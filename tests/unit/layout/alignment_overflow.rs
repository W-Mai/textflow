use super::super::*;
use super::{bidi_slots, LogicalGlyphs, Source};
use crate::bidi::BaseDirection;
use crate::shaping::{GlyphId, SimpleTypeface};
use std::prelude::v1::*;

#[test]
fn fixed_scratch_runs_the_complete_pipeline() {
    let font = SimpleTypeface::new(&Source {
        key: 7,
        ascii: true,
    });
    let typefaces: [&dyn Typeface; 1] = [&font];
    let mut scratch = LayoutScratch::<2, 4, 2, 8>::new();

    let layout = crate::TextFlow::new("abc", 1)
        .without_width()
        .with_line_height(12)
        .with_wrap(WrapMode::NoWrap)
        .with_alignment(Alignment::Center)
        .with_overflow(Overflow::Ellipsis)
        .layout_with_scratch(&typefaces, &mut scratch)
        .unwrap();

    assert_eq!(layout.lines().len(), 1);
    assert_eq!(layout.lines()[0].origin().x, 0);
    assert_eq!(layout.runs().len(), 1);
    assert_eq!(layout.glyphs().len(), 3);
    assert_eq!(layout.carets().len(), 4);
}

#[test]
fn alignment_uses_the_width_of_its_line() {
    let font = SimpleTypeface::new(&Source {
        key: 7,
        ascii: true,
    });
    let typefaces: [&dyn Typeface; 1] = [&font];
    let widths = [4, 4];
    let mut scratch = LayoutScratch::<8, 16, 8, 32>::new();

    let layout = crate::TextFlow::new("abcdef", 99)
        .with_line_widths(&widths)
        .with_wrap(WrapMode::Grapheme)
        .with_alignment(Alignment::Center)
        .layout_with_scratch(&typefaces, &mut scratch)
        .unwrap();

    assert_eq!(layout.lines().len(), 2);
    assert_eq!(layout.lines()[0].origin().x, 0);
    assert_eq!(layout.lines()[1].origin().x, 1);
}

#[test]
fn max_lines_needs_no_hidden_line_width_or_storage() {
    let font = SimpleTypeface::new(&Source {
        key: 7,
        ascii: true,
    });
    let symbols = SimpleTypeface::new(&Source {
        key: 8,
        ascii: false,
    });
    let typefaces: [&dyn Typeface; 2] = [&font, &symbols];
    let widths = [2];
    let mut scratch = LayoutScratch::<8, 16, 1, 32>::new();

    let layout = crate::TextFlow::new("abc", 99)
        .with_line_widths(&widths)
        .with_wrap(WrapMode::Grapheme)
        .with_max_lines(1)
        .with_overflow(Overflow::Ellipsis)
        .layout_with_scratch(&typefaces, &mut scratch)
        .unwrap();

    assert_eq!(layout.lines().len(), 1);
    assert_eq!(layout.glyphs().len(), 2);
    assert_eq!(
        layout.glyphs()[1].glyph_id(),
        GlyphId::new('\u{2026}' as u16)
    );
}

#[test]
fn alignment_is_applied_to_glyphs_lines_and_carets() {
    let text = "ab";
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
    let mut initial_glyphs = [ShapedGlyph::default(); 2];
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
    let broken_storage = [BrokenLine {
        text: TextRange::new(0, 2),
        advance: 2,
        end: LineEnd::Paragraph,
    }];
    let broken = BrokenLines {
        shaped: &shaped,
        lines: &broken_storage,
        truncated: false,
    };
    let mut scratch = [ShapedGlyph::default(); 2];
    let mut glyphs = [PositionedGlyph::default(); 2];
    let mut runs = [VisualRun::empty(); 1];
    let mut lines = [LayoutLine::empty(); 1];
    let mut carets = [CaretStop::default(); 3];
    let layout = logical
        .layout_into(
            text,
            &typefaces,
            &[],
            &broken,
            &ParagraphConfig::new(
                LayoutOptions::new(10)
                    .with_width(10)
                    .with_alignment(Alignment::Center),
                None,
            ),
            LayoutBuffers::new(
                &mut scratch,
                &mut glyphs,
                &mut runs,
                &mut lines,
                &mut carets,
            ),
        )
        .unwrap();

    assert_eq!(layout.lines()[0].origin().x, 4);
    assert_eq!(layout.glyphs()[0].origin.x, 4);
    assert_eq!(layout.glyphs()[1].origin.x, 5);
    assert_eq!(layout.carets()[0].position.x, 4);
    assert_eq!(layout.carets().last().unwrap().position.x, 6);

    let mut scratch = [ShapedGlyph::default(); 2];
    let mut glyphs = [PositionedGlyph::default(); 2];
    let mut runs = [VisualRun::empty(); 1];
    let mut lines = [LayoutLine::empty(); 1];
    let mut carets = [CaretStop::default(); 3];
    let rtl_start = logical
        .layout_into(
            text,
            &typefaces,
            &[],
            &broken,
            &ParagraphConfig::new(
                LayoutOptions::new(10)
                    .with_width(10)
                    .with_alignment(Alignment::Start)
                    .with_direction(Direction::RightToLeft),
                None,
            ),
            LayoutBuffers::new(
                &mut scratch,
                &mut glyphs,
                &mut runs,
                &mut lines,
                &mut carets,
            ),
        )
        .unwrap();
    assert_eq!(rtl_start.lines()[0].origin().x, 8);
    assert_eq!(rtl_start.glyphs()[0].origin.x, 8);
}

#[test]
fn overflowing_lines_preserve_directional_alignment() {
    let ascii = SimpleTypeface::new(&Source {
        key: 1,
        ascii: true,
    });
    let non_ascii = SimpleTypeface::new(&Source {
        key: 2,
        ascii: false,
    });
    let typefaces: [&dyn Typeface; 2] = [&ascii, &non_ascii];
    let cases = [
        ("abcd", BaseDirection::LeftToRight, Alignment::Start, 2, 0),
        ("abcd", BaseDirection::LeftToRight, Alignment::Center, 2, -1),
        ("abcd", BaseDirection::LeftToRight, Alignment::End, 2, -2),
        ("אבגד", BaseDirection::RightToLeft, Alignment::Start, 2, -2),
        ("אבגד", BaseDirection::RightToLeft, Alignment::Center, 2, -1),
        ("אבגד", BaseDirection::RightToLeft, Alignment::End, 2, 0),
        (
            "אבגד",
            BaseDirection::RightToLeft,
            Alignment::Justify,
            2,
            -2,
        ),
        ("אבגד", BaseDirection::RightToLeft, Alignment::Justify, 6, 2),
    ];

    for (text, direction, alignment, width, expected_x) in cases {
        let mut scratch = LayoutScratch::<4, 8, 2, 12>::new();
        let layout = crate::TextFlow::new(text, 16)
            .with_width(width)
            .with_direction(direction)
            .with_wrap(WrapMode::NoWrap)
            .with_alignment(alignment)
            .layout_with_scratch(&typefaces, &mut scratch)
            .unwrap();

        assert_eq!(
            layout.lines()[0].origin().x,
            expected_x,
            "{text} {alignment:?}"
        );
        assert_eq!(
            layout.glyphs()[0].origin.x,
            expected_x,
            "{text} {alignment:?}"
        );
        assert_eq!(layout.carets().first().unwrap().position.x, expected_x);
        assert_eq!(layout.carets().last().unwrap().position.x, expected_x + 4);
        if alignment == Alignment::Start && direction == BaseDirection::RightToLeft {
            let visible: Vec<_> = layout
                .glyphs()
                .iter()
                .filter(|glyph| (0..2).contains(&glyph.origin.x))
                .map(|glyph| glyph.cluster.start)
                .collect();
            assert_eq!(visible, [2, 0]);
        }
    }
}

#[test]
fn rtl_justification_keeps_unexpanded_lines_at_the_start_edge() {
    let ascii = SimpleTypeface::new(&Source {
        key: 1,
        ascii: true,
    });
    let font = SimpleTypeface::new(&Source {
        key: 2,
        ascii: false,
    });
    let typefaces: [&dyn Typeface; 2] = [&ascii, &font];
    let mut scratch = LayoutScratch::<4, 8, 4, 12>::new();
    let layout = crate::TextFlow::new("אב גד", 4)
        .with_direction(BaseDirection::RightToLeft)
        .with_wrap(WrapMode::Word)
        .with_alignment(Alignment::Justify)
        .layout_with_scratch(&typefaces, &mut scratch)
        .unwrap();

    assert_eq!(layout.lines().len(), 2);
    assert_eq!(layout.lines()[0].origin().x, 1);
    assert_eq!(layout.lines()[1].origin().x, 2);
}

#[test]
fn justification_expands_internal_spaces_on_wrapped_lines() {
    let text = "a b ";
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
    let broken_storage = [BrokenLine {
        text: TextRange::new(0, 4),
        advance: 4,
        end: LineEnd::Wrap,
    }];
    let broken = BrokenLines {
        shaped: &shaped,
        lines: &broken_storage,
        truncated: false,
    };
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
            &ParagraphConfig::new(
                LayoutOptions::new(10)
                    .with_width(8)
                    .with_alignment(Alignment::Justify),
                None,
            ),
            LayoutBuffers::new(
                &mut scratch,
                &mut glyphs,
                &mut runs,
                &mut lines,
                &mut carets,
            ),
        )
        .unwrap();

    assert_eq!(layout.lines()[0].advance(), 8);
    assert_eq!(layout.glyphs()[1].advance.x, 5);
    assert_eq!(layout.glyphs()[2].origin.x, 6);
    assert_eq!(layout.glyphs()[3].origin.x, 7);
    assert_eq!(layout.carets()[2].position.x, 6);
    assert_eq!(layout.carets().last().unwrap().position.x, 8);
}

#[test]
fn ellipsis_keeps_unsafe_cluster_boundaries_together() {
    let text = "abc";
    let mut glyphs = [ShapedGlyph::default(); 3];
    for (index, glyph) in glyphs.iter_mut().enumerate() {
        *glyph = ShapedGlyph::new(
            GlyphId::new(index as u16),
            TextRange::new(index as u32, index as u32 + 1),
        );
        glyph.advance.x = 1;
    }
    glyphs[2].set_unsafe_to_break(true);
    let runs = [GlyphRun {
        text: TextRange::new(0, 3),
        glyphs: TextRange::new(0, 3),
        typeface_index: 0,
        bidi_level: 0,
        flags: 0,
    }];
    let shaped = ShapedText {
        text: TextRange::new(0, 3),
        glyphs: &glyphs,
        runs: &runs,
    };

    assert_eq!(
        fit_prefix(
            &shaped,
            text,
            TextRange::new(0, 3),
            2,
            TextSpacing::default(),
            TabStops::None,
        )
        .unwrap(),
        1
    );
}

#[test]
fn layout_math_kernels_cover_ranges_alignment_justification_and_bsearch() {
    assert!(layout_math::valid_range_bounds(0, 0, 0));
    assert!(layout_math::valid_range_bounds(2, 5, 5));
    assert!(!layout_math::valid_range_bounds(5, 2, 5));
    assert!(!layout_math::valid_range_bounds(0, 6, 5));

    assert_eq!(
        layout_math::intersect_range_bounds(0, 5, 3, 8),
        Some((3, 5))
    );
    assert_eq!(layout_math::intersect_range_bounds(0, 3, 3, 8), None);

    assert_eq!(
        layout_math::alignment_offset_i32(layout_math::ALIGN_START, false, 10, 4, false),
        Some(0)
    );
    assert_eq!(
        layout_math::alignment_offset_i32(layout_math::ALIGN_START, true, 10, 4, false),
        Some(6)
    );
    assert_eq!(
        layout_math::alignment_offset_i32(layout_math::ALIGN_CENTER, false, 10, 3, false),
        Some(3)
    );
    assert_eq!(
        layout_math::alignment_offset_i32(layout_math::ALIGN_JUSTIFY, true, 10, 4, true),
        Some(0)
    );
    assert_eq!(
        layout_math::alignment_offset_i32(layout_math::ALIGN_JUSTIFY, true, 4, 10, true),
        Some(-6)
    );
    assert_eq!(
        layout_math::alignment_offset_i32(layout_math::ALIGN_START, false, i32::MIN, 1, false),
        None
    );

    assert_eq!(layout_math::justify_gap_plan(10, 3), (3, 1));
    assert_eq!(layout_math::justify_gap_plan(10, 0), (0, 0));
    assert_eq!(layout_math::justify_gap_plan(10, -2), (0, 0));

    assert_eq!(layout_math::line_origin_y_i32(10, 12, 3), Some(46));
    assert_eq!(layout_math::line_origin_y_i32(i32::MAX, 1, 1), None);
    assert_eq!(layout_math::line_origin_y_i32(0, 1, usize::MAX), None);

    assert_eq!(
        layout_math::line_edges_bits(0, 5, 0, 5),
        layout_math::LINE_EDGE_BOTH
    );
    assert_eq!(
        layout_math::line_edges_bits(0, 3, 0, 5),
        layout_math::LINE_EDGE_START
    );
    assert_eq!(
        layout_math::line_edges_bits(2, 5, 0, 5),
        layout_math::LINE_EDGE_END
    );
    assert_eq!(
        layout_math::line_edges_bits(1, 4, 0, 5),
        layout_math::LINE_EDGE_NONE
    );

    let asc = [1u32, 3, 3, 7, 10];
    assert_eq!(layout_math::bsearch_first_ge_u32(&asc, 0), 0);
    assert_eq!(layout_math::bsearch_first_ge_u32(&asc, 3), 1);
    assert_eq!(layout_math::bsearch_first_gt_u32(&asc, 3), 3);
    assert_eq!(layout_math::bsearch_first_gt_u32(&asc, 10), 5);

    let desc = [10u32, 7, 3, 3, 1];
    assert_eq!(layout_math::bsearch_first_le_desc_u32(&desc, 3), 2);
    assert_eq!(layout_math::bsearch_first_lt_desc_u32(&desc, 3), 4);
    assert_eq!(layout_math::bsearch_first_lt_desc_u32(&desc, 1), 5);

    let spans_asc = [(0u32, 2u32), (2, 5), (5, 9)];
    assert_eq!(layout_math::bsearch_span_end_gt(&spans_asc, 2), 1);
    assert_eq!(layout_math::bsearch_span_start_ge(&spans_asc, 2), 1);
    assert_eq!(layout_math::bsearch_span_end_ge(&spans_asc, 5), 1);

    let spans_desc = [(5u32, 9u32), (2, 5), (0, 2)];
    assert_eq!(layout_math::bsearch_span_start_lt_desc(&spans_desc, 5), 1);
    assert_eq!(layout_math::bsearch_span_end_lt_desc(&spans_desc, 5), 2);
}

#[test]
fn logical_glyphs_for_line_and_fit_prefix_match_reference_across_ltr_rtl_and_non_monotonic() {
    fn ref_fit_prefix(
        shaped: &ShapedText<'_>,
        text: &str,
        line: TextRange,
        max_width: i32,
        spacing: TextSpacing,
        tab_stops: TabStops,
    ) -> u32 {
        let mut glyphs = LogicalGlyphs::for_line(shaped, line).peekable();
        let mut width = 0i32;
        let mut cutoff = line.start;
        while let Some(first) = glyphs.next() {
            let cluster = first.cluster;
            let mut advance = first.advance.x;
            while let Some(next) = glyphs.peek() {
                if next.cluster != cluster {
                    break;
                }
                advance += next.advance.x;
                glyphs.next();
            }
            if cluster.start < line.start || cluster.end > line.end {
                continue;
            }
            if tab_stops != TabStops::None && is_tab_cluster(text, cluster) {
                if let Some(tab_adv) = tab_advance_i32(tab_stops, width).unwrap() {
                    advance = tab_adv;
                } else {
                    advance += cluster_spacing(text, cluster, spacing).unwrap();
                }
            } else {
                advance += cluster_spacing(text, cluster, spacing).unwrap();
            }
            let next = width + advance;
            if next > max_width {
                break;
            }
            width = next;
            let content = &text[cluster.start as usize..cluster.end as usize];
            if !content.chars().all(char::is_whitespace) && shaped.is_safe_break(cluster.end) {
                cutoff = cluster.end;
            }
        }
        cutoff
    }

    let text = "中文\tאבגabcd";
    let han_end = "中文\t".len() as u32;
    let heb_end = "中文\tאבג".len() as u32;
    let total = text.len() as u32;
    let mut glyphs = [
        // Run 0 (LTR, 0..7): "中", "文", "\t"
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 3)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(3, 6)),
        ShapedGlyph::new(GlyphId::new(3), TextRange::new(6, 7)),
        // Run 1 (RTL, 7..13): visual order [11..13, 9..11, 9..11, 7..9]
        ShapedGlyph::new(GlyphId::new(4), TextRange::new(11, 13)),
        ShapedGlyph::new(GlyphId::new(5), TextRange::new(9, 11)),
        ShapedGlyph::new(GlyphId::new(6), TextRange::new(9, 11)),
        ShapedGlyph::new(GlyphId::new(7), TextRange::new(7, 9)),
        // Run 2 (LTR non-monotonic overlapping clusters in 13..17)
        ShapedGlyph::new(GlyphId::new(8), TextRange::new(13, 16)),
        ShapedGlyph::new(GlyphId::new(9), TextRange::new(14, 17)),
    ];
    for g in &mut glyphs {
        g.advance.x = 2;
    }
    glyphs[5].set_unsafe_to_break(true);

    let runs_mixed = [
        GlyphRun {
            text: TextRange::new(0, han_end),
            glyphs: TextRange::new(0, 3),
            typeface_index: 0,
            bidi_level: 0,
            flags: GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC,
        },
        GlyphRun {
            text: TextRange::new(han_end, heb_end),
            glyphs: TextRange::new(3, 7),
            typeface_index: 1,
            bidi_level: 1,
            flags: GLYPH_RUN_DISJOINT_MONOTONIC,
        },
        GlyphRun {
            text: TextRange::new(heb_end, total),
            glyphs: TextRange::new(7, 9),
            typeface_index: 2,
            bidi_level: 0,
            flags: 0,
        },
    ];
    let shaped_mixed = ShapedText {
        text: TextRange::new(0, total),
        glyphs: &glyphs,
        runs: &runs_mixed,
    };
    assert!(!shaped_mixed.all_runs_safe_monotonic());

    // Also test all_runs_safe_monotonic == true case on Runs 0 + 1 (with unsafe cleared).
    let mut safe_glyphs = glyphs;
    safe_glyphs[5].set_unsafe_to_break(false);
    let runs_safe = [
        GlyphRun {
            text: TextRange::new(0, han_end),
            glyphs: TextRange::new(0, 3),
            typeface_index: 0,
            bidi_level: 0,
            flags: GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC,
        },
        GlyphRun {
            text: TextRange::new(han_end, heb_end),
            glyphs: TextRange::new(3, 7),
            typeface_index: 1,
            bidi_level: 1,
            flags: GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC,
        },
    ];
    let shaped_safe = ShapedText {
        text: TextRange::new(0, heb_end),
        glyphs: &safe_glyphs[..7],
        runs: &runs_safe,
    };
    assert!(shaped_safe.all_runs_safe_monotonic());

    for shaped in [&shaped_mixed, &shaped_safe] {
        let max_end = shaped.text.end;
        for line_start in [0, 3, 6, han_end, 9, 11, heb_end] {
            if line_start >= max_end {
                continue;
            }
            for line_end in [6, han_end, 11, heb_end, max_end] {
                if line_start >= line_end || line_end > max_end {
                    continue;
                }
                let line = TextRange::new(line_start, line_end);
                // Verify LogicalGlyphs::for_line yields every in-line glyph of LogicalGlyphs::new in exact order.
                let all_in_line: Vec<TextRange> = LogicalGlyphs::new(shaped)
                    .filter(|g| g.cluster.start >= line.start && g.cluster.end <= line.end)
                    .map(|g| g.cluster)
                    .collect();
                let for_line_in_line: Vec<TextRange> = LogicalGlyphs::for_line(shaped, line)
                    .filter(|g| g.cluster.start >= line.start && g.cluster.end <= line.end)
                    .map(|g| g.cluster)
                    .collect();
                assert_eq!(for_line_in_line, all_in_line, "for_line mismatch {line:?}");

                for spacing in [TextSpacing::default(), TextSpacing { letter: 1, word: 2 }] {
                    for tab_stops in [TabStops::None, TabStops::uniform(4)] {
                        for max_w in [0, 2, 4, 7, 10, 20] {
                            let actual =
                                fit_prefix(shaped, text, line, max_w, spacing, tab_stops).unwrap();
                            let expected =
                                ref_fit_prefix(shaped, text, line, max_w, spacing, tab_stops);
                            assert_eq!(
                                actual, expected,
                                "fit_prefix mismatch line={line:?} max_w={max_w} spacing={spacing:?} tabs={tab_stops:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}
