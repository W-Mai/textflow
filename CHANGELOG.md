# Changelog

## [0.5.0] - 2026-12-25

### Added

- `textflow::simple` provides zero-scratch, zero-allocation left-to-right paragraph layout directly over `&[&dyn GlyphSource]` (`SimpleLayoutOptions`, `SimpleLayoutError`, `layout_into`) without referencing Unicode, bidi, or complex-shaping tables:
  - Supports multi-source font fallback, optional `GlyphSource::kerning`, `WrapMode`, `Alignment::{Start, Center, End}`, `TextSpacing`, `Overflow::{Clip, Ellipsis}` (preferring `…` with `...` fallback and exact kerning undo across truncated glyph pairs), `\r\n`/`\r`/`\n` hard-break normalization, and optional `CaretStop` emission (`carets_out: Option<&mut [CaretStop]>`).
  - Fails closed with `SimpleLayoutError::UnsupportedCapability` on unsupported paragraph options (`BaseDirection::RightToLeft`, non-empty `FontFeature` slices, `Alignment::Justify`, variable `LineWidthProvider`, `\t` with uniform `TabStops`) and Unicode scalar ranges requiring bidirectional reordering, complex shaping, or multi-scalar grapheme composition.
  - Backed by unbounded Verus proofs (`src/simple_math.rs`, `proofs/verus/simple_math.rs`), Kani bounded harnesses (`proofs/kani/simple.rs`), and Miri checks.

### Fixed

- Included `proofs/kani/**` in packaged crates (excluding only `proofs/verus/**` in `Cargo.toml`) so downstream `cargo kani` verification compiles `textflow-rs` cleanly under `--cfg kani`.

## [0.4.0] - 2026-12-25

### Breaking Changes

- Added `ShapeError::CoordinateOverflow` for checked signed 32-bit kerning accumulation in `SimpleTypeface::shape_into` (eliminating debug overflow panics / release wrapping on extreme advance + kerning pairs).

### Added

- `Typeface::has_kerning` and `GlyphSource::has_kerning` (defaulting to `true`) allow non-kerned and bitmap/CJK faces to bypass redundant Pass-2 line-edge reshaping safely.
- Crate-level `#![forbid(unsafe_code)]` enforcing zero unsafe code across the entire `textflow` library.
- Formal verification suite (`cargo xtask verify [all|verus|miri|kani]`) with zero runtime dependencies in `Cargo.toml`:
  - **Verus** unbounded SMT proofs (`proofs/verus/`, 325 verified, 0 errors, 0 `assume`/`admit`) covering pure `no_std` math kernels in `src/{unicode,bidi,shaping,placement,layout,workspace}_math.rs`.
  - **Kani** bounded model checking harnesses (`proofs/kani/`, 15 `--no-default-features` + 63 `--all-features` harnesses verified).
  - **Miri** dynamic UB checks across minimal and full feature sets (`cargo +nightly miri test`).
- Static test-layout gate (`cargo xtask test-layout`) and GitHub Actions CI/verification workflows (`.github/workflows/{ci,verify}.yml`) covering the 10-entry feature matrix, `riscv32imc-unknown-none-elf` cross-compilation, MSRV 1.85, and WASM budget checks.

### Changed

- Hot-path embedded performance & code-size optimizations across `unicode`, `bidi`, `shaping`, `layout`, `placement`, and `workspace`:
  - UTF-8 lead-byte fast paths for `next_cluster_end`, `allows_wide_cluster_break`, `BidiText::resolve` (single-pass LTR fast path for ASCII, Latin-1, CJK, and fullwidth punctuation), `SimpleTypeface::shape_into`, and `LogicalRuns::resolve`.
  - `WrapMode::NoWrap` single-line break fast path, O(1) `all_runs_safe_monotonic` break checks, zero-spacing early-out in `cluster_spacing`, Pass-2 initial-glyph reuse, `ParagraphBuilder::push_line` hot/cold split, `GlyphRun` shrink (32 B → 20 B), compact `LineBreaks` (16 B on 32-bit), and O(1) steady-state `TextWorkspace::prepare` fast-out.
  - Replaced `u128`/`i128` software division (`__udivti3`) in `placement` with division-free restoring integer square roots + `u64`/`i64` geometry and active-segment caching in `PolylineCursor`.
  - Upgraded `Arabic`, `Devanagari`, and cluster normalization passes in `shaping::scripts` from O(N²) to O(N) and eliminated eager `notdef_glyph()` lookups in `ScriptTypeface`.
  - Decoupled `unicode::cluster_is_wide` from `CellWidth::of_with` and `is_ambiguous`, removing 4 remaining `.unwrap()`/`.expect()` sites from `no_std` production paths.
- Refactored tests to strict zero-test-code `src/` architecture (`tests/unit/` mirrors + grouped `tests/textflow_{core,shaping,workspace}/main.rs` with `[[test]] required-features`).

### Fixed

- Fixed signed `i64` overflow in `placement::validate_unit` for extreme `(i32::MIN, i32::MIN)` tangent vectors by evaluating squared magnitude in `u64`.

## [0.3.5] - 2026-12-23

### Added

- `CellWidth`, `AmbiguousWidth`, `WidthStability`, `display_width`, and `display_width_with` measure monospace and terminal display columns for CJK, fullwidth forms, Emoji sequences, and ambiguous symbols while keeping box-drawing and Braille glyphs strictly 1 column wide.
- `Graphemes` implements `DoubleEndedIterator` and `FusedIterator`; `Grapheme` implements `AsRef<str>` with `cell_width` / `cell_width_with`; and `is_grapheme_boundary`, `floor_grapheme_boundary`, `ceil_grapheme_boundary`, `prev_grapheme_boundary`, and `next_grapheme_boundary` provide O(1)-amortized cluster boundary navigation.
- Zero-division-safe `TabStops` (`None` / `Uniform(NonZeroUsize)`) and `TextFlow::with_tab_stops` / `LayoutOptions::with_tab_stops` add pen-position-aware `\t` expansion across both monospace `Lines` and shaped `ParagraphLayout` (including glyph advances, wrapping, and caret stops).

### Fixed

- Emoji skin-tone modifiers (`U+1F3FB..=U+1F3FF`) are classified as `Extend` before `ExtendedPictographic`, preventing UAX #29 cluster splits on skin-tone emoji such as `👍🏽`.
- `LineBreaks` (`FusedIterator`) never emits `Allowed` line-break opportunities inside extended grapheme clusters (such as ZWJ or skin-tone sequences) and recognizes fullwidth ASCII/punctuation forms as wide.

## [0.3.4] - 2026-11-06

### Fixed

- Slice and array baseline providers compile on Rust 1.85 without requiring static baseline storage.

- Leading, consecutive and trailing paragraph breaks retain empty lines and bounded caret positions, including CRLF without an intermediate caret.

- Paragraph separators bypass font coverage and both shaping passes. LF, CR and CRLF retain their source ranges without producing missing glyphs or contributing width.

## [0.3.3] - 2026-09-25

### Added

- `TextWorkspace::try_new_bounded` reserves fixed private layout capacities before use, and `reserve_bounded` can increase those capacities explicitly.

## [0.3.2] - 2026-09-15

### Added

- Glyph layout uses bundled Lato Regular metrics, pair kerning, and fi/fl ligatures for positioned Latin text.
- Free draw opens with a spring-timed near-square heart; its guide clears behind the tip unless Show curve is enabled.
- A Playground budget panel reports feature-specific reference WASM sizes, memory capacities, metered work, and browser-measured throughput.

### Fixed

- Glyph layout canvas text now uses the same font and scale as its layout metrics.
- The site build runs its budget script as an ES module on Node.js versions that default to CommonJS.
- Overlong RTL lines retain their logical start at the right viewport edge when clipped; unexpanded justified lines also honor that edge.
- API atlas method searches include only methods available under the selected features and open directly on matching methods.

### Changed

- Free draw defaults to end alignment and morphs hand-drawn paths into the reset heart; other scenes retain their alignment and font size.
- Baseline and atmospheric motion follow display refresh timing; repeated frames reuse glyph metrics and canvas backing storage.
- Clicking the yuuu canvas briefly highlights Free draw without switching examples.
- The Playground opens on the yuuu Baselines example.
- Free draw hides its baseline guide by default and exposes a Show curve control.
- Site guides cover font adapters, positioned glyphs, bidi overflow, baseline placement, and bounded memory; the README includes a concise coordinate example.
- Scaffold Rust files and API atlas code examples and signatures use syntax highlighting.
- Scaffold manifest and README previews use TOML and Markdown syntax highlighting.

## [0.3.1] - 2026-09-14

### Added

- Baselines accepts up to 512 hand-drawn anchors and places repeated Greek text along the complete yuuu portrait curve.
- A browser Playground runs the TextFlow WebAssembly engine with interactive layout, script, memory, and baseline scenes.
- Feature-aware example scaffolding and a source-derived API atlas accompany the Playground.
- The Baselines scene places text and carets on a hand-drawn curve.
- A Trunk-built Playground site is configured for GitHub Pages.
- The Baselines scene smooths drawn paths, animates glyph placement, and exposes path and text controls.
- Baseline curves can be copied as static Rust `FlowPoint` slices.
- A typographic field behind the page content lets the pointer displace individual multilingual glyphs with spring return.
- Width-constrained scenes provide a draggable viewport boundary and Line flow bars on the same column scale.
- The Bidi scene shows source and screen run order with matched colors and numbers.

### Fixed

- Narrow CJK text wraps in the Playground, and baseline guides follow the placement geometry.
- Line-flow widths are distinguished from rendered text bounds.
- Baseline font size no longer scales the drawn curve; clipped layout output respects the viewport width.
- Desktop panels fit the viewport with independent scrolling for longer content.
- Baseline bounds follow glyph rotation and ink dimensions; short paths apply clip or ellipsis overflow.
- Scaffold examples use the released crate version, and the multilingual page background renders text without visible guide curves.
- Baseline examples keep the selected font size in canvas pixels while fitting curves to the stage.
- Clip hides incomplete glyph clusters at the viewport edge and reports the number of visible glyphs.

### Changed

- The crate homepage points to the browser Playground, and the published package excludes development tooling.

## [0.3.0] - 2026-09-13

### Added

- Borrowed per-line width providers constrain wrapping, alignment, justification, and ellipsis without allocating an intermediate width table.
- `BaselineProvider` places independent paragraph lines through indexed borrowed cursors without materializing a baseline array.
- Allocation-free line and borrowed-polyline baseline cursors with forward sampling, normalized fixed-point tangents, and checked coordinate bounds.
- `ParagraphLayout::place_on` produces caller-owned glyph and optional caret frame sidecars after capacity and geometry preflight.
- `ParagraphLayout::from_slices` validates and borrows retained layout products without copying them.
- `BaselinePlacement::place_carets_into` writes oriented caret frames without requiring a glyph-frame buffer.

### Changed

- Finite `max_lines` layout records truncation without requesting hidden line widths or broken-line storage beyond the configured limit.

## [0.2.4] - 2026-09-11

### Changed

- `TextFlow::layout_with_scratch` runs the complete allocation-free paragraph pipeline with one reusable `LayoutScratch` value.
- Logical-run, initial-shaping, and line-breaking records are internal implementation details.
- The optional `TextWorkspace` grows only private pipeline buffers within runtime limits and writes final glyphs, runs, lines, and carets directly into caller-owned slices.
- Final alignment and overflow width can differ from breaking width or remain unbounded.
- Workspace growth observes an adjustable private-memory byte limit.

## [0.2.3] - 2026-09-10

### Added

- Optional allocation-free Devanagari shaping with conjunct forms, pre-base matra reordering, mark positioning, and linked grapheme clusters.

## [0.2.2] - 2026-09-10

### Fixed

- Arabic combining marks retain transparent joining masks when grapheme clusters are merged.

## [0.2.1] - 2026-09-10

### Added

- Optional allocation-free Arabic and Thai shaping providers with contextual substitution and mark positioning stages.

## [0.2.0] - 2026-09-10

### Added

- Thai script and combining-mark classification.
- Application-provided line-break opportunities through borrowed `LineBreakProvider` values.
- Strict word wrapping with explicit `WordOrGrapheme` fallback.
- Optional bounded shaping engine with separate font-data and script-provider interfaces.

## [0.1.0] - 2026-09-09

### Added

- Bounded `no_std` line layout with borrowed results.
- Caller-buffer Unicode analysis, bidirectional resolution, glyph shaping, line breaking, visual runs, and caret positioning.
- Format-neutral `Typeface` and `GlyphSource` interfaces with stable font and glyph identities.
- Optional reusable `alloc` workspace with fixed admission limits.
- Explicit capacity, font access, and unsupported-text errors.

[0.5.0]: https://github.com/W-Mai/textflow/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/W-Mai/textflow/compare/v0.3.5...v0.4.0
[0.3.5]: https://github.com/W-Mai/textflow/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/W-Mai/textflow/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/W-Mai/textflow/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/W-Mai/textflow/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/W-Mai/textflow/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/W-Mai/textflow/compare/v0.2.4...v0.3.0
[0.2.4]: https://github.com/W-Mai/textflow/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/W-Mai/textflow/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/W-Mai/textflow/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/W-Mai/textflow/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/W-Mai/textflow/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/W-Mai/textflow/releases/tag/v0.1.0
