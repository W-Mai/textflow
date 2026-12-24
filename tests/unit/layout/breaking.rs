use super::super::*;
use super::{bidi_slots, LogicalGlyphs, Source};
use crate::bidi::BaseDirection;
use crate::shaping::{GlyphId, SimpleTypeface};

#[test]
fn line_widths_control_each_break_independently() {
    let font = SimpleTypeface::new(&Source {
        key: 7,
        ascii: true,
    });
    let typefaces: [&dyn Typeface; 1] = [&font];
    let widths = [3, 1, 2];
    let mut scratch = LayoutScratch::<8, 16, 8, 32>::new();

    let layout = crate::TextFlow::new("abcdef", 99)
        .with_line_widths(&widths)
        .with_wrap(WrapMode::Grapheme)
        .layout_with_scratch(&typefaces, &mut scratch)
        .unwrap();

    assert_eq!(layout.lines().len(), 3);
    assert_eq!(layout.lines()[0].advance(), 3);
    assert_eq!(layout.lines()[1].advance(), 1);
    assert_eq!(layout.lines()[2].advance(), 2);
}

#[test]
fn missing_line_width_is_reported() {
    let font = SimpleTypeface::new(&Source {
        key: 7,
        ascii: true,
    });
    let typefaces: [&dyn Typeface; 1] = [&font];
    let widths = [2];
    let mut scratch = LayoutScratch::<8, 16, 8, 32>::new();

    let result = crate::TextFlow::new("abc", 99)
        .with_line_widths(&widths)
        .with_wrap(WrapMode::Grapheme)
        .layout_with_scratch(&typefaces, &mut scratch);

    assert!(matches!(
        result,
        Err(LayoutError::MissingLineWidth { line: 1 })
    ));
}

#[test]
fn breaks_at_the_last_allowed_width() {
    let text = "ab cd";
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
    let mut glyph_output = [ShapedGlyph::default(); 5];
    let mut run_output = [GlyphRun::empty(); 1];
    let shaped = logical
        .shape_into(text, &typefaces, &[], &mut glyph_output, &mut run_output)
        .unwrap();
    let mut line_output = [BrokenLine::empty(); 2];
    let lines = shaped
        .break_into(
            text,
            3,
            WrapMode::Word,
            TextSpacing::default(),
            &mut line_output,
        )
        .unwrap();

    assert_eq!(lines.lines().len(), 2);
    assert_eq!(lines.lines()[0].text(), TextRange::new(0, 3));
    assert_eq!(lines.lines()[0].advance(), 3);
    assert_eq!(lines.lines()[1].text(), TextRange::new(3, 5));
    assert_eq!(lines.lines()[1].advance(), 2);

    let mut no_lines = [];
    assert_eq!(
        shaped
            .break_into(
                text,
                3,
                WrapMode::Word,
                TextSpacing::default(),
                &mut no_lines,
            )
            .err()
            .unwrap(),
        LayoutError::InsufficientLineCapacity { required: 2 }
    );
}

#[test]
fn wrap_mode_controls_optional_breaks() {
    let text = "ab cd";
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
    let mut glyph_output = [ShapedGlyph::default(); 5];
    let mut run_output = [GlyphRun::empty(); 1];
    let shaped = logical
        .shape_into(text, &typefaces, &[], &mut glyph_output, &mut run_output)
        .unwrap();
    let mut line_output = [BrokenLine::empty(); 2];

    let word = shaped
        .break_into(
            text,
            4,
            WrapMode::Word,
            TextSpacing::default(),
            &mut line_output,
        )
        .unwrap();
    assert_eq!(word.lines()[0].text(), TextRange::new(0, 3));

    let grapheme = shaped
        .break_into(
            text,
            4,
            WrapMode::Grapheme,
            TextSpacing::default(),
            &mut line_output,
        )
        .unwrap();
    assert_eq!(grapheme.lines()[0].text(), TextRange::new(0, 4));

    let no_wrap = shaped
        .break_into(
            text,
            4,
            WrapMode::NoWrap,
            TextSpacing::default(),
            &mut line_output,
        )
        .unwrap();
    assert_eq!(
        no_wrap.lines(),
        &[BrokenLine {
            text: TextRange::new(0, 5),
            advance: 5,
            end: LineEnd::Paragraph,
        }]
    );
}

#[test]
fn spacing_changes_break_width_and_positioned_advances() {
    let text = "ab c";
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
    let mut initial_glyphs = [ShapedGlyph::default(); 4];
    let mut initial_runs = [GlyphRun::empty(); 1];
    let shaped = logical
        .shape_into(
            text,
            &typefaces,
            &[],
            &mut initial_glyphs,
            &mut initial_runs,
        )
        .unwrap();
    let spacing = TextSpacing { letter: 1, word: 2 };
    let mut broken_output = [BrokenLine::empty(); 1];
    let broken = shaped
        .break_into(text, 9, WrapMode::NoWrap, spacing, &mut broken_output)
        .unwrap();
    assert_eq!(broken.lines()[0].advance(), 9);

    let mut scratch = [ShapedGlyph::default(); 4];
    let mut glyphs = [PositionedGlyph::default(); 4];
    let mut runs = [VisualRun::empty(); 1];
    let mut lines = [LayoutLine::empty(); 1];
    let mut carets = [CaretStop::default(); 5];
    let layout = logical
        .layout_into(
            text,
            &typefaces,
            &[],
            &broken,
            &ParagraphConfig::new(LayoutOptions::new(10).with_spacing(spacing), None),
            LayoutBuffers::new(
                &mut scratch,
                &mut glyphs,
                &mut runs,
                &mut lines,
                &mut carets,
            ),
        )
        .unwrap();

    assert_eq!(layout.lines()[0].advance(), 9);
    assert_eq!(layout.glyphs()[1].origin.x, 2);
    assert_eq!(layout.glyphs()[2].origin.x, 4);
    assert_eq!(layout.glyphs()[3].origin.x, 8);
    assert_eq!(layout.carets().last().unwrap().position.x, 9);
}

#[test]
fn lets_unsafe_sequences_exceed_the_width() {
    let text = "ab cd";
    let mut glyphs = [ShapedGlyph::default(); 5];
    for (index, glyph) in glyphs.iter_mut().enumerate() {
        *glyph = ShapedGlyph::new(
            GlyphId::new(index as u16),
            TextRange::new(index as u32, index as u32 + 1),
        );
        glyph.advance.x = 1;
    }
    glyphs[3].set_unsafe_to_break(true);
    let runs = [GlyphRun {
        text: TextRange::new(0, 5),
        glyphs: TextRange::new(0, 5),
        typeface_index: 0,
        bidi_level: 0,
        flags: 0,
    }];
    let shaped = ShapedText {
        text: TextRange::new(0, 5),
        glyphs: &glyphs,
        runs: &runs,
    };
    let mut line_output = [BrokenLine::empty(); 2];
    let lines = shaped
        .break_into(
            text,
            3,
            WrapMode::WordOrGrapheme,
            TextSpacing::default(),
            &mut line_output,
        )
        .unwrap();

    assert_eq!(lines.lines()[0].advance(), 4);
    assert_eq!(lines.lines()[1].text(), TextRange::new(4, 5));
}

struct ThaiBreaks;

impl LineBreakProvider for ThaiBreaks {
    fn break_at(&self, text: &str, offset: usize) -> Option<LineBreakKind> {
        (text.get(..offset) == Some("ภาษา")).then_some(LineBreakKind::Allowed)
    }
}

#[test]
fn continuous_thai_requires_an_explicit_break_policy() {
    let text = "ภาษาไทย";
    let mut glyphs = [ShapedGlyph::default(); 7];
    for ((start, character), glyph) in text.char_indices().zip(&mut glyphs) {
        *glyph = ShapedGlyph::new(
            GlyphId::new(character as u16),
            TextRange::new(start as u32, (start + character.len_utf8()) as u32),
        );
        glyph.advance.x = 1;
    }
    let runs = [GlyphRun {
        text: TextRange::new(0, text.len() as u32),
        glyphs: TextRange::new(0, glyphs.len() as u32),
        typeface_index: 0,
        bidi_level: 0,
        flags: 0,
    }];
    let shaped = ShapedText {
        text: TextRange::new(0, text.len() as u32),
        glyphs: &glyphs,
        runs: &runs,
    };
    let mut output = [BrokenLine::empty(); 3];

    let word = shaped
        .break_into(text, 4, WrapMode::Word, TextSpacing::default(), &mut output)
        .unwrap();
    assert_eq!(word.lines().len(), 1);
    assert_eq!(word.lines()[0].text(), TextRange::new(0, text.len() as u32));

    let fallback = shaped
        .break_into(
            text,
            4,
            WrapMode::WordOrGrapheme,
            TextSpacing::default(),
            &mut output,
        )
        .unwrap();
    assert_eq!(fallback.lines().len(), 2);
    assert_eq!(
        fallback.lines()[0].text(),
        TextRange::new(0, "ภาษา".len() as u32)
    );

    let provided = shaped
        .break_into_with(
            text,
            4,
            WrapMode::Word,
            TextSpacing::default(),
            &ThaiBreaks,
            &mut output,
        )
        .unwrap();
    assert_eq!(provided.lines().len(), 2);
    assert_eq!(
        provided.lines()[0].text(),
        TextRange::new(0, "ภาษา".len() as u32)
    );
}

#[test]
fn safe_break_and_prefix_helpers_match_linear_reference_for_ltr_rtl_and_non_monotonic() {
    fn ref_is_safe_break(shaped: &ShapedText<'_>, offset: u32) -> bool {
        if offset == shaped.text.start || offset == shaped.text.end {
            return true;
        }
        if offset < shaped.text.start || offset > shaped.text.end {
            return false;
        }
        !shaped.glyphs.iter().any(|glyph| {
            glyph.cluster.start < offset && offset < glyph.cluster.end
                || glyph.cluster.start == offset && glyph.unsafe_to_break()
        })
    }

    fn ref_previous_cluster_start(shaped: &ShapedText<'_>, line: TextRange, cutoff: u32) -> u32 {
        let mut previous = line.start;
        for glyph in LogicalGlyphs::new(shaped) {
            let cluster = glyph.cluster;
            if cluster.start < line.start || cluster.end > line.end || cluster.end >= cutoff {
                continue;
            }
            if ref_is_safe_break(shaped, cluster.end) {
                previous = previous.max(cluster.end);
            }
        }
        previous
    }

    // Multi-run: LTR CJK monotonic + RTL Hebrew monotonic with unsafe head + non-monotonic overlap.
    let text = "中文אבגabcd";
    let han_end = "中文".len() as u32;
    let heb_end = "中文אבג".len() as u32;
    let total = text.len() as u32;
    let mut glyphs = [
        // Run 0 (LTR Han, 0..6): two 3-byte clusters, first cluster unsafe at start=0
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 3)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(3, 6)),
        // Run 1 (RTL Hebrew, 6..12): visual order [10..12, 8..10, 6..8], multi-glyph at 8..10 with 2nd unsafe
        ShapedGlyph::new(GlyphId::new(3), TextRange::new(10, 12)),
        ShapedGlyph::new(GlyphId::new(4), TextRange::new(8, 10)),
        ShapedGlyph::new(GlyphId::new(5), TextRange::new(8, 10)),
        ShapedGlyph::new(GlyphId::new(6), TextRange::new(6, 8)),
        // Run 2 (LTR non-monotonic overlapping clusters in 12..16)
        ShapedGlyph::new(GlyphId::new(7), TextRange::new(12, 15)),
        ShapedGlyph::new(GlyphId::new(8), TextRange::new(13, 16)),
    ];
    for g in &mut glyphs {
        g.advance.x = 2;
    }
    glyphs[0].set_unsafe_to_break(true);
    glyphs[4].set_unsafe_to_break(true);
    glyphs[5].set_unsafe_to_break(true); // run 1 start offset=6 unsafe!

    let runs = [
        GlyphRun {
            text: TextRange::new(0, han_end),
            glyphs: TextRange::new(0, 2),
            typeface_index: 0,
            bidi_level: 0,
            flags: GLYPH_RUN_DISJOINT_MONOTONIC,
        },
        GlyphRun {
            text: TextRange::new(han_end, heb_end),
            glyphs: TextRange::new(2, 6),
            typeface_index: 1,
            bidi_level: 1,
            flags: GLYPH_RUN_DISJOINT_MONOTONIC,
        },
        GlyphRun {
            text: TextRange::new(heb_end, total),
            glyphs: TextRange::new(6, 8),
            typeface_index: 2,
            bidi_level: 0,
            flags: 0, // non-monotonic
        },
    ];
    let shaped = ShapedText {
        text: TextRange::new(0, total),
        glyphs: &glyphs,
        runs: &runs,
    };

    for offset in 0..=total + 1 {
        assert_eq!(
            shaped.is_safe_break(offset),
            ref_is_safe_break(&shaped, offset),
            "offset={offset}"
        );
    }
    // Explicitly verify run-start unsafe is NOT skipped.
    assert!(!shaped.is_safe_break(han_end));
    // Interior byte of 3-byte Han char is unsafe even if run were ALL_SAFE.
    assert!(!shaped.is_safe_break(1));
    assert!(!shaped.is_safe_break(7));

    for line_start in [0, 3, han_end, 8, heb_end] {
        for line_end in [han_end, heb_end, total] {
            if line_start >= line_end {
                continue;
            }
            let line = TextRange::new(line_start, line_end);
            for cutoff in line_start..=line_end {
                assert_eq!(
                    previous_cluster_start(&shaped, line, cutoff).unwrap(),
                    ref_previous_cluster_start(&shaped, line, cutoff),
                    "line={line:?} cutoff={cutoff}"
                );
            }
        }
    }
}

#[test]
fn no_wrap_fast_path_handles_breaks_max_lines_spacing_tabs_and_empty_text() {
    struct NoopBreakProvider;
    impl LineBreakProvider for NoopBreakProvider {
        fn break_at(&self, _: &str, _: usize) -> Option<LineBreakKind> {
            None
        }
    }

    let ascii = SimpleTypeface::new(&Source {
        key: 1,
        ascii: true,
    });
    let non_ascii = SimpleTypeface::new(&Source {
        key: 2,
        ascii: false,
    });
    let typefaces: [&dyn Typeface; 2] = [&ascii, &non_ascii];
    let noop = NoopBreakProvider;

    let cases = [
        ("", BaseDirection::Auto),
        ("hello world", BaseDirection::LeftToRight),
        ("a\tb\tc", BaseDirection::LeftToRight),
        ("a\nb", BaseDirection::LeftToRight),
        ("a\rb", BaseDirection::LeftToRight),
        ("a\r\nb", BaseDirection::LeftToRight),
        ("אב גד", BaseDirection::RightToLeft),
        ("א\tב", BaseDirection::RightToLeft),
    ];

    for (text, dir) in cases {
        let mut bidi_buf = bidi_slots::<8>();
        let bidi = BidiText::resolve(text, 0..text.len(), dir, &mut bidi_buf).unwrap();
        let mut logical_buf = [LogicalRun::empty(); 8];
        let logical = LogicalRuns::resolve(text, &bidi, &typefaces, &mut logical_buf).unwrap();
        let mut glyph_buf = [ShapedGlyph::default(); 32];
        let mut run_buf = [GlyphRun::empty(); 8];
        let shaped = logical
            .shape_into(text, &typefaces, &[], &mut glyph_buf, &mut run_buf)
            .unwrap();

        for spacing in [TextSpacing::default(), TextSpacing { letter: 1, word: 2 }] {
            for tab_stops in [TabStops::None, TabStops::uniform(4)] {
                for max_lines in [0usize, 1, 4] {
                    let fast_cfg = BreakConfig {
                        max_width: 2,
                        mode: WrapMode::NoWrap,
                        spacing,
                        tab_stops,
                        breaks: None,
                        widths: None,
                        max_lines,
                    };
                    let slow_cfg = BreakConfig {
                        breaks: Some(&noop),
                        ..fast_cfg
                    };
                    let mut fast_out = [BrokenLine::empty(); 8];
                    let mut slow_out = [BrokenLine::empty(); 8];
                    let fast = shaped
                        .break_into_with_provider(text, &fast_cfg, &mut fast_out)
                        .unwrap();
                    let slow = shaped
                        .break_into_with_provider(text, &slow_cfg, &mut slow_out)
                        .unwrap();
                    assert_eq!(
                        fast.lines(),
                        slow.lines(),
                        "lines mismatch for {text:?} spacing={spacing:?} tabs={tab_stops:?} max_lines={max_lines}"
                    );
                    assert_eq!(
                        fast.truncated, slow.truncated,
                        "truncated mismatch for {text:?} spacing={spacing:?} tabs={tab_stops:?} max_lines={max_lines}"
                    );
                }
            }
        }
    }

    // Verify zero-capacity output returns InsufficientLineCapacity { required: 1 } for non-empty NoWrap.
    let text = "abc";
    let mut bidi_buf = bidi_slots::<4>();
    let bidi = BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut bidi_buf).unwrap();
    let mut logical_buf = [LogicalRun::empty(); 4];
    let logical = LogicalRuns::resolve(text, &bidi, &typefaces, &mut logical_buf).unwrap();
    let mut glyph_buf = [ShapedGlyph::default(); 8];
    let mut run_buf = [GlyphRun::empty(); 4];
    let shaped = logical
        .shape_into(text, &typefaces, &[], &mut glyph_buf, &mut run_buf)
        .unwrap();
    let mut empty_out = [];
    assert_eq!(
        shaped
            .break_into(
                text,
                10,
                WrapMode::NoWrap,
                TextSpacing::default(),
                &mut empty_out
            )
            .err()
            .unwrap(),
        LayoutError::InsufficientLineCapacity { required: 1 }
    );
}

#[test]
fn all_runs_safe_monotonic_fast_path_rejects_breaks_inside_multi_grapheme_clusters() {
    // Cluster 0..3 spans "a b" as a single ligature/merged cluster; Unicode line_breaks emits
    // an Allowed break at offset 2 (after space), which is strictly inside cluster 0..3!
    let text = "a bc";
    let mut glyphs = [
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 3)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(3, 4)),
    ];
    glyphs[0].advance.x = 3;
    glyphs[1].advance.x = 2;

    let runs_fast = [GlyphRun {
        text: TextRange::new(0, 4),
        glyphs: TextRange::new(0, 2),
        typeface_index: 0,
        bidi_level: 0,
        flags: GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC,
    }];
    let runs_slow = [GlyphRun {
        flags: 0,
        ..runs_fast[0]
    }];
    let shaped_fast = ShapedText {
        text: TextRange::new(0, 4),
        glyphs: &glyphs,
        runs: &runs_fast,
    };
    let shaped_slow = ShapedText {
        text: TextRange::new(0, 4),
        glyphs: &glyphs,
        runs: &runs_slow,
    };
    assert!(shaped_fast.all_runs_safe_monotonic());
    assert!(!shaped_slow.all_runs_safe_monotonic());

    for mode in [WrapMode::Word, WrapMode::WordOrGrapheme, WrapMode::Grapheme] {
        for width in [1, 2, 3, 4, 5] {
            let mut fast_out = [BrokenLine::empty(); 4];
            let mut slow_out = [BrokenLine::empty(); 4];
            let fast = shaped_fast
                .break_into(text, width, mode, TextSpacing::default(), &mut fast_out)
                .unwrap();
            let slow = shaped_slow
                .break_into(text, width, mode, TextSpacing::default(), &mut slow_out)
                .unwrap();
            assert_eq!(fast.lines(), slow.lines(), "mode={mode:?} width={width}");
            // Offset 2 must NEVER appear as a line break because it splits cluster 0..3.
            assert!(
                fast.lines().iter().all(|l| l.text().end != 2),
                "split inside merged cluster: {:?}",
                fast.lines()
            );
        }
    }
}
