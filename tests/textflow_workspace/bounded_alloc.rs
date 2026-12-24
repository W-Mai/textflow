use textflow::layout::{LayoutLine, VisualRun};
use textflow::shaping::{
    CaretStop, FlowPoint, FontAccessError, FontId, FontMetrics, GlyphId, GlyphSource,
    PositionedGlyph, SimpleTypeface, Typeface,
};
use textflow::workspace::{LayoutLimits, LayoutOutput, TextWorkspace, WorkspaceCapacity};
use textflow::TextFlow;

struct Source;

impl GlyphSource for Source {
    fn id(&self) -> FontId {
        FontId::new(1)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics::default())
    }

    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
        Ok(Some(GlyphId::new(character as u16)))
    }

    fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
        Ok(FlowPoint { x: 1, y: 0 })
    }
}

#[test]
fn prepared_workspace_does_not_allocate_for_first_or_changed_text() {
    let limits = LayoutLimits {
        text_bytes: 16,
        runs: 8,
        glyphs: 16,
        scratch_glyphs: 8,
        lines: 8,
        memory_bytes: 4096,
    };
    let capacity = WorkspaceCapacity {
        runs: 8,
        glyphs: 16,
        scratch_glyphs: 8,
        lines: 8,
    };
    let mut workspace = TextWorkspace::try_new_bounded(limits, capacity).unwrap();
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let mut glyphs = [PositionedGlyph::default(); 16];
    let mut runs = [VisualRun::empty(); 8];
    let mut lines = [LayoutLine::empty(); 8];
    let mut carets = [CaretStop::default(); 24];

    let iterations = if cfg!(miri) { 16 } else { 20_000 };
    let ((), allocations) = crate::alloc_track::count_allocations(|| {
        for index in 0..iterations {
            let (text, glyph_count) = match index % 4 {
                0 => ("ab cd", 5),
                1 => ("99 ms", 5),
                2 => ("\r\n\n", 0),
                _ => ("A\r\nB\n", 2),
            };
            let mut output = LayoutOutput::new(&mut glyphs, &mut runs, &mut lines, &mut carets);
            let layout = TextFlow::new(text, 3)
                .with_line_height(10)
                .layout_into(&typefaces, &mut workspace, &mut output)
                .unwrap();
            assert_eq!(layout.glyphs().len(), glyph_count);
        }
    });
    assert_eq!(allocations, 0);
}
