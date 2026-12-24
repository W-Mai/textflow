use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use syn::visit::Visit;

/// All Rust crates in the textflow repository (each sub-crate is a standalone package).
const REPO_CRATES: &[&str] = &[
    ".",
    "playground",
    "tools/extract-docs",
    "tools/xtask",
    "tools/budget-probe",
    "examples/esp32c3",
];

/// Single canonical location allowed to implement `GlobalAlloc` across the repository.
const CANONICAL_GLOBAL_ALLOC_PATH: &str = "tests/support/alloc_track.rs";

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Summary {
    pub(crate) crates_checked: usize,
    pub(crate) src_files_checked: usize,
    pub(crate) test_files_checked: usize,
}

pub(crate) fn run(root: &Path) -> Result<(), String> {
    match check_workspace(root) {
        Ok(summary) => {
            println!(
                "test-layout passed ({} crates, {} src files, {} test files).",
                summary.crates_checked, summary.src_files_checked, summary.test_files_checked
            );
            Ok(())
        }
        Err(violations) => {
            let mut msg = format!(
                "test-layout failed with {} violation(s):\n",
                violations.len()
            );
            for violation in violations {
                msg.push_str("  - ");
                msg.push_str(&violation);
                msg.push('\n');
            }
            Err(msg)
        }
    }
}

pub(crate) fn check_workspace(root: &Path) -> Result<Summary, Vec<String>> {
    let mut violations = Vec::new();
    let mut summary = Summary::default();

    for &rel_crate in REPO_CRATES {
        let crate_dir = if rel_crate == "." {
            root.to_path_buf()
        } else {
            root.join(rel_crate)
        };
        if !crate_dir.join("Cargo.toml").is_file() {
            continue;
        }
        summary.crates_checked += 1;
        check_crate(root, rel_crate, &crate_dir, &mut summary, &mut violations);
    }

    if violations.is_empty() {
        Ok(summary)
    } else {
        Err(violations)
    }
}

fn check_crate(
    repo_root: &Path,
    rel_crate: &str,
    crate_dir: &Path,
    summary: &mut Summary,
    violations: &mut Vec<String>,
) {
    let manifest_text = fs::read_to_string(crate_dir.join("Cargo.toml")).unwrap_or_default();
    let test_required_features = parse_test_required_features(&manifest_text);
    let has_contract_metadata = manifest_text.contains("contract-tests");

    // 1. Check `src/` for R1, R2, R2b, and R6.
    let src_dir = crate_dir.join("src");
    if src_dir.is_dir() {
        for file in collect_rs_files(&src_dir) {
            summary.src_files_checked += 1;
            let rel_from_root = rel_posix(&file, repo_root);
            let rel_from_src = rel_posix(&file, &src_dir);
            let file_name = file
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();

            // R1: zero test-only files inside `src/`.
            let in_tests_subdir = rel_from_src.split('/').any(|seg| seg == "tests");
            let is_forbidden_name = file_name == "tests.rs"
                || file_name == "test_support.rs"
                || file_name.ends_with("_tests.rs")
                || file_name.ends_with("_test.rs");
            if in_tests_subdir || is_forbidden_name {
                violations.push(format!(
                    "[R1] test-only file under src/: {rel_from_root} (move to {rel_crate}/tests/unit/)"
                ));
            }

            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };

            let maybe_test =
                text.contains("test") || text.contains("kani") || text.contains("verus_keep_ghost");
            let maybe_alloc = text.contains("GlobalAlloc");
            if maybe_test || maybe_alloc {
                if let Ok(parsed) = syn::parse_file(&text) {
                    if maybe_alloc {
                        let mut alloc_visitor = GlobalAllocVisitor {
                            file: &rel_from_root,
                            violations,
                        };
                        alloc_visitor.visit_file(&parsed);
                    }
                    if maybe_test {
                        let mut visitor = SrcTestHygieneVisitor {
                            file: &rel_from_root,
                            violations,
                        };
                        visitor.visit_file(&parsed);
                    }
                }
            }
        }
    }

    // 2. Check `tests/` for R3, R4, R5, R6, and R7.
    let tests_dir = crate_dir.join("tests");
    if !tests_dir.is_dir() {
        return;
    }

    let mut integration_targets: Vec<(String, Vec<PathBuf>)> = Vec::new();
    if let Ok(entries) = fs::read_dir(&tests_dir) {
        let mut sorted_entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        sorted_entries.sort();
        for path in sorted_entries {
            if path.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
                // R3: disallow loose `tests/*.rs` binaries.
                violations.push(format!(
                    "[R3] loose integration test binary {}: group into tests/<crate>_<domain>/main.rs",
                    rel_posix(&path, repo_root)
                ));
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    integration_targets.push((stem.to_owned(), vec![path]));
                }
            } else if path.is_dir() {
                let main_rs = path.join("main.rs");
                if main_rs.is_file() {
                    if let Some(dir_name) = path.file_name().and_then(|s| s.to_str()) {
                        if dir_name == "unit" {
                            violations.push(format!(
                                "[R3] {} is auto-discovered by Cargo as an integration test binary; rename to tests/unit/main_tests.rs",
                                rel_posix(&main_rs, repo_root)
                            ));
                        } else {
                            let files = collect_rs_files(&path);
                            integration_targets.push((dir_name.to_owned(), files));
                        }
                    }
                }
            }
        }
    }

    // R7: inner `#![cfg(...feature...)]` in integration test targets must declare `[[test]] required-features`.
    for (target_name, files) in integration_targets {
        for file_path in files {
            let Ok(text) = fs::read_to_string(&file_path) else {
                continue;
            };
            if !text.contains("feature") {
                continue;
            }
            let Ok(parsed) = syn::parse_file(&text) else {
                continue;
            };
            let (required_by_cfg, any_feature_gates) = extract_inner_feature_gates(&parsed.attrs);
            let declared = test_required_features.get(&target_name);
            if !required_by_cfg.is_empty() {
                let missing: Vec<_> = required_by_cfg
                    .iter()
                    .filter(|feat| !declared.is_some_and(|set| set.contains(*feat)))
                    .cloned()
                    .collect();
                if !missing.is_empty() {
                    violations.push(format!(
                        "[R7] {} gates target `{target_name}` with inner `#![cfg(...)]` for feature(s) {:?} without matching `[[test]] required-features` in Cargo.toml",
                        rel_posix(&file_path, repo_root),
                        missing
                    ));
                }
            }
            if !any_feature_gates.is_empty() && declared.is_none() {
                violations.push(format!(
                    "[R7] {} gates target `{target_name}` with inner `#![cfg(any(...))]` for feature(s) {:?} without `[[test]] required-features` in Cargo.toml",
                    rel_posix(&file_path, repo_root),
                    any_feature_gates
                ));
            }
        }
    }

    let mut trybuild_calls: Vec<String> = Vec::new();
    for file in collect_rs_files(&tests_dir) {
        summary.test_files_checked += 1;
        let rel_from_root = rel_posix(&file, repo_root);
        let rel_from_tests = rel_posix(&file, &tests_dir);
        let is_unit_dir = rel_from_tests.starts_with("unit/");

        let is_trybuild_fixture = rel_from_tests.contains("/fail/")
            || rel_from_tests.contains("/pass/")
            || rel_from_tests.starts_with("ui/");
        if is_trybuild_fixture {
            continue;
        }

        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };

        let maybe_alloc =
            rel_from_root != CANONICAL_GLOBAL_ALLOC_PATH && text.contains("GlobalAlloc");
        let maybe_trybuild = text.contains("TestCases");
        let maybe_src_pierce = !is_unit_dir && text.contains("src/");
        if !maybe_alloc && !maybe_trybuild && !maybe_src_pierce {
            continue;
        }

        let Ok(parsed) = syn::parse_file(&text) else {
            continue;
        };

        // R6: single `impl GlobalAlloc` across repository.
        if maybe_alloc {
            let mut alloc_visitor = GlobalAllocVisitor {
                file: &rel_from_root,
                violations,
            };
            alloc_visitor.visit_file(&parsed);
        }

        // R4: at most one `trybuild::TestCases::new()` per crate.
        if maybe_trybuild {
            let mut trybuild_visitor = TrybuildVisitor::default();
            trybuild_visitor.visit_file(&parsed);
            for _ in 0..trybuild_visitor.count {
                trybuild_calls.push(rel_from_root.clone());
            }
        }

        // R5: disallow `#[path = "...src/..."]` or `include!("...src/...")` outside `tests/unit/`.
        if maybe_src_pierce {
            let mut visitor = SrcPiercingVisitor {
                file: &rel_from_root,
                violations,
            };
            visitor.visit_file(&parsed);
        }
    }

    if trybuild_calls.len() > 1 {
        violations.push(format!(
            "[R4] crate `{rel_crate}` creates {} trybuild::TestCases instances (max 1): {}",
            trybuild_calls.len(),
            trybuild_calls.join(", ")
        ));
    }
    if !trybuild_calls.is_empty() && !has_contract_metadata {
        violations.push(format!(
            "[R4] crate `{rel_crate}` runs trybuild ({}) without registering `[package.metadata.ci].contract-tests` in Cargo.toml",
            trybuild_calls.join(", ")
        ));
    }
}

struct GlobalAllocVisitor<'a> {
    file: &'a str,
    violations: &'a mut Vec<String>,
}

impl<'ast> Visit<'ast> for GlobalAllocVisitor<'_> {
    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if node.trait_.as_ref().is_some_and(|(_, path, _)| {
            path.segments
                .last()
                .is_some_and(|seg| seg.ident == "GlobalAlloc")
        }) {
            self.violations.push(format!(
                "[R6] duplicate `impl GlobalAlloc` in {} (use `{CANONICAL_GLOBAL_ALLOC_PATH}`)",
                self.file
            ));
        }
        syn::visit::visit_item_impl(self, node);
    }
}

#[derive(Default)]
struct TrybuildVisitor {
    count: usize,
}

impl<'ast> Visit<'ast> for TrybuildVisitor {
    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let syn::Expr::Path(expr_path) = node.func.as_ref() {
            let mut rev = expr_path.path.segments.iter().rev();
            if rev.next().is_some_and(|seg| seg.ident == "new")
                && rev.next().is_some_and(|seg| seg.ident == "TestCases")
            {
                self.count += 1;
            }
        }
        syn::visit::visit_expr_call(self, node);
    }
}

struct SrcTestHygieneVisitor<'a> {
    file: &'a str,
    violations: &'a mut Vec<String>,
}

impl<'ast> Visit<'ast> for SrcTestHygieneVisitor<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        let mut flagged = false;
        if has_test_attr(&node.attrs) {
            self.violations.push(format!(
                "[R2] standalone `#[test]` fn `{}` inside src/: {} (move to tests/unit/)",
                node.sig.ident, self.file
            ));
            flagged = true;
        }
        if has_kani_proof_attr(&node.attrs) {
            self.violations.push(format!(
                "[R2] standalone `#[kani::proof]` fn `{}` inside src/: {} (move to proofs/kani/)",
                node.sig.ident, self.file
            ));
            flagged = true;
        }
        if !flagged && is_cfg_test_only(&node.attrs) {
            self.violations.push(format!(
                "[R2b] `#[cfg(test)]`-only fn `{}` inside src/: {} (move to tests/unit/)",
                node.sig.ident, self.file
            ));
            return;
        }
        syn::visit::visit_item_fn(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        if has_test_attr(&node.attrs) {
            self.violations.push(format!(
                "[R2] standalone `#[test]` method `{}` inside src/: {} (move to tests/unit/)",
                node.sig.ident, self.file
            ));
            return;
        }
        if has_kani_proof_attr(&node.attrs) {
            self.violations.push(format!(
                "[R2] standalone `#[kani::proof]` method `{}` inside src/: {} (move to proofs/kani/)",
                node.sig.ident, self.file
            ));
            return;
        }
        if is_cfg_test_only(&node.attrs) {
            self.violations.push(format!(
                "[R2b] `#[cfg(test)]`-only method `{}` inside src/: {} (move inherent impl to tests/unit/)",
                node.sig.ident, self.file
            ));
            return;
        }
        syn::visit::visit_impl_item_fn(self, node);
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if is_cfg_test_only(&node.attrs) {
            self.violations.push(format!(
                "[R2b] `#[cfg(test)]`-only `impl` block inside src/: {} (move to tests/unit/)",
                self.file
            ));
            return;
        }
        syn::visit::visit_item_impl(self, node);
    }

    fn visit_item_struct(&mut self, node: &'ast syn::ItemStruct) {
        if is_cfg_test_only(&node.attrs) {
            self.violations.push(format!(
                "[R2b] `#[cfg(test)]`-only struct `{}` inside src/: {} (move to tests/unit/)",
                node.ident, self.file
            ));
            return;
        }
        syn::visit::visit_item_struct(self, node);
    }

    fn visit_item_enum(&mut self, node: &'ast syn::ItemEnum) {
        if is_cfg_test_only(&node.attrs) {
            self.violations.push(format!(
                "[R2b] `#[cfg(test)]`-only enum `{}` inside src/: {} (move to tests/unit/)",
                node.ident, self.file
            ));
            return;
        }
        syn::visit::visit_item_enum(self, node);
    }

    fn visit_item_union(&mut self, node: &'ast syn::ItemUnion) {
        if is_cfg_test_only(&node.attrs) {
            self.violations.push(format!(
                "[R2b] `#[cfg(test)]`-only union `{}` inside src/: {} (move to tests/unit/)",
                node.ident, self.file
            ));
            return;
        }
        syn::visit::visit_item_union(self, node);
    }

    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        if is_cfg_test_only(&node.attrs) {
            self.violations.push(format!(
                "[R2b] `#[cfg(test)]`-only trait `{}` inside src/: {} (move to tests/unit/)",
                node.ident, self.file
            ));
            return;
        }
        syn::visit::visit_item_trait(self, node);
    }

    fn visit_item_type(&mut self, node: &'ast syn::ItemType) {
        if is_cfg_test_only(&node.attrs) {
            self.violations.push(format!(
                "[R2b] `#[cfg(test)]`-only type `{}` inside src/: {} (move to tests/unit/)",
                node.ident, self.file
            ));
            return;
        }
        syn::visit::visit_item_type(self, node);
    }

    fn visit_item_const(&mut self, node: &'ast syn::ItemConst) {
        if is_cfg_test_only(&node.attrs) {
            self.violations.push(format!(
                "[R2b] `#[cfg(test)]`-only const `{}` inside src/: {} (move to tests/unit/)",
                node.ident, self.file
            ));
            return;
        }
        syn::visit::visit_item_const(self, node);
    }

    fn visit_item_static(&mut self, node: &'ast syn::ItemStatic) {
        if is_cfg_test_only(&node.attrs) {
            self.violations.push(format!(
                "[R2b] `#[cfg(test)]`-only static `{}` inside src/: {} (move to tests/unit/)",
                node.ident, self.file
            ));
            return;
        }
        syn::visit::visit_item_static(self, node);
    }

    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        if is_cfg_test_only(&node.attrs) {
            self.violations.push(format!(
                "[R2b] `#[cfg(test)]`-only `use` inside src/: {} (move to tests/unit/)",
                self.file
            ));
            return;
        }
        syn::visit::visit_item_use(self, node);
    }

    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        if node.content.is_some() {
            if is_cfg_test_only(&node.attrs) {
                self.violations.push(format!(
                    "[R2] inline `#[cfg(test)] mod {} {{ ... }}` inside src/: {} (extract to tests/unit/)",
                    node.ident, self.file
                ));
                return;
            }
            if is_cfg_only(&node.attrs, "kani") {
                self.violations.push(format!(
                    "[R2] inline `#[cfg(kani)] mod {} {{ ... }}` inside src/: {} (extract to proofs/kani/)",
                    node.ident, self.file
                ));
                return;
            }
            if is_cfg_only(&node.attrs, "verus_keep_ghost") {
                self.violations.push(format!(
                    "[R2] inline `#[cfg(verus_keep_ghost)] mod {} {{ ... }}` inside src/: {} (extract to proofs/verus/)",
                    node.ident, self.file
                ));
                return;
            }
        } else {
            if is_cfg_test_only(&node.attrs)
                && !has_path_attr_containing(&node.attrs, "tests/unit/")
            {
                self.violations.push(format!(
                    "[R2] external `#[cfg(test)] mod {};` inside src/: {} must point into `tests/unit/` via `#[path = \"...\"]`",
                    node.ident, self.file
                ));
                return;
            }
            if is_cfg_only(&node.attrs, "kani")
                && !has_path_attr_containing(&node.attrs, "proofs/kani/")
            {
                self.violations.push(format!(
                    "[R2] external `#[cfg(kani)] mod {};` inside src/: {} must point into `proofs/kani/` via `#[path = \"...\"]`",
                    node.ident, self.file
                ));
                return;
            }
            if is_cfg_only(&node.attrs, "verus_keep_ghost")
                && !has_path_attr_containing(&node.attrs, "proofs/verus/")
            {
                self.violations.push(format!(
                    "[R2] external `#[cfg(verus_keep_ghost)] mod {};` inside src/: {} must point into `proofs/verus/` via `#[path = \"...\"]`",
                    node.ident, self.file
                ));
                return;
            }
        }
        syn::visit::visit_item_mod(self, node);
    }
}

struct SrcPiercingVisitor<'a> {
    file: &'a str,
    violations: &'a mut Vec<String>,
}

impl<'ast> Visit<'ast> for SrcPiercingVisitor<'_> {
    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
        if attr.path().is_ident("path") {
            if let syn::Meta::NameValue(nv) = &attr.meta {
                if let syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(lit),
                    ..
                }) = &nv.value
                {
                    let val = lit.value();
                    if val.contains("src/") {
                        self.violations.push(format!(
                            "[R5] integration test {} pierces private source via `#[path = \"{val}\"]` (move to tests/unit/)",
                            self.file
                        ));
                    }
                }
            }
        }
        syn::visit::visit_attribute(self, attr);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if mac.path.is_ident("include") {
            if let Ok(lit) = syn::parse2::<syn::LitStr>(mac.tokens.clone()) {
                let val = lit.value();
                if val.contains("src/") {
                    self.violations.push(format!(
                        "[R5] integration test {} pierces private source via `include!(\"{val}\")` (move to tests/unit/)",
                        self.file
                    ));
                }
            }
        }
        syn::visit::visit_macro(self, mac);
    }
}

fn has_path_attr_containing(attrs: &[syn::Attribute], needle: &str) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("path") {
            return false;
        }
        if let syn::Meta::NameValue(nv) = &attr.meta {
            if let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(lit),
                ..
            }) = &nv.value
            {
                return lit.value().contains(needle);
            }
        }
        false
    })
}

fn has_test_attr(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let segs: Vec<_> = attr
            .path()
            .segments
            .iter()
            .map(|seg| seg.ident.to_string())
            .collect();
        segs.last().is_some_and(|last| last == "test")
            && (segs.len() == 1 || segs.ends_with(&["v1".into(), "test".into()]))
    })
}

fn has_kani_proof_attr(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let segs: Vec<_> = attr
            .path()
            .segments
            .iter()
            .map(|seg| seg.ident.to_string())
            .collect();
        segs.len() == 2 && segs[0] == "kani" && segs[1] == "proof"
    })
}

fn is_cfg_test_only(attrs: &[syn::Attribute]) -> bool {
    is_cfg_only(attrs, "test")
}

fn is_cfg_only(attrs: &[syn::Attribute], flag: &str) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("cfg") {
            return false;
        }
        let Ok(meta) = attr.parse_args::<syn::Meta>() else {
            return false;
        };
        meta_requires_flag(&meta, flag)
    })
}

fn meta_requires_flag(meta: &syn::Meta, flag: &str) -> bool {
    match meta {
        syn::Meta::Path(path) => path.is_ident(flag),
        syn::Meta::List(list) if list.path.is_ident("all") => list
            .parse_args_with(
                syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
            )
            .is_ok_and(|items| items.iter().any(|item| meta_requires_flag(item, flag))),
        _ => false,
    }
}

fn extract_inner_feature_gates(attrs: &[syn::Attribute]) -> (Vec<String>, Vec<String>) {
    let mut required = Vec::new();
    let mut any_gates = Vec::new();
    for attr in attrs {
        if !matches!(attr.style, syn::AttrStyle::Inner(_)) || !attr.path().is_ident("cfg") {
            continue;
        }
        if let Ok(meta) = attr.parse_args::<syn::Meta>() {
            collect_feature_gates(&meta, &mut required, &mut any_gates);
        }
    }
    (required, any_gates)
}

fn collect_feature_gates(
    meta: &syn::Meta,
    required: &mut Vec<String>,
    any_gates: &mut Vec<String>,
) {
    match meta {
        syn::Meta::NameValue(nv) if nv.path.is_ident("feature") => {
            if let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(lit),
                ..
            }) = &nv.value
            {
                required.push(lit.value());
            }
        }
        syn::Meta::List(list) if list.path.is_ident("all") => {
            if let Ok(items) = list.parse_args_with(
                syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
            ) {
                for item in &items {
                    collect_feature_gates(item, required, any_gates);
                }
            }
        }
        syn::Meta::List(list) if list.path.is_ident("any") => {
            if let Ok(items) = list.parse_args_with(
                syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
            ) {
                for item in &items {
                    collect_any_features(item, any_gates);
                }
            }
        }
        _ => {}
    }
}

fn collect_any_features(meta: &syn::Meta, out: &mut Vec<String>) {
    match meta {
        syn::Meta::NameValue(nv) if nv.path.is_ident("feature") => {
            if let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(lit),
                ..
            }) = &nv.value
            {
                out.push(lit.value());
            }
        }
        syn::Meta::List(list) if list.path.is_ident("all") || list.path.is_ident("any") => {
            if let Ok(items) = list.parse_args_with(
                syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
            ) {
                for item in &items {
                    collect_any_features(item, out);
                }
            }
        }
        _ => {}
    }
}

fn extract_quoted_strings(s: &str, out: &mut BTreeSet<String>) {
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            let mut val = String::new();
            for next in chars.by_ref() {
                if next == '"' {
                    break;
                }
                val.push(next);
            }
            if !val.is_empty() {
                out.insert(val);
            }
        }
    }
}

fn parse_test_required_features(manifest: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut in_test = false;
    let mut cur_name: Option<String> = None;
    let mut cur_feats: BTreeSet<String> = BTreeSet::new();
    let mut in_req_array = false;

    let flush = |name: &mut Option<String>,
                 feats: &mut BTreeSet<String>,
                 map: &mut BTreeMap<String, BTreeSet<String>>| {
        if let Some(target) = name.take() {
            if !feats.is_empty() {
                map.insert(target, std::mem::take(feats));
            }
        }
        feats.clear();
    };

    for raw_line in manifest.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            flush(&mut cur_name, &mut cur_feats, &mut map);
            in_test = line == "[[test]]";
            in_req_array = false;
            continue;
        }
        if !in_test {
            continue;
        }
        if let Some(rest) = line.strip_prefix("name") {
            if let Some(after_eq) = rest.trim_start().strip_prefix('=') {
                let mut vals = BTreeSet::new();
                extract_quoted_strings(after_eq, &mut vals);
                cur_name = vals.into_iter().next();
                continue;
            }
        }
        if let Some(rest) = line.strip_prefix("required-features") {
            if let Some(after_eq) = rest.trim_start().strip_prefix('=') {
                in_req_array = true;
                extract_quoted_strings(after_eq, &mut cur_feats);
                if after_eq.contains(']') {
                    in_req_array = false;
                }
                continue;
            }
        }
        if in_req_array {
            extract_quoted_strings(line, &mut cur_feats);
            if line.contains(']') {
                in_req_array = false;
            }
        }
    }
    flush(&mut cur_name, &mut cur_feats, &mut map);
    map
}

fn collect_rs_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect_rs_files_inner(dir, &mut out);
    out.sort();
    out
}

fn collect_rs_files_inner(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files_inner(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn rel_posix(path: &Path, base: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
