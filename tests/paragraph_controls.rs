#![cfg(feature = "shaping")]

use core::cell::Cell;
use textflow::layout::{LayoutScratch, WrapMode};
use textflow::shaping::{
    FlowPoint, FontAccessError, FontId, FontMetrics, GlyphId, GlyphSource, ShapeError,
    ShapeRequest, ShapedGlyph, SimpleTypeface, Typeface,
};
use textflow::TextFlow;

#[derive(Default)]
struct StrictTypeface {
    shapes: Cell<usize>,
}

impl GlyphSource for StrictTypeface {
    fn id(&self) -> FontId {
        FontId::new(1)
    }
    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics::default())
    }
    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
        assert!(
            !matches!(character, '\r' | '\n'),
            "separator reached font lookup"
        );
        Ok(character
            .is_ascii()
            .then_some(GlyphId::new(character as u16)))
    }
    fn glyph_advance(&self, glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
        Ok(FlowPoint {
            x: if glyph == GlyphId::new(0) { 2 } else { 1 },
            y: 0,
        })
    }
    fn notdef_glyph(&self) -> Result<Option<GlyphId>, FontAccessError> {
        Ok(Some(GlyphId::new(0)))
    }
}

impl Typeface for StrictTypeface {
    fn id(&self) -> FontId {
        GlyphSource::id(self)
    }
    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        GlyphSource::metrics(self)
    }
    fn covers(&self, text: &str) -> Result<bool, FontAccessError> {
        assert!(
            !text.contains(['\r', '\n']),
            "separator reached font coverage"
        );
        SimpleTypeface::new(self).covers(text)
    }
    fn shape_into(
        &self,
        request: &ShapeRequest<'_>,
        output: &mut [ShapedGlyph],
    ) -> Result<usize, ShapeError> {
        assert!(
            !request.text[request.range.clone()].contains(['\r', '\n']),
            "separator reached shaping"
        );
        self.shapes.set(self.shapes.get() + 1);
        SimpleTypeface::new(self).shape_into(request, output)
    }
}

#[test]
fn separators_never_reach_coverage_or_either_shaping_pass() {
    for separator in ["\n", "\r", "\r\n"] {
        let text = format!("A{separator}B");
        let face = StrictTypeface::default();
        let mut scratch = LayoutScratch::<8, 8, 4, 16>::new();
        let layout = TextFlow::new(&text, 1)
            .with_wrap(WrapMode::NoWrap)
            .with_letter_spacing(9)
            .layout_with_scratch(&[&face], &mut scratch)
            .unwrap();
        assert_eq!(face.shapes.get(), 4);
        assert_eq!(layout.lines().len(), 2);
        assert_eq!(layout.glyphs().len(), 2);
        assert!(layout.lines().iter().all(|line| line.advance() == 1));
        assert_eq!(layout.glyphs()[0].cluster.start, 0);
        assert_eq!(layout.glyphs()[0].cluster.end, 1);
        assert_eq!(
            layout.glyphs()[1].cluster.start as usize,
            1 + separator.len()
        );
        assert_eq!(layout.glyphs()[1].cluster.end as usize, text.len());
        assert_eq!(layout.lines()[0].text().end as usize, 1 + separator.len());
    }
}

#[test]
fn glyphless_leading_and_repeated_breaks_keep_their_lines() {
    let face = StrictTypeface::default();
    let mut scratch = LayoutScratch::<12, 8, 8, 16>::new();
    let layout = TextFlow::new("\r\nA\n\nB", 20)
        .layout_with_scratch(&[&face], &mut scratch)
        .unwrap();
    assert_eq!(layout.lines().len(), 4);
    assert_eq!(layout.glyphs().len(), 2);
    assert_eq!(layout.lines()[0].advance(), 0);
    assert_eq!(layout.lines()[2].advance(), 0);
    assert!(layout.runs().iter().all(|run| !run.glyphs().is_empty()));
}

#[test]
fn ordinary_missing_glyphs_and_spaces_keep_their_advances() {
    let face = StrictTypeface::default();
    let mut scratch = LayoutScratch::<8, 8, 4, 16>::new();
    let layout = TextFlow::new("A \u{10ffff}B", 100)
        .layout_with_scratch(&[&face], &mut scratch)
        .unwrap();
    assert_eq!(layout.lines().len(), 1);
    assert_eq!(layout.glyphs().len(), 4);
    assert_eq!(layout.glyphs()[1].glyph_id(), GlyphId::new(' ' as u16));
    assert_eq!(layout.glyphs()[2].glyph_id(), GlyphId::new(0));
    assert_eq!(layout.lines()[0].advance(), 5);
}

#[test]
fn original_offsets_and_empty_lines_have_carets_without_control_glyphs() {
    let text = "A\r\n\nB\r";
    for direction in [
        textflow::bidi::BaseDirection::LeftToRight,
        textflow::bidi::BaseDirection::RightToLeft,
    ] {
        let face = StrictTypeface::default();
        let mut scratch = LayoutScratch::<12, 8, 8, 16>::new();
        let layout = TextFlow::new(text, 20)
            .with_line_height(10)
            .with_direction(direction)
            .layout_with_scratch(&[&face], &mut scratch)
            .unwrap();
        assert_eq!(layout.lines().len(), 4);
        assert_eq!(layout.glyphs().len(), 2);
        for (line, expected) in
            layout
                .lines()
                .iter()
                .zip([&[0, 1][..], &[3][..], &[4, 5][..], &[6][..]])
        {
            let range = line.carets();
            let stops = &layout.carets()[range.start as usize..range.end as usize];
            assert_eq!(stops.len(), expected.len());
            assert!(stops
                .iter()
                .all(|caret| expected.contains(&caret.text_offset)));
            assert!(stops
                .iter()
                .all(|caret| caret.position.y == line.origin().y));
        }
        assert!(!layout.carets().iter().any(|caret| caret.text_offset == 2));
        let range = layout.lines()[3].text();
        assert_eq!((range.start, range.end), (6, 6));
    }
}

#[test]
fn blank_paragraphs_use_zero_glyph_slots_and_exact_line_and_caret_capacity() {
    use textflow::layout::LayoutError;
    let face = StrictTypeface::default();
    let mut scratch = LayoutScratch::<8, 0, 3, 3>::new();
    let layout = TextFlow::new("\r\n\n", 20)
        .with_line_height(10)
        .layout_with_scratch(&[&face], &mut scratch)
        .unwrap();
    assert_eq!(layout.lines().len(), 3);
    assert!(layout.glyphs().is_empty());
    assert!(layout.runs().is_empty());
    assert_eq!(face.shapes.get(), 0);
    assert_eq!(
        layout
            .carets()
            .iter()
            .map(|caret| caret.text_offset)
            .collect::<Vec<_>>(),
        [0, 2, 3]
    );

    let mut lines = LayoutScratch::<8, 0, 2, 3>::new();
    assert!(matches!(
        TextFlow::new("\n\n", 20).layout_with_scratch(&[&face], &mut lines),
        Err(LayoutError::InsufficientLineCapacity { required: 3 })
    ));
    let mut carets = LayoutScratch::<8, 0, 3, 2>::new();
    assert!(matches!(
        TextFlow::new("\n\n", 20).layout_with_scratch(&[&face], &mut carets),
        Err(LayoutError::InsufficientCaretCapacity { minimum: 3 })
    ));
}

#[test]
fn terminal_blank_line_honors_line_limits_and_alignment() {
    let face = StrictTypeface::default();
    let mut scratch = LayoutScratch::<8, 8, 4, 16>::new();
    let layout = TextFlow::new("A\n", 20)
        .with_line_height(10)
        .with_alignment(textflow::layout::Alignment::Center)
        .layout_with_scratch(&[&face], &mut scratch)
        .unwrap();
    assert_eq!(layout.lines().len(), 2);
    assert_eq!(layout.lines()[1].origin().x, 10);
    assert_eq!(
        layout.carets().last().unwrap().position,
        FlowPoint { x: 10, y: 10 }
    );

    let widths = [20];
    let mut capped = LayoutScratch::<8, 8, 1, 16>::new();
    let layout = TextFlow::new("A\n", 20)
        .with_line_widths(&widths)
        .with_max_lines(1)
        .layout_with_scratch(&[&face], &mut capped)
        .unwrap();
    assert_eq!(layout.lines().len(), 1);
    assert_eq!(layout.glyphs().len(), 1);
    let layout = TextFlow::new("A\nB", 20)
        .with_max_lines(1)
        .with_overflow(textflow::layout::Overflow::Ellipsis)
        .layout_with_scratch(&[&face], &mut capped)
        .unwrap();
    assert_eq!(layout.lines().len(), 1);
    assert!(layout.runs().iter().any(|run| run.is_synthetic()));
    assert!(layout.glyphs().iter().all(|glyph| glyph.cluster.end <= 1));
}

#[test]
fn zero_width_forced_wrap_does_not_invent_a_line_before_a_separator() {
    for mode in [WrapMode::Grapheme, WrapMode::WordOrGrapheme] {
        let face = StrictTypeface::default();
        let mut scratch = LayoutScratch::<8, 8, 5, 16>::new();
        let layout = TextFlow::new("A\r\nB", 0)
            .with_wrap(mode)
            .layout_with_scratch(&[&face], &mut scratch)
            .unwrap();
        assert_eq!(layout.lines().len(), 2);
        assert!(layout.lines().iter().all(|line| line.advance() == 1));
    }
}

#[test]
fn source_less_mandatory_breaks_preserve_all_visible_characters() {
    struct Break;
    impl textflow::unicode::LineBreakProvider for Break {
        fn break_at(&self, _: &str, offset: usize) -> Option<textflow::unicode::LineBreakKind> {
            (offset == 1).then_some(textflow::unicode::LineBreakKind::Mandatory)
        }
    }
    let face = StrictTypeface::default();
    let mut scratch = LayoutScratch::<8, 8, 4, 16>::new();
    let layout = TextFlow::new("AB", 20)
        .with_line_break_provider(&Break)
        .layout_with_scratch(&[&face], &mut scratch)
        .unwrap();
    assert_eq!(layout.lines().len(), 2);
    assert_eq!(layout.glyphs().len(), 2);
    assert_eq!(layout.glyphs()[1].glyph_id(), GlyphId::new('B' as u16));
}

#[test]
fn tab_stops_align_shaped_glyphs_and_carets_to_pen_position() {
    let face = StrictTypeface::default();
    let mut scratch = LayoutScratch::<8, 16, 4, 24>::new();
    // Each ASCII glyph has advance 1.
    // "A\tBC\tD" with TabStops::uniform(4):
    //   'A'  at x=0, adv=1
    //   '\t' at x=1, adv=3 -> next stop x=4
    //   'B'  at x=4, adv=1
    //   'C'  at x=5, adv=1
    //   '\t' at x=6, adv=2 -> next stop x=8
    //   'D'  at x=8, adv=1 -> total advance = 9
    let layout = TextFlow::new("A\tBC\tD", 40)
        .with_tab_stops(textflow::TabStops::uniform(4))
        .layout_with_scratch(&[&face], &mut scratch)
        .unwrap();
    assert_eq!(layout.lines().len(), 1);
    assert_eq!(layout.lines()[0].advance(), 9);
    let xs: Vec<(i32, i32)> = layout
        .glyphs()
        .iter()
        .map(|g| (g.origin.x, g.advance.x))
        .collect();
    assert_eq!(xs, [(0, 1), (1, 3), (4, 1), (5, 1), (6, 2), (8, 1)]);

    let caret_xs: Vec<i32> = layout.carets().iter().map(|c| c.position.x).collect();
    assert_eq!(caret_xs, [0, 1, 4, 5, 6, 8, 9]);
}

#[test]
fn tab_stops_measure_relative_to_nonzero_origin_and_wrapped_lines() {
    let face = StrictTypeface::default();
    let mut scratch = LayoutScratch::<8, 16, 4, 24>::new();
    // With origin.x = 100 and TabStops::uniform(4):
    //   "A\tB" -> 'A' at x=100 (rel 0, adv 1), '\t' at x=101 (rel 1, adv 3), 'B' at x=104 (rel 4, adv 1).
    let layout = TextFlow::new("A\tB", 40)
        .with_origin(FlowPoint { x: 100, y: 20 })
        .with_tab_stops(textflow::TabStops::uniform(4))
        .layout_with_scratch(&[&face], &mut scratch)
        .unwrap();
    let xs: Vec<(i32, i32)> = layout
        .glyphs()
        .iter()
        .map(|g| (g.origin.x, g.advance.x))
        .collect();
    assert_eq!(xs, [(100, 1), (101, 3), (104, 1)]);

    // Wrapping with tab stops resets the pen to 0 on the next line.
    let mut wrap_scratch = LayoutScratch::<8, 16, 4, 24>::new();
    let wrapped = TextFlow::new("ABCD\nA\tB", 8)
        .with_tab_stops(textflow::TabStops::uniform(4))
        .layout_with_scratch(&[&face], &mut wrap_scratch)
        .unwrap();
    assert_eq!(wrapped.lines().len(), 2);
    assert_eq!(wrapped.lines()[1].advance(), 5);
}
