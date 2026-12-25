use textflow::bidi::BaseDirection;
use textflow::layout::{
    Alignment, LayoutLine, LayoutScratch, Overflow, TextSpacing, VisualRun, WrapMode,
};
use textflow::shaping::{
    CaretStop, FlowPoint, FontAccessError, FontId, FontMetrics, GlyphId, GlyphSource,
    PositionedGlyph, SimpleTypeface, Typeface,
};
use textflow::simple::{layout_into, SimpleLayoutOptions};
use textflow::TextFlow;

struct ParityFont {
    id: u64,
    ascii_only: bool,
    non_ascii_only: bool,
    ascii_adv: i32,
    wide_adv: i32,
    kerning: bool,
}

impl GlyphSource for ParityFont {
    fn id(&self) -> FontId {
        FontId::new(self.id)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics {
            units_per_em: 16,
            ascender: 12,
            descender: -4,
            line_gap: 0,
        })
    }

    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
        if self.ascii_only && !character.is_ascii() {
            return Ok(None);
        }
        if self.non_ascii_only && character.is_ascii() {
            return Ok(None);
        }
        let gid = u16::try_from(character as u32).unwrap_or(0xFFFE);
        Ok(Some(GlyphId::new(gid)))
    }

    fn glyph_advance(&self, glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
        let x = if glyph.value() < 0x80 || glyph.value() == 0x2026 {
            self.ascii_adv
        } else {
            self.wide_adv
        };
        Ok(FlowPoint { x, y: 0 })
    }

    fn has_kerning(&self) -> bool {
        self.kerning
    }

    fn kerning(&self, left: GlyphId, right: GlyphId) -> Result<i32, FontAccessError> {
        if !self.kerning {
            return Ok(0);
        }
        match (left.value() as u8, right.value() as u8) {
            (b'A', b'V') | (b'V', b'A') => Ok(-2),
            (b'T', b'o') => Ok(-1),
            (b'V', b'B') => Ok(-3),
            _ => Ok(0),
        }
    }
}

fn assert_full_parity(
    text: &str,
    sources: &[&dyn GlyphSource],
    typefaces: &[&dyn Typeface],
    opts: SimpleLayoutOptions,
) {
    let mut flow = TextFlow::new(text, opts.max_width() as usize)
        .with_line_height(opts.line_height() as usize)
        .with_origin(opts.origin())
        .with_direction(opts.direction())
        .with_wrap(opts.wrap())
        .with_alignment(opts.alignment())
        .with_overflow(opts.overflow())
        .with_letter_spacing(opts.spacing().letter)
        .with_word_spacing(opts.spacing().word)
        .with_max_lines(opts.max_lines());
    flow = match opts.width() {
        Some(w) => flow.with_width(w as usize),
        None => flow.without_width(),
    };

    let mut scratch = LayoutScratch::<64, 128, 32, 256>::new();
    let expected = flow
        .layout_with_scratch(typefaces, &mut scratch)
        .expect("full TextFlow layout");

    let mut glyphs = [PositionedGlyph::default(); 128];
    let mut runs = [VisualRun::empty(); 64];
    let mut lines = [LayoutLine::empty(); 32];
    let mut carets = [CaretStop::default(); 256];

    let actual = layout_into(
        text,
        sources,
        &opts,
        &mut glyphs,
        &mut runs,
        &mut lines,
        Some(&mut carets),
    )
    .expect("simple layout");

    let ctx = format!("text={text:?} opts={opts:?}");
    assert_eq!(actual.lines(), expected.lines(), "lines mismatch: {ctx}");
    assert_eq!(actual.glyphs(), expected.glyphs(), "glyphs mismatch: {ctx}");
    assert_eq!(actual.carets(), expected.carets(), "carets mismatch: {ctx}");
    assert_eq!(
        actual.runs().len(),
        expected.runs().len(),
        "run count mismatch: {ctx}"
    );
    for (act_run, exp_run) in actual.runs().iter().zip(expected.runs().iter()) {
        assert_eq!(act_run.text(), exp_run.text(), "run text mismatch: {ctx}");
        assert_eq!(
            act_run.glyphs(),
            exp_run.glyphs(),
            "run glyphs mismatch: {ctx}"
        );
        assert_eq!(
            act_run.font_id(),
            exp_run.font_id(),
            "run font_id mismatch: {ctx}"
        );
        assert_eq!(
            act_run.bidi_level(),
            exp_run.bidi_level(),
            "run bidi_level mismatch: {ctx}"
        );
        assert_eq!(
            act_run.is_synthetic(),
            exp_run.is_synthetic(),
            "run synthetic mismatch: {ctx}"
        );
    }
}

#[test]
fn simple_matches_full_textflow_across_latin_cjk_kerning_and_controls() {
    let mono = ParityFont {
        id: 1,
        ascii_only: false,
        non_ascii_only: false,
        ascii_adv: 6,
        wide_adv: 12,
        kerning: false,
    };
    let mono_face = SimpleTypeface::new(&mono);
    let mono_sources: [&dyn GlyphSource; 1] = [&mono];
    let mono_faces: [&dyn Typeface; 1] = [&mono_face];

    let texts = [
        "",
        "hello",
        "hello world from textflow",
        "a  b   c",
        "foo-bar/baz qux",
        "A\nB",
        "A\r\nB\rC\n",
        "\r\n\n",
        "   ",
        "你好世界",
        "你好，世界。今天天气很好！",
        "「你好」（世界）",
    ];

    for text in texts {
        for wrap in [
            WrapMode::NoWrap,
            WrapMode::Word,
            WrapMode::WordOrGrapheme,
            WrapMode::Grapheme,
        ] {
            for alignment in [Alignment::Start, Alignment::Center, Alignment::End] {
                for overflow in [Overflow::Clip, Overflow::Ellipsis] {
                    for max_lines in [0usize, 1, 2, 10] {
                        let opts = SimpleLayoutOptions::new(30, 16)
                            .with_origin(FlowPoint { x: 4, y: 12 })
                            .with_direction(BaseDirection::Auto)
                            .with_wrap(wrap)
                            .with_alignment(alignment)
                            .with_overflow(overflow)
                            .with_max_lines(max_lines);
                        assert_full_parity(text, &mono_sources, &mono_faces, opts);
                    }
                }
            }
        }
    }

    // Separate breaking width vs alignment width (`without_width` and distinct `width`), plus spacing.
    for spacing in [
        TextSpacing::default(),
        TextSpacing { letter: 2, word: 0 },
        TextSpacing { letter: 1, word: 3 },
        TextSpacing {
            letter: -1,
            word: 0,
        },
    ] {
        for width in [None, Some(12), Some(24), Some(48)] {
            for overflow in [Overflow::Clip, Overflow::Ellipsis] {
                let opts = SimpleLayoutOptions::new(24, 14)
                    .with_optional_width(width)
                    .with_origin(FlowPoint { x: -8, y: 6 })
                    .with_wrap(WrapMode::Word)
                    .with_alignment(Alignment::Center)
                    .with_overflow(overflow)
                    .with_spacing(spacing)
                    .with_max_lines(2);
                assert_full_parity("ab cd ef\ngh", &mono_sources, &mono_faces, opts);
            }
        }
    }

    // Zero-width forced wrap parity with CRLF and Clip/Ellipsis overflow.
    for wrap in [WrapMode::WordOrGrapheme, WrapMode::Grapheme] {
        for alignment in [Alignment::Start, Alignment::Center, Alignment::End] {
            let opts = SimpleLayoutOptions::new(0, 12)
                .with_wrap(wrap)
                .with_alignment(alignment)
                .with_max_lines(8);
            assert_full_parity("A\r\nBC", &mono_sources, &mono_faces, opts);
        }
    }
}

#[test]
fn simple_exact_capacity_retry_converges_in_at_most_four_attempts() {
    use textflow::layout::ParagraphLayout;
    use textflow::simple::SimpleLayoutError;

    let ascii = ParityFont {
        id: 1,
        ascii_only: true,
        non_ascii_only: false,
        ascii_adv: 8,
        wide_adv: 8,
        kerning: true,
    };
    let cjk = ParityFont {
        id: 2,
        ascii_only: false,
        non_ascii_only: true,
        ascii_adv: 16,
        wide_adv: 16,
        kerning: false,
    };
    let sources: [&dyn GlyphSource; 2] = [&ascii, &cjk];
    let opts = SimpleLayoutOptions::new(40, 16).with_alignment(Alignment::Center);
    let text = "AV hello 你好世界\r\nTo end!";

    let mut glyphs = Vec::new();
    let mut runs = Vec::new();
    let mut lines = Vec::new();
    let mut carets = Vec::new();

    let mut attempts = 0usize;
    let layout_summary = loop {
        attempts += 1;
        assert!(attempts <= 5, "capacity convergence exceeded 4 retries");
        match layout_into(
            text,
            &sources,
            &opts,
            &mut glyphs,
            &mut runs,
            &mut lines,
            Some(&mut carets),
        ) {
            Ok(layout) => {
                // Output ranges must pass `ParagraphLayout::from_slices` validation.
                assert!(ParagraphLayout::from_slices(
                    layout.lines(),
                    layout.runs(),
                    layout.glyphs(),
                    layout.carets(),
                )
                .is_ok());
                break (
                    layout.lines().len(),
                    layout.runs().len(),
                    layout.glyphs().len(),
                    layout.carets().len(),
                );
            }
            Err(SimpleLayoutError::InsufficientLineCapacity { required }) => {
                lines.resize(required, LayoutLine::empty());
            }
            Err(SimpleLayoutError::InsufficientRunCapacity { required }) => {
                runs.resize(required, VisualRun::empty());
            }
            Err(SimpleLayoutError::InsufficientGlyphCapacity { required }) => {
                glyphs.resize(required, PositionedGlyph::default());
            }
            Err(SimpleLayoutError::InsufficientCaretCapacity { required }) => {
                carets.resize(required, CaretStop::default());
            }
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    };
    assert_eq!(
        layout_summary,
        (lines.len(), runs.len(), glyphs.len(), carets.len())
    );
}

#[test]
fn simple_matches_full_textflow_with_multi_source_fallback_and_kerning() {
    let ascii = ParityFont {
        id: 101,
        ascii_only: true,
        non_ascii_only: false,
        ascii_adv: 8,
        wide_adv: 8,
        kerning: true,
    };
    let cjk = ParityFont {
        id: 202,
        ascii_only: false,
        non_ascii_only: true,
        ascii_adv: 12,
        wide_adv: 16,
        kerning: false,
    };
    let ascii_face = SimpleTypeface::new(&ascii);
    let cjk_face = SimpleTypeface::new(&cjk);
    let sources: [&dyn GlyphSource; 2] = [&ascii, &cjk];
    let faces: [&dyn Typeface; 2] = [&ascii_face, &cjk_face];

    for text in [
        "AVB To AVA",
        "AV你好VA世界",
        "To AVB\n你好世界",
        "AVB",
        "A\r\nB",
    ] {
        for wrap in [WrapMode::NoWrap, WrapMode::Word, WrapMode::WordOrGrapheme] {
            for overflow in [Overflow::Clip, Overflow::Ellipsis] {
                for width in [20i32, 26, 27, 40, 80] {
                    let opts_single = SimpleLayoutOptions::new(width, 18)
                        .with_wrap(wrap)
                        .with_alignment(Alignment::Start)
                        .with_overflow(overflow)
                        .with_max_lines(1);
                    assert_full_parity(text, &sources, &faces, opts_single);

                    let opts_multi = SimpleLayoutOptions::new(width, 18)
                        .with_wrap(wrap)
                        .with_alignment(Alignment::End)
                        .with_overflow(overflow)
                        .with_max_lines(4);
                    assert_full_parity(text, &sources, &faces, opts_multi);
                }
            }
        }
    }
}
