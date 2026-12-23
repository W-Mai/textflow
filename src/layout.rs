use crate::bidi::{BidiError, BidiRun, BidiText, Direction};
use crate::shaping::{
    CaretStop, FlowPoint, FontAccessError, FontFeature, FontId, GlyphId, LineEdges, PositionError,
    PositionedGlyph, ShapeError, ShapeRequest, ShapedGlyph, ShapedRun, TextRange, Typeface,
};
use crate::unicode::{
    graphemes, hard_break_len, is_hard_break, line_breaks, script_runs, LineBreakKind,
    LineBreakProvider, LineBreaks, Script,
};
use core::iter::Peekable;

use crate::buffer::SliceWriter;
use crate::TabStops;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct LogicalRun {
    text: TextRange,
    typeface: u16,
    script: Script,
    bidi_level: u8,
}

impl LogicalRun {
    pub(crate) const fn empty() -> Self {
        Self {
            text: TextRange::new(0, 0),
            typeface: 0,
            script: Script::Common,
            bidi_level: 0,
        }
    }

    const fn typeface_index(self) -> usize {
        self.typeface as usize
    }

    #[cfg(test)]
    const fn script(self) -> Script {
        self.script
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LayoutError {
    Bidi(BidiError),
    NoTypeface,
    TooManyTypefaces,
    InsufficientRunCapacity { required: usize },
    InsufficientGlyphCapacity { minimum: usize },
    InsufficientLineCapacity { required: usize },
    InsufficientScratchCapacity { minimum: usize },
    InsufficientPositionedCapacity { minimum: usize },
    InsufficientCaretCapacity { minimum: usize },
    InvalidRun,
    InvalidTypefaceOutput { run: usize },
    InvalidWidth,
    MissingLineWidth { line: usize },
    InvalidLineHeight,
    CoordinateOverflow,
    Font(FontAccessError),
    Shape { run: usize, error: ShapeError },
}

/// Supplies the available inline extent for each laid-out line.
///
/// Layout never requests a width beyond [`crate::TextFlow::with_max_lines`].
pub trait LineWidthProvider {
    fn line_count(&self) -> usize;

    fn width(&self, line: usize) -> Option<usize>;

    fn is_empty(&self) -> bool {
        self.line_count() == 0
    }
}

impl LineWidthProvider for [usize] {
    fn line_count(&self) -> usize {
        self.len()
    }

    fn width(&self, line: usize) -> Option<usize> {
        self.get(line).copied()
    }
}

impl<const N: usize> LineWidthProvider for [usize; N] {
    fn line_count(&self) -> usize {
        N
    }

    fn width(&self, line: usize) -> Option<usize> {
        self.get(line).copied()
    }
}

impl From<FontAccessError> for LayoutError {
    fn from(error: FontAccessError) -> Self {
        Self::Font(error)
    }
}

impl From<BidiError> for LayoutError {
    fn from(error: BidiError) -> Self {
        match error {
            BidiError::InsufficientCapacity { required } => {
                Self::InsufficientRunCapacity { required }
            }
            error => Self::Bidi(error),
        }
    }
}

pub(crate) struct LogicalRuns<'a> {
    text: TextRange,
    runs: &'a [LogicalRun],
}

impl<'a> LogicalRuns<'a> {
    pub(crate) fn resolve(
        text: &str,
        bidi: &BidiText<'_>,
        typefaces: &[&dyn Typeface],
        output: &'a mut [LogicalRun],
    ) -> Result<Self, LayoutError> {
        if typefaces.is_empty() {
            return Err(LayoutError::NoTypeface);
        }
        if typefaces.len() > u16::MAX as usize {
            return Err(LayoutError::TooManyTypefaces);
        }
        let paragraph = bidi.text();
        if paragraph.end > u32::MAX as usize {
            return Err(LayoutError::InvalidRun);
        }
        let mut writer = LogicalRunWriter::new(output);
        for bidi_run in bidi.logical_runs() {
            let bidi_start = bidi_run.text.start;
            let bidi_end = bidi_run.text.end;
            if bidi_start > bidi_end
                || bidi_end > text.len()
                || !text.is_char_boundary(bidi_start)
                || !text.is_char_boundary(bidi_end)
            {
                return Err(LayoutError::InvalidRun);
            }
            for script_run in script_runs(&text[bidi_start..bidi_end]) {
                let script_start = bidi_start + script_run.text.start;
                let script_end = bidi_start + script_run.text.end;
                for cluster in graphemes(&text[script_start..script_end]) {
                    let start = script_start + cluster.range.start;
                    let end = script_start + cluster.range.end;
                    if is_hard_break(cluster.text) {
                        writer.push_break(LogicalRun {
                            text: TextRange::new(start as u32, end as u32),
                            typeface: 0,
                            script: script_run.script,
                            bidi_level: bidi_run.level,
                        });
                        continue;
                    }
                    let typeface = select_typeface(cluster.text, typefaces)?;
                    writer.push(LogicalRun {
                        text: TextRange::new(start as u32, end as u32),
                        typeface,
                        script: script_run.script,
                        bidi_level: bidi_run.level,
                    });
                }
            }
        }
        let runs = writer.finish()?;
        Ok(Self {
            text: TextRange::new(paragraph.start as u32, paragraph.end as u32),
            runs,
        })
    }

    #[cfg(test)]
    const fn runs(&self) -> &[LogicalRun] {
        self.runs
    }

    pub(crate) fn shape_into<'output>(
        &self,
        text: &str,
        typefaces: &[&dyn Typeface],
        features: &[FontFeature],
        glyphs: &'output mut [ShapedGlyph],
        runs: &'output mut [GlyphRun],
    ) -> Result<ShapedText<'output>, LayoutError> {
        if runs.len() < self.runs.len() {
            return Err(LayoutError::InsufficientRunCapacity {
                required: self.runs.len(),
            });
        }
        let mut glyph_count = 0;
        for (run_index, logical) in self.runs.iter().enumerate() {
            let Some(typeface) = typefaces.get(logical.typeface_index()) else {
                return Err(LayoutError::InvalidRun);
            };
            let range = logical.text.start as usize..logical.text.end as usize;
            if is_hard_break(&text[range.clone()]) {
                runs[run_index] = GlyphRun {
                    text: logical.text,
                    glyphs: TextRange::new(glyph_count as u32, glyph_count as u32),
                    font_id: typeface.id(),
                    bidi_level: logical.bidi_level,
                };
                continue;
            }
            let request = ShapeRequest::new(
                text,
                range,
                crate::bidi::Direction::from_level(logical.bidi_level),
                logical.script,
            )
            .with_features(features);
            let count = match typeface.shape_into(&request, &mut glyphs[glyph_count..]) {
                Ok(count) => count,
                Err(ShapeError::InsufficientCapacity { required }) => {
                    return Err(LayoutError::InsufficientGlyphCapacity {
                        minimum: glyph_count.saturating_add(required),
                    });
                }
                Err(error) => {
                    return Err(LayoutError::Shape {
                        run: run_index,
                        error,
                    });
                }
            };
            let end = glyph_count
                .checked_add(count)
                .ok_or(LayoutError::InvalidRun)?;
            if end > glyphs.len()
                || end > u32::MAX as usize
                || !valid_shaped_output(&request, &glyphs[glyph_count..end])
            {
                return Err(LayoutError::InvalidTypefaceOutput { run: run_index });
            }
            runs[run_index] = GlyphRun {
                text: logical.text,
                glyphs: TextRange::new(glyph_count as u32, end as u32),
                font_id: typeface.id(),
                bidi_level: logical.bidi_level,
            };
            glyph_count = end;
        }
        Ok(ShapedText {
            text: self.text,
            glyphs: &glyphs[..glyph_count],
            runs: &runs[..self.runs.len()],
        })
    }

    pub(crate) fn layout_into<'output>(
        &self,
        text: &str,
        typefaces: &[&dyn Typeface],
        features: &[FontFeature],
        broken: &BrokenLines<'_, '_>,
        config: ParagraphConfig<'_>,
        buffers: LayoutBuffers<'output>,
    ) -> Result<ParagraphLayout<'output>, LayoutError> {
        ParagraphBuilder::new(config, buffers).layout(
            LayoutInput {
                text,
                typefaces,
                features,
                logical: self.runs,
                shaped: broken.shaped,
            },
            broken,
        )
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ParagraphConfig<'a> {
    options: LayoutOptions,
    line_widths: Option<&'a dyn LineWidthProvider>,
}

impl<'a> ParagraphConfig<'a> {
    pub(crate) const fn new(
        options: LayoutOptions,
        line_widths: Option<&'a dyn LineWidthProvider>,
    ) -> Self {
        Self {
            options,
            line_widths,
        }
    }
}

#[derive(Clone, Copy)]
struct LayoutInput<'a, 'face> {
    text: &'a str,
    typefaces: &'a [&'face dyn Typeface],
    features: &'a [FontFeature],
    logical: &'a [LogicalRun],
    shaped: &'a ShapedText<'a>,
}

#[derive(Clone, Copy)]
struct SyntheticRun {
    typeface: u16,
    font_id: FontId,
    anchor: u32,
}

struct ParagraphBuilder<'output, 'config> {
    options: LayoutOptions,
    line_widths: Option<&'config dyn LineWidthProvider>,
    buffers: LayoutBuffers<'output>,
    run_count: usize,
    glyph_count: usize,
    caret_count: usize,
}

impl<'output, 'config> ParagraphBuilder<'output, 'config> {
    fn new(config: ParagraphConfig<'config>, buffers: LayoutBuffers<'output>) -> Self {
        Self {
            options: config.options,
            line_widths: config.line_widths,
            buffers,
            run_count: 0,
            glyph_count: 0,
            caret_count: 0,
        }
    }

    fn layout(
        mut self,
        input: LayoutInput<'_, '_>,
        broken: &BrokenLines<'_, '_>,
    ) -> Result<ParagraphLayout<'output>, LayoutError> {
        let line_count = broken.lines.len().min(self.options.max_lines);
        let truncates_lines = self.options.overflow == Overflow::Ellipsis
            && line_count > 0
            && (broken.truncated || line_count < broken.lines.len());
        self.preflight(
            input.text,
            input.logical,
            broken,
            line_count,
            truncates_lines,
        )?;
        for (line_index, broken_line) in broken.lines[..line_count].iter().enumerate() {
            if truncates_lines && line_index + 1 == line_count {
                self.push_ellipsized_line(input, line_index, *broken_line)?;
            } else {
                self.push_line(input, line_index, *broken_line, None)?;
                if self.options.overflow == Overflow::Ellipsis
                    && line_index + 1 == line_count
                    && self
                        .width(line_index)?
                        .is_some_and(|width| self.buffers.lines[line_index].advance > width)
                {
                    let line_run_start = self.buffers.lines[line_index].runs.start as usize;
                    let line_glyph_start = self.buffers.lines[line_index].glyphs.start as usize;
                    let line_caret_start = self.buffers.lines[line_index].carets.start as usize;
                    self.run_count = line_run_start;
                    self.glyph_count = line_glyph_start;
                    self.caret_count = line_caret_start;
                    self.push_ellipsized_line(input, line_index, *broken_line)?;
                }
            }
        }
        Ok(self.finish(line_count))
    }

    fn preflight(
        &self,
        text: &str,
        logical: &[LogicalRun],
        broken: &BrokenLines<'_, '_>,
        line_count: usize,
        ellipsized: bool,
    ) -> Result<(), LayoutError> {
        if self.options.line_height < 0 {
            return Err(LayoutError::InvalidLineHeight);
        }
        if self.buffers.lines.len() < line_count {
            return Err(LayoutError::InsufficientLineCapacity {
                required: line_count,
            });
        }
        let required_runs = broken.lines[..line_count]
            .iter()
            .try_fold(0usize, |count, line| {
                let line_runs = logical
                    .iter()
                    .filter(|run| {
                        intersection(run.text, line.text).is_some()
                            && !is_hard_break(&text[run.text.start as usize..run.text.end as usize])
                    })
                    .count();
                count
                    .checked_add(line_runs)
                    .ok_or(LayoutError::CoordinateOverflow)
            })?
            .checked_add(usize::from(ellipsized))
            .ok_or(LayoutError::CoordinateOverflow)?;
        if required_runs > u32::MAX as usize || line_count > u32::MAX as usize {
            return Err(LayoutError::CoordinateOverflow);
        }
        if self.buffers.runs.len() < required_runs {
            return Err(LayoutError::InsufficientRunCapacity {
                required: required_runs,
            });
        }
        Ok(())
    }

    fn push_line(
        &mut self,
        input: LayoutInput<'_, '_>,
        line_index: usize,
        broken: BrokenLine,
        synthetic: Option<SyntheticRun>,
    ) -> Result<(), LayoutError> {
        let line_run_start = self.run_count;
        self.append_visual_runs(input.text, input.logical, input.typefaces, broken)?;
        reorder_visual_runs(&mut self.buffers.runs[line_run_start..self.run_count]);
        if let Some(synthetic) = synthetic {
            self.insert_synthetic_run(line_run_start, synthetic)?;
        }

        let origin = self.line_origin(line_index)?;
        let line_glyph_start = self.glyph_count;
        let line_caret_start = self.caret_count;
        let mut pen = origin;
        let line_run_end = self.run_count;
        for run_index in line_run_start..self.run_count {
            pen = self.shape_run(input, run_index, line_run_end, broken, origin.x, pen)?;
        }
        if self.caret_count == line_caret_start && synthetic.is_none() {
            let count = self
                .caret_count
                .checked_add(1)
                .ok_or(LayoutError::CoordinateOverflow)?;
            if count > u32::MAX as usize {
                return Err(LayoutError::CoordinateOverflow);
            }
            let slot = self
                .buffers
                .carets
                .get_mut(self.caret_count)
                .ok_or(LayoutError::InsufficientCaretCapacity { minimum: count })?;
            *slot = CaretStop {
                text_offset: broken.text.start,
                position: origin,
                bidi_level: u8::from(self.options.direction == Direction::RightToLeft),
            };
            self.caret_count = count;
        }
        let mut advance = pen
            .x
            .checked_sub(origin.x)
            .ok_or(LayoutError::CoordinateOverflow)?;
        let justifies = self.options.alignment == Alignment::Justify && broken.end == LineEnd::Wrap;
        let offset = self.alignment_offset(line_index, advance, justifies)?;
        let mut aligned_origin = FlowPoint {
            x: origin
                .x
                .checked_add(offset)
                .ok_or(LayoutError::CoordinateOverflow)?,
            y: origin.y,
        };
        self.translate_line(line_glyph_start, line_caret_start, offset)?;
        if justifies {
            advance = self.justify_line(
                input.text,
                broken,
                line_index,
                line_glyph_start,
                line_caret_start,
                advance,
            )?;
            if self.options.direction == Direction::RightToLeft {
                let adjustment = self.alignment_offset(line_index, advance, false)?;
                if adjustment > 0 {
                    self.translate_line(line_glyph_start, line_caret_start, adjustment)?;
                    aligned_origin.x = aligned_origin
                        .x
                        .checked_add(adjustment)
                        .ok_or(LayoutError::CoordinateOverflow)?;
                }
            }
        }
        self.buffers.lines[line_index] = LayoutLine {
            text: broken.text,
            runs: TextRange::new(line_run_start as u32, self.run_count as u32),
            glyphs: TextRange::new(line_glyph_start as u32, self.glyph_count as u32),
            carets: TextRange::new(line_caret_start as u32, self.caret_count as u32),
            origin: aligned_origin,
            advance,
        };
        Ok(())
    }

    fn push_ellipsized_line(
        &mut self,
        input: LayoutInput<'_, '_>,
        line_index: usize,
        line: BrokenLine,
    ) -> Result<(), LayoutError> {
        const ELLIPSIS: &str = "\u{2026}";

        let typeface = select_typeface(ELLIPSIS, input.typefaces)?;
        let face = input
            .typefaces
            .get(typeface as usize)
            .ok_or(LayoutError::InvalidRun)?;
        let direction = self.options.direction;
        let request = ShapeRequest::new(ELLIPSIS, 0..ELLIPSIS.len(), direction, Script::Common)
            .with_features(input.features)
            .with_line_edges(LineEdges::BOTH);
        let count = match face.shape_into(&request, self.buffers.scratch) {
            Ok(count) => count,
            Err(ShapeError::InsufficientCapacity { required }) => {
                return Err(LayoutError::InsufficientScratchCapacity { minimum: required });
            }
            Err(error) => {
                return Err(LayoutError::Shape {
                    run: self.run_count,
                    error,
                });
            }
        };
        if count > self.buffers.scratch.len()
            || !valid_shaped_output(&request, &self.buffers.scratch[..count])
        {
            return Err(LayoutError::InvalidTypefaceOutput {
                run: self.run_count,
            });
        }
        let suffix_advance =
            self.buffers.scratch[..count]
                .iter()
                .try_fold(0i32, |total, glyph| {
                    total
                        .checked_add(glyph.advance.x)
                        .ok_or(LayoutError::CoordinateOverflow)
                })?;
        let width = self.width(line_index)?.unwrap_or(i32::MAX);
        let content_limit = width
            .checked_sub(suffix_advance)
            .and_then(|value| value.checked_sub(self.options.spacing.letter))
            .ok_or(LayoutError::CoordinateOverflow)?
            .max(0);
        let mut cutoff = fit_prefix(
            input.shaped,
            input.text,
            line.text,
            content_limit,
            self.options.spacing,
            self.options.tab_stops,
        )?;
        loop {
            let counts = (self.run_count, self.glyph_count, self.caret_count);
            self.push_line(
                input,
                line_index,
                BrokenLine {
                    text: TextRange::new(line.text.start, cutoff),
                    advance: 0,
                    end: LineEnd::Paragraph,
                },
                Some(SyntheticRun {
                    typeface,
                    font_id: face.id(),
                    anchor: cutoff,
                }),
            )?;
            if self.buffers.lines[line_index].advance <= width || cutoff == line.text.start {
                return Ok(());
            }
            (self.run_count, self.glyph_count, self.caret_count) = counts;
            cutoff = previous_cluster_start(input.shaped, line.text, cutoff)?;
        }
    }

    fn insert_synthetic_run(
        &mut self,
        line_run_start: usize,
        synthetic: SyntheticRun,
    ) -> Result<(), LayoutError> {
        if self.run_count >= self.buffers.runs.len() {
            return Err(LayoutError::InsufficientRunCapacity {
                required: self.run_count.saturating_add(1),
            });
        }
        let index = match self.options.direction {
            Direction::LeftToRight => self.run_count,
            Direction::RightToLeft => line_run_start,
        };
        self.buffers
            .runs
            .copy_within(index..self.run_count, index + 1);
        let face = synthetic.typeface;
        self.buffers.runs[index] = VisualRun {
            text: TextRange::new(synthetic.anchor, synthetic.anchor),
            glyphs: TextRange::new(0, 0),
            font_id: synthetic.font_id,
            typeface_index: face,
            script: Script::Common,
            bidi_level: match self.options.direction {
                Direction::LeftToRight => 0,
                Direction::RightToLeft => 1,
            },
            synthetic: true,
        };
        self.run_count += 1;
        Ok(())
    }

    fn width(&self, line: usize) -> Result<Option<i32>, LayoutError> {
        let Some(provider) = self.line_widths else {
            return Ok(self.options.width);
        };
        let width = provider
            .width(line)
            .ok_or(LayoutError::MissingLineWidth { line })?;
        i32::try_from(width)
            .map(Some)
            .map_err(|_| LayoutError::InvalidWidth)
    }

    fn alignment_offset(
        &self,
        line: usize,
        advance: i32,
        justifies: bool,
    ) -> Result<i32, LayoutError> {
        let Some(width) = self.width(line)? else {
            return Ok(0);
        };
        let remaining = width
            .checked_sub(advance)
            .ok_or(LayoutError::CoordinateOverflow)?;
        Ok(match (self.options.alignment, self.options.direction) {
            (Alignment::Start, Direction::LeftToRight)
            | (Alignment::End, Direction::RightToLeft) => 0,
            (Alignment::Start, Direction::RightToLeft)
            | (Alignment::End, Direction::LeftToRight) => remaining,
            (Alignment::Center, _) => remaining / 2,
            (Alignment::Justify, Direction::LeftToRight) => 0,
            (Alignment::Justify, Direction::RightToLeft) if justifies => remaining.min(0),
            (Alignment::Justify, Direction::RightToLeft) => remaining,
        })
    }

    fn translate_line(
        &mut self,
        glyph_start: usize,
        caret_start: usize,
        offset: i32,
    ) -> Result<(), LayoutError> {
        if offset == 0 {
            return Ok(());
        }
        for glyph in &mut self.buffers.glyphs[glyph_start..self.glyph_count] {
            glyph.origin.x = glyph
                .origin
                .x
                .checked_add(offset)
                .ok_or(LayoutError::CoordinateOverflow)?;
        }
        for caret in &mut self.buffers.carets[caret_start..self.caret_count] {
            caret.position.x = caret
                .position
                .x
                .checked_add(offset)
                .ok_or(LayoutError::CoordinateOverflow)?;
        }
        Ok(())
    }

    fn justify_line(
        &mut self,
        text: &str,
        line: BrokenLine,
        line_index: usize,
        glyph_start: usize,
        caret_start: usize,
        advance: i32,
    ) -> Result<i32, LayoutError> {
        let Some(width) = self.width(line_index)? else {
            return Ok(advance);
        };
        let remaining = width.saturating_sub(advance);
        if remaining <= 0 {
            return Ok(advance);
        }
        let trimmed_end = trailing_content_end(text, line.text)?;
        let glyphs = &self.buffers.glyphs[glyph_start..self.glyph_count];
        let gaps = glyphs
            .iter()
            .enumerate()
            .filter(|(index, glyph)| {
                glyphs
                    .get(index + 1)
                    .is_none_or(|next| next.cluster != glyph.cluster)
                    && justification_gap(text, glyph.cluster, trimmed_end)
            })
            .count();
        if gaps == 0 {
            return Ok(advance);
        }
        let gaps = i32::try_from(gaps).map_err(|_| LayoutError::CoordinateOverflow)?;
        let each = remaining / gaps;
        let mut remainder = remaining % gaps;
        let mut shift = 0i32;
        let (glyphs, carets) = (&mut self.buffers.glyphs, &mut self.buffers.carets);
        let glyphs = &mut glyphs[glyph_start..self.glyph_count];
        let carets = &mut carets[caret_start..self.caret_count];
        for index in 0..glyphs.len() {
            glyphs[index].origin.x = glyphs[index]
                .origin
                .x
                .checked_add(shift)
                .ok_or(LayoutError::CoordinateOverflow)?;
            let cluster_end = glyphs
                .get(index + 1)
                .is_none_or(|next| next.cluster != glyphs[index].cluster);
            if cluster_end && justification_gap(text, glyphs[index].cluster, trimmed_end) {
                let extra = each + i32::from(remainder > 0);
                remainder = remainder.saturating_sub(1);
                let boundary = glyphs[index]
                    .origin
                    .x
                    .checked_add(glyphs[index].advance.x)
                    .ok_or(LayoutError::CoordinateOverflow)?;
                glyphs[index].advance.x = glyphs[index]
                    .advance
                    .x
                    .checked_add(extra)
                    .ok_or(LayoutError::CoordinateOverflow)?;
                shift = shift
                    .checked_add(extra)
                    .ok_or(LayoutError::CoordinateOverflow)?;
                for caret in carets
                    .iter_mut()
                    .filter(|caret| caret.position.x >= boundary)
                {
                    caret.position.x = caret
                        .position
                        .x
                        .checked_add(extra)
                        .ok_or(LayoutError::CoordinateOverflow)?;
                }
            }
        }
        advance
            .checked_add(shift)
            .ok_or(LayoutError::CoordinateOverflow)
    }

    fn append_visual_runs(
        &mut self,
        source: &str,
        logical: &[LogicalRun],
        typefaces: &[&dyn Typeface],
        broken: BrokenLine,
    ) -> Result<(), LayoutError> {
        for logical in logical {
            if is_hard_break(&source[logical.text.start as usize..logical.text.end as usize]) {
                continue;
            }
            let Some(text) = intersection(logical.text, broken.text) else {
                continue;
            };
            let Some(typeface) = typefaces.get(logical.typeface_index()) else {
                return Err(LayoutError::InvalidRun);
            };
            self.buffers.runs[self.run_count] = VisualRun {
                text,
                glyphs: TextRange::new(0, 0),
                font_id: typeface.id(),
                typeface_index: logical.typeface,
                script: logical.script,
                bidi_level: logical.bidi_level,
                synthetic: false,
            };
            self.run_count += 1;
        }
        Ok(())
    }

    fn line_origin(&self, line_index: usize) -> Result<FlowPoint, LayoutError> {
        let line = i32::try_from(line_index).map_err(|_| LayoutError::CoordinateOverflow)?;
        let y = self
            .options
            .line_height
            .checked_mul(line)
            .and_then(|offset| self.options.origin.y.checked_add(offset))
            .ok_or(LayoutError::CoordinateOverflow)?;
        Ok(FlowPoint {
            x: self.options.origin.x,
            y,
        })
    }

    fn shape_run(
        &mut self,
        input: LayoutInput<'_, '_>,
        run_index: usize,
        line_run_end: usize,
        line: BrokenLine,
        line_origin_x: i32,
        origin: FlowPoint,
    ) -> Result<FlowPoint, LayoutError> {
        let mut visual = self.buffers.runs[run_index];
        let Some(typeface) = input.typefaces.get(visual.typeface_index as usize) else {
            return Err(LayoutError::InvalidRun);
        };
        const ELLIPSIS: &str = "\u{2026}";
        let (text, range, edges) = if visual.synthetic {
            (ELLIPSIS, 0..ELLIPSIS.len(), LineEdges::BOTH)
        } else {
            (
                input.text,
                visual.text.start as usize..visual.text.end as usize,
                line_edges(visual.text, drawable_line(input.text, line.text)),
            )
        };
        let request = ShapeRequest::new(
            text,
            range,
            crate::bidi::Direction::from_level(visual.bidi_level),
            visual.script,
        )
        .with_features(input.features)
        .with_line_edges(edges);
        let count = match typeface.shape_into(&request, self.buffers.scratch) {
            Ok(count) => count,
            Err(ShapeError::InsufficientCapacity { required }) => {
                return Err(LayoutError::InsufficientScratchCapacity { minimum: required });
            }
            Err(error) => {
                return Err(LayoutError::Shape {
                    run: run_index,
                    error,
                });
            }
        };
        if count > self.buffers.scratch.len()
            || !valid_shaped_output(&request, &self.buffers.scratch[..count])
        {
            return Err(LayoutError::InvalidTypefaceOutput { run: run_index });
        }
        let rel_pen = origin
            .x
            .checked_sub(line_origin_x)
            .ok_or(LayoutError::CoordinateOverflow)?;
        apply_spacing_and_tabs(
            text,
            run_index + 1 < line_run_end,
            self.options.spacing,
            self.options.tab_stops,
            rel_pen,
            &mut self.buffers.scratch[..count],
        )?;
        if visual.synthetic {
            for glyph in &mut self.buffers.scratch[..count] {
                glyph.cluster = visual.text;
            }
        }
        let glyph_end = self
            .glyph_count
            .checked_add(count)
            .ok_or(LayoutError::CoordinateOverflow)?;
        if glyph_end > u32::MAX as usize {
            return Err(LayoutError::CoordinateOverflow);
        }
        if glyph_end > self.buffers.glyphs.len() {
            return Err(LayoutError::InsufficientPositionedCapacity { minimum: glyph_end });
        }
        let shaped = ShapedRun::new(
            visual.font_id,
            visual.text,
            visual.bidi_level,
            &self.buffers.scratch[..count],
        );
        let positioned = shaped
            .position_into(
                origin,
                &mut self.buffers.glyphs[self.glyph_count..glyph_end],
            )
            .map_err(|error| position_error(error, self.glyph_count))?;
        let end = positioned.end();
        if !visual.synthetic {
            let carets = positioned
                .carets_into(&mut self.buffers.carets[self.caret_count..])
                .map_err(|error| caret_error(error, self.caret_count))?;
            self.caret_count = self
                .caret_count
                .checked_add(carets.len())
                .ok_or(LayoutError::CoordinateOverflow)?;
        }
        if self.caret_count > u32::MAX as usize {
            return Err(LayoutError::CoordinateOverflow);
        }
        visual.glyphs = TextRange::new(self.glyph_count as u32, glyph_end as u32);
        self.buffers.runs[run_index] = visual;
        self.glyph_count = glyph_end;
        Ok(end)
    }

    fn finish(self, line_count: usize) -> ParagraphLayout<'output> {
        ParagraphLayout {
            lines: &self.buffers.lines[..line_count],
            runs: &self.buffers.runs[..self.run_count],
            glyphs: &self.buffers.glyphs[..self.glyph_count],
            carets: &self.buffers.carets[..self.caret_count],
        }
    }
}

fn drawable_line(text: &str, mut line: TextRange) -> TextRange {
    for bytes in [2, 1] {
        if line.end - line.start >= bytes {
            let start = line.end - bytes;
            if text
                .get(start as usize..line.end as usize)
                .is_some_and(is_hard_break)
            {
                line.end = start;
                break;
            }
        }
    }
    line
}

fn line_edges(run: TextRange, line: TextRange) -> LineEdges {
    match (run.start == line.start, run.end == line.end) {
        (true, true) => LineEdges::BOTH,
        (true, false) => LineEdges::START,
        (false, true) => LineEdges::END,
        (false, false) => LineEdges::NONE,
    }
}

fn spacing_after(
    text: &str,
    cluster: TextRange,
    paragraph: TextRange,
    spacing: TextSpacing,
) -> Result<i32, LayoutError> {
    if cluster.end >= paragraph.end
        || hard_break_len(&text[cluster.end as usize..paragraph.end as usize]) != 0
    {
        return Ok(0);
    }
    cluster_spacing(text, cluster, spacing)
}

fn tab_advance_i32(stops: TabStops, pen_x: i32) -> Result<Option<i32>, LayoutError> {
    let pen = usize::try_from(pen_x.max(0)).map_err(|_| LayoutError::CoordinateOverflow)?;
    match stops.advance_from(pen) {
        Some(adv) => i32::try_from(adv)
            .map(Some)
            .map_err(|_| LayoutError::CoordinateOverflow),
        None => Ok(None),
    }
}

fn is_tab_cluster(text: &str, cluster: TextRange) -> bool {
    text.get(cluster.start as usize..cluster.end as usize) == Some("\t")
}

fn apply_spacing_and_tabs(
    text: &str,
    has_following_run: bool,
    spacing: TextSpacing,
    tab_stops: TabStops,
    mut pen_x: i32,
    glyphs: &mut [ShapedGlyph],
) -> Result<(), LayoutError> {
    let mut start = 0;
    while start < glyphs.len() {
        let cluster = glyphs[start].cluster;
        let mut end = start + 1;
        while end < glyphs.len() && glyphs[end].cluster == cluster {
            end += 1;
        }
        if is_tab_cluster(text, cluster) {
            if let Some(tab_adv) = tab_advance_i32(tab_stops, pen_x)? {
                glyphs[start].advance.x = tab_adv;
                for extra_glyph in &mut glyphs[start + 1..end] {
                    extra_glyph.advance.x = 0;
                }
                pen_x = pen_x
                    .checked_add(tab_adv)
                    .ok_or(LayoutError::CoordinateOverflow)?;
                start = end;
                continue;
            }
        }
        if end < glyphs.len() || has_following_run {
            let extra = cluster_spacing(text, cluster, spacing)?;
            glyphs[end - 1].advance.x = glyphs[end - 1]
                .advance
                .x
                .checked_add(extra)
                .ok_or(LayoutError::CoordinateOverflow)?;
        }
        for glyph in &glyphs[start..end] {
            pen_x = pen_x
                .checked_add(glyph.advance.x)
                .ok_or(LayoutError::CoordinateOverflow)?;
        }
        start = end;
    }
    Ok(())
}

fn cluster_spacing(
    text: &str,
    cluster: TextRange,
    spacing: TextSpacing,
) -> Result<i32, LayoutError> {
    let value = text
        .get(cluster.start as usize..cluster.end as usize)
        .ok_or(LayoutError::InvalidRun)?;
    if value
        .chars()
        .any(|character| matches!(character, '\r' | '\n'))
    {
        return Ok(0);
    }
    let word = if !value.is_empty() && value.chars().all(char::is_whitespace) {
        spacing.word
    } else {
        0
    };
    spacing
        .letter
        .checked_add(word)
        .ok_or(LayoutError::CoordinateOverflow)
}

fn trailing_content_end(text: &str, line: TextRange) -> Result<u32, LayoutError> {
    let content = text
        .get(line.start as usize..line.end as usize)
        .ok_or(LayoutError::InvalidRun)?;
    let trimmed = content.trim_end_matches(char::is_whitespace);
    let end = line.start as usize + trimmed.len();
    u32::try_from(end).map_err(|_| LayoutError::CoordinateOverflow)
}

fn justification_gap(text: &str, cluster: TextRange, content_end: u32) -> bool {
    cluster.end <= content_end
        && text
            .get(cluster.start as usize..cluster.end as usize)
            .is_some_and(|value| !value.is_empty() && value.chars().all(char::is_whitespace))
}

fn fit_prefix(
    shaped: &ShapedText<'_>,
    text: &str,
    line: TextRange,
    max_width: i32,
    spacing: TextSpacing,
    tab_stops: TabStops,
) -> Result<u32, LayoutError> {
    let mut glyphs = LogicalGlyphs::new(shaped).peekable();
    let mut width = 0i32;
    let mut cutoff = line.start;
    while let Some(first) = glyphs.next() {
        let cluster = first.cluster;
        let mut advance = first.advance.x;
        while let Some(next) = glyphs.peek() {
            if next.cluster != cluster {
                break;
            }
            advance = advance
                .checked_add(next.advance.x)
                .ok_or(LayoutError::CoordinateOverflow)?;
            glyphs.next();
        }
        if cluster.start < line.start || cluster.end > line.end {
            continue;
        }
        if is_tab_cluster(text, cluster) {
            if let Some(tab_adv) = tab_advance_i32(tab_stops, width)? {
                advance = tab_adv;
            } else {
                advance = advance
                    .checked_add(cluster_spacing(text, cluster, spacing)?)
                    .ok_or(LayoutError::CoordinateOverflow)?;
            }
        } else {
            advance = advance
                .checked_add(cluster_spacing(text, cluster, spacing)?)
                .ok_or(LayoutError::CoordinateOverflow)?;
        }
        let next = width
            .checked_add(advance)
            .ok_or(LayoutError::CoordinateOverflow)?;
        if next > max_width {
            break;
        }
        width = next;
        let content = text
            .get(cluster.start as usize..cluster.end as usize)
            .ok_or(LayoutError::InvalidRun)?;
        if !content.chars().all(char::is_whitespace) && shaped.is_safe_break(cluster.end) {
            cutoff = cluster.end;
        }
    }
    Ok(cutoff)
}

fn previous_cluster_start(
    shaped: &ShapedText<'_>,
    line: TextRange,
    cutoff: u32,
) -> Result<u32, LayoutError> {
    let mut previous = line.start;
    for glyph in LogicalGlyphs::new(shaped) {
        let cluster = glyph.cluster;
        if cluster.start < line.start || cluster.end > line.end || cluster.end >= cutoff {
            continue;
        }
        if shaped.is_safe_break(cluster.end) {
            previous = previous.max(cluster.end);
        }
    }
    Ok(previous)
}

struct LogicalRunWriter<'a> {
    output: SliceWriter<'a, LogicalRun>,
    last: Option<LogicalRun>,
}

impl<'a> LogicalRunWriter<'a> {
    fn new(output: &'a mut [LogicalRun]) -> Self {
        Self {
            output: SliceWriter::new(output),
            last: None,
        }
    }

    fn push_break(&mut self, run: LogicalRun) {
        self.output.push(run);
        self.last = None;
    }

    fn push(&mut self, run: LogicalRun) {
        if let Some(previous) = self.last.as_mut() {
            if previous.text.end == run.text.start
                && previous.typeface == run.typeface
                && previous.script == run.script
                && previous.bidi_level == run.bidi_level
            {
                previous.text.end = run.text.end;
                if let Some(stored) = self.output.last_mut() {
                    stored.text.end = run.text.end;
                }
                return;
            }
        }
        self.output.push(run);
        self.last = Some(run);
    }

    fn finish(self) -> Result<&'a [LogicalRun], LayoutError> {
        self.output
            .finish()
            .map_err(|required| LayoutError::InsufficientRunCapacity { required })
    }
}

fn select_typeface(grapheme: &str, typefaces: &[&dyn Typeface]) -> Result<u16, FontAccessError> {
    for (index, typeface) in typefaces.iter().enumerate() {
        if typeface.covers(grapheme)? {
            return Ok(index as u16);
        }
    }
    Ok(0)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct GlyphRun {
    text: TextRange,
    glyphs: TextRange,
    font_id: FontId,
    bidi_level: u8,
}

impl GlyphRun {
    pub(crate) const fn empty() -> Self {
        Self {
            text: TextRange::new(0, 0),
            glyphs: TextRange::new(0, 0),
            font_id: FontId::new(0),
            bidi_level: 0,
        }
    }
}

pub(crate) struct ShapedText<'a> {
    text: TextRange,
    glyphs: &'a [ShapedGlyph],
    runs: &'a [GlyphRun],
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WrapMode {
    /// Preserves the paragraph as one line except for mandatory breaks.
    NoWrap,
    /// Wraps only at declared line-break opportunities.
    #[default]
    Word,
    /// Wraps at declared opportunities, then falls back to grapheme boundaries.
    WordOrGrapheme,
    /// Wraps at every safe grapheme boundary.
    Grapheme,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TextSpacing {
    pub letter: i32,
    pub word: i32,
}

impl ShapedText<'_> {
    #[cfg(test)]
    const fn glyphs(&self) -> &[ShapedGlyph] {
        self.glyphs
    }

    #[cfg(test)]
    const fn runs(&self) -> &[GlyphRun] {
        self.runs
    }

    #[cfg(test)]
    fn run(&self, index: usize) -> Option<ShapedRun<'_>> {
        let run = *self.runs.get(index)?;
        let glyphs = self
            .glyphs
            .get(run.glyphs.start as usize..run.glyphs.end as usize)?;
        Some(ShapedRun::new(
            run.font_id,
            run.text,
            run.bidi_level,
            glyphs,
        ))
    }

    pub fn is_safe_break(&self, offset: u32) -> bool {
        if offset == self.text.start || offset == self.text.end {
            return true;
        }
        if offset < self.text.start || offset > self.text.end {
            return false;
        }
        !self.glyphs.iter().any(|glyph| {
            glyph.cluster.start < offset && offset < glyph.cluster.end
                || glyph.cluster.start == offset && glyph.unsafe_to_break()
        })
    }

    #[cfg(test)]
    fn break_into<'shaped, 'output>(
        &'shaped self,
        text: &str,
        max_width: i32,
        mode: WrapMode,
        spacing: TextSpacing,
        output: &'output mut [BrokenLine],
    ) -> Result<BrokenLines<'shaped, 'output>, LayoutError> {
        self.break_into_with_provider(text, BreakConfig::new(max_width, mode, spacing), output)
    }

    /// Breaks shaped text with additional opportunities supplied by `provider`.
    #[cfg(test)]
    fn break_into_with<'shaped, 'output>(
        &'shaped self,
        text: &str,
        max_width: i32,
        mode: WrapMode,
        spacing: TextSpacing,
        provider: &dyn LineBreakProvider,
        output: &'output mut [BrokenLine],
    ) -> Result<BrokenLines<'shaped, 'output>, LayoutError> {
        self.break_into_with_provider(
            text,
            BreakConfig::new(max_width, mode, spacing).with_breaks(provider),
            output,
        )
    }

    pub(crate) fn break_into_with_provider<'shaped, 'output>(
        &'shaped self,
        text: &str,
        config: BreakConfig<'_>,
        output: &'output mut [BrokenLine],
    ) -> Result<BrokenLines<'shaped, 'output>, LayoutError> {
        if config.max_width < 0 {
            return Err(LayoutError::InvalidWidth);
        }
        let start = self.text.start as usize;
        let end = self.text.end as usize;
        if start > end
            || end > text.len()
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
        {
            return Err(LayoutError::InvalidRun);
        }
        let breaks = line_breaks(&text[start..end]).peekable();
        let mut breaker = LineBreaker::new(self, text, config, breaks, output);
        let mut glyphs = LogicalGlyphs::new(self).peekable();
        while let Some(first) = glyphs.next() {
            let cluster = first.cluster;
            let mut advance = first.advance.x;
            while let Some(next) = glyphs.peek() {
                if next.cluster != cluster {
                    break;
                }
                advance = advance
                    .checked_add(next.advance.x)
                    .ok_or(LayoutError::CoordinateOverflow)?;
                glyphs.next();
            }
            advance = advance
                .checked_add(spacing_after(text, cluster, self.text, config.spacing)?)
                .ok_or(LayoutError::CoordinateOverflow)?;
            breaker.add_cluster(cluster, advance)?;
        }
        breaker.finish()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct BreakConfig<'a> {
    pub(crate) max_width: i32,
    pub(crate) mode: WrapMode,
    pub(crate) spacing: TextSpacing,
    pub(crate) tab_stops: TabStops,
    pub(crate) breaks: Option<&'a dyn LineBreakProvider>,
    pub(crate) widths: Option<&'a dyn LineWidthProvider>,
    pub(crate) max_lines: usize,
}

impl<'a> BreakConfig<'a> {
    #[cfg(test)]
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

    #[cfg(test)]
    const fn with_breaks(mut self, breaks: &'a dyn LineBreakProvider) -> Self {
        self.breaks = Some(breaks);
        self
    }
}

struct LogicalGlyphs<'a> {
    shaped: &'a ShapedText<'a>,
    run: usize,
    glyph: usize,
}

impl<'a> LogicalGlyphs<'a> {
    fn new(shaped: &'a ShapedText<'a>) -> Self {
        Self {
            shaped,
            run: 0,
            glyph: 0,
        }
    }
}

impl<'a> Iterator for LogicalGlyphs<'a> {
    type Item = &'a ShapedGlyph;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct BrokenLine {
    text: TextRange,
    advance: i32,
    end: LineEnd,
}

impl BrokenLine {
    pub(crate) const fn empty() -> Self {
        Self {
            text: TextRange::new(0, 0),
            advance: 0,
            end: LineEnd::Paragraph,
        }
    }

    #[cfg(test)]
    const fn text(self) -> TextRange {
        self.text
    }

    #[cfg(test)]
    const fn advance(self) -> i32 {
        self.advance
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum LineEnd {
    Wrap,
    Mandatory,
    #[default]
    Paragraph,
}

pub(crate) struct BrokenLines<'shaped, 'output> {
    shaped: &'shaped ShapedText<'shaped>,
    lines: &'output [BrokenLine],
    truncated: bool,
}

impl BrokenLines<'_, '_> {
    #[cfg(test)]
    const fn lines(&self) -> &[BrokenLine] {
        self.lines
    }
}

struct LineBreaker<'shaped, 'glyphs, 'text, 'output> {
    shaped: &'shaped ShapedText<'glyphs>,
    text: &'text str,
    paragraph: TextRange,
    max_width: i32,
    mode: WrapMode,
    tab_stops: TabStops,
    breaks: Peekable<LineBreaks<'text>>,
    provider: Option<&'text dyn LineBreakProvider>,
    widths: Option<&'text dyn LineWidthProvider>,
    max_lines: usize,
    line: usize,
    writer: LineWriter<'output>,
    line_start: u32,
    width: i32,
    last_allowed: Option<(u32, i32)>,
    truncated: bool,
}

impl<'shaped, 'glyphs, 'text, 'output> LineBreaker<'shaped, 'glyphs, 'text, 'output> {
    fn new(
        shaped: &'shaped ShapedText<'glyphs>,
        text: &'text str,
        config: BreakConfig<'text>,
        breaks: Peekable<LineBreaks<'text>>,
        output: &'output mut [BrokenLine],
    ) -> Self {
        Self {
            shaped,
            text,
            paragraph: shaped.text,
            max_width: config.max_width,
            mode: config.mode,
            tab_stops: config.tab_stops,
            breaks,
            provider: config.breaks,
            widths: config.widths,
            max_lines: config.max_lines,
            line: 0,
            writer: LineWriter::new(output),
            line_start: shaped.text.start,
            width: 0,
            last_allowed: None,
            truncated: false,
        }
    }

    fn add_cluster(&mut self, cluster: TextRange, advance: i32) -> Result<(), LayoutError> {
        if self.line >= self.max_lines {
            self.truncated = true;
            return Ok(());
        }
        self.take_breaks_through(cluster.start)?;
        if self.line >= self.max_lines {
            self.truncated = true;
            return Ok(());
        }
        let width_before = self.width;
        let is_tab = is_tab_cluster(self.text, cluster);
        let effective_advance = if is_tab {
            tab_advance_i32(self.tab_stops, width_before)?.unwrap_or(advance)
        } else {
            advance
        };
        self.width = self
            .width
            .checked_add(effective_advance)
            .ok_or(LayoutError::CoordinateOverflow)?;
        let line_width = self.line_width()?;
        if self.width > line_width {
            let prev_line = self.line;
            match self.mode {
                WrapMode::NoWrap => {}
                WrapMode::Word => {
                    if let Some((offset, width)) = self.last_allowed.take() {
                        self.emit(offset, width, LineEnd::Wrap)?;
                    }
                }
                WrapMode::WordOrGrapheme => {
                    if let Some((offset, width)) = self.last_allowed.take() {
                        self.emit(offset, width, LineEnd::Wrap)?;
                    } else if width_before > 0
                        && cluster.start > self.line_start
                        && self.shaped.is_safe_break(cluster.start)
                    {
                        self.emit(cluster.start, width_before, LineEnd::Wrap)?;
                    } else if self.line_start == cluster.start
                        && self.shaped.is_safe_break(cluster.end)
                        && hard_break_len(
                            &self.text[cluster.end as usize..self.paragraph.end as usize],
                        ) == 0
                    {
                        self.emit(cluster.end, self.width, LineEnd::Wrap)?;
                    }
                }
                WrapMode::Grapheme if width_before > 0 && cluster.start > self.line_start => {
                    self.emit(cluster.start, width_before, LineEnd::Wrap)?;
                }
                WrapMode::Grapheme
                    if self.line_start == cluster.start
                        && hard_break_len(
                            &self.text[cluster.end as usize..self.paragraph.end as usize],
                        ) == 0 =>
                {
                    self.emit(cluster.end, self.width, LineEnd::Wrap)?;
                }
                WrapMode::Grapheme => {}
            }
            if is_tab && self.line > prev_line && self.line_start == cluster.start {
                if let Some(fresh_tab) = tab_advance_i32(self.tab_stops, 0)? {
                    self.width = fresh_tab;
                }
            }
        }
        self.take_breaks_through(cluster.end)?;
        self.take_provider_break(cluster.end)
    }

    fn take_provider_break(&mut self, offset: u32) -> Result<(), LayoutError> {
        if self.line >= self.max_lines {
            return Ok(());
        }
        let Some(provider) = self.provider else {
            return Ok(());
        };
        if offset <= self.line_start || !self.shaped.is_safe_break(offset) {
            return Ok(());
        }
        match provider.break_at(self.text, offset as usize) {
            Some(LineBreakKind::Allowed) => self.take_allowed_break(offset),
            Some(LineBreakKind::Mandatory) => self.emit(offset, self.width, LineEnd::Mandatory),
            None => Ok(()),
        }
    }

    fn take_breaks_through(&mut self, offset: u32) -> Result<(), LayoutError> {
        while self
            .breaks
            .peek()
            .is_some_and(|next| self.paragraph.start as usize + next.offset <= offset as usize)
        {
            let next = self.breaks.next().unwrap();
            let global = self.paragraph.start + next.offset as u32;
            if self.line >= self.max_lines {
                continue;
            }
            if global <= self.line_start || !self.shaped.is_safe_break(global) {
                continue;
            }
            match next.kind {
                LineBreakKind::Mandatory => {
                    let end = if global == self.paragraph.end {
                        LineEnd::Paragraph
                    } else {
                        LineEnd::Mandatory
                    };
                    self.emit(global, self.width, end)?;
                }
                LineBreakKind::Allowed => self.take_allowed_break(global)?,
            }
        }
        Ok(())
    }

    fn take_allowed_break(&mut self, offset: u32) -> Result<(), LayoutError> {
        if !matches!(self.mode, WrapMode::Word | WrapMode::WordOrGrapheme) {
            return Ok(());
        }
        if self.width > self.line_width()? {
            self.emit(offset, self.width, LineEnd::Wrap)
        } else {
            self.last_allowed = Some((offset, self.width));
            Ok(())
        }
    }

    fn emit(&mut self, end: u32, advance: i32, line_end: LineEnd) -> Result<(), LayoutError> {
        if end <= self.line_start {
            return Ok(());
        }
        self.writer.push(BrokenLine {
            text: TextRange::new(self.line_start, end),
            advance,
            end: line_end,
        });
        self.line_start = end;
        self.width = self
            .width
            .checked_sub(advance)
            .ok_or(LayoutError::CoordinateOverflow)?;
        self.last_allowed = None;
        self.line = self
            .line
            .checked_add(1)
            .ok_or(LayoutError::CoordinateOverflow)?;
        Ok(())
    }

    fn line_width(&self) -> Result<i32, LayoutError> {
        if self.line >= self.max_lines {
            return Ok(i32::MAX);
        }
        let Some(widths) = self.widths else {
            return Ok(self.max_width);
        };
        let width = widths
            .width(self.line)
            .ok_or(LayoutError::MissingLineWidth { line: self.line })?;
        i32::try_from(width).map_err(|_| LayoutError::InvalidWidth)
    }

    fn finish(mut self) -> Result<BrokenLines<'shaped, 'output>, LayoutError> {
        self.take_breaks_through(self.paragraph.end)?;
        if self.line_start < self.paragraph.end && self.line < self.max_lines {
            self.emit(self.paragraph.end, self.width, LineEnd::Paragraph)?;
        } else if self.line_start < self.paragraph.end {
            self.truncated = true;
        }
        if drawable_line(self.text, self.paragraph).end < self.paragraph.end {
            if self.line < self.max_lines {
                self.writer.push(BrokenLine {
                    text: TextRange::new(self.paragraph.end, self.paragraph.end),
                    advance: 0,
                    end: LineEnd::Paragraph,
                });
            } else {
                self.truncated = true;
            }
        }
        let lines = self.writer.finish()?;
        Ok(BrokenLines {
            shaped: self.shaped,
            lines,
            truncated: self.truncated,
        })
    }
}

struct LineWriter<'a> {
    output: SliceWriter<'a, BrokenLine>,
}

impl<'a> LineWriter<'a> {
    fn new(output: &'a mut [BrokenLine]) -> Self {
        Self {
            output: SliceWriter::new(output),
        }
    }

    fn push(&mut self, line: BrokenLine) {
        self.output.push(line);
    }

    fn finish(self) -> Result<&'a [BrokenLine], LayoutError> {
        self.output
            .finish()
            .map_err(|required| LayoutError::InsufficientLineCapacity { required })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LayoutOptions {
    pub origin: FlowPoint,
    pub line_height: i32,
    pub spacing: TextSpacing,
    pub tab_stops: TabStops,
    pub width: Option<i32>,
    pub alignment: Alignment,
    pub direction: Direction,
    pub max_lines: usize,
    pub overflow: Overflow,
}

impl LayoutOptions {
    pub const fn new(line_height: i32) -> Self {
        Self {
            origin: FlowPoint { x: 0, y: 0 },
            line_height,
            spacing: TextSpacing { letter: 0, word: 0 },
            tab_stops: TabStops::None,
            width: None,
            alignment: Alignment::Start,
            direction: Direction::LeftToRight,
            max_lines: usize::MAX,
            overflow: Overflow::Clip,
        }
    }

    pub const fn with_origin(mut self, origin: FlowPoint) -> Self {
        self.origin = origin;
        self
    }

    pub const fn with_spacing(mut self, spacing: TextSpacing) -> Self {
        self.spacing = spacing;
        self
    }

    pub const fn with_tab_stops(mut self, tab_stops: TabStops) -> Self {
        self.tab_stops = tab_stops;
        self
    }

    pub const fn with_width(mut self, width: i32) -> Self {
        self.width = Some(width);
        self
    }

    pub const fn with_alignment(mut self, alignment: Alignment) -> Self {
        self.alignment = alignment;
        self
    }

    pub const fn with_direction(mut self, direction: Direction) -> Self {
        self.direction = direction;
        self
    }

    pub const fn with_max_lines(mut self, max_lines: usize) -> Self {
        self.max_lines = max_lines;
        self
    }

    pub const fn with_overflow(mut self, overflow: Overflow) -> Self {
        self.overflow = overflow;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Alignment {
    #[default]
    Start,
    Center,
    End,
    Justify,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Overflow {
    #[default]
    Clip,
    Ellipsis,
}

/// Fixed-capacity storage for allocation-free paragraph layout.
///
/// `RUNS` bounds bidi, script, fallback, and visual runs. `GLYPHS` bounds both
/// intermediate and positioned glyphs. `LINES` bounds wrapped lines, and
/// `CARETS` bounds emitted caret stops. The storage is reusable and performs
/// no allocation during [`crate::TextFlow::layout_with_scratch`].
pub struct LayoutScratch<
    const RUNS: usize,
    const GLYPHS: usize,
    const LINES: usize,
    const CARETS: usize,
> {
    bidi: [BidiRun; RUNS],
    logical: [LogicalRun; RUNS],
    initial_glyphs: [ShapedGlyph; GLYPHS],
    initial_runs: [GlyphRun; RUNS],
    broken: [BrokenLine; LINES],
    scratch: [ShapedGlyph; GLYPHS],
    glyphs: [PositionedGlyph; GLYPHS],
    runs: [VisualRun; RUNS],
    lines: [LayoutLine; LINES],
    carets: [CaretStop; CARETS],
}

impl<const RUNS: usize, const GLYPHS: usize, const LINES: usize, const CARETS: usize>
    LayoutScratch<RUNS, GLYPHS, LINES, CARETS>
{
    const EMPTY: Self = Self {
        bidi: [const { BidiRun::empty() }; RUNS],
        logical: [const { LogicalRun::empty() }; RUNS],
        initial_glyphs: [const { ShapedGlyph::new(GlyphId::new(0), TextRange::new(0, 0)) }; GLYPHS],
        initial_runs: [const { GlyphRun::empty() }; RUNS],
        broken: [const { BrokenLine::empty() }; LINES],
        scratch: [const { ShapedGlyph::new(GlyphId::new(0), TextRange::new(0, 0)) }; GLYPHS],
        glyphs: [const { PositionedGlyph::new(GlyphId::new(0), FlowPoint { x: 0, y: 0 }) }; GLYPHS],
        runs: [const { VisualRun::empty() }; RUNS],
        lines: [const { LayoutLine::empty() }; LINES],
        carets: [const {
            CaretStop {
                text_offset: 0,
                position: FlowPoint { x: 0, y: 0 },
                bidi_level: 0,
            }
        }; CARETS],
    };

    pub const fn new() -> Self {
        Self::EMPTY
    }

    // Keeps fixed storage and pipeline temporaries in separate embedded stack frames.
    #[inline(never)]
    pub(crate) fn layout<'scratch>(
        &'scratch mut self,
        flow: &crate::TextFlow<'_>,
        typefaces: &[&dyn Typeface],
    ) -> Result<ParagraphLayout<'scratch>, LayoutError> {
        let max_width = i32::try_from(flow.max_width).map_err(|_| LayoutError::InvalidWidth)?;
        let width = flow
            .width
            .map(i32::try_from)
            .transpose()
            .map_err(|_| LayoutError::InvalidWidth)?;
        let line_height =
            i32::try_from(flow.line_height).map_err(|_| LayoutError::InvalidLineHeight)?;
        let line_spacing =
            i32::try_from(flow.line_spacing).map_err(|_| LayoutError::InvalidLineHeight)?;
        let line_advance = line_height
            .checked_add(line_spacing)
            .ok_or(LayoutError::CoordinateOverflow)?;
        let bidi = BidiText::resolve(
            flow.text,
            0..flow.text.len(),
            flow.base_direction,
            &mut self.bidi,
        )?;
        let direction = bidi.direction();
        let logical = LogicalRuns::resolve(flow.text, &bidi, typefaces, &mut self.logical)?;
        let shaped = logical.shape_into(
            flow.text,
            typefaces,
            flow.features,
            &mut self.initial_glyphs,
            &mut self.initial_runs,
        )?;
        let spacing = TextSpacing {
            letter: flow.letter_spacing,
            word: flow.word_spacing,
        };
        let broken = shaped.break_into_with_provider(
            flow.text,
            BreakConfig {
                max_width,
                mode: flow.wrap,
                spacing,
                tab_stops: flow.tab_stops,
                breaks: flow.line_break_provider,
                widths: flow.line_width_provider,
                max_lines: flow.max_lines,
            },
            &mut self.broken,
        )?;
        let options = flow.layout_options(line_advance, direction, width);
        logical.layout_into(
            flow.text,
            typefaces,
            flow.features,
            &broken,
            ParagraphConfig::new(options, flow.line_width_provider),
            LayoutBuffers::new(
                &mut self.scratch,
                &mut self.glyphs,
                &mut self.runs,
                &mut self.lines,
                &mut self.carets,
            ),
        )
    }
}

impl<const RUNS: usize, const GLYPHS: usize, const LINES: usize, const CARETS: usize> Default
    for LayoutScratch<RUNS, GLYPHS, LINES, CARETS>
{
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) struct LayoutBuffers<'a> {
    scratch: &'a mut [ShapedGlyph],
    glyphs: &'a mut [PositionedGlyph],
    runs: &'a mut [VisualRun],
    lines: &'a mut [LayoutLine],
    carets: &'a mut [CaretStop],
}

impl<'a> LayoutBuffers<'a> {
    pub(crate) fn new(
        scratch: &'a mut [ShapedGlyph],
        glyphs: &'a mut [PositionedGlyph],
        runs: &'a mut [VisualRun],
        lines: &'a mut [LayoutLine],
        carets: &'a mut [CaretStop],
    ) -> Self {
        Self {
            scratch,
            glyphs,
            runs,
            lines,
            carets,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VisualRun {
    text: TextRange,
    glyphs: TextRange,
    font_id: FontId,
    typeface_index: u16,
    script: Script,
    bidi_level: u8,
    synthetic: bool,
}

impl VisualRun {
    pub const fn empty() -> Self {
        Self {
            text: TextRange::new(0, 0),
            glyphs: TextRange::new(0, 0),
            font_id: FontId::new(0),
            typeface_index: 0,
            script: Script::Common,
            bidi_level: 0,
            synthetic: false,
        }
    }

    pub const fn text(self) -> TextRange {
        self.text
    }

    pub const fn glyphs(self) -> TextRange {
        self.glyphs
    }

    pub const fn font_id(self) -> FontId {
        self.font_id
    }

    pub const fn bidi_level(self) -> u8 {
        self.bidi_level
    }

    pub const fn is_synthetic(self) -> bool {
        self.synthetic
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LayoutLine {
    text: TextRange,
    runs: TextRange,
    glyphs: TextRange,
    carets: TextRange,
    origin: FlowPoint,
    advance: i32,
}

impl LayoutLine {
    pub const fn empty() -> Self {
        Self {
            text: TextRange::new(0, 0),
            runs: TextRange::new(0, 0),
            glyphs: TextRange::new(0, 0),
            carets: TextRange::new(0, 0),
            origin: FlowPoint { x: 0, y: 0 },
            advance: 0,
        }
    }

    pub const fn text(self) -> TextRange {
        self.text
    }

    pub const fn runs(self) -> TextRange {
        self.runs
    }

    pub const fn glyphs(self) -> TextRange {
        self.glyphs
    }

    pub const fn carets(self) -> TextRange {
        self.carets
    }

    pub const fn origin(self) -> FlowPoint {
        self.origin
    }

    pub const fn advance(self) -> i32 {
        self.advance
    }
}

pub struct ParagraphLayout<'a> {
    lines: &'a [LayoutLine],
    runs: &'a [VisualRun],
    glyphs: &'a [PositionedGlyph],
    carets: &'a [CaretStop],
}

impl<'a> ParagraphLayout<'a> {
    pub(crate) const fn from_parts(
        lines: &'a [LayoutLine],
        runs: &'a [VisualRun],
        glyphs: &'a [PositionedGlyph],
        carets: &'a [CaretStop],
    ) -> Self {
        Self {
            lines,
            runs,
            glyphs,
            carets,
        }
    }

    /// Borrows cached paragraph products after validating their ranges.
    pub fn from_slices(
        lines: &'a [LayoutLine],
        runs: &'a [VisualRun],
        glyphs: &'a [PositionedGlyph],
        carets: &'a [CaretStop],
    ) -> Result<Self, LayoutError> {
        let valid_lines = lines.iter().all(|line| {
            valid_range(line.runs, runs.len())
                && valid_range(line.glyphs, glyphs.len())
                && valid_range(line.carets, carets.len())
        });
        let valid_runs = runs.iter().all(|run| valid_range(run.glyphs, glyphs.len()));
        if !valid_lines || !valid_runs {
            return Err(LayoutError::InvalidRun);
        }
        Ok(Self::from_parts(lines, runs, glyphs, carets))
    }

    pub const fn lines(&self) -> &[LayoutLine] {
        self.lines
    }

    pub const fn runs(&self) -> &[VisualRun] {
        self.runs
    }

    pub const fn glyphs(&self) -> &[PositionedGlyph] {
        self.glyphs
    }

    pub const fn carets(&self) -> &[CaretStop] {
        self.carets
    }
}

fn valid_range(range: TextRange, len: usize) -> bool {
    range.start <= range.end && range.end as usize <= len
}

fn intersection(left: TextRange, right: TextRange) -> Option<TextRange> {
    let start = left.start.max(right.start);
    let end = left.end.min(right.end);
    (start < end).then_some(TextRange::new(start, end))
}

fn valid_shaped_output(request: &ShapeRequest<'_>, glyphs: &[ShapedGlyph]) -> bool {
    let mut previous = None;
    glyphs.iter().all(|glyph| {
        let start = glyph.cluster.start as usize;
        let end = glyph.cluster.end as usize;
        let ordered = match (request.direction, previous) {
            (_, None) => true,
            (crate::bidi::Direction::LeftToRight, Some(previous)) => {
                glyph.cluster.start >= previous
            }
            (crate::bidi::Direction::RightToLeft, Some(previous)) => {
                glyph.cluster.start <= previous
            }
        };
        previous = Some(glyph.cluster.start);
        start < end
            && start >= request.range.start
            && end <= request.range.end
            && request.text.is_char_boundary(start)
            && request.text.is_char_boundary(end)
            && ordered
    })
}

fn reorder_visual_runs(runs: &mut [VisualRun]) {
    let max_level = runs.iter().map(|run| run.bidi_level).max().unwrap_or(0);
    let min_odd = runs
        .iter()
        .filter(|run| run.bidi_level & 1 == 1)
        .map(|run| run.bidi_level)
        .min();
    let Some(min_odd) = min_odd else {
        return;
    };
    for level in (min_odd..=max_level).rev() {
        let mut start = 0;
        while start < runs.len() {
            if runs[start].bidi_level < level {
                start += 1;
                continue;
            }
            let mut end = start + 1;
            while end < runs.len() && runs[end].bidi_level >= level {
                end += 1;
            }
            runs[start..end].reverse();
            start = end;
        }
    }
}

fn position_error(error: PositionError, current: usize) -> LayoutError {
    match error {
        PositionError::InsufficientCapacity { required } => {
            LayoutError::InsufficientPositionedCapacity {
                minimum: current.saturating_add(required),
            }
        }
        PositionError::CoordinateOverflow => LayoutError::CoordinateOverflow,
    }
}

fn caret_error(error: PositionError, current: usize) -> LayoutError {
    match error {
        PositionError::InsufficientCapacity { required } => {
            LayoutError::InsufficientCaretCapacity {
                minimum: current.saturating_add(required),
            }
        }
        PositionError::CoordinateOverflow => LayoutError::CoordinateOverflow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bidi::{BaseDirection, BidiRun};
    use crate::shaping::{FlowPoint, FontId, FontMetrics, GlyphId, GlyphSource, SimpleTypeface};
    use std::prelude::v1::*;

    struct Source {
        key: u64,
        ascii: bool,
    }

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
        assert_eq!(shaped.run(0).unwrap().font_id(), FontId::new(1));
        assert_eq!(shaped.run(1).unwrap().font_id(), FontId::new(2));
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
                ParagraphConfig::new(LayoutOptions::new(10).with_spacing(spacing), None),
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
                ParagraphConfig::new(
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
                ParagraphConfig::new(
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
                ParagraphConfig::new(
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
            font_id: FontId::new(1),
            bidi_level: 0,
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

        assert_eq!(lines.lines()[0].text(), TextRange::new(0, 4));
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
            font_id: FontId::new(1),
            bidi_level: 0,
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
            font_id: FontId::new(1),
            bidi_level: 0,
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
                ParagraphConfig::new(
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
                ParagraphConfig::new(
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
                ParagraphConfig::new(LayoutOptions::new(10), None),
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
}
