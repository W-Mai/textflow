use crate::bidi::{BidiError, BidiRun, BidiText};
use crate::layout::{
    BrokenLine, GlyphRun, LayoutBuffers, LayoutError, LayoutLine, LogicalRun, LogicalRuns,
    ParagraphLayout, TextSpacing, VisualRun,
};
use crate::shaping::{CaretStop, PositionedGlyph, ShapedGlyph, Typeface};
use crate::workspace_math;
use crate::TextFlow;
use alloc::vec::Vec;
use core::mem::size_of;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
/// Runtime limits for lazily allocated private pipeline storage.
pub struct LayoutLimits {
    pub text_bytes: usize,
    pub runs: usize,
    pub glyphs: usize,
    pub scratch_glyphs: usize,
    pub lines: usize,
    pub memory_bytes: usize,
}

/// Capacities retained for private paragraph-layout intermediates.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WorkspaceCapacity {
    pub runs: usize,
    pub glyphs: usize,
    pub scratch_glyphs: usize,
    pub lines: usize,
}

impl WorkspaceCapacity {
    fn max(self, other: Self) -> Self {
        Self {
            runs: self.runs.max(other.runs),
            glyphs: self.glyphs.max(other.glyphs),
            scratch_glyphs: self.scratch_glyphs.max(other.scratch_glyphs),
            lines: self.lines.max(other.lines),
        }
    }
}

impl LayoutLimits {
    /// Element storage for private buffers at their limits.
    ///
    /// Final output and allocator bookkeeping are not included.
    pub fn buffer_bytes(self) -> Option<usize> {
        workspace_math::total_buffer_bytes_6(
            self.runs,
            size_of::<BidiRun>(),
            self.runs,
            size_of::<LogicalRun>(),
            self.runs,
            size_of::<GlyphRun>(),
            self.glyphs,
            size_of::<ShapedGlyph>(),
            self.scratch_glyphs,
            size_of::<ShapedGlyph>(),
            self.lines,
            size_of::<BrokenLine>(),
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
/// Failure to admit, allocate, or lay out a paragraph with a workspace.
pub enum WorkspaceError {
    Allocation,
    MemoryLimit { required: usize, limit: usize },
    TextLimit { required: usize, limit: usize },
    RunLimit { required: usize, limit: usize },
    GlyphLimit { required: usize, limit: usize },
    ScratchLimit { required: usize, limit: usize },
    LineLimit { required: usize, limit: usize },
    DimensionOverflow,
    Bidi(BidiError),
    Layout(LayoutError),
}

impl From<BidiError> for WorkspaceError {
    fn from(error: BidiError) -> Self {
        Self::Bidi(error)
    }
}

impl From<LayoutError> for WorkspaceError {
    fn from(error: LayoutError) -> Self {
        Self::Layout(error)
    }
}

/// Caller-owned storage for final paragraph products.
pub struct LayoutOutput<'a> {
    glyphs: &'a mut [PositionedGlyph],
    runs: &'a mut [VisualRun],
    lines: &'a mut [LayoutLine],
    carets: &'a mut [CaretStop],
}

impl<'a> LayoutOutput<'a> {
    /// Combines final glyph, run, line, and caret slices into one output target.
    pub fn new(
        glyphs: &'a mut [PositionedGlyph],
        runs: &'a mut [VisualRun],
        lines: &'a mut [LayoutLine],
        carets: &'a mut [CaretStop],
    ) -> Self {
        Self {
            glyphs,
            runs,
            lines,
            carets,
        }
    }

    pub(crate) fn layout(&self, result: LayoutResult) -> ParagraphLayout<'_> {
        ParagraphLayout::from_parts(
            &self.lines[..result.lines],
            &self.runs[..result.runs],
            &self.glyphs[..result.glyphs],
            &self.carets[..result.carets],
        )
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct LayoutResult {
    lines: usize,
    runs: usize,
    glyphs: usize,
    carets: usize,
}

/// Reusable heap storage for private paragraph-layout intermediates.
pub struct TextWorkspace {
    limits: LayoutLimits,
    fixed_capacity: Option<WorkspaceCapacity>,
    bidi: Vec<BidiRun>,
    logical: Vec<LogicalRun>,
    initial_glyphs: Vec<ShapedGlyph>,
    initial_runs: Vec<GlyphRun>,
    broken: Vec<BrokenLine>,
    scratch: Vec<ShapedGlyph>,
}

impl TextWorkspace {
    /// Creates an empty workspace that grows within `limits` on demand.
    pub const fn new(limits: LayoutLimits) -> Self {
        Self {
            limits,
            fixed_capacity: None,
            bidi: Vec::new(),
            logical: Vec::new(),
            initial_glyphs: Vec::new(),
            initial_runs: Vec::new(),
            broken: Vec::new(),
            scratch: Vec::new(),
        }
    }

    /// Builds a bounded workspace, releasing any partial reservation on failure.
    pub fn try_new_bounded(
        limits: LayoutLimits,
        capacity: WorkspaceCapacity,
    ) -> Result<Self, WorkspaceError> {
        let mut workspace = Self::new(limits);
        workspace.reserve_bounded(capacity)?;
        Ok(workspace)
    }

    pub const fn limits(&self) -> LayoutLimits {
        self.limits
    }

    /// Reserves private storage and rejects subsequent growth beyond `capacity`.
    ///
    /// A failed reservation on an existing workspace may retain partial allocations;
    /// use `try_new_bounded` when construction must be all-or-nothing.
    pub fn reserve_bounded(&mut self, capacity: WorkspaceCapacity) -> Result<(), WorkspaceError> {
        let capacity = self.fixed_capacity.unwrap_or_default().max(capacity);
        let retained = WorkspaceCapacity {
            runs: self
                .bidi
                .len()
                .max(self.logical.len())
                .max(self.initial_runs.len()),
            glyphs: self.initial_glyphs.len(),
            scratch_glyphs: self.scratch.len(),
            lines: self.broken.len(),
        };
        for (kind, required, limit) in [
            (BufferKind::Runs, retained.runs, capacity.runs),
            (BufferKind::Glyphs, retained.glyphs, capacity.glyphs),
            (
                BufferKind::Scratch,
                retained.scratch_glyphs,
                capacity.scratch_glyphs,
            ),
            (BufferKind::Lines, retained.lines, capacity.lines),
        ] {
            if required > limit {
                return Err(kind.limit_error(required, limit));
            }
        }
        for (kind, required, limit) in [
            (BufferKind::Runs, capacity.runs, self.limits.runs),
            (BufferKind::Glyphs, capacity.glyphs, self.limits.glyphs),
            (
                BufferKind::Scratch,
                capacity.scratch_glyphs,
                self.limits.scratch_glyphs,
            ),
            (BufferKind::Lines, capacity.lines, self.limits.lines),
        ] {
            if required > limit {
                return Err(kind.limit_error(required, limit));
            }
        }
        let required = self
            .projected_capacity_bytes(capacity)
            .ok_or(WorkspaceError::DimensionOverflow)?;
        if required > self.limits.memory_bytes {
            return Err(WorkspaceError::MemoryLimit {
                required,
                limit: self.limits.memory_bytes,
            });
        }
        let previous = self.fixed_capacity.replace(capacity);
        let result = self
            .grow(BufferKind::Runs, capacity.runs)
            .and_then(|()| self.grow(BufferKind::Glyphs, capacity.glyphs))
            .and_then(|()| self.grow(BufferKind::Scratch, capacity.scratch_glyphs))
            .and_then(|()| self.grow(BufferKind::Lines, capacity.lines))
            .and_then(|()| {
                let actual = self.resident_bytes();
                if actual > self.limits.memory_bytes {
                    Err(WorkspaceError::MemoryLimit {
                        required: actual,
                        limit: self.limits.memory_bytes,
                    })
                } else {
                    Ok(())
                }
            });
        if result.is_err() {
            self.fixed_capacity = previous;
        }
        result
    }

    /// Updates the private-buffer byte limit without releasing retained capacity.
    pub fn set_memory_limit(&mut self, memory_bytes: usize) -> Result<(), WorkspaceError> {
        let required = self.resident_bytes();
        if required > memory_bytes {
            return Err(WorkspaceError::MemoryLimit {
                required,
                limit: memory_bytes,
            });
        }
        self.limits.memory_bytes = memory_bytes;
        Ok(())
    }

    pub(crate) fn layout_into(
        &mut self,
        flow: &TextFlow<'_>,
        typefaces: &[&dyn Typeface],
        output: &mut LayoutOutput<'_>,
    ) -> Result<LayoutResult, WorkspaceError> {
        if flow.text.len() > self.limits.text_bytes {
            return Err(WorkspaceError::TextLimit {
                required: flow.text.len(),
                limit: self.limits.text_bytes,
            });
        }
        self.prepare(flow.text)?;
        loop {
            match self.try_layout(flow, typefaces, output) {
                Ok(result) => return Ok(result),
                Err(AttemptError::Grow(kind, required)) => self.grow(kind, required)?,
                Err(AttemptError::Public(error)) => return Err(error),
            }
        }
    }

    /// Returns allocated element capacity for private pipeline buffers.
    pub fn resident_bytes(&self) -> usize {
        vec_bytes(&self.bidi)
            .saturating_add(vec_bytes(&self.logical))
            .saturating_add(vec_bytes(&self.initial_glyphs))
            .saturating_add(vec_bytes(&self.initial_runs))
            .saturating_add(vec_bytes(&self.broken))
            .saturating_add(vec_bytes(&self.scratch))
    }

    fn try_layout(
        &mut self,
        flow: &TextFlow<'_>,
        typefaces: &[&dyn Typeface],
        output: &mut LayoutOutput<'_>,
    ) -> Result<LayoutResult, AttemptError> {
        let max_width =
            i32::try_from(flow.max_width).map_err(|_| WorkspaceError::DimensionOverflow)?;
        let width = flow
            .width
            .map(i32::try_from)
            .transpose()
            .map_err(|_| WorkspaceError::DimensionOverflow)?;
        let line_height =
            i32::try_from(flow.line_height).map_err(|_| WorkspaceError::DimensionOverflow)?;
        let line_spacing =
            i32::try_from(flow.line_spacing).map_err(|_| WorkspaceError::DimensionOverflow)?;
        let line_advance = line_height
            .checked_add(line_spacing)
            .ok_or(WorkspaceError::DimensionOverflow)?;
        let bidi = BidiText::resolve(
            flow.text,
            0..flow.text.len(),
            flow.base_direction,
            &mut self.bidi,
        )
        .map_err(|error| match error {
            BidiError::InsufficientCapacity { required } => {
                AttemptError::Grow(BufferKind::Runs, required)
            }
            error => AttemptError::Public(WorkspaceError::Bidi(error)),
        })?;
        let logical = LogicalRuns::resolve(flow.text, &bidi, typefaces, &mut self.logical)
            .map_err(map_logical)?;
        let shaped = logical
            .shape_into(
                flow.text,
                typefaces,
                flow.features,
                &mut self.initial_glyphs,
                &mut self.initial_runs,
            )
            .map_err(map_shape)?;
        let spacing = TextSpacing {
            letter: flow.letter_spacing,
            word: flow.word_spacing,
        };
        let break_config = crate::layout::BreakConfig {
            max_width,
            mode: flow.wrap,
            spacing,
            tab_stops: flow.tab_stops,
            breaks: flow.line_break_provider,
            widths: flow.line_width_provider,
            max_lines: flow.max_lines,
        };
        let broken = shaped
            .break_into_with_provider(flow.text, &break_config, &mut self.broken)
            .map_err(map_break)?;
        let options = flow.layout_options(line_advance, bidi.direction(), width);
        let paragraph_config =
            crate::layout::ParagraphConfig::new(options, flow.line_width_provider);
        let layout = logical
            .layout_into(
                flow.text,
                typefaces,
                flow.features,
                &broken,
                &paragraph_config,
                LayoutBuffers::new(
                    &mut self.scratch,
                    &mut *output.glyphs,
                    &mut *output.runs,
                    &mut *output.lines,
                    &mut *output.carets,
                ),
            )
            .map_err(|error| match error {
                LayoutError::InsufficientScratchCapacity { minimum } => {
                    AttemptError::Grow(BufferKind::Scratch, minimum)
                }
                error => AttemptError::Public(WorkspaceError::Layout(error)),
            })?;
        Ok(LayoutResult {
            lines: layout.lines().len(),
            runs: layout.runs().len(),
            glyphs: layout.glyphs().len(),
            carets: layout.carets().len(),
        })
    }

    #[inline]
    fn prepare(&mut self, text: &str) -> Result<(), WorkspaceError> {
        let upper = text.len().min(self.limits.glyphs);
        let fits_cap = upper <= self.initial_glyphs.len()
            && self.fixed_capacity.is_none_or(|c| upper <= c.glyphs);
        if fits_cap && self.resident_bytes() <= self.limits.memory_bytes {
            return Ok(());
        }
        self.prepare_slow(text)
    }

    #[cold]
    #[inline(never)]
    fn prepare_slow(&mut self, text: &str) -> Result<(), WorkspaceError> {
        let glyphs = text.chars().count();
        let initial = glyphs.min(self.limits.glyphs);
        self.grow(BufferKind::Glyphs, initial)
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self, kind: BufferKind, required: usize) -> Result<(), WorkspaceError> {
        let limit = match (kind, self.fixed_capacity) {
            (BufferKind::Runs, Some(capacity)) => capacity.runs,
            (BufferKind::Glyphs, Some(capacity)) => capacity.glyphs,
            (BufferKind::Scratch, Some(capacity)) => capacity.scratch_glyphs,
            (BufferKind::Lines, Some(capacity)) => capacity.lines,
            (BufferKind::Runs, None) => self.limits.runs,
            (BufferKind::Glyphs, None) => self.limits.glyphs,
            (BufferKind::Scratch, None) => self.limits.scratch_glyphs,
            (BufferKind::Lines, None) => self.limits.lines,
        };
        if required > limit {
            return Err(kind.limit_error(required, limit));
        }
        let current_len = match kind {
            BufferKind::Runs => self
                .bidi
                .len()
                .min(self.logical.len())
                .min(self.initial_runs.len()),
            BufferKind::Glyphs => self.initial_glyphs.len(),
            BufferKind::Scratch => self.scratch.len(),
            BufferKind::Lines => self.broken.len(),
        };
        if required <= current_len && self.resident_bytes() <= self.limits.memory_bytes {
            return Ok(());
        }
        let projected = self
            .projected_bytes(kind, required)
            .ok_or(WorkspaceError::DimensionOverflow)?;
        if projected > self.limits.memory_bytes {
            return Err(WorkspaceError::MemoryLimit {
                required: projected,
                limit: self.limits.memory_bytes,
            });
        }
        match kind {
            BufferKind::Runs => {
                resize_slots(&mut self.bidi, required, BidiRun::empty())?;
                resize_slots(&mut self.logical, required, LogicalRun::empty())?;
                resize_slots(&mut self.initial_runs, required, GlyphRun::empty())
            }
            BufferKind::Glyphs => {
                resize_slots(&mut self.initial_glyphs, required, ShapedGlyph::default())
            }
            BufferKind::Scratch => {
                resize_slots(&mut self.scratch, required, ShapedGlyph::default())
            }
            BufferKind::Lines => resize_slots(&mut self.broken, required, BrokenLine::empty()),
        }
    }

    fn projected_bytes(&self, kind: BufferKind, required: usize) -> Option<usize> {
        let added = match kind {
            BufferKind::Runs => additional_bytes(&self.bidi, required)?
                .checked_add(additional_bytes(&self.logical, required)?)?
                .checked_add(additional_bytes(&self.initial_runs, required)?)?,
            BufferKind::Glyphs => additional_bytes(&self.initial_glyphs, required)?,
            BufferKind::Scratch => additional_bytes(&self.scratch, required)?,
            BufferKind::Lines => additional_bytes(&self.broken, required)?,
        };
        workspace_math::projected_total_bytes(self.resident_bytes(), added)
    }

    fn projected_capacity_bytes(&self, capacity: WorkspaceCapacity) -> Option<usize> {
        let added = additional_bytes(&self.bidi, capacity.runs)?
            .checked_add(additional_bytes(&self.logical, capacity.runs)?)?
            .checked_add(additional_bytes(&self.initial_runs, capacity.runs)?)?
            .checked_add(additional_bytes(&self.initial_glyphs, capacity.glyphs)?)?
            .checked_add(additional_bytes(&self.scratch, capacity.scratch_glyphs)?)?
            .checked_add(additional_bytes(&self.broken, capacity.lines)?)?;
        workspace_math::projected_total_bytes(self.resident_bytes(), added)
    }
}

#[derive(Clone, Copy)]
enum BufferKind {
    Runs,
    Glyphs,
    Scratch,
    Lines,
}

impl BufferKind {
    const fn limit_error(self, required: usize, limit: usize) -> WorkspaceError {
        match self {
            Self::Runs => WorkspaceError::RunLimit { required, limit },
            Self::Glyphs => WorkspaceError::GlyphLimit { required, limit },
            Self::Scratch => WorkspaceError::ScratchLimit { required, limit },
            Self::Lines => WorkspaceError::LineLimit { required, limit },
        }
    }
}

enum AttemptError {
    Grow(BufferKind, usize),
    Public(WorkspaceError),
}

impl From<WorkspaceError> for AttemptError {
    fn from(error: WorkspaceError) -> Self {
        Self::Public(error)
    }
}

fn map_logical(error: LayoutError) -> AttemptError {
    match error {
        LayoutError::InsufficientRunCapacity { required } => {
            AttemptError::Grow(BufferKind::Runs, required)
        }
        error => AttemptError::Public(WorkspaceError::Layout(error)),
    }
}

fn map_shape(error: LayoutError) -> AttemptError {
    match error {
        LayoutError::InsufficientRunCapacity { required } => {
            AttemptError::Grow(BufferKind::Runs, required)
        }
        LayoutError::InsufficientGlyphCapacity { minimum } => {
            AttemptError::Grow(BufferKind::Glyphs, minimum)
        }
        error => AttemptError::Public(WorkspaceError::Layout(error)),
    }
}

fn map_break(error: LayoutError) -> AttemptError {
    match error {
        LayoutError::InsufficientLineCapacity { required } => {
            AttemptError::Grow(BufferKind::Lines, required)
        }
        error => AttemptError::Public(WorkspaceError::Layout(error)),
    }
}

fn resize_slots<T: Clone>(
    slots: &mut Vec<T>,
    length: usize,
    value: T,
) -> Result<(), WorkspaceError> {
    if length <= slots.len() {
        return Ok(());
    }
    slots
        .try_reserve_exact(length - slots.len())
        .map_err(|_| WorkspaceError::Allocation)?;
    slots.resize(length, value);
    Ok(())
}

fn vec_bytes<T>(values: &Vec<T>) -> usize {
    values.capacity().saturating_mul(size_of::<T>())
}

fn additional_bytes<T>(values: &Vec<T>, required: usize) -> Option<usize> {
    workspace_math::additional_bytes_usize(values.capacity(), required, size_of::<T>())
}

#[cfg(test)]
#[path = "../tests/unit/workspace.rs"]
mod tests;

#[cfg(kani)]
#[path = "../proofs/kani/workspace.rs"]
mod kani_proofs;
