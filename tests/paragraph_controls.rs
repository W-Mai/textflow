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
