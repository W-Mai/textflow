use crate::bidi::{BidiError, BidiRun, BidiText, Direction};
use crate::layout_math;
use crate::shaping::{
    CaretStop, FlowPoint, FontAccessError, FontFeature, FontId, GlyphId, LineEdges, PositionError,
    PositionedGlyph, ShapeError, ShapeRequest, ShapedGlyph, ShapedRun, TextRange, Typeface,
};
use crate::unicode::{
    graphemes, hard_break_len, is_hard_break, line_breaks, strong_script, LineBreakKind,
    LineBreakProvider, LineBreaks, Script,
};
use core::iter::Peekable;

use crate::buffer::SliceWriter;
use crate::TabStops;

const LOGICAL_HARD_BREAK_BIT: u8 = 0x80;
const LOGICAL_BIDI_LEVEL_MASK: u8 = 0x7F;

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

    #[inline]
    const fn new(text: TextRange, typeface: u16, script: Script, bidi_level: u8) -> Self {
        Self {
            text,
            typeface,
            script,
            bidi_level: bidi_level & LOGICAL_BIDI_LEVEL_MASK,
        }
    }

    #[inline]
    const fn new_break(text: TextRange, script: Script, bidi_level: u8) -> Self {
        Self {
            text,
            typeface: 0,
            script,
            bidi_level: (bidi_level & LOGICAL_BIDI_LEVEL_MASK) | LOGICAL_HARD_BREAK_BIT,
        }
    }

    #[inline]
    const fn typeface_index(self) -> usize {
        self.typeface as usize
    }

    #[inline]
    const fn bidi_level(self) -> u8 {
        self.bidi_level & LOGICAL_BIDI_LEVEL_MASK
    }

    #[inline]
    const fn is_hard_break(self) -> bool {
        self.bidi_level & LOGICAL_HARD_BREAK_BIT != 0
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
        let single_face = typefaces.len() == 1;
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
            let run_slice = &text[bidi_start..bidi_end];
            let pending_neutral_start = writer.len();
            if single_face && run_slice.is_ascii() {
                let bytes = run_slice.as_bytes();
                let mut has_latin = false;
                let mut seg_start = 0usize;
                let mut pos = 0usize;
                while pos < bytes.len() {
                    let b = bytes[pos];
                    if b == b'\r' || b == b'\n' {
                        let script = if has_latin {
                            Script::Latin
                        } else {
                            Script::Common
                        };
                        if seg_start < pos {
                            writer.push(LogicalRun::new(
                                TextRange::new(
                                    (bidi_start + seg_start) as u32,
                                    (bidi_start + pos) as u32,
                                ),
                                0,
                                script,
                                bidi_run.level,
                            ));
                        }
                        let brk_len = if b == b'\r' && bytes.get(pos + 1) == Some(&b'\n') {
                            2
                        } else {
                            1
                        };
                        writer.push_break(LogicalRun::new_break(
                            TextRange::new(
                                (bidi_start + pos) as u32,
                                (bidi_start + pos + brk_len) as u32,
                            ),
                            script,
                            bidi_run.level,
                        ));
                        pos += brk_len;
                        seg_start = pos;
                        continue;
                    }
                    if !has_latin && b.is_ascii_alphabetic() {
                        has_latin = true;
                        writer.backfill_script(pending_neutral_start, Script::Latin);
                    }
                    pos += 1;
                }
                if seg_start < bytes.len() {
                    let script = if has_latin {
                        Script::Latin
                    } else {
                        Script::Common
                    };
                    writer.push(LogicalRun::new(
                        TextRange::new((bidi_start + seg_start) as u32, bidi_end as u32),
                        0,
                        script,
                        bidi_run.level,
                    ));
                }
                continue;
            }
            let mut current_script: Option<Script> = None;
            for cluster in graphemes(run_slice) {
                let start = bidi_start + cluster.range.start;
                let end = bidi_start + cluster.range.end;
                let next_script = fast_strong_script(cluster.text);
                if current_script.is_none() {
                    if let Some(strong) = next_script {
                        current_script = Some(strong);
                        writer.backfill_script(pending_neutral_start, strong);
                    }
                } else if next_script.is_some() && next_script != current_script {
                    current_script = next_script;
                }
                let script = current_script.unwrap_or(Script::Common);
                if is_hard_break(cluster.text) {
                    writer.push_break(LogicalRun::new_break(
                        TextRange::new(start as u32, end as u32),
                        script,
                        bidi_run.level,
                    ));
                    continue;
                }
                let typeface = select_typeface(cluster.text, typefaces)?;
                writer.push(LogicalRun::new(
                    TextRange::new(start as u32, end as u32),
                    typeface,
                    script,
                    bidi_run.level,
                ));
            }
        }
        let runs = writer.finish()?;
        Ok(Self {
            text: TextRange::new(paragraph.start as u32, paragraph.end as u32),
            runs,
        })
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
            let level = logical.bidi_level();
            if logical.is_hard_break() {
                runs[run_index] = GlyphRun {
                    text: logical.text,
                    glyphs: TextRange::new(glyph_count as u32, glyph_count as u32),
                    typeface_index: logical.typeface,
                    bidi_level: level,
                    flags: GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC,
                };
                continue;
            }
            let range = logical.text.start as usize..logical.text.end as usize;
            let request = ShapeRequest::new(
                text,
                range,
                crate::bidi::Direction::from_level(level),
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
            if end > glyphs.len() || end > u32::MAX as usize {
                return Err(LayoutError::InvalidTypefaceOutput { run: run_index });
            }
            let Some(flags) = validate_shaped_output(&request, &glyphs[glyph_count..end]) else {
                return Err(LayoutError::InvalidTypefaceOutput { run: run_index });
            };
            runs[run_index] = GlyphRun {
                text: logical.text,
                glyphs: TextRange::new(glyph_count as u32, end as u32),
                typeface_index: logical.typeface,
                bidi_level: level,
                flags,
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
        config: &ParagraphConfig<'_>,
        buffers: LayoutBuffers<'output>,
    ) -> Result<ParagraphLayout<'output>, LayoutError> {
        let input = LayoutInput {
            text,
            typefaces,
            features,
            logical: self.runs,
            shaped: broken.shaped,
        };
        ParagraphBuilder::new(config, buffers).layout(&input, broken)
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

#[derive(Clone, Copy)]
struct LineShapeContext<'a> {
    line: BrokenLine,
    line_run_end: usize,
    line_origin_x: i32,
    ellipsis_cached: Option<&'a [ShapedGlyph]>,
}

struct ParagraphBuilder<'output, 'config> {
    options: LayoutOptions,
    line_widths: Option<&'config dyn LineWidthProvider>,
    buffers: LayoutBuffers<'output>,
    run_count: usize,
    glyph_count: usize,
    caret_count: usize,
    logical_cursor: usize,
}

impl<'output, 'config> ParagraphBuilder<'output, 'config> {
    fn new(config: &ParagraphConfig<'config>, buffers: LayoutBuffers<'output>) -> Self {
        Self {
            options: config.options,
            line_widths: config.line_widths,
            buffers,
            run_count: 0,
            glyph_count: 0,
            caret_count: 0,
            logical_cursor: 0,
        }
    }

    fn layout(
        mut self,
        input: &LayoutInput<'_, '_>,
        broken: &BrokenLines<'_, '_>,
    ) -> Result<ParagraphLayout<'output>, LayoutError> {
        let line_count = broken.lines.len().min(self.options.max_lines);
        let truncates_lines = self.options.overflow == Overflow::Ellipsis
            && line_count > 0
            && (broken.truncated || line_count < broken.lines.len());
        self.preflight(input.logical, broken, line_count, truncates_lines)?;
        for (line_index, broken_line) in broken.lines[..line_count].iter().enumerate() {
            if truncates_lines && line_index + 1 == line_count {
                self.push_ellipsized_line(input, line_index, broken_line)?;
            } else {
                let saved_cursor = self.logical_cursor;
                self.push_line(input, line_index, broken_line, None, None)?;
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
                    self.logical_cursor = saved_cursor;
                    self.push_ellipsized_line(input, line_index, broken_line)?;
                }
            }
        }
        Ok(self.finish(line_count))
    }

    fn preflight(
        &self,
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
        if line_count > u32::MAX as usize {
            return Err(LayoutError::CoordinateOverflow);
        }
        let upper_bound = logical
            .len()
            .saturating_mul(line_count)
            .saturating_add(usize::from(ellipsized));
        if upper_bound <= self.buffers.runs.len() && upper_bound <= u32::MAX as usize {
            return Ok(());
        }
        self.preflight_exact_runs(logical, broken, line_count, ellipsized)
    }

    #[cold]
    #[inline(never)]
    fn preflight_exact_runs(
        &self,
        logical: &[LogicalRun],
        broken: &BrokenLines<'_, '_>,
        line_count: usize,
        ellipsized: bool,
    ) -> Result<(), LayoutError> {
        let mut cursor = 0usize;
        let required_runs = broken.lines[..line_count]
            .iter()
            .try_fold(0usize, |count, line| {
                if line.text.start >= line.text.end {
                    return Ok(count);
                }
                while cursor < logical.len() && logical[cursor].text.end <= line.text.start {
                    cursor += 1;
                }
                let mut line_runs = 0usize;
                for run in &logical[cursor..] {
                    if run.text.start >= line.text.end {
                        break;
                    }
                    if !run.is_hard_break() && intersection(run.text, line.text).is_some() {
                        line_runs += 1;
                    }
                }
                count
                    .checked_add(line_runs)
                    .ok_or(LayoutError::CoordinateOverflow)
            })?
            .checked_add(usize::from(ellipsized))
            .ok_or(LayoutError::CoordinateOverflow)?;
        if required_runs > u32::MAX as usize {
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
        input: &LayoutInput<'_, '_>,
        line_index: usize,
        broken: &BrokenLine,
        synthetic: Option<SyntheticRun>,
        ellipsis_cached: Option<&[ShapedGlyph]>,
    ) -> Result<(), LayoutError> {
        let line_run_start = self.run_count;
        self.append_visual_runs(input.logical, input.typefaces, broken)?;
        reorder_visual_runs(&mut self.buffers.runs[line_run_start..self.run_count]);
        if let Some(synthetic) = synthetic {
            self.insert_synthetic_run(line_run_start, synthetic)?;
        }

        let origin = self.line_origin(line_index)?;
        let line_glyph_start = self.glyph_count;
        let line_caret_start = self.caret_count;
        let mut pen = origin;
        let shape_ctx = LineShapeContext {
            line: *broken,
            line_run_end: self.run_count,
            line_origin_x: origin.x,
            ellipsis_cached,
        };
        for run_index in line_run_start..shape_ctx.line_run_end {
            pen = self.shape_run(input, run_index, &shape_ctx, pen)?;
        }
        if self.caret_count == line_caret_start && synthetic.is_none() {
            self.push_empty_line_caret(broken.text.start, origin)?;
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
        if offset != 0 {
            self.translate_line(line_glyph_start, line_caret_start, offset)?;
        }
        if justifies {
            advance = self.apply_justification(
                input.text,
                broken,
                line_index,
                (line_glyph_start, line_caret_start),
                advance,
                &mut aligned_origin,
            )?;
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

    #[cold]
    #[inline(never)]
    fn push_empty_line_caret(
        &mut self,
        text_offset: u32,
        origin: FlowPoint,
    ) -> Result<(), LayoutError> {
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
            text_offset,
            position: origin,
            bidi_level: u8::from(self.options.direction == Direction::RightToLeft),
        };
        self.caret_count = count;
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn push_ellipsized_line(
        &mut self,
        input: &LayoutInput<'_, '_>,
        line_index: usize,
        line: &BrokenLine,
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
            || validate_shaped_output(&request, &self.buffers.scratch[..count]).is_none()
        {
            return Err(LayoutError::InvalidTypefaceOutput {
                run: self.run_count,
            });
        }
        let mut ellipsis_buf = [ShapedGlyph::default(); 4];
        let ellipsis_cached = if !face.supports_complex_shaping() && count <= ellipsis_buf.len() {
            ellipsis_buf[..count].copy_from_slice(&self.buffers.scratch[..count]);
            Some(&ellipsis_buf[..count])
        } else {
            None
        };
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
            let counts = (
                self.run_count,
                self.glyph_count,
                self.caret_count,
                self.logical_cursor,
            );
            let candidate = BrokenLine {
                text: TextRange::new(line.text.start, cutoff),
                advance: 0,
                end: LineEnd::Paragraph,
            };
            self.push_line(
                input,
                line_index,
                &candidate,
                Some(SyntheticRun {
                    typeface,
                    font_id: face.id(),
                    anchor: cutoff,
                }),
                ellipsis_cached,
            )?;
            if self.buffers.lines[line_index].advance <= width || cutoff == line.text.start {
                return Ok(());
            }
            (
                self.run_count,
                self.glyph_count,
                self.caret_count,
                self.logical_cursor,
            ) = counts;
            cutoff = previous_cluster_start(input.shaped, line.text, cutoff)?;
        }
    }

    #[cold]
    #[inline(never)]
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
            logical_run_index: NO_LOGICAL_RUN,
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
        let align_code = match self.options.alignment {
            Alignment::Start => layout_math::ALIGN_START,
            Alignment::Center => layout_math::ALIGN_CENTER,
            Alignment::End => layout_math::ALIGN_END,
            Alignment::Justify => layout_math::ALIGN_JUSTIFY,
        };
        layout_math::alignment_offset_i32(
            align_code,
            self.options.direction == Direction::RightToLeft,
            width,
            advance,
            justifies,
        )
        .ok_or(LayoutError::CoordinateOverflow)
    }

    #[inline(never)]
    fn translate_line(
        &mut self,
        glyph_start: usize,
        caret_start: usize,
        offset: i32,
    ) -> Result<(), LayoutError> {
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

    #[cold]
    #[inline(never)]
    fn apply_justification(
        &mut self,
        text: &str,
        line: &BrokenLine,
        line_index: usize,
        starts: (usize, usize),
        advance: i32,
        aligned_origin: &mut FlowPoint,
    ) -> Result<i32, LayoutError> {
        let (glyph_start, caret_start) = starts;
        let advance =
            self.justify_line(text, line, line_index, glyph_start, caret_start, advance)?;
        if self.options.direction == Direction::RightToLeft {
            let adjustment = self.alignment_offset(line_index, advance, false)?;
            if adjustment > 0 {
                self.translate_line(glyph_start, caret_start, adjustment)?;
                aligned_origin.x = aligned_origin
                    .x
                    .checked_add(adjustment)
                    .ok_or(LayoutError::CoordinateOverflow)?;
            }
        }
        Ok(advance)
    }

    fn justify_line(
        &mut self,
        text: &str,
        line: &BrokenLine,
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
        let (each, mut remainder) = layout_math::justify_gap_plan(remaining, gaps);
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
        logical: &[LogicalRun],
        typefaces: &[&dyn Typeface],
        broken: &BrokenLine,
    ) -> Result<(), LayoutError> {
        if broken.text.start >= broken.text.end {
            return Ok(());
        }
        while self.logical_cursor < logical.len()
            && logical[self.logical_cursor].text.end <= broken.text.start
        {
            self.logical_cursor += 1;
        }
        for (offset, logical_run) in logical[self.logical_cursor..].iter().enumerate() {
            if logical_run.text.start >= broken.text.end {
                break;
            }
            if logical_run.is_hard_break() {
                continue;
            }
            let Some(text) = intersection(logical_run.text, broken.text) else {
                continue;
            };
            let Some(typeface) = typefaces.get(logical_run.typeface_index()) else {
                return Err(LayoutError::InvalidRun);
            };
            let logical_idx = self.logical_cursor + offset;
            let logical_run_index = u16::try_from(logical_idx)
                .ok()
                .filter(|&idx| idx != NO_LOGICAL_RUN)
                .unwrap_or(NO_LOGICAL_RUN);
            self.buffers.runs[self.run_count] = VisualRun {
                text,
                glyphs: TextRange::new(0, 0),
                font_id: typeface.id(),
                typeface_index: logical_run.typeface,
                logical_run_index,
                script: logical_run.script,
                bidi_level: logical_run.bidi_level(),
                synthetic: false,
            };
            self.run_count += 1;
        }
        Ok(())
    }

    fn line_origin(&self, line_index: usize) -> Result<FlowPoint, LayoutError> {
        let y = layout_math::line_origin_y_i32(
            self.options.origin.y,
            self.options.line_height,
            line_index,
        )
        .ok_or(LayoutError::CoordinateOverflow)?;
        Ok(FlowPoint {
            x: self.options.origin.x,
            y,
        })
    }

    fn shape_run(
        &mut self,
        input: &LayoutInput<'_, '_>,
        run_index: usize,
        ctx: &LineShapeContext<'_>,
        origin: FlowPoint,
    ) -> Result<FlowPoint, LayoutError> {
        let mut visual = self.buffers.runs[run_index];
        let Some(&typeface) = input.typefaces.get(visual.typeface_index as usize) else {
            return Err(LayoutError::InvalidRun);
        };
        let zero_style = self.options.spacing == TextSpacing::default()
            && self.options.tab_stops == TabStops::None;

        let reused = reuse_initial_glyphs(input.shaped, &visual, typeface, input.features);
        let shaped_glyphs: &[ShapedGlyph] = match reused {
            Some(reused) if zero_style => {
                let glyph_end = self
                    .glyph_count
                    .checked_add(reused.len())
                    .ok_or(LayoutError::CoordinateOverflow)?;
                if ctx.line_origin_x != 0
                    || glyph_end > self.buffers.glyphs.len()
                    || glyph_end > u32::MAX as usize
                {
                    check_reused_advance_overflow(origin.x, ctx.line_origin_x, reused)?;
                }
                reused
            }
            other => {
                let count = self.shape_run_slow(input, run_index, &visual, ctx, origin.x, other)?;
                &self.buffers.scratch[..count]
            }
        };

        let count = shaped_glyphs.len();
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
            shaped_glyphs,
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

    #[cold]
    #[inline(never)]
    fn shape_run_slow(
        &mut self,
        input: &LayoutInput<'_, '_>,
        run_index: usize,
        visual: &VisualRun,
        ctx: &LineShapeContext<'_>,
        origin_x: i32,
        reused: Option<&[ShapedGlyph]>,
    ) -> Result<usize, LayoutError> {
        const ELLIPSIS: &str = "\u{2026}";
        let zero_style = self.options.spacing == TextSpacing::default()
            && self.options.tab_stops == TabStops::None;

        let (text, count) = if let Some(reused) = reused {
            let count = reused.len();
            if self.buffers.scratch.len() < count {
                return Err(LayoutError::InsufficientScratchCapacity { minimum: count });
            }
            self.buffers.scratch[..count].copy_from_slice(reused);
            (input.text, count)
        } else if let (true, Some(cached)) = (visual.synthetic, ctx.ellipsis_cached) {
            let count = cached.len();
            if self.buffers.scratch.len() < count {
                return Err(LayoutError::InsufficientScratchCapacity { minimum: count });
            }
            self.buffers.scratch[..count].copy_from_slice(cached);
            (ELLIPSIS, count)
        } else {
            let Some(&typeface) = input.typefaces.get(visual.typeface_index as usize) else {
                return Err(LayoutError::InvalidRun);
            };
            let (text, range, edges) = if visual.synthetic {
                (ELLIPSIS, 0..ELLIPSIS.len(), LineEdges::BOTH)
            } else {
                (
                    input.text,
                    visual.text.start as usize..visual.text.end as usize,
                    line_edges(visual.text, drawable_line(input.text, ctx.line.text)),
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
                || validate_shaped_output(&request, &self.buffers.scratch[..count]).is_none()
            {
                return Err(LayoutError::InvalidTypefaceOutput { run: run_index });
            }
            (text, count)
        };

        if !zero_style {
            let rel_pen = origin_x
                .checked_sub(ctx.line_origin_x)
                .ok_or(LayoutError::CoordinateOverflow)?;
            apply_spacing_and_tabs(
                text,
                run_index + 1 < ctx.line_run_end,
                self.options.spacing,
                self.options.tab_stops,
                rel_pen,
                &mut self.buffers.scratch[..count],
            )?;
        } else {
            let glyph_end = self
                .glyph_count
                .checked_add(count)
                .ok_or(LayoutError::CoordinateOverflow)?;
            if ctx.line_origin_x != 0
                || glyph_end > self.buffers.glyphs.len()
                || glyph_end > u32::MAX as usize
            {
                check_reused_advance_overflow(
                    origin_x,
                    ctx.line_origin_x,
                    &self.buffers.scratch[..count],
                )?;
            }
        }
        if visual.synthetic {
            for glyph in &mut self.buffers.scratch[..count] {
                glyph.cluster = visual.text;
            }
        }
        Ok(count)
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

#[cold]
#[inline(never)]
fn check_reused_advance_overflow(
    origin_x: i32,
    line_origin_x: i32,
    glyphs: &[ShapedGlyph],
) -> Result<(), LayoutError> {
    let mut pen_x = origin_x
        .checked_sub(line_origin_x)
        .ok_or(LayoutError::CoordinateOverflow)?;
    for glyph in glyphs {
        pen_x = pen_x
            .checked_add(glyph.advance.x)
            .ok_or(LayoutError::CoordinateOverflow)?;
    }
    Ok(())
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
    match layout_math::line_edges_bits(run.start, run.end, line.start, line.end) {
        layout_math::LINE_EDGE_BOTH => LineEdges::BOTH,
        layout_math::LINE_EDGE_START => LineEdges::START,
        layout_math::LINE_EDGE_END => LineEdges::END,
        _ => LineEdges::NONE,
    }
}

#[inline]
const fn is_ascii_unicode_whitespace(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\x0B' | b'\x0C' | b'\r')
}

#[inline]
fn is_all_whitespace(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() == 1 {
        return is_ascii_unicode_whitespace(bytes[0]);
    }
    text.chars().all(char::is_whitespace)
}

fn spacing_after(
    text: &str,
    cluster: TextRange,
    paragraph: TextRange,
    spacing: TextSpacing,
) -> Result<i32, LayoutError> {
    if spacing.letter == 0 && spacing.word == 0 {
        return Ok(0);
    }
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
    let has_tabs = tab_stops != TabStops::None;
    let has_spacing = spacing != TextSpacing::default();
    if !has_tabs && !has_spacing {
        for glyph in glyphs.iter() {
            pen_x = pen_x
                .checked_add(glyph.advance.x)
                .ok_or(LayoutError::CoordinateOverflow)?;
        }
        return Ok(());
    }
    let mut start = 0;
    while start < glyphs.len() {
        let cluster = glyphs[start].cluster;
        let mut end = start + 1;
        while end < glyphs.len() && glyphs[end].cluster == cluster {
            end += 1;
        }
        if has_tabs && is_tab_cluster(text, cluster) {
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
        if has_spacing && (end < glyphs.len() || has_following_run) {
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
    if spacing.letter == 0 && spacing.word == 0 {
        return Ok(0);
    }
    let value = text
        .get(cluster.start as usize..cluster.end as usize)
        .ok_or(LayoutError::InvalidRun)?;
    let bytes = value.as_bytes();
    if bytes.len() == 1 {
        let b = bytes[0];
        if b == b'\r' || b == b'\n' {
            return Ok(0);
        }
        let word = if is_ascii_unicode_whitespace(b) {
            spacing.word
        } else {
            0
        };
        return spacing
            .letter
            .checked_add(word)
            .ok_or(LayoutError::CoordinateOverflow);
    }
    if bytes.iter().any(|&b| b == b'\r' || b == b'\n') {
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
            .is_some_and(|value| !value.is_empty() && is_all_whitespace(value))
}

fn fit_prefix(
    shaped: &ShapedText<'_>,
    text: &str,
    line: TextRange,
    max_width: i32,
    spacing: TextSpacing,
    tab_stops: TabStops,
) -> Result<u32, LayoutError> {
    if line.start >= line.end {
        return Ok(line.start);
    }
    let all_safe_mono = shaped.all_runs_safe_monotonic();
    let has_spacing = spacing.letter != 0 || spacing.word != 0;
    let has_tabs = tab_stops != TabStops::None;
    let start_run = run_first_end_gt(shaped.runs, line.start);
    let end_run = run_first_start_ge(shaped.runs, line.end);
    let mut width = 0i32;
    let mut cutoff = line.start;
    for (rel_run, run) in shaped.runs[start_run..end_run].iter().enumerate() {
        let glyphs = &shaped.glyphs[run.glyphs.start as usize..run.glyphs.end as usize];
        if glyphs.is_empty() {
            continue;
        }
        if run.bidi_level & 1 == 0 {
            let mut i = if rel_run == 0 && run.is_disjoint_monotonic() {
                match line.start.checked_add(1) {
                    Some(target) => glyph_ltr_end_ge(glyphs, target),
                    None => glyphs.len(),
                }
            } else {
                0
            };
            while i < glyphs.len() {
                let cluster = glyphs[i].cluster;
                let mut advance = glyphs[i].advance.x;
                i += 1;
                while i < glyphs.len() && glyphs[i].cluster == cluster {
                    advance = advance
                        .checked_add(glyphs[i].advance.x)
                        .ok_or(LayoutError::CoordinateOverflow)?;
                    i += 1;
                }
                if cluster.start < line.start || cluster.end > line.end {
                    continue;
                }
                if has_tabs && is_tab_cluster(text, cluster) {
                    if let Some(tab_adv) = tab_advance_i32(tab_stops, width)? {
                        advance = tab_adv;
                    } else if has_spacing {
                        advance = advance
                            .checked_add(cluster_spacing(text, cluster, spacing)?)
                            .ok_or(LayoutError::CoordinateOverflow)?;
                    }
                } else if has_spacing {
                    advance = advance
                        .checked_add(cluster_spacing(text, cluster, spacing)?)
                        .ok_or(LayoutError::CoordinateOverflow)?;
                }
                let next = width
                    .checked_add(advance)
                    .ok_or(LayoutError::CoordinateOverflow)?;
                if next > max_width {
                    return Ok(cutoff);
                }
                width = next;
                let content = text
                    .get(cluster.start as usize..cluster.end as usize)
                    .ok_or(LayoutError::InvalidRun)?;
                if !is_all_whitespace(content)
                    && (all_safe_mono || shaped.is_safe_break(cluster.end))
                {
                    cutoff = cluster.end;
                }
            }
        } else {
            let mut i = if rel_run == 0 && run.is_disjoint_monotonic() {
                match line.start.checked_add(1) {
                    Some(target) => glyph_rtl_end_lt(glyphs, target),
                    None => 0,
                }
            } else {
                glyphs.len()
            };
            while i > 0 {
                i -= 1;
                let cluster = glyphs[i].cluster;
                let mut advance = glyphs[i].advance.x;
                while i > 0 && glyphs[i - 1].cluster == cluster {
                    i -= 1;
                    advance = advance
                        .checked_add(glyphs[i].advance.x)
                        .ok_or(LayoutError::CoordinateOverflow)?;
                }
                if cluster.start < line.start || cluster.end > line.end {
                    continue;
                }
                if has_tabs && is_tab_cluster(text, cluster) {
                    if let Some(tab_adv) = tab_advance_i32(tab_stops, width)? {
                        advance = tab_adv;
                    } else if has_spacing {
                        advance = advance
                            .checked_add(cluster_spacing(text, cluster, spacing)?)
                            .ok_or(LayoutError::CoordinateOverflow)?;
                    }
                } else if has_spacing {
                    advance = advance
                        .checked_add(cluster_spacing(text, cluster, spacing)?)
                        .ok_or(LayoutError::CoordinateOverflow)?;
                }
                let next = width
                    .checked_add(advance)
                    .ok_or(LayoutError::CoordinateOverflow)?;
                if next > max_width {
                    return Ok(cutoff);
                }
                width = next;
                let content = text
                    .get(cluster.start as usize..cluster.end as usize)
                    .ok_or(LayoutError::InvalidRun)?;
                if !is_all_whitespace(content)
                    && (all_safe_mono || shaped.is_safe_break(cluster.end))
                {
                    cutoff = cluster.end;
                }
            }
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
    let end_run = run_first_start_ge(shaped.runs, cutoff);
    for run in shaped.runs[..end_run].iter().rev() {
        if run.text.end <= line.start {
            break;
        }
        let glyphs = &shaped.glyphs[run.glyphs.start as usize..run.glyphs.end as usize];
        let monotonic = run.is_disjoint_monotonic();
        if run.bidi_level & 1 == 0 {
            let slice = if monotonic {
                let hi = glyph_ltr_end_ge(glyphs, cutoff);
                &glyphs[..hi]
            } else {
                glyphs
            };
            for glyph in slice.iter().rev() {
                let cluster = glyph.cluster;
                if cluster.start >= line.start
                    && cluster.end <= line.end
                    && cluster.end < cutoff
                    && shaped.is_safe_break(cluster.end)
                {
                    if monotonic {
                        return Ok(cluster.end);
                    }
                    previous = previous.max(cluster.end);
                }
            }
        } else {
            let slice = if monotonic {
                let lo = glyph_rtl_end_lt(glyphs, cutoff);
                &glyphs[lo..]
            } else {
                glyphs
            };
            for glyph in slice.iter() {
                let cluster = glyph.cluster;
                if cluster.start >= line.start
                    && cluster.end <= line.end
                    && cluster.end < cutoff
                    && shaped.is_safe_break(cluster.end)
                {
                    if monotonic {
                        return Ok(cluster.end);
                    }
                    previous = previous.max(cluster.end);
                }
            }
        }
        if previous > line.start {
            return Ok(previous);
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

    const fn len(&self) -> usize {
        self.output.required()
    }

    fn backfill_script(&mut self, from: usize, script: Script) {
        if let Some(tail) = self.output.written_mut().get_mut(from..) {
            for run in tail {
                run.script = script;
            }
        }
        if from < self.output.required() {
            if let Some(last) = self.last.as_mut() {
                last.script = script;
            }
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

#[inline]
fn fast_strong_script(cluster: &str) -> Option<Script> {
    let bytes = cluster.as_bytes();
    if bytes.len() == 1 {
        return bytes[0].is_ascii_alphabetic().then_some(Script::Latin);
    }
    if bytes.len() == 3
        && ((0xE5..=0xE9).contains(&bytes[0]) || (bytes[0] == 0xE4 && bytes[1] != 0xB7))
    {
        return Some(Script::Han);
    }
    strong_script_slow(cluster)
}

#[cold]
#[inline(never)]
fn strong_script_slow(cluster: &str) -> Option<Script> {
    strong_script(cluster)
}

fn select_typeface(grapheme: &str, typefaces: &[&dyn Typeface]) -> Result<u16, FontAccessError> {
    if typefaces.len() == 1 {
        return Ok(0);
    }
    for (index, typeface) in typefaces.iter().enumerate() {
        if typeface.covers(grapheme)? {
            return Ok(index as u16);
        }
    }
    Ok(0)
}

const GLYPH_RUN_ALL_SAFE: u8 = 1 << 0;
const GLYPH_RUN_DISJOINT_MONOTONIC: u8 = 1 << 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct GlyphRun {
    text: TextRange,
    glyphs: TextRange,
    typeface_index: u16,
    bidi_level: u8,
    flags: u8,
}

const _: () = assert!(core::mem::size_of::<GlyphRun>() <= 24);

impl GlyphRun {
    pub(crate) const fn empty() -> Self {
        Self {
            text: TextRange::new(0, 0),
            glyphs: TextRange::new(0, 0),
            typeface_index: 0,
            bidi_level: 0,
            flags: 0,
        }
    }

    #[inline]
    const fn all_safe(self) -> bool {
        self.flags & GLYPH_RUN_ALL_SAFE != 0
    }

    #[inline]
    const fn is_disjoint_monotonic(self) -> bool {
        self.flags & GLYPH_RUN_DISJOINT_MONOTONIC != 0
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
    fn all_runs_safe_monotonic(&self) -> bool {
        let mut prev_end = self.text.start;
        for run in self.runs {
            if !run.all_safe()
                || !run.is_disjoint_monotonic()
                || run.text.start < prev_end
                || run.text.start > run.text.end
                || run.text.end > self.text.end
            {
                return false;
            }
            prev_end = run.text.end;
        }
        true
    }

    pub(crate) fn is_safe_break(&self, offset: u32) -> bool {
        if offset == self.text.start || offset == self.text.end {
            return true;
        }
        if offset < self.text.start || offset > self.text.end {
            return false;
        }
        let run_idx = run_first_end_gt(self.runs, offset);
        let Some(run) = self.runs.get(run_idx) else {
            return true;
        };
        if offset < run.text.start {
            return true;
        }
        let glyphs = &self.glyphs[run.glyphs.start as usize..run.glyphs.end as usize];
        if glyphs.is_empty() {
            return true;
        }
        if !run.is_disjoint_monotonic() {
            return !glyphs.iter().any(|glyph| {
                glyph.cluster.start < offset && offset < glyph.cluster.end
                    || glyph.cluster.start == offset && glyph.unsafe_to_break()
            });
        }
        if run.bidi_level & 1 == 0 {
            let idx = glyph_ltr_start_ge(glyphs, offset);
            if idx > 0 && glyphs[idx - 1].cluster.end > offset {
                return false;
            }
            if !run.all_safe() {
                for glyph in &glyphs[idx..] {
                    if glyph.cluster.start != offset {
                        break;
                    }
                    if glyph.unsafe_to_break() {
                        return false;
                    }
                }
            }
            true
        } else {
            let idx = match offset.checked_add(1) {
                Some(target) => glyph_rtl_start_lt(glyphs, target),
                None => 0,
            };
            if idx < glyphs.len() {
                if glyphs[idx].cluster.start < offset && offset < glyphs[idx].cluster.end {
                    return false;
                }
                if !run.all_safe() {
                    for glyph in &glyphs[idx..] {
                        if glyph.cluster.start != offset {
                            break;
                        }
                        if glyph.unsafe_to_break() {
                            return false;
                        }
                    }
                }
            }
            true
        }
    }

    pub(crate) fn break_into_with_provider<'shaped, 'output>(
        &'shaped self,
        text: &str,
        config: &BreakConfig<'_>,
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
        let slice = &text[start..end];
        if config.mode == WrapMode::NoWrap
            && config.breaks.is_none()
            && config.widths.is_none()
            && !slice.as_bytes().iter().any(|&b| b == b'\n' || b == b'\r')
        {
            return self.break_no_wrap_single_line(text, config, output);
        }
        let all_safe_mono = self.all_runs_safe_monotonic();
        let has_spacing = config.spacing.letter != 0 || config.spacing.word != 0;
        let breaks = line_breaks(slice).peekable();
        let mut breaker = LineBreaker::new(self, text, config, all_safe_mono, breaks, output);
        for run in self.runs {
            let glyphs = &self.glyphs[run.glyphs.start as usize..run.glyphs.end as usize];
            if glyphs.is_empty() {
                continue;
            }
            if run.bidi_level & 1 == 0 {
                let mut i = 0;
                while i < glyphs.len() {
                    let cluster = glyphs[i].cluster;
                    let mut advance = glyphs[i].advance.x;
                    i += 1;
                    while i < glyphs.len() && glyphs[i].cluster == cluster {
                        advance = advance
                            .checked_add(glyphs[i].advance.x)
                            .ok_or(LayoutError::CoordinateOverflow)?;
                        i += 1;
                    }
                    if has_spacing {
                        advance = advance
                            .checked_add(spacing_after(text, cluster, self.text, config.spacing)?)
                            .ok_or(LayoutError::CoordinateOverflow)?;
                    }
                    breaker.add_cluster(cluster, advance)?;
                }
            } else {
                break_rtl_run(
                    text,
                    self.text,
                    glyphs,
                    has_spacing,
                    config.spacing,
                    &mut breaker,
                )?;
            }
        }
        breaker.finish()
    }

    fn break_no_wrap_single_line<'shaped, 'output>(
        &'shaped self,
        text: &str,
        config: &BreakConfig<'_>,
        output: &'output mut [BrokenLine],
    ) -> Result<BrokenLines<'shaped, 'output>, LayoutError> {
        if self.text.start == self.text.end {
            return Ok(BrokenLines {
                shaped: self,
                lines: &output[..0],
                truncated: false,
            });
        }
        if config.max_lines == 0 {
            return Ok(BrokenLines {
                shaped: self,
                lines: &output[..0],
                truncated: true,
            });
        }
        let has_spacing = config.spacing.letter != 0 || config.spacing.word != 0;
        let has_tabs = config.tab_stops != TabStops::None;
        let advance = if !has_spacing && !has_tabs {
            let mut total = 0i32;
            for run in self.runs {
                let glyphs = &self.glyphs[run.glyphs.start as usize..run.glyphs.end as usize];
                if run.bidi_level & 1 == 0 {
                    for glyph in glyphs {
                        total = total
                            .checked_add(glyph.advance.x)
                            .ok_or(LayoutError::CoordinateOverflow)?;
                    }
                } else {
                    for glyph in glyphs.iter().rev() {
                        total = total
                            .checked_add(glyph.advance.x)
                            .ok_or(LayoutError::CoordinateOverflow)?;
                    }
                }
            }
            total
        } else {
            self.sum_no_wrap_styled(text, config.spacing, config.tab_stops)?
        };
        if output.is_empty() {
            return Err(LayoutError::InsufficientLineCapacity { required: 1 });
        }
        output[0] = BrokenLine {
            text: self.text,
            advance,
            end: LineEnd::Paragraph,
        };
        Ok(BrokenLines {
            shaped: self,
            lines: &output[..1],
            truncated: false,
        })
    }

    #[cold]
    #[inline(never)]
    fn sum_no_wrap_styled(
        &self,
        text: &str,
        spacing: TextSpacing,
        tab_stops: TabStops,
    ) -> Result<i32, LayoutError> {
        let has_spacing = spacing.letter != 0 || spacing.word != 0;
        let has_tabs = tab_stops != TabStops::None;
        let mut total = 0i32;
        for run in self.runs {
            let glyphs = &self.glyphs[run.glyphs.start as usize..run.glyphs.end as usize];
            if glyphs.is_empty() {
                continue;
            }
            if run.bidi_level & 1 == 0 {
                let mut i = 0;
                while i < glyphs.len() {
                    let cluster = glyphs[i].cluster;
                    let mut adv = glyphs[i].advance.x;
                    i += 1;
                    while i < glyphs.len() && glyphs[i].cluster == cluster {
                        adv = adv
                            .checked_add(glyphs[i].advance.x)
                            .ok_or(LayoutError::CoordinateOverflow)?;
                        i += 1;
                    }
                    if has_spacing {
                        adv = adv
                            .checked_add(spacing_after(text, cluster, self.text, spacing)?)
                            .ok_or(LayoutError::CoordinateOverflow)?;
                    }
                    if has_tabs && is_tab_cluster(text, cluster) {
                        if let Some(tab_adv) = tab_advance_i32(tab_stops, total)? {
                            adv = tab_adv;
                        }
                    }
                    total = total
                        .checked_add(adv)
                        .ok_or(LayoutError::CoordinateOverflow)?;
                }
            } else {
                let mut i = glyphs.len();
                while i > 0 {
                    i -= 1;
                    let cluster = glyphs[i].cluster;
                    let mut adv = glyphs[i].advance.x;
                    while i > 0 && glyphs[i - 1].cluster == cluster {
                        i -= 1;
                        adv = adv
                            .checked_add(glyphs[i].advance.x)
                            .ok_or(LayoutError::CoordinateOverflow)?;
                    }
                    if has_spacing {
                        adv = adv
                            .checked_add(spacing_after(text, cluster, self.text, spacing)?)
                            .ok_or(LayoutError::CoordinateOverflow)?;
                    }
                    if has_tabs && is_tab_cluster(text, cluster) {
                        if let Some(tab_adv) = tab_advance_i32(tab_stops, total)? {
                            adv = tab_adv;
                        }
                    }
                    total = total
                        .checked_add(adv)
                        .ok_or(LayoutError::CoordinateOverflow)?;
                }
            }
        }
        Ok(total)
    }
}

#[cold]
#[inline(never)]
fn break_rtl_run(
    text: &str,
    paragraph: TextRange,
    glyphs: &[ShapedGlyph],
    has_spacing: bool,
    spacing: TextSpacing,
    breaker: &mut LineBreaker<'_, '_, '_, '_>,
) -> Result<(), LayoutError> {
    let mut i = glyphs.len();
    while i > 0 {
        i -= 1;
        let cluster = glyphs[i].cluster;
        let mut advance = glyphs[i].advance.x;
        while i > 0 && glyphs[i - 1].cluster == cluster {
            i -= 1;
            advance = advance
                .checked_add(glyphs[i].advance.x)
                .ok_or(LayoutError::CoordinateOverflow)?;
        }
        if has_spacing {
            advance = advance
                .checked_add(spacing_after(text, cluster, paragraph, spacing)?)
                .ok_or(LayoutError::CoordinateOverflow)?;
        }
        breaker.add_cluster(cluster, advance)?;
    }
    Ok(())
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

struct LineBreaker<'shaped, 'glyphs, 'text, 'output> {
    shaped: &'shaped ShapedText<'glyphs>,
    text: &'text str,
    paragraph: TextRange,
    max_width: i32,
    mode: WrapMode,
    tab_stops: TabStops,
    all_safe_mono: bool,
    breaks: Peekable<LineBreaks<'text>>,
    provider: Option<&'text dyn LineBreakProvider>,
    widths: Option<&'text dyn LineWidthProvider>,
    max_lines: usize,
    line: usize,
    line_width_cache: Option<i32>,
    last_break_offset: u32,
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
        config: &BreakConfig<'text>,
        all_safe_mono: bool,
        breaks: Peekable<LineBreaks<'text>>,
        output: &'output mut [BrokenLine],
    ) -> Self {
        let line_width_cache = if config.widths.is_none() {
            Some(if config.max_lines == 0 {
                i32::MAX
            } else {
                config.max_width
            })
        } else {
            None
        };
        Self {
            shaped,
            text,
            paragraph: shaped.text,
            max_width: config.max_width,
            mode: config.mode,
            tab_stops: config.tab_stops,
            all_safe_mono,
            breaks,
            provider: config.breaks,
            widths: config.widths,
            max_lines: config.max_lines,
            line: 0,
            line_width_cache,
            last_break_offset: shaped.text.start,
            writer: LineWriter::new(output),
            line_start: shaped.text.start,
            width: 0,
            last_allowed: None,
            truncated: false,
        }
    }

    #[inline]
    fn is_safe_boundary(&self, offset: u32) -> bool {
        self.all_safe_mono || self.shaped.is_safe_break(offset)
    }

    fn add_cluster(&mut self, cluster: TextRange, advance: i32) -> Result<(), LayoutError> {
        if self.line >= self.max_lines {
            self.truncated = true;
            return Ok(());
        }
        if cluster.start > self.last_break_offset {
            self.take_breaks_through(cluster.start, None)?;
            if self.line >= self.max_lines {
                self.truncated = true;
                return Ok(());
            }
        }
        let width_before = self.width;
        let is_tab = self.tab_stops != TabStops::None && is_tab_cluster(self.text, cluster);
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
                        && self.is_safe_boundary(cluster.start)
                    {
                        self.emit(cluster.start, width_before, LineEnd::Wrap)?;
                    } else if self.line_start == cluster.start
                        && self.is_safe_boundary(cluster.end)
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
        if cluster.end > self.last_break_offset {
            self.take_breaks_through(cluster.end, Some(cluster))?;
        }
        self.take_provider_break(cluster.end)
    }

    fn take_provider_break(&mut self, offset: u32) -> Result<(), LayoutError> {
        if self.line >= self.max_lines {
            return Ok(());
        }
        let Some(provider) = self.provider else {
            return Ok(());
        };
        if offset <= self.line_start || !self.is_safe_boundary(offset) {
            return Ok(());
        }
        match provider.break_at(self.text, offset as usize) {
            Some(LineBreakKind::Allowed) => self.take_allowed_break(offset),
            Some(LineBreakKind::Mandatory) => self.emit(offset, self.width, LineEnd::Mandatory),
            None => Ok(()),
        }
    }

    fn take_breaks_through(
        &mut self,
        offset: u32,
        inside_cluster: Option<TextRange>,
    ) -> Result<(), LayoutError> {
        while self
            .breaks
            .peek()
            .is_some_and(|next| self.paragraph.start as usize + next.offset <= offset as usize)
        {
            let Some(next) = self.breaks.next() else {
                break;
            };
            let global = self.paragraph.start + next.offset as u32;
            if self.line >= self.max_lines {
                continue;
            }
            if global <= self.line_start {
                continue;
            }
            let safe = if self.all_safe_mono {
                match inside_cluster {
                    Some(cluster) => !(cluster.start < global && global < cluster.end),
                    None => true,
                }
            } else {
                self.shaped.is_safe_break(global)
            };
            if !safe {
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
        if offset > self.last_break_offset {
            self.last_break_offset = offset;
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
        if self.widths.is_some() || self.line >= self.max_lines {
            self.line_width_cache = None;
        }
        Ok(())
    }

    #[inline]
    fn line_width(&mut self) -> Result<i32, LayoutError> {
        if let Some(width) = self.line_width_cache {
            return Ok(width);
        }
        self.load_line_width()
    }

    #[cold]
    #[inline(never)]
    fn load_line_width(&mut self) -> Result<i32, LayoutError> {
        let width = if self.line >= self.max_lines {
            i32::MAX
        } else if let Some(widths) = self.widths {
            let width = widths
                .width(self.line)
                .ok_or(LayoutError::MissingLineWidth { line: self.line })?;
            i32::try_from(width).map_err(|_| LayoutError::InvalidWidth)?
        } else {
            self.max_width
        };
        self.line_width_cache = Some(width);
        Ok(width)
    }

    fn finish(mut self) -> Result<BrokenLines<'shaped, 'output>, LayoutError> {
        if self.paragraph.end > self.last_break_offset {
            self.take_breaks_through(self.paragraph.end, None)?;
        }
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

    // Forwards to a single non-generic helper so distinct const-generic scratch sizes share code.
    #[inline]
    pub(crate) fn layout<'scratch>(
        &'scratch mut self,
        flow: &crate::TextFlow<'_>,
        typefaces: &[&dyn Typeface],
    ) -> Result<ParagraphLayout<'scratch>, LayoutError> {
        layout_with_slices(
            flow,
            typefaces,
            ScratchSlices {
                bidi: &mut self.bidi,
                logical: &mut self.logical,
                initial_glyphs: &mut self.initial_glyphs,
                initial_runs: &mut self.initial_runs,
                broken: &mut self.broken,
                output: LayoutBuffers::new(
                    &mut self.scratch,
                    &mut self.glyphs,
                    &mut self.runs,
                    &mut self.lines,
                    &mut self.carets,
                ),
            },
        )
    }
}

struct ScratchSlices<'a> {
    bidi: &'a mut [BidiRun],
    logical: &'a mut [LogicalRun],
    initial_glyphs: &'a mut [ShapedGlyph],
    initial_runs: &'a mut [GlyphRun],
    broken: &'a mut [BrokenLine],
    output: LayoutBuffers<'a>,
}

// Keeps fixed storage and pipeline temporaries in separate embedded stack frames.
#[inline(never)]
fn layout_with_slices<'scratch>(
    flow: &crate::TextFlow<'_>,
    typefaces: &[&dyn Typeface],
    slices: ScratchSlices<'scratch>,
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
        slices.bidi,
    )?;
    let direction = bidi.direction();
    let logical = LogicalRuns::resolve(flow.text, &bidi, typefaces, slices.logical)?;
    let shaped = logical.shape_into(
        flow.text,
        typefaces,
        flow.features,
        slices.initial_glyphs,
        slices.initial_runs,
    )?;
    let spacing = TextSpacing {
        letter: flow.letter_spacing,
        word: flow.word_spacing,
    };
    let break_config = BreakConfig {
        max_width,
        mode: flow.wrap,
        spacing,
        tab_stops: flow.tab_stops,
        breaks: flow.line_break_provider,
        widths: flow.line_width_provider,
        max_lines: flow.max_lines,
    };
    let broken = shaped.break_into_with_provider(flow.text, &break_config, slices.broken)?;
    let options = flow.layout_options(line_advance, direction, width);
    let paragraph_config = ParagraphConfig::new(options, flow.line_width_provider);
    logical.layout_into(
        flow.text,
        typefaces,
        flow.features,
        &broken,
        &paragraph_config,
        slices.output,
    )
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

const NO_LOGICAL_RUN: u16 = u16::MAX;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VisualRun {
    text: TextRange,
    glyphs: TextRange,
    font_id: FontId,
    typeface_index: u16,
    logical_run_index: u16,
    script: Script,
    bidi_level: u8,
    synthetic: bool,
}

const _: () = assert!(core::mem::size_of::<VisualRun>() <= 32);

impl VisualRun {
    pub const fn empty() -> Self {
        Self {
            text: TextRange::new(0, 0),
            glyphs: TextRange::new(0, 0),
            font_id: FontId::new(0),
            typeface_index: 0,
            logical_run_index: NO_LOGICAL_RUN,
            script: Script::Common,
            bidi_level: 0,
            synthetic: false,
        }
    }

    pub(crate) const fn from_parts(
        text: TextRange,
        glyphs: TextRange,
        font_id: FontId,
        typeface_index: u16,
        bidi_level: u8,
        synthetic: bool,
    ) -> Self {
        Self {
            text,
            glyphs,
            font_id,
            typeface_index,
            logical_run_index: NO_LOGICAL_RUN,
            script: Script::Common,
            bidi_level,
            synthetic,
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

    pub(crate) const fn from_parts(
        text: TextRange,
        runs: TextRange,
        glyphs: TextRange,
        carets: TextRange,
        origin: FlowPoint,
        advance: i32,
    ) -> Self {
        Self {
            text,
            runs,
            glyphs,
            carets,
            origin,
            advance,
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

#[inline]
fn valid_range(range: TextRange, len: usize) -> bool {
    layout_math::valid_range_bounds(range.start, range.end, len)
}

#[inline]
fn intersection(left: TextRange, right: TextRange) -> Option<TextRange> {
    layout_math::intersect_range_bounds(left.start, left.end, right.start, right.end)
        .map(|(start, end)| TextRange::new(start, end))
}

#[inline(never)]
fn run_first_end_gt(runs: &[GlyphRun], offset: u32) -> usize {
    let mut lo = 0;
    let mut hi = runs.len();
    while lo < hi {
        let mid = layout_math::bsearch_mid(lo, hi);
        if runs[mid].text.end <= offset {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[inline(never)]
fn run_first_start_ge(runs: &[GlyphRun], offset: u32) -> usize {
    let mut lo = 0;
    let mut hi = runs.len();
    while lo < hi {
        let mid = layout_math::bsearch_mid(lo, hi);
        if runs[mid].text.start < offset {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[inline(never)]
fn glyph_ltr_start_ge(glyphs: &[ShapedGlyph], target: u32) -> usize {
    let mut lo = 0;
    let mut hi = glyphs.len();
    while lo < hi {
        let mid = layout_math::bsearch_mid(lo, hi);
        if glyphs[mid].cluster.start < target {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[inline(never)]
fn glyph_ltr_end_ge(glyphs: &[ShapedGlyph], target: u32) -> usize {
    let mut lo = 0;
    let mut hi = glyphs.len();
    while lo < hi {
        let mid = layout_math::bsearch_mid(lo, hi);
        if glyphs[mid].cluster.end < target {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cold]
#[inline(never)]
fn glyph_rtl_start_lt(glyphs: &[ShapedGlyph], target: u32) -> usize {
    let mut lo = 0;
    let mut hi = glyphs.len();
    while lo < hi {
        let mid = layout_math::bsearch_mid(lo, hi);
        if glyphs[mid].cluster.start >= target {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cold]
#[inline(never)]
fn glyph_rtl_end_lt(glyphs: &[ShapedGlyph], target: u32) -> usize {
    let mut lo = 0;
    let mut hi = glyphs.len();
    while lo < hi {
        let mid = layout_math::bsearch_mid(lo, hi);
        if glyphs[mid].cluster.end >= target {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

fn features_disable_kerning_for_range(features: &[FontFeature], run: TextRange) -> bool {
    let mut disabled = false;
    for feature in features {
        if feature.tag != *b"kern" {
            return false;
        }
        if feature.value == 0 {
            if feature.range.start <= run.start && run.end <= feature.range.end {
                disabled = true;
            }
        } else {
            disabled = false;
        }
    }
    disabled
}

fn reuse_initial_glyphs<'a>(
    shaped: &'a ShapedText<'a>,
    visual: &VisualRun,
    typeface: &dyn Typeface,
    features: &[FontFeature],
) -> Option<&'a [ShapedGlyph]> {
    if visual.synthetic || typeface.supports_complex_shaping() {
        return None;
    }
    let initial_run = if visual.logical_run_index != NO_LOGICAL_RUN {
        shaped.runs.get(visual.logical_run_index as usize)?
    } else {
        let run_idx = run_first_end_gt(shaped.runs, visual.text.start);
        shaped.runs.get(run_idx)?
    };
    if initial_run.text.start > visual.text.start
        || visual.text.end > initial_run.text.end
        || initial_run.typeface_index != visual.typeface_index
        || initial_run.bidi_level != visual.bidi_level
    {
        return None;
    }
    let glyphs = &shaped.glyphs[initial_run.glyphs.start as usize..initial_run.glyphs.end as usize];
    if visual.text == initial_run.text {
        return Some(glyphs);
    }
    if !initial_run.is_disjoint_monotonic() || !initial_run.all_safe() {
        return None;
    }
    if typeface.has_kerning() && !features_disable_kerning_for_range(features, initial_run.text) {
        return None;
    }
    if visual.bidi_level & 1 == 0 {
        let sub_start = glyph_ltr_start_ge(glyphs, visual.text.start);
        let sub_end = glyph_ltr_start_ge(glyphs, visual.text.end);
        if sub_start > 0 && glyphs[sub_start - 1].cluster.end > visual.text.start {
            return None;
        }
        if sub_start < sub_end && glyphs[sub_end - 1].cluster.end > visual.text.end {
            return None;
        }
        Some(&glyphs[sub_start..sub_end])
    } else {
        reuse_subslice_rtl(glyphs, visual.text)
    }
}

#[cold]
#[inline(never)]
fn reuse_subslice_rtl(glyphs: &[ShapedGlyph], visual_text: TextRange) -> Option<&[ShapedGlyph]> {
    let sub_start = glyph_rtl_start_lt(glyphs, visual_text.end);
    let sub_end = glyph_rtl_start_lt(glyphs, visual_text.start);
    if sub_start < sub_end && glyphs[sub_start].cluster.end > visual_text.end {
        return None;
    }
    if sub_end < glyphs.len() && glyphs[sub_end].cluster.end > visual_text.start {
        return None;
    }
    Some(&glyphs[sub_start..sub_end])
}

fn validate_shaped_output(request: &ShapeRequest<'_>, glyphs: &[ShapedGlyph]) -> Option<u8> {
    if glyphs.is_empty() {
        return Some(GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC);
    }
    let is_ascii = request
        .text
        .get(request.range.clone())
        .is_some_and(str::is_ascii);
    if request.direction == crate::bidi::Direction::RightToLeft {
        return validate_shaped_output_rtl(request, glyphs, is_ascii);
    }
    let mut prev_start = 0u32;
    let mut prev_end = 0u32;
    let mut has_prev = false;
    let mut all_safe = true;
    let mut disjoint_monotonic = true;
    for glyph in glyphs {
        let start = glyph.cluster.start as usize;
        let end = glyph.cluster.end as usize;
        if start >= end || start < request.range.start || end > request.range.end {
            return None;
        }
        if has_prev && glyph.cluster.start == prev_end {
            if !is_ascii && !request.text.is_char_boundary(end) {
                return None;
            }
        } else {
            if !is_ascii
                && (!(has_prev && glyph.cluster.start == prev_start)
                    && !request.text.is_char_boundary(start)
                    || !request.text.is_char_boundary(end))
            {
                return None;
            }
            if has_prev {
                if glyph.cluster.start < prev_start {
                    return None;
                }
                if (glyph.cluster.start != prev_start || glyph.cluster.end != prev_end)
                    && glyph.cluster.start < prev_end
                {
                    disjoint_monotonic = false;
                }
            }
        }
        if glyph.unsafe_to_break() {
            all_safe = false;
        }
        prev_start = glyph.cluster.start;
        prev_end = glyph.cluster.end;
        has_prev = true;
    }
    let mut flags = 0u8;
    if all_safe {
        flags |= GLYPH_RUN_ALL_SAFE;
    }
    if disjoint_monotonic {
        flags |= GLYPH_RUN_DISJOINT_MONOTONIC;
    }
    Some(flags)
}

#[cold]
#[inline(never)]
fn validate_shaped_output_rtl(
    request: &ShapeRequest<'_>,
    glyphs: &[ShapedGlyph],
    is_ascii: bool,
) -> Option<u8> {
    let mut prev_start = 0u32;
    let mut prev_end = 0u32;
    let mut has_prev = false;
    let mut all_safe = true;
    let mut disjoint_monotonic = true;
    for glyph in glyphs {
        let start = glyph.cluster.start as usize;
        let end = glyph.cluster.end as usize;
        if start >= end || start < request.range.start || end > request.range.end {
            return None;
        }
        if has_prev && glyph.cluster.end == prev_start {
            if !is_ascii && !request.text.is_char_boundary(start) {
                return None;
            }
        } else {
            if !is_ascii
                && (!request.text.is_char_boundary(start)
                    || !(has_prev && glyph.cluster.end == prev_end)
                        && !request.text.is_char_boundary(end))
            {
                return None;
            }
            if has_prev {
                if glyph.cluster.start > prev_start {
                    return None;
                }
                if (glyph.cluster.start != prev_start || glyph.cluster.end != prev_end)
                    && glyph.cluster.end > prev_start
                {
                    disjoint_monotonic = false;
                }
            }
        }
        if glyph.unsafe_to_break() {
            all_safe = false;
        }
        prev_start = glyph.cluster.start;
        prev_end = glyph.cluster.end;
        has_prev = true;
    }
    let mut flags = 0u8;
    if all_safe {
        flags |= GLYPH_RUN_ALL_SAFE;
    }
    if disjoint_monotonic {
        flags |= GLYPH_RUN_DISJOINT_MONOTONIC;
    }
    Some(flags)
}

#[inline]
fn reorder_visual_runs(runs: &mut [VisualRun]) {
    if runs.len() > 1
        && runs
            .iter()
            .any(|run| crate::bidi_math::is_rtl_level(run.bidi_level))
    {
        reorder_visual_runs_bidi(runs);
    }
}

#[cold]
#[inline(never)]
fn reorder_visual_runs_bidi(runs: &mut [VisualRun]) {
    let max_level = runs.iter().map(|run| run.bidi_level).max().unwrap_or(0);
    let min_odd = runs
        .iter()
        .filter(|run| crate::bidi_math::is_rtl_level(run.bidi_level))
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
#[path = "../tests/unit/layout/mod.rs"]
mod tests;

#[cfg(kani)]
#[path = "../proofs/kani/layout.rs"]
mod kani_proofs;
