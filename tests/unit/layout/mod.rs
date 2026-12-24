use super::*;
use crate::bidi::BidiRun;
use crate::shaping::{FlowPoint, FontId, FontMetrics, GlyphId, GlyphSource};

impl LogicalRun {
    const fn script(self) -> Script {
        self.script
    }
}

impl LogicalRuns<'_> {
    const fn runs(&self) -> &[LogicalRun] {
        self.runs
    }
}

impl ShapedText<'_> {
    const fn glyphs(&self) -> &[ShapedGlyph] {
        self.glyphs
    }

    const fn runs(&self) -> &[GlyphRun] {
        self.runs
    }

    fn run(&self, index: usize, typefaces: &[&dyn Typeface]) -> Option<ShapedRun<'_>> {
        let run = *self.runs.get(index)?;
        let typeface = typefaces.get(run.typeface_index as usize)?;
        let glyphs = self
            .glyphs
            .get(run.glyphs.start as usize..run.glyphs.end as usize)?;
        Some(ShapedRun::new(
            typeface.id(),
            run.text,
            run.bidi_level,
            glyphs,
        ))
    }

    fn break_into<'shaped, 'output>(
        &'shaped self,
        text: &str,
        max_width: i32,
        mode: WrapMode,
        spacing: TextSpacing,
        output: &'output mut [BrokenLine],
    ) -> Result<BrokenLines<'shaped, 'output>, LayoutError> {
        let config = BreakConfig::new(max_width, mode, spacing);
        self.break_into_with_provider(text, &config, output)
    }

    /// Breaks shaped text with additional opportunities supplied by `provider`.
    fn break_into_with<'shaped, 'output>(
        &'shaped self,
        text: &str,
        max_width: i32,
        mode: WrapMode,
        spacing: TextSpacing,
        provider: &dyn LineBreakProvider,
        output: &'output mut [BrokenLine],
    ) -> Result<BrokenLines<'shaped, 'output>, LayoutError> {
        let config = BreakConfig::new(max_width, mode, spacing).with_breaks(provider);
        self.break_into_with_provider(text, &config, output)
    }
}

impl<'a> BreakConfig<'a> {
    const fn new(max_width: i32, mode: WrapMode, spacing: TextSpacing) -> Self {
        Self {
            max_width,
            mode,
            spacing,
            tab_stops: TabStops::None,
            breaks: None,
            widths: None,
            max_lines: usize::MAX,
        }
    }

    const fn with_breaks(mut self, breaks: &'a dyn LineBreakProvider) -> Self {
        self.breaks = Some(breaks);
        self
    }
}

struct LogicalGlyphs<'a> {
    shaped: &'a ShapedText<'a>,
    run: usize,
    end_run: usize,
    glyph: usize,
}

impl<'a> LogicalGlyphs<'a> {
    fn new(shaped: &'a ShapedText<'a>) -> Self {
        Self {
            shaped,
            run: 0,
            end_run: shaped.runs.len(),
            glyph: 0,
        }
    }

    fn for_line(shaped: &'a ShapedText<'a>, line: TextRange) -> Self {
        if line.start >= line.end {
            return Self {
                shaped,
                run: 0,
                end_run: 0,
                glyph: 0,
            };
        }
        let start_run = run_first_end_gt(shaped.runs, line.start);
        let end_run = run_first_start_ge(shaped.runs, line.end);
        let mut start_glyph = 0usize;
        if start_run < end_run {
            let run = shaped.runs[start_run];
            if run.is_disjoint_monotonic() {
                let glyphs = &shaped.glyphs[run.glyphs.start as usize..run.glyphs.end as usize];
                if run.bidi_level & 1 == 0 {
                    start_glyph = match line.start.checked_add(1) {
                        Some(target) => glyph_ltr_end_ge(glyphs, target),
                        None => glyphs.len(),
                    };
                } else {
                    let p = match line.start.checked_add(1) {
                        Some(target) => glyph_rtl_end_lt(glyphs, target),
                        None => 0,
                    };
                    start_glyph = glyphs.len() - p;
                }
            }
        }
        Self {
            shaped,
            run: start_run,
            end_run,
            glyph: start_glyph,
        }
    }
}

impl<'a> Iterator for LogicalGlyphs<'a> {
    type Item = &'a ShapedGlyph;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.run >= self.end_run {
                return None;
            }
            let run = self.shaped.runs.get(self.run)?;
            let start = run.glyphs.start as usize;
            let end = run.glyphs.end as usize;
            if self.glyph < end.saturating_sub(start) {
                let index = if run.bidi_level & 1 == 0 {
                    start + self.glyph
                } else {
                    end - self.glyph - 1
                };
                self.glyph += 1;
                return self.shaped.glyphs.get(index);
            }
            self.run += 1;
            self.glyph = 0;
        }
    }
}

impl BrokenLine {
    const fn text(self) -> TextRange {
        self.text
    }

    const fn advance(self) -> i32 {
        self.advance
    }
}

impl BrokenLines<'_, '_> {
    const fn lines(&self) -> &[BrokenLine] {
        self.lines
    }
}

struct Source {
    key: u64,
    ascii: bool,
}

impl GlyphSource for Source {
    fn id(&self) -> FontId {
        FontId::new(self.key)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics::default())
    }

    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
        let covered = character.is_ascii() == self.ascii;
        Ok(covered.then_some(GlyphId::new(character as u16)))
    }

    fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
        Ok(FlowPoint { x: 1, y: 0 })
    }
}

struct EdgeTypeface;

impl Typeface for EdgeTypeface {
    fn id(&self) -> FontId {
        FontId::new(9)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics::default())
    }

    fn covers(&self, _grapheme: &str) -> Result<bool, FontAccessError> {
        Ok(true)
    }

    fn shape_into(
        &self,
        request: &ShapeRequest<'_>,
        output: &mut [ShapedGlyph],
    ) -> Result<usize, ShapeError> {
        let shaped = &request.text[request.range.clone()];
        let required = shaped.chars().count();
        if output.len() < required {
            return Err(ShapeError::InsufficientCapacity { required });
        }
        let advance = if request.line_edges.has_start() || request.line_edges.has_end() {
            2
        } else {
            1
        };
        for (index, (offset, character)) in shaped.char_indices().enumerate() {
            let start = request.range.start + offset;
            let end = start + character.len_utf8();
            output[index] = ShapedGlyph::new(
                GlyphId::new(character as u16),
                TextRange::new(start as u32, end as u32),
            );
            output[index].advance.x = advance;
        }
        Ok(required)
    }
}

struct InvalidTypeface;

impl Typeface for InvalidTypeface {
    fn id(&self) -> FontId {
        FontId::new(10)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics::default())
    }

    fn covers(&self, _grapheme: &str) -> Result<bool, FontAccessError> {
        Ok(true)
    }

    fn shape_into(
        &self,
        _request: &ShapeRequest<'_>,
        output: &mut [ShapedGlyph],
    ) -> Result<usize, ShapeError> {
        Ok(output.len() + 1)
    }
}

fn bidi_slots<const N: usize>() -> [BidiRun; N] {
    core::array::from_fn(|_| BidiRun::empty())
}

mod alignment_overflow;
mod breaking;
mod reshaping;
mod runs;
