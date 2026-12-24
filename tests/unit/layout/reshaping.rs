use super::super::*;
use super::{bidi_slots, EdgeTypeface, Source};
use crate::bidi::BaseDirection;
use crate::shaping::{FlowPoint, FontId, FontMetrics, GlyphId, SimpleTypeface};

#[test]
fn reshapes_line_edges_into_visual_outputs() {
    let text = "ab cd";
    let typefaces: [&dyn Typeface; 1] = [&EdgeTypeface];
    let mut bidi_output = bidi_slots::<1>();
    let bidi =
        BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut bidi_output).unwrap();
    let mut logical_output = [LogicalRun::empty(); 1];
    let logical = LogicalRuns::resolve(text, &bidi, &typefaces, &mut logical_output).unwrap();
    let mut initial_glyphs = [ShapedGlyph::default(); 5];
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
    let mut broken_output = [BrokenLine::empty(); 2];
    let broken = shaped
        .break_into(
            text,
            3,
            WrapMode::Word,
            TextSpacing::default(),
            &mut broken_output,
        )
        .unwrap();
    let mut scratch = [ShapedGlyph::default(); 3];
    let mut glyphs = [PositionedGlyph::default(); 5];
    let mut runs = [VisualRun::empty(); 2];
    let mut lines = [LayoutLine::empty(); 2];
    let mut carets = [CaretStop::default(); 7];
    let layout = logical
        .layout_into(
            text,
            &typefaces,
            &[],
            &broken,
            &ParagraphConfig::new(
                LayoutOptions::new(10).with_origin(FlowPoint { x: 5, y: 7 }),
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

    assert_eq!(layout.lines().len(), 2);
    assert_eq!(layout.lines()[0].advance(), 6);
    assert_eq!(layout.lines()[1].advance(), 4);
    assert_eq!(layout.lines()[0].origin(), FlowPoint { x: 5, y: 7 });
    assert_eq!(layout.lines()[1].origin(), FlowPoint { x: 5, y: 17 });
    assert_eq!(layout.runs().len(), 2);
    assert_eq!(layout.runs()[0].font_id(), FontId::new(9));
    assert_eq!(layout.glyphs().len(), 5);
    assert_eq!(layout.carets().len(), 7);
}

#[test]
fn ellipsis_rechecks_the_reshaped_line_width() {
    let text = "ab cd";
    let typefaces: [&dyn Typeface; 1] = [&EdgeTypeface];
    let mut bidi_output = bidi_slots::<1>();
    let bidi =
        BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut bidi_output).unwrap();
    let mut logical_output = [LogicalRun::empty(); 1];
    let logical = LogicalRuns::resolve(text, &bidi, &typefaces, &mut logical_output).unwrap();
    let mut initial_glyphs = [ShapedGlyph::default(); 5];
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
    let mut broken_output = [BrokenLine::empty(); 2];
    let broken = shaped
        .break_into(
            text,
            4,
            WrapMode::Word,
            TextSpacing::default(),
            &mut broken_output,
        )
        .unwrap();
    let mut scratch = [ShapedGlyph::default(); 5];
    let mut glyphs = [PositionedGlyph::default(); 5];
    let mut runs = [VisualRun::empty(); 3];
    let mut lines = [LayoutLine::empty(); 1];
    let mut carets = [CaretStop::default(); 6];
    let layout = logical
        .layout_into(
            text,
            &typefaces,
            &[],
            &broken,
            &ParagraphConfig::new(
                LayoutOptions::new(10)
                    .with_width(4)
                    .with_max_lines(1)
                    .with_overflow(Overflow::Ellipsis),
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

    assert_eq!(layout.lines()[0].text(), TextRange::new(0, 1));
    assert_eq!(layout.lines()[0].advance(), 4);
    assert_eq!(layout.glyphs()[0].glyph_id(), GlyphId::new('a' as u16));
    assert_eq!(
        layout.glyphs()[1].glyph_id(),
        GlyphId::new('\u{2026}' as u16)
    );
}

#[test]
fn reorders_mixed_runs_for_rtl_lines() {
    let text = "אבג abc";
    let primary = SimpleTypeface::new(&Source {
        key: 1,
        ascii: false,
    });
    let fallback = SimpleTypeface::new(&Source {
        key: 2,
        ascii: true,
    });
    let typefaces: [&dyn Typeface; 2] = [&primary, &fallback];
    let mut bidi_output = bidi_slots::<4>();
    let bidi = BidiText::resolve(
        text,
        0..text.len(),
        BaseDirection::RightToLeft,
        &mut bidi_output,
    )
    .unwrap();
    let mut logical_output = [LogicalRun::empty(); 4];
    let logical = LogicalRuns::resolve(text, &bidi, &typefaces, &mut logical_output).unwrap();
    let mut initial_glyphs = [ShapedGlyph::default(); 7];
    let mut initial_runs = [GlyphRun::empty(); 4];
    let shaped = logical
        .shape_into(
            text,
            &typefaces,
            &[],
            &mut initial_glyphs,
            &mut initial_runs,
        )
        .unwrap();
    let mut broken_output = [BrokenLine::empty(); 1];
    let broken = shaped
        .break_into(
            text,
            100,
            WrapMode::Word,
            TextSpacing::default(),
            &mut broken_output,
        )
        .unwrap();
    let mut scratch = [ShapedGlyph::default(); 3];
    let mut glyphs = [PositionedGlyph::default(); 7];
    let mut runs = [VisualRun::empty(); 4];
    let mut lines = [LayoutLine::empty(); 1];
    let mut carets = [CaretStop::default(); 12];
    let layout = logical
        .layout_into(
            text,
            &typefaces,
            &[],
            &broken,
            &ParagraphConfig::new(LayoutOptions::new(10), None),
            LayoutBuffers::new(
                &mut scratch,
                &mut glyphs,
                &mut runs,
                &mut lines,
                &mut carets,
            ),
        )
        .unwrap();

    let first = layout.runs()[0].text();
    assert_eq!(&text[first.start as usize..first.end as usize], "abc");
    assert_eq!(layout.runs()[0].bidi_level(), 2);
}

#[test]
fn pass2_reuse_skips_redundant_shaping_and_preserves_kerning_and_ellipsis_semantics() {
    use core::cell::Cell;

    struct CountingFace {
        key: u64,
        has_kern: bool,
        complex: bool,
        shape_calls: Cell<usize>,
    }

    impl Typeface for CountingFace {
        fn id(&self) -> FontId {
            FontId::new(self.key)
        }

        fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
            Ok(FontMetrics::default())
        }

        fn covers(&self, _grapheme: &str) -> Result<bool, FontAccessError> {
            Ok(true)
        }

        fn supports_complex_shaping(&self) -> bool {
            self.complex
        }

        fn has_kerning(&self) -> bool {
            self.has_kern
        }

        fn shape_into(
            &self,
            request: &ShapeRequest<'_>,
            output: &mut [ShapedGlyph],
        ) -> Result<usize, ShapeError> {
            self.shape_calls.set(self.shape_calls.get() + 1);
            let slice = &request.text[request.range.clone()];
            let count = slice.chars().count();
            if output.len() < count {
                return Err(ShapeError::InsufficientCapacity { required: count });
            }
            let kern_on = self.has_kern
                && !request
                    .features
                    .iter()
                    .any(|f| f.tag == *b"kern" && f.value == 0);
            let mut written = 0usize;
            let mut prev: Option<char> = None;
            for (off, ch) in slice.char_indices() {
                let start = (request.range.start + off) as u32;
                let end = start + ch.len_utf8() as u32;
                let mut g = ShapedGlyph::new(GlyphId::new(ch as u16), TextRange::new(start, end));
                g.advance.x = 2;
                if kern_on && prev.is_some() {
                    output[written - 1].advance.x = 1;
                }
                output[written] = g;
                written += 1;
                prev = Some(ch);
            }
            if request.direction == Direction::RightToLeft {
                output[..written].reverse();
            }
            Ok(written)
        }
    }

    // Condition A: unbroken run with kerning still reuses Pass 1 (total shape_calls == 1).
    let face_a = CountingFace {
        key: 1,
        has_kern: true,
        complex: false,
        shape_calls: Cell::new(0),
    };
    let mut scratch = LayoutScratch::<8, 32, 8, 64>::new();
    let tf_a: [&dyn Typeface; 1] = [&face_a];
    let _ = crate::TextFlow::new("abcd", 100)
        .layout_with_scratch(&tf_a, &mut scratch)
        .unwrap();
    assert_eq!(face_a.shape_calls.get(), 1);

    // Condition B: wrapped CJK run with has_kerning=false reuses Pass 1 for EVERY wrapped line!
    let face_b = CountingFace {
        key: 2,
        has_kern: false,
        complex: false,
        shape_calls: Cell::new(0),
    };
    let tf_b: [&dyn Typeface; 1] = [&face_b];
    let text_cjk = "天地玄黄宇宙洪荒";
    let layout_b = crate::TextFlow::new(text_cjk, 4)
        .with_wrap(WrapMode::Word)
        .layout_with_scratch(&tf_b, &mut scratch)
        .unwrap();
    assert_eq!(layout_b.lines().len(), 4);
    assert_eq!(face_b.shape_calls.get(), 1);

    // Compare bit-exact against non-reusing complex=true reference!
    let face_ref = CountingFace {
        key: 2,
        has_kern: false,
        complex: true,
        shape_calls: Cell::new(0),
    };
    let tf_ref: [&dyn Typeface; 1] = [&face_ref];
    let mut scratch_ref = LayoutScratch::<8, 32, 8, 64>::new();
    let layout_ref = crate::TextFlow::new(text_cjk, 4)
        .with_wrap(WrapMode::Word)
        .layout_with_scratch(&tf_ref, &mut scratch_ref)
        .unwrap();
    assert_eq!(layout_b.lines(), layout_ref.lines());
    assert_eq!(layout_b.runs(), layout_ref.runs());
    assert_eq!(layout_b.glyphs(), layout_ref.glyphs());
    assert_eq!(layout_b.carets(), layout_ref.carets());
    assert_eq!(face_ref.shape_calls.get(), 5);

    // Condition B MUST fall back when has_kerning=true and run is wrapped.
    let face_kern = CountingFace {
        key: 3,
        has_kern: true,
        complex: false,
        shape_calls: Cell::new(0),
    };
    let tf_kern: [&dyn Typeface; 1] = [&face_kern];
    let layout_k = crate::TextFlow::new("abcd", 3)
        .with_wrap(WrapMode::Grapheme)
        .layout_with_scratch(&tf_kern, &mut scratch)
        .unwrap();
    assert!(layout_k.lines().len() >= 2);
    assert!(face_kern.shape_calls.get() > 1);

    // Feature helper conservatism: trailing kern=1 resets even on disjoint range.
    let run = TextRange::new(0, 10);
    assert!(features_disable_kerning_for_range(
        &[FontFeature::new(*b"kern", 0).with_range(TextRange::new(0, 10))],
        run
    ));
    assert!(!features_disable_kerning_for_range(
        &[FontFeature::new(*b"kern", 0).with_range(TextRange::new(0, 5))],
        run
    ));
    assert!(!features_disable_kerning_for_range(
        &[
            FontFeature::new(*b"kern", 0).with_range(TextRange::new(0, 10)),
            FontFeature::new(*b"kern", 1).with_range(TextRange::new(20, 30)),
        ],
        run
    ));
    assert!(!features_disable_kerning_for_range(
        &[
            FontFeature::new(*b"kern", 0).with_range(TextRange::new(0, 10)),
            FontFeature::new(*b"liga", 0).with_range(TextRange::new(0, 10)),
        ],
        run
    ));

    // Zero-style reuse succeeds with zero-length scratch buffer.
    let mut bidi_buf = bidi_slots::<4>();
    let bidi = BidiText::resolve(
        text_cjk,
        0..text_cjk.len(),
        BaseDirection::Auto,
        &mut bidi_buf,
    )
    .unwrap();
    let mut log_buf = [LogicalRun::empty(); 4];
    let logical = LogicalRuns::resolve(text_cjk, &bidi, &tf_b, &mut log_buf).unwrap();
    let mut init_g = [ShapedGlyph::default(); 16];
    let mut init_r = [GlyphRun::empty(); 4];
    let shaped = logical
        .shape_into(text_cjk, &tf_b, &[], &mut init_g, &mut init_r)
        .unwrap();
    let mut brk_buf = [BrokenLine::empty(); 8];
    let broken = shaped
        .break_into(
            text_cjk,
            4,
            WrapMode::Word,
            TextSpacing::default(),
            &mut brk_buf,
        )
        .unwrap();
    let mut zero_scratch = [];
    let mut pos_g = [PositionedGlyph::default(); 16];
    let mut vis_r = [VisualRun::empty(); 8];
    let mut out_l = [LayoutLine::empty(); 8];
    let mut out_c = [CaretStop::default(); 32];
    let layout_zero_scratch = logical
        .layout_into(
            text_cjk,
            &tf_b,
            &[],
            &broken,
            &ParagraphConfig::new(LayoutOptions::new(0), None),
            LayoutBuffers::new(
                &mut zero_scratch,
                &mut pos_g,
                &mut vis_r,
                &mut out_l,
                &mut out_c,
            ),
        )
        .unwrap();
    assert_eq!(layout_zero_scratch.glyphs(), layout_ref.glyphs());

    // RTL ellipsis with letter_spacing + retry must match complex=true reference bit-for-bit!
    let rtl_text = "אבגדהוזח";
    let face_rtl = CountingFace {
        key: 4,
        has_kern: false,
        complex: false,
        shape_calls: Cell::new(0),
    };
    let face_rtl_ref = CountingFace {
        key: 4,
        has_kern: false,
        complex: true,
        shape_calls: Cell::new(0),
    };
    let tf_rtl: [&dyn Typeface; 1] = [&face_rtl];
    let tf_rtl_ref: [&dyn Typeface; 1] = [&face_rtl_ref];
    let mut s1 = LayoutScratch::<8, 32, 4, 64>::new();
    let mut s2 = LayoutScratch::<8, 32, 4, 64>::new();
    let l1 = crate::TextFlow::new(rtl_text, 7)
        .with_direction(BaseDirection::RightToLeft)
        .with_letter_spacing(1)
        .with_max_lines(1)
        .with_overflow(Overflow::Ellipsis)
        .layout_with_scratch(&tf_rtl, &mut s1)
        .unwrap();
    let l2 = crate::TextFlow::new(rtl_text, 7)
        .with_direction(BaseDirection::RightToLeft)
        .with_letter_spacing(1)
        .with_max_lines(1)
        .with_overflow(Overflow::Ellipsis)
        .layout_with_scratch(&tf_rtl_ref, &mut s2)
        .unwrap();
    assert_eq!(l1.lines(), l2.lines());
    assert_eq!(l1.runs(), l2.runs());
    assert_eq!(l1.glyphs(), l2.glyphs());
    assert_eq!(l1.carets(), l2.carets());
}

#[test]
fn preflight_exact_fallback_accepts_tight_run_capacity_and_reports_exact_shortfall() {
    // "ab\ncd\nef": 5 logical runs (3 text + 2 hard breaks), 3 lines.
    // Upper bound = 5 * 3 = 15 > 3, so preflight falls back to exact count = 3.
    let face = SimpleTypeface::new(&Source {
        key: 1,
        ascii: true,
    });
    let typefaces: [&dyn Typeface; 1] = [&face];
    let text = "ab\ncd\nef";
    let mut bidi_buf = bidi_slots::<8>();
    let bidi = BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut bidi_buf).unwrap();
    let mut logical_buf = [LogicalRun::empty(); 8];
    let logical = LogicalRuns::resolve(text, &bidi, &typefaces, &mut logical_buf).unwrap();
    assert_eq!(logical.runs().len(), 5);
    let mut init_glyphs = [ShapedGlyph::default(); 8];
    let mut init_runs = [GlyphRun::empty(); 8];
    let shaped = logical
        .shape_into(text, &typefaces, &[], &mut init_glyphs, &mut init_runs)
        .unwrap();
    let mut broken_buf = [BrokenLine::empty(); 4];
    let broken = shaped
        .break_into(
            text,
            10,
            WrapMode::Word,
            TextSpacing::default(),
            &mut broken_buf,
        )
        .unwrap();
    assert_eq!(broken.lines().len(), 3);

    let config = ParagraphConfig::new(LayoutOptions::new(10), None);
    let mut scratch = [ShapedGlyph::default(); 4];
    let mut glyphs = [PositionedGlyph::default(); 8];
    let mut lines = [LayoutLine::empty(); 3];
    let mut carets = [CaretStop::default(); 16];

    // Exact 3 visual runs succeeds even though logical.len() * line_count == 15 > 3.
    let mut tight_runs = [VisualRun::empty(); 3];
    let layout = logical
        .layout_into(
            text,
            &typefaces,
            &[],
            &broken,
            &config,
            LayoutBuffers::new(
                &mut scratch,
                &mut glyphs,
                &mut tight_runs,
                &mut lines,
                &mut carets,
            ),
        )
        .unwrap();
    assert_eq!(layout.runs().len(), 3);

    // 2 visual run slots reports exact required == 3.
    let mut short_runs = [VisualRun::empty(); 2];
    assert_eq!(
        logical
            .layout_into(
                text,
                &typefaces,
                &[],
                &broken,
                &config,
                LayoutBuffers::new(
                    &mut scratch,
                    &mut glyphs,
                    &mut short_runs,
                    &mut lines,
                    &mut carets,
                ),
            )
            .err()
            .unwrap(),
        LayoutError::InsufficientRunCapacity { required: 3 }
    );
}
