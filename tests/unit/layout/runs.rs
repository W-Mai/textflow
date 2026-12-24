use super::super::*;
use super::{bidi_slots, InvalidTypeface, Source};
use crate::bidi::BaseDirection;
use crate::shaping::{FontId, GlyphId, SimpleTypeface};

#[test]
fn borrowed_paragraph_rejects_ranges_outside_cached_slices() {
    let mut line = LayoutLine::empty();
    line.glyphs = TextRange::new(0, 1);
    assert!(matches!(
        ParagraphLayout::from_slices(&[line], &[], &[], &[]),
        Err(LayoutError::InvalidRun)
    ));
}

#[test]
fn borrowed_paragraph_accepts_valid_empty_ranges() {
    let lines = [LayoutLine::empty()];
    let layout = ParagraphLayout::from_slices(&lines, &[], &[], &[]).unwrap();
    assert_eq!(layout.lines(), &lines);
}

#[test]
fn splits_runs_by_script_and_fallback_face() {
    let text = "ab世界cd";
    let primary = SimpleTypeface::new(&Source {
        key: 1,
        ascii: true,
    });
    let fallback = SimpleTypeface::new(&Source {
        key: 2,
        ascii: false,
    });
    let typefaces: [&dyn Typeface; 2] = [&primary, &fallback];
    let mut bidi_output = bidi_slots::<4>();
    let bidi =
        BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut bidi_output).unwrap();
    let mut output = [LogicalRun::empty(); 4];
    let runs = LogicalRuns::resolve(text, &bidi, &typefaces, &mut output).unwrap();

    assert_eq!(runs.runs().len(), 3);
    assert_eq!(runs.runs()[0].typeface_index(), 0);
    assert_eq!(runs.runs()[1].typeface_index(), 1);
    assert_eq!(runs.runs()[1].script(), Script::Han);
    assert_eq!(runs.runs()[2].typeface_index(), 0);
}

#[test]
fn shapes_resolved_runs_into_caller_storage() {
    let text = "ab世界";
    let primary = SimpleTypeface::new(&Source {
        key: 1,
        ascii: true,
    });
    let fallback = SimpleTypeface::new(&Source {
        key: 2,
        ascii: false,
    });
    let typefaces: [&dyn Typeface; 2] = [&primary, &fallback];
    let mut bidi_output = bidi_slots::<4>();
    let bidi =
        BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut bidi_output).unwrap();
    let mut logical_output = [LogicalRun::empty(); 4];
    let logical = LogicalRuns::resolve(text, &bidi, &typefaces, &mut logical_output).unwrap();
    let mut glyph_output = [ShapedGlyph::default(); 4];
    let mut run_output = [GlyphRun::empty(); 4];
    let shaped = logical
        .shape_into(text, &typefaces, &[], &mut glyph_output, &mut run_output)
        .unwrap();

    assert_eq!(shaped.glyphs().len(), 4);
    assert_eq!(shaped.runs().len(), 2);
    assert_eq!(shaped.run(0, &typefaces).unwrap().font_id(), FontId::new(1));
    assert_eq!(shaped.run(1, &typefaces).unwrap().font_id(), FontId::new(2));
}

#[test]
fn reports_exact_run_and_minimum_glyph_capacity() {
    let text = "abc";
    let primary = SimpleTypeface::new(&Source {
        key: 1,
        ascii: true,
    });
    let typefaces: [&dyn Typeface; 1] = [&primary];
    let mut bidi_output = bidi_slots::<1>();
    let bidi =
        BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut bidi_output).unwrap();
    let mut logical_output = [LogicalRun::empty(); 1];
    let logical = LogicalRuns::resolve(text, &bidi, &typefaces, &mut logical_output).unwrap();
    let mut glyph_output = [ShapedGlyph::default(); 2];
    let mut run_output = [GlyphRun::empty(); 1];

    assert_eq!(
        logical
            .shape_into(text, &typefaces, &[], &mut glyph_output, &mut run_output,)
            .err()
            .unwrap(),
        LayoutError::InsufficientGlyphCapacity { minimum: 3 }
    );
}

#[test]
fn run_capacity_is_exact_when_no_slots_are_available() {
    let text = "abc";
    let primary = SimpleTypeface::new(&Source {
        key: 1,
        ascii: true,
    });
    let typefaces: [&dyn Typeface; 1] = [&primary];
    let mut bidi_output = bidi_slots::<1>();
    let bidi =
        BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut bidi_output).unwrap();
    let mut output = [];

    assert_eq!(
        LogicalRuns::resolve(text, &bidi, &typefaces, &mut output)
            .err()
            .unwrap(),
        LayoutError::InsufficientRunCapacity { required: 1 }
    );
}

#[test]
fn rejects_invalid_typeface_output_counts() {
    let text = "a";
    let typefaces: [&dyn Typeface; 1] = [&InvalidTypeface];
    let mut bidi_output = bidi_slots::<1>();
    let bidi =
        BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut bidi_output).unwrap();
    let mut logical_output = [LogicalRun::empty(); 1];
    let logical = LogicalRuns::resolve(text, &bidi, &typefaces, &mut logical_output).unwrap();
    let mut glyphs = [ShapedGlyph::default(); 1];
    let mut runs = [GlyphRun::empty(); 1];

    assert_eq!(
        logical
            .shape_into(text, &typefaces, &[], &mut glyphs, &mut runs)
            .err()
            .unwrap(),
        LayoutError::InvalidTypefaceOutput { run: 0 }
    );
}

#[test]
fn logical_runs_single_pass_backfill_matches_script_runs_and_empty_buffer() {
    let primary = SimpleTypeface::new(&Source {
        key: 1,
        ascii: true,
    });
    let fallback = SimpleTypeface::new(&Source {
        key: 2,
        ascii: false,
    });
    let typefaces: [&dyn Typeface; 2] = [&primary, &fallback];

    for text in [
        "123abc",
        "123\nabc",
        "123世界",
        "abc 123א",
        "abc א",
        "123 456",
        "!!!\r\n中文ABC",
    ] {
        let mut bidi_output = bidi_slots::<8>();
        let bidi =
            BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut bidi_output).unwrap();

        // 1. Empty slice capacity probe must never panic and must report exact count.
        let mut empty = [];
        let required = match LogicalRuns::resolve(text, &bidi, &typefaces, &mut empty) {
            Ok(runs) => runs.runs().len(),
            Err(LayoutError::InsufficientRunCapacity { required }) => required,
            Err(other) => core::panic!("unexpected error for {text:?}: {other:?}"),
        };

        // 2. Partial capacity-1 slice must also never panic.
        if required > 1 {
            let mut one = [LogicalRun::empty(); 1];
            assert_eq!(
                LogicalRuns::resolve(text, &bidi, &typefaces, &mut one)
                    .err()
                    .unwrap(),
                LayoutError::InsufficientRunCapacity { required }
            );
        }

        // 3. Full resolve must match script_runs reference script assignments.
        let mut actual_buf = [LogicalRun::empty(); 16];
        let actual = LogicalRuns::resolve(text, &bidi, &typefaces, &mut actual_buf).unwrap();
        assert_eq!(actual.runs().len(), required, "text={text:?}");

        let mut ref_buf = [LogicalRun::empty(); 16];
        let mut ref_writer = LogicalRunWriter::new(&mut ref_buf);
        for bidi_run in bidi.logical_runs() {
            let bidi_start = bidi_run.text.start;
            let bidi_end = bidi_run.text.end;
            for sr in crate::unicode::script_runs(&text[bidi_start..bidi_end]) {
                let s_start = bidi_start + sr.text.start;
                let s_end = bidi_start + sr.text.end;
                for cluster in graphemes(&text[s_start..s_end]) {
                    let start = s_start + cluster.range.start;
                    let end = s_start + cluster.range.end;
                    if is_hard_break(cluster.text) {
                        ref_writer.push_break(LogicalRun::new_break(
                            TextRange::new(start as u32, end as u32),
                            sr.script,
                            bidi_run.level,
                        ));
                    } else {
                        let tf = select_typeface(cluster.text, &typefaces).unwrap();
                        ref_writer.push(LogicalRun::new(
                            TextRange::new(start as u32, end as u32),
                            tf,
                            sr.script,
                            bidi_run.level,
                        ));
                    }
                }
            }
        }
        let expected = ref_writer.finish().unwrap();
        assert_eq!(actual.runs(), expected, "text={text:?}");
    }
}

#[test]
fn fast_strong_script_and_single_face_ascii_resolve_match_reference() {
    // Test boundary UTF-8 lead bytes including U+4DBF (E4 B6 BF Han), U+4DC0 (E4 B7 80 Unknown),
    // U+4DFF (E4 B7 BF Unknown), U+4E00 (E4 B8 80 Han), and U+9FFF (E9 BF BF Han).
    let samples = [
        "a",
        "Z",
        "0",
        " ",
        "\t",
        "\n",
        "\r\n",
        "\u{3400}",
        "\u{4DBF}",
        "\u{4DC0}",
        "\u{4DFF}",
        "\u{4E00}",
        "\u{5000}",
        "\u{9FFF}",
        "あ",
        "ア",
        "한",
        "א",
        "م",
        "😀",
        "a\u{0301}",
    ];
    for s in samples {
        assert_eq!(fast_strong_script(s), strong_script(s), "sample={s:?}");
    }

    // Single-face ASCII fast path must match general 2-face resolve (with identical coverage).
    let face = SimpleTypeface::new(&Source {
        key: 1,
        ascii: true,
    });
    let one_face: [&dyn Typeface; 1] = [&face];
    let two_faces: [&dyn Typeface; 2] = [&face, &face];

    for text in [
        "",
        "abc",
        "123 456",
        "123\nabc",
        "\r\n\n",
        "A\r\nB\r",
        "A\r\r\nB",
        "123\r\n456\nabc\n789",
    ] {
        let mut bidi_buf = bidi_slots::<8>();
        let bidi =
            BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut bidi_buf).unwrap();
        let mut buf_one = [LogicalRun::empty(); 16];
        let mut buf_two = [LogicalRun::empty(); 16];
        let r1 = LogicalRuns::resolve(text, &bidi, &one_face, &mut buf_one).unwrap();
        let r2 = LogicalRuns::resolve(text, &bidi, &two_faces, &mut buf_two).unwrap();
        assert_eq!(r1.runs(), r2.runs(), "text={text:?}");
    }
}

#[test]
fn validate_shaped_output_fast_paths_handle_ltr_rtl_utf8_overlaps_and_invalid_boundaries() {
    // Contiguous LTR ASCII -> ALL_SAFE | DISJOINT_MONOTONIC
    let ascii = "abcd";
    let req_ltr = ShapeRequest::new(ascii, 0..4, Direction::LeftToRight, Script::Latin);
    let g_ltr = [
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 1)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(1, 2)),
        ShapedGlyph::new(GlyphId::new(3), TextRange::new(2, 4)),
    ];
    assert_eq!(
        validate_shaped_output(&req_ltr, &g_ltr),
        Some(GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC)
    );

    // Multi-glyph same cluster + gap -> still DISJOINT_MONOTONIC
    let g_multi = [
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 2)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(0, 2)),
        ShapedGlyph::new(GlyphId::new(3), TextRange::new(3, 4)),
    ];
    assert_eq!(
        validate_shaped_output(&req_ltr, &g_multi),
        Some(GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC)
    );

    // Overlapping LTR clusters -> ALL_SAFE only (not DISJOINT_MONOTONIC)
    let g_overlap = [
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 3)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(1, 4)),
    ];
    assert_eq!(
        validate_shaped_output(&req_ltr, &g_overlap),
        Some(GLYPH_RUN_ALL_SAFE)
    );

    // Out-of-order LTR -> None
    let g_bad_order = [
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(2, 4)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(0, 2)),
    ];
    assert_eq!(validate_shaped_output(&req_ltr, &g_bad_order), None);

    // Non-ASCII UTF-8: contiguous CJK valid, mid-char boundary rejected
    let cjk = "中文";
    let req_cjk = ShapeRequest::new(cjk, 0..6, Direction::LeftToRight, Script::Han);
    let g_cjk_ok = [
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 3)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(3, 6)),
    ];
    assert_eq!(
        validate_shaped_output(&req_cjk, &g_cjk_ok),
        Some(GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC)
    );
    let g_cjk_bad = [
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 2)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(2, 6)),
    ];
    assert_eq!(validate_shaped_output(&req_cjk, &g_cjk_bad), None);

    // RTL UTF-8: contiguous descending valid, unsafe flag clears ALL_SAFE, mid-char rejected
    let heb = "אבג";
    let req_rtl = ShapeRequest::new(heb, 0..6, Direction::RightToLeft, Script::Hebrew);
    let mut g_rtl = [
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(4, 6)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(2, 4)),
        ShapedGlyph::new(GlyphId::new(3), TextRange::new(0, 2)),
    ];
    g_rtl[1].set_unsafe_to_break(true);
    assert_eq!(
        validate_shaped_output(&req_rtl, &g_rtl),
        Some(GLYPH_RUN_DISJOINT_MONOTONIC)
    );
    let g_rtl_bad_utf8 = [ShapedGlyph::new(GlyphId::new(1), TextRange::new(1, 6))];
    assert_eq!(validate_shaped_output(&req_rtl, &g_rtl_bad_utf8), None);
}
