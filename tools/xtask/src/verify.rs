use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const VERSIONS_FILE: &str = ".github/verify-versions.env";

// Exhaustive `0..=0xFFFF` / `0..=0x10_FFFF` scalar sweep tests over pure integer
// tables that Verus proves unboundedly; skipping them keeps Miri fast while still
// checking all real slice, buffer, shaping, layout, placement, and alloc paths.
const MIRI_EXHAUSTIVE_UNICODE_SKIPS: &[&str] = &[
    "properties::tests::open_and_close_punctuation_u32_tables_match_char_sets",
    "properties::tests::wide_single_scalar_matches_narrow_cell_width_across_unicode",
    "unicode::tests::script_fast_path_matches_reference_across_bmp_prefix",
    "unicode::tests::fast_cluster_end_and_wide_break_match_reference",
    "unicode::tests::cluster_is_wide_matches_cell_width_across_single_and_multi_scalars",
    "bidi::tests::utf8_bytes_ltr_safe_soundness_across_all_unicode_scalars",
];

struct ToolVersions {
    kani_version: String,
    verus_release: String,
    verus_version: String,
    verus_toolchain: String,
    miri_toolchain: String,
}

impl ToolVersions {
    fn load(root: &Path) -> Result<Self, String> {
        let path = root.join(VERSIONS_FILE);
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        let mut map = BTreeMap::new();
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim().to_owned(), v.trim().to_owned());
            }
        }
        let get = |key: &str| -> Result<String, String> {
            map.get(key)
                .cloned()
                .ok_or_else(|| format!("missing `{key}` in {VERSIONS_FILE}"))
        };
        Ok(Self {
            kani_version: get("KANI_VERSION")?,
            verus_release: get("VERUS_RELEASE")?,
            verus_version: get("VERUS_VERSION")?,
            verus_toolchain: get("VERUS_TOOLCHAIN")?,
            miri_toolchain: get("MIRI_TOOLCHAIN")?,
        })
    }
}

pub(crate) fn run(root: &Path, args: &[String]) -> Result<(), String> {
    let versions = ToolVersions::load(root)?;

    let targets: Vec<&str> = if args.is_empty() {
        vec!["verus", "miri", "kani"]
    } else {
        args.iter().map(String::as_str).collect()
    };

    if targets
        .iter()
        .any(|&a| matches!(a, "-h" | "--help" | "help"))
    {
        print_usage();
        return Ok(());
    }

    let mut run_verus = false;
    let mut run_miri = false;
    let mut run_kani = false;
    for target in targets {
        match target {
            "all" => {
                run_verus = true;
                run_miri = true;
                run_kani = true;
            }
            "verus" => run_verus = true,
            "miri" => run_miri = true,
            "kani" => run_kani = true,
            other => {
                print_usage();
                return Err(format!("unknown verify target `{other}`"));
            }
        }
    }

    if run_verus {
        cmd_verus(root, &versions)?;
    }
    if run_miri {
        cmd_miri(root, &versions)?;
    }
    if run_kani {
        cmd_kani(root, &versions)?;
    }

    println!("  verification completed.");
    Ok(())
}

fn print_usage() {
    println!("usage: cargo xtask verify [all|verus|miri|kani]");
    println!();
    println!("Runs formal verification suites pinned in {VERSIONS_FILE}:");
    println!("  verus  Unbounded SMT proofs for textflow pure math kernels");
    println!("  miri   Dynamic UB checks for textflow core, shaping, layout, and workspace tests");
    println!("  kani   Bounded model checking harnesses for textflow pipelines");
}

fn cmd_verus(root: &Path, versions: &ToolVersions) -> Result<(), String> {
    println!(
        "  -> Verus ({}) - textflow unbounded proofs",
        versions.verus_version
    );
    let verus_bin = find_verus_binary().ok_or_else(|| {
        format!(
            "verus binary not found. Set VERUS_BIN, add `verus` to PATH, or unpack {} into ~/.local/share/verus/ (requires rustup toolchain `{}`)",
            versions.verus_release, versions.verus_toolchain
        )
    })?;

    let ver = Command::new(&verus_bin)
        .arg("--version")
        .output()
        .map_err(|e| format!("failed to run {}: {e}", verus_bin.display()))?;
    if !ver.status.success() {
        return Err(format!(
            "verus --version failed:\n{}",
            String::from_utf8_lossy(&ver.stderr)
        ));
    }
    let ver_stdout = String::from_utf8_lossy(&ver.stdout);
    if !ver_stdout.contains(&versions.verus_version) {
        eprintln!(
            "  warning: verus version mismatch: expected {}, got:\n{}",
            versions.verus_version,
            ver_stdout.trim()
        );
    }

    run_checked(
        Command::new(&verus_bin)
            .args([
                "--crate-type=lib",
                "--edition=2021",
                "proofs/verus/lib.rs",
                "--time",
            ])
            .current_dir(root),
        "verus (textflow)",
    )
}

fn find_verus_binary() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("VERUS_BIN") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }
    if Command::new("verus")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        return Some(PathBuf::from("verus"));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let candidates = [
        home.join(".local/share/verus/verus-arm64-macos/verus"),
        home.join(".local/share/verus/verus-x86-macos/verus"),
        home.join(".local/share/verus/verus-x86-linux/verus"),
        home.join(".local/share/verus/verus-arm64-linux/verus"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn cmd_miri(root: &Path, versions: &ToolVersions) -> Result<(), String> {
    println!(
        "  -> Miri ({}) - textflow UB checks",
        versions.miri_toolchain
    );
    let cargo_path = rustup_toolchain_cargo(&versions.miri_toolchain).ok_or_else(|| {
        format!(
            "nightly Miri toolchain `{}` not found (install: rustup toolchain install {} --component miri --component rust-src)",
            versions.miri_toolchain, versions.miri_toolchain
        )
    })?;
    let bin_dir = cargo_path
        .parent()
        .ok_or("failed to determine nightly cargo bin directory")?;
    let path_env = prepend_to_path(bin_dir);

    let check = Command::new(&cargo_path)
        .args(["miri", "--version"])
        .env("PATH", &path_env)
        .output()
        .map_err(|e| format!("failed to execute cargo miri: {e}"))?;
    if !check.status.success() {
        return Err(format!(
            "cargo miri unavailable on toolchain `{}` (install: rustup component add --toolchain {} miri rust-src)",
            versions.miri_toolchain, versions.miri_toolchain
        ));
    }

    let mut core_cmd = Command::new(&cargo_path);
    core_cmd
        .args([
            "miri",
            "test",
            "--no-default-features",
            "--lib",
            "--test",
            "textflow_core",
            "--",
        ])
        .env("PATH", &path_env)
        .current_dir(root);
    for skip in MIRI_EXHAUSTIVE_UNICODE_SKIPS {
        core_cmd.args(["--skip", skip]);
    }
    run_checked(&mut core_cmd, "miri (no-default-features)")?;

    let mut all_cmd = Command::new(&cargo_path);
    all_cmd
        .args([
            "miri",
            "test",
            "--all-features",
            "--lib",
            "--test",
            "textflow_core",
            "--test",
            "textflow_shaping",
            "--test",
            "textflow_workspace",
            "--",
        ])
        .env("PATH", &path_env)
        .current_dir(root);
    for skip in MIRI_EXHAUSTIVE_UNICODE_SKIPS {
        all_cmd.args(["--skip", skip]);
    }
    run_checked(&mut all_cmd, "miri (all-features)")
}

fn cmd_kani(root: &Path, versions: &ToolVersions) -> Result<(), String> {
    println!(
        "  -> Kani ({}) - textflow bounded proofs",
        versions.kani_version
    );
    let ver = Command::new("cargo-kani").arg("--version").output().map_err(|_| {
        format!(
            "cargo-kani not found (install: cargo install --locked kani-verifier --version {} && cargo kani setup)",
            versions.kani_version
        )
    })?;
    if !ver.status.success() {
        return Err("cargo-kani --version failed".into());
    }
    let ver_stdout = String::from_utf8_lossy(&ver.stdout);
    if !ver_stdout.contains(&versions.kani_version) {
        eprintln!(
            "  warning: kani version mismatch: expected {}, got {}",
            versions.kani_version,
            ver_stdout.trim()
        );
    }

    run_checked(
        Command::new("cargo-kani")
            .args([
                "kani",
                "--lib",
                "--no-default-features",
                "-j",
                "--output-format=terse",
            ])
            .current_dir(root),
        "kani (no-default-features)",
    )?;

    run_checked(
        Command::new("cargo-kani")
            .args([
                "kani",
                "--lib",
                "--all-features",
                "-j",
                "--output-format=terse",
            ])
            .current_dir(root),
        "kani (all-features)",
    )
}

fn rustup_toolchain_cargo(toolchain: &str) -> Option<PathBuf> {
    let out = Command::new("rustup")
        .args(["which", "--toolchain", toolchain, "cargo"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let trimmed = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

fn prepend_to_path(dir: &Path) -> OsString {
    let mut paths = vec![dir.to_path_buf()];
    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    std::env::join_paths(paths).unwrap_or_else(|_| dir.as_os_str().to_os_string())
}

fn run_checked(cmd: &mut Command, label: &str) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("failed to launch {label}: {e}"))?;
    if !status.success() {
        return Err(format!("{label} exited non-zero"));
    }
    Ok(())
}
