use super::*;
use std::prelude::v1::*;

#[test]
fn positioned_glyph_builder_preserves_static_placement() {
    let glyph = PositionedGlyph::new(GlyphId::new(7), FlowPoint { x: 10, y: 20 })
        .with_cluster(TextRange::new(2, 4))
        .with_advance(FlowPoint { x: 8, y: 0 })
        .with_offset(FlowPoint { x: 1, y: -2 })
        .with_bidi_level(1);

    assert_eq!(glyph.glyph_id(), GlyphId::new(7));
    assert_eq!(glyph.cluster, TextRange::new(2, 4));
    assert_eq!(glyph.origin, FlowPoint { x: 10, y: 20 });
    assert_eq!(glyph.advance, FlowPoint { x: 8, y: 0 });
    assert_eq!(glyph.offset, FlowPoint { x: 1, y: -2 });
    assert_eq!(glyph.bidi_level, 1);
}

struct MockFont;

impl GlyphSource for MockFont {
    fn id(&self) -> FontId {
        FontId::new(4)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics {
            units_per_em: 1000,
            ascender: 800,
            descender: -200,
            line_gap: 0,
        })
    }

    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
        Ok(character
            .is_ascii()
            .then_some(GlyphId::new(character as u16)))
    }

    fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
        Ok(FlowPoint { x: 600, y: 0 })
    }

    fn kerning(&self, left: GlyphId, right: GlyphId) -> Result<i32, FontAccessError> {
        Ok(
            if left.value() == b'A' as u16 && right.value() == b'V' as u16 {
                -80
            } else {
                0
            },
        )
    }
}

#[test]
fn shapes_into_caller_storage_with_kerning() {
    let face = SimpleTypeface::new(&MockFont);
    assert!(!face.supports_complex_shaping());
    let text = "AV";
    let mut output = [ShapedGlyph::default(); 2];
    let count = face
        .shape_into(
            &ShapeRequest::new(text, 0..text.len(), Direction::LeftToRight, Script::Latin),
            &mut output,
        )
        .unwrap();

    assert_eq!(count, 2);
    assert_eq!(output[0].advance.x, 520);
    assert_eq!(output[1].advance.x, 600);
}

#[test]
fn reverses_rtl_output_without_heap_storage() {
    let face = SimpleTypeface::new(&MockFont);
    let text = "abc";
    let mut output = [ShapedGlyph::default(); 3];
    face.shape_into(
        &ShapeRequest::new(text, 0..text.len(), Direction::RightToLeft, Script::Hebrew),
        &mut output,
    )
    .unwrap();

    assert_eq!(output[0].glyph_id(), GlyphId::new(b'c' as u16));
    assert_eq!(output[2].glyph_id(), GlyphId::new(b'a' as u16));
}

#[test]
fn reports_capacity_and_unsupported_clusters() {
    let face = SimpleTypeface::new(&MockFont);
    let mut output = [ShapedGlyph::default(); 1];
    let text = "ab";
    assert_eq!(
        face.shape_into(
            &ShapeRequest::new(text, 0..text.len(), Direction::LeftToRight, Script::Latin,),
            &mut output,
        ),
        Err(ShapeError::InsufficientCapacity { required: 2 })
    );
    let combined = "a\u{301}";
    assert_eq!(
        face.shape_into(
            &ShapeRequest::new(
                combined,
                0..combined.len(),
                Direction::LeftToRight,
                Script::Latin,
            ),
            &mut output,
        ),
        Err(ShapeError::UnsupportedCluster { offset: 0 })
    );
}

#[test]
fn run_rejects_breaks_inside_or_before_unsafe_clusters() {
    let mut glyphs = [
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 3)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(3, 4)),
    ];
    glyphs[1].set_unsafe_to_break(true);
    let run = ShapedRun::new(FontId::new(4), TextRange::new(0, 4), 0, &glyphs);

    assert!(run.is_safe_break(0));
    assert!(!run.is_safe_break(1));
    assert!(!run.is_safe_break(3));
    assert!(run.is_safe_break(4));
    assert!(!run.is_safe_break(5));
}

#[test]
fn run_filters_unsafe_unicode_breaks() {
    let text = "hello world";
    let mut glyphs = [ShapedGlyph::default(); 11];
    for (index, glyph) in glyphs.iter_mut().enumerate() {
        *glyph = ShapedGlyph::new(
            GlyphId::new(index as u16),
            TextRange::new(index as u32, index as u32 + 1),
        );
    }
    glyphs[6].set_unsafe_to_break(true);
    let run = ShapedRun::new(
        FontId::new(4),
        TextRange::new(0, text.len() as u32),
        0,
        &glyphs,
    );
    let breaks = run.line_breaks(text).unwrap().collect::<Vec<_>>();

    assert_eq!(breaks.len(), 1);
    assert_eq!(breaks[0].offset, text.len());
}

#[test]
fn positions_glyphs_and_emits_visual_carets() {
    let mut glyphs = [
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 1)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(1, 2)),
    ];
    glyphs[0].advance.x = 3;
    glyphs[1].advance.x = 4;
    let run = ShapedRun::new(FontId::new(4), TextRange::new(0, 2), 0, &glyphs);
    let mut positioned = [PositionedGlyph::default(); 2];
    let positioned = run
        .position_into(FlowPoint { x: 10, y: 20 }, &mut positioned)
        .unwrap();

    assert_eq!(positioned.glyphs()[0].origin, FlowPoint { x: 10, y: 20 });
    assert_eq!(positioned.glyphs()[1].origin, FlowPoint { x: 13, y: 20 });
    assert_eq!(positioned.end(), FlowPoint { x: 17, y: 20 });

    let mut carets = [CaretStop::default(); 3];
    let carets = positioned.carets_into(&mut carets).unwrap();
    assert_eq!(carets[0].text_offset, 0);
    assert_eq!(carets[1].text_offset, 1);
    assert_eq!(carets[2].text_offset, 2);
    assert_eq!(carets[2].position.x, 17);
}

#[test]
fn request_carries_explicit_line_edges() {
    let request = ShapeRequest::new("a", 0..1, Direction::LeftToRight, Script::Latin)
        .with_line_edges(LineEdges::BOTH);

    assert!(request.line_edges.has_start());
    assert!(request.line_edges.has_end());
}

#[test]
fn uses_notdef_for_an_uncovered_scalar() {
    let face = SimpleTypeface::new(&MockFont);
    let text = "世";
    let mut output = [ShapedGlyph::default(); 1];
    let count = face
        .shape_into(
            &ShapeRequest::new(text, 0..text.len(), Direction::LeftToRight, Script::Han),
            &mut output,
        )
        .unwrap();

    assert_eq!(count, 1);
    assert_eq!(output[0].glyph_id(), GlyphId::new(0));
}

#[test]
fn simple_typeface_capacity_check_has_zero_side_effects_and_respects_has_kerning() {
    use core::cell::Cell;

    struct CountingSource {
        glyph_calls: Cell<usize>,
        kern_calls: Cell<usize>,
        has_kern: bool,
    }

    impl GlyphSource for CountingSource {
        fn id(&self) -> FontId {
            FontId::new(42)
        }

        fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
            Ok(FontMetrics::default())
        }

        fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
            self.glyph_calls.set(self.glyph_calls.get() + 1);
            Ok(Some(GlyphId::new(character as u16)))
        }

        fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
            Ok(FlowPoint { x: 10, y: 0 })
        }

        fn has_kerning(&self) -> bool {
            self.has_kern
        }

        fn kerning(&self, left: GlyphId, right: GlyphId) -> Result<i32, FontAccessError> {
            self.kern_calls.set(self.kern_calls.get() + 1);
            Ok(
                if left == GlyphId::new(b'a' as u16) && right == GlyphId::new(b'b' as u16) {
                    -2
                } else {
                    0
                },
            )
        }
    }

    // 1. Capacity error must occur before touching source or output (ASCII, CJK, combining).
    let src = CountingSource {
        glyph_calls: Cell::new(0),
        kern_calls: Cell::new(0),
        has_kern: false,
    };
    let face = SimpleTypeface::new(&src);
    let sentinel = ShapedGlyph::new(GlyphId::new(999), TextRange::new(7, 8));
    let mut small = [sentinel; 1];
    for (text, script) in [("ab", Script::Latin), ("中文", Script::Han)] {
        assert_eq!(
            face.shape_into(
                &ShapeRequest::new(text, 0..text.len(), Direction::LeftToRight, script),
                &mut small,
            ),
            Err(ShapeError::InsufficientCapacity { required: 2 })
        );
        assert_eq!(src.glyph_calls.get(), 0);
        assert_eq!(small[0], sentinel);
    }

    // 2. has_kerning() == false skips kerning() calls, yet still rejects unsupported features.
    let mut out = [ShapedGlyph::default(); 3];
    let bad_feature = [FontFeature::new(*b"liga", 1).with_range(TextRange::new(0, 3))];
    assert_eq!(
        face.shape_into(
            &ShapeRequest::new("abc", 0..3, Direction::LeftToRight, Script::Latin)
                .with_features(&bad_feature),
            &mut out,
        ),
        Err(ShapeError::UnsupportedFeature { tag: *b"liga" })
    );
    let count = face
        .shape_into(
            &ShapeRequest::new("abc", 0..3, Direction::LeftToRight, Script::Latin),
            &mut out,
        )
        .unwrap();
    assert_eq!(count, 3);
    assert_eq!(src.kern_calls.get(), 0);

    // 3. RTL kerning attaches to logical predecessor after visual reversal.
    let kern_src = CountingSource {
        glyph_calls: Cell::new(0),
        kern_calls: Cell::new(0),
        has_kern: true,
    };
    let kern_face = SimpleTypeface::new(&kern_src);
    let count = kern_face
        .shape_into(
            &ShapeRequest::new("abc", 0..3, Direction::RightToLeft, Script::Hebrew),
            &mut out,
        )
        .unwrap();
    assert_eq!(count, 3);
    assert_eq!(out[0].glyph_id(), GlyphId::new(b'c' as u16));
    assert_eq!(out[0].advance.x, 10);
    assert_eq!(out[1].glyph_id(), GlyphId::new(b'b' as u16));
    assert_eq!(out[1].advance.x, 10);
    assert_eq!(out[2].glyph_id(), GlyphId::new(b'a' as u16));
    assert_eq!(out[2].advance.x, 8); // 10 + (-2) kerning on logical predecessor 'a'
}

#[test]
fn kerning_overflow_returns_coordinate_overflow_on_ascii_and_unicode() {
    struct OverflowKernSource {
        advance: i32,
        kern: i32,
    }

    impl GlyphSource for OverflowKernSource {
        fn id(&self) -> FontId {
            FontId::new(99)
        }

        fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
            Ok(FontMetrics::default())
        }

        fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
            Ok(Some(GlyphId::new(character as u16)))
        }

        fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
            Ok(FlowPoint {
                x: self.advance,
                y: 0,
            })
        }

        fn kerning(&self, _left: GlyphId, _right: GlyphId) -> Result<i32, FontAccessError> {
            Ok(self.kern)
        }
    }

    for (advance, kern) in [(i32::MAX, 1), (i32::MIN, -1)] {
        let source = OverflowKernSource { advance, kern };
        let face = SimpleTypeface::new(&source);
        let mut out = [ShapedGlyph::default(); 2];
        for (text, script) in [("ab", Script::Latin), ("αβ", Script::Common)] {
            assert_eq!(
                face.shape_into(
                    &ShapeRequest::new(text, 0..text.len(), Direction::LeftToRight, script),
                    &mut out,
                ),
                Err(ShapeError::CoordinateOverflow)
            );
        }
    }
}

#[test]
fn ascii_fast_path_matches_unicode_for_crlf_capacity_subranges_and_missing_glyph() {
    use core::cell::Cell;

    struct StrictSource {
        calls: Cell<usize>,
        allow_notdef: bool,
    }

    impl GlyphSource for StrictSource {
        fn id(&self) -> FontId {
            FontId::new(55)
        }

        fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
            Ok(FontMetrics::default())
        }

        fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
            self.calls.set(self.calls.get() + 1);
            if character == '?' {
                Ok(None)
            } else {
                Ok(Some(GlyphId::new(character as u16)))
            }
        }

        fn notdef_glyph(&self) -> Result<Option<GlyphId>, FontAccessError> {
            Ok(self.allow_notdef.then_some(GlyphId::new(0)))
        }

        fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
            Ok(FlowPoint { x: 10, y: 0 })
        }

        fn has_kerning(&self) -> bool {
            false
        }
    }

    let src = StrictSource {
        calls: Cell::new(0),
        allow_notdef: false,
    };
    let face = SimpleTypeface::new(&src);

    // "a\r\nb" has 3 grapheme clusters: "a", "\r\n", "b".
    let sentinel = ShapedGlyph::new(GlyphId::new(777), TextRange::new(9, 10));
    let mut two = [sentinel; 2];
    assert_eq!(
        face.shape_into(
            &ShapeRequest::new("a\r\nb", 0..4, Direction::LeftToRight, Script::Latin),
            &mut two,
        ),
        Err(ShapeError::InsufficientCapacity { required: 3 })
    );
    assert_eq!(src.calls.get(), 0);
    assert_eq!(two, [sentinel; 2]);

    // Exact capacity 3 reaches "\r\n" at offset 1 (and offset 3 in subrange "xxa\r\nbyy"[2..6]).
    let mut three = [ShapedGlyph::default(); 3];
    assert_eq!(
        face.shape_into(
            &ShapeRequest::new("xxa\r\nbyy", 2..6, Direction::LeftToRight, Script::Latin),
            &mut three,
        ),
        Err(ShapeError::UnsupportedCluster { offset: 3 })
    );
    assert_eq!(three[0].cluster, TextRange::new(2, 3));

    // "\r\r\n" has 2 grapheme clusters: "\r" and "\r\n".
    let mut one = [sentinel; 1];
    assert_eq!(
        face.shape_into(
            &ShapeRequest::new("\r\r\n", 0..3, Direction::LeftToRight, Script::Latin),
            &mut one,
        ),
        Err(ShapeError::InsufficientCapacity { required: 2 })
    );
    assert_eq!(
        face.shape_into(
            &ShapeRequest::new("\r\r\n", 0..3, Direction::LeftToRight, Script::Latin),
            &mut two,
        ),
        Err(ShapeError::UnsupportedCluster { offset: 1 })
    );

    // Lone trailing "\r" is a valid single-char cluster.
    assert_eq!(
        face.shape_into(
            &ShapeRequest::new("a\r", 0..2, Direction::LeftToRight, Script::Latin),
            &mut two,
        ),
        Ok(2)
    );

    // Missing glyph without notdef reports exact byte offset.
    assert_eq!(
        face.shape_into(
            &ShapeRequest::new("ab?", 0..3, Direction::LeftToRight, Script::Latin),
            &mut three,
        ),
        Err(ShapeError::MissingGlyph { offset: 2 })
    );

    // Empty slice succeeds with 0 glyphs.
    let mut empty = [];
    assert_eq!(
        face.shape_into(
            &ShapeRequest::new("", 0..0, Direction::LeftToRight, Script::Latin),
            &mut empty,
        ),
        Ok(0)
    );
}

#[test]
fn carets_into_single_pass_and_two_pass_parity_ltr_rtl_and_empty() {
    // Multi-glyph cluster: 3 glyphs across 2 clusters -> requires 3 carets (<= glyphs.len()).
    let mut ltr_glyphs = [
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 2)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(0, 2)),
        ShapedGlyph::new(GlyphId::new(3), TextRange::new(2, 5)),
    ];
    ltr_glyphs[0].advance.x = 4;
    ltr_glyphs[1].advance.x = 6;
    ltr_glyphs[2].advance.x = 5;
    let ltr_run = ShapedRun::new(FontId::new(1), TextRange::new(0, 5), 0, &ltr_glyphs);
    let mut ltr_pos_buf = [PositionedGlyph::default(); 3];
    let ltr_pos = ltr_run
        .position_into(FlowPoint { x: 10, y: 0 }, &mut ltr_pos_buf)
        .unwrap();

    // Failure-atomic 2-pass rejection when output.len() < required.
    let sentinel = CaretStop {
        text_offset: 99,
        position: FlowPoint { x: 99, y: 99 },
        bidi_level: 7,
    };
    let mut small = [sentinel; 2];
    assert_eq!(
        ltr_pos.carets_into(&mut small),
        Err(PositionError::InsufficientCapacity { required: 3 })
    );
    assert_eq!(small, [sentinel; 2]);

    // 2-pass exact fit (output.len() == 3 <= glyphs.len()) vs 1-pass fast path (output.len() == 4 > glyphs.len()).
    let mut exact = [CaretStop::default(); 3];
    let mut ample = [CaretStop::default(); 4];
    let c_exact = ltr_pos.carets_into(&mut exact).unwrap();
    let c_ample = ltr_pos.carets_into(&mut ample).unwrap();
    assert_eq!(c_exact, c_ample);
    assert_eq!(c_exact.len(), 3);
    assert_eq!(c_exact[0].text_offset, 0);
    assert_eq!(c_exact[0].position.x, 10);
    assert_eq!(c_exact[1].text_offset, 2);
    assert_eq!(c_exact[1].position.x, 20);
    assert_eq!(c_exact[2].text_offset, 5);
    assert_eq!(c_exact[2].position.x, 25);

    // RTL visual order: glyphs ordered from high cluster to low cluster.
    let mut rtl_glyphs = [
        ShapedGlyph::new(GlyphId::new(3), TextRange::new(2, 5)),
        ShapedGlyph::new(GlyphId::new(2), TextRange::new(0, 2)),
        ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 2)),
    ];
    rtl_glyphs[0].advance.x = 5;
    rtl_glyphs[1].advance.x = 6;
    rtl_glyphs[2].advance.x = 4;
    let rtl_run = ShapedRun::new(FontId::new(1), TextRange::new(0, 5), 1, &rtl_glyphs);
    let mut rtl_pos_buf = [PositionedGlyph::default(); 3];
    let rtl_pos = rtl_run
        .position_into(FlowPoint { x: 10, y: 0 }, &mut rtl_pos_buf)
        .unwrap();
    let c_rtl_exact = rtl_pos.carets_into(&mut exact).unwrap();
    let c_rtl_ample = rtl_pos.carets_into(&mut ample).unwrap();
    assert_eq!(c_rtl_exact, c_rtl_ample);
    assert_eq!(c_rtl_exact[0].text_offset, 5);
    assert_eq!(c_rtl_exact[1].text_offset, 2);
    assert_eq!(c_rtl_exact[2].text_offset, 0);
    assert_eq!(c_rtl_exact[2].position.x, 25);

    // Empty run requires 1 trailing caret.
    let empty_run = ShapedRun::new(FontId::new(1), TextRange::new(3, 3), 0, &[]);
    let mut empty_pos_buf = [];
    let empty_pos = empty_run
        .position_into(FlowPoint { x: 7, y: 8 }, &mut empty_pos_buf)
        .unwrap();
    let mut zero_carets = [];
    assert_eq!(
        empty_pos.carets_into(&mut zero_carets),
        Err(PositionError::InsufficientCapacity { required: 1 })
    );
    let mut one_caret = [CaretStop::default(); 1];
    let c_empty = empty_pos.carets_into(&mut one_caret).unwrap();
    assert_eq!(c_empty.len(), 1);
    assert_eq!(c_empty[0].text_offset, 3);
    assert_eq!(c_empty[0].position, FlowPoint { x: 7, y: 8 });
}
