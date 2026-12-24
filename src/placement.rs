//! Allocation-free placement of linear paragraph output on sampled baselines.
//!
//! A baseline creates a fresh forward cursor for each pass. Cursors must return
//! deterministic samples for monotonically increasing distances. This permits
//! capacity and geometry validation before caller-owned output is modified.

use crate::layout::{LayoutLine, ParagraphLayout};
use crate::placement_math::{
    self, checked_range_u32, interpolate_i32, project_offset_i32, segment_metrics_i32,
    validate_distance_bounds, validate_unit_i32, DistanceError,
};
use crate::shaping::{CaretStop, FlowPoint, PositionedGlyph};

/// Fixed-point value representing a unit-length direction.
pub const UNIT_SCALE: i32 = placement_math::UNIT_SCALE;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BaselineError {
    InvalidGeometry,
    CoordinateOverflow,
    NonMonotonic { previous: i32, requested: i32 },
    OutOfRange { distance: i32, length: i32 },
    InvalidDirection,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BaselineSample {
    /// Baseline position in the layout coordinate space.
    pub position: FlowPoint,
    /// Normalized direction in `UNIT_SCALE` units.
    pub unit_tangent: FlowPoint,
}

/// Stateful forward-only access to one baseline.
pub trait BaselineCursor {
    fn length(&self) -> i32;

    fn sample_forward(&mut self, distance: i32) -> Result<BaselineSample, BaselineError>;
}

/// Reusable baseline geometry capable of creating independent cursors.
pub trait TextBaseline {
    type Cursor<'a>: BaselineCursor
    where
        Self: 'a;

    fn length(&self) -> i32;

    fn cursor(&self) -> Self::Cursor<'_>;
}

/// Borrows one independently sampled baseline for each paragraph line.
pub trait BaselineProvider {
    type Cursor<'a>: BaselineCursor
    where
        Self: 'a;

    fn line_count(&self) -> usize;

    fn cursor(&self, line: usize) -> Option<Self::Cursor<'_>>;

    fn is_empty(&self) -> bool {
        self.line_count() == 0
    }
}

impl<B> BaselineProvider for [B]
where
    B: TextBaseline,
{
    type Cursor<'a>
        = B::Cursor<'a>
    where
        Self: 'a;

    fn line_count(&self) -> usize {
        self.len()
    }

    fn cursor(&self, line: usize) -> Option<Self::Cursor<'_>> {
        self.get(line).map(|baseline| baseline.cursor())
    }
}

impl<B, const N: usize> BaselineProvider for [B; N]
where
    B: TextBaseline,
{
    type Cursor<'a>
        = B::Cursor<'a>
    where
        Self: 'a;

    fn line_count(&self) -> usize {
        N
    }

    fn cursor(&self, line: usize) -> Option<Self::Cursor<'_>> {
        self.get(line).map(|baseline| baseline.cursor())
    }
}

/// A straight baseline between two fixed-point positions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LineBaseline {
    start: FlowPoint,
    end: FlowPoint,
    length: i32,
    unit_tangent: FlowPoint,
}

impl LineBaseline {
    pub fn new(start: FlowPoint, end: FlowPoint) -> Result<Self, BaselineError> {
        let (length, unit_tangent) = segment_metrics(start, end)?;
        Ok(Self {
            start,
            end,
            length,
            unit_tangent,
        })
    }

    pub const fn start(self) -> FlowPoint {
        self.start
    }

    pub const fn end(self) -> FlowPoint {
        self.end
    }
}

impl TextBaseline for LineBaseline {
    type Cursor<'a> = LineCursor;

    fn length(&self) -> i32 {
        self.length
    }

    fn cursor(&self) -> Self::Cursor<'_> {
        LineCursor {
            baseline: *self,
            previous: None,
        }
    }
}

/// Forward cursor returned by [`LineBaseline`].
pub struct LineCursor {
    baseline: LineBaseline,
    previous: Option<i32>,
}

impl BaselineCursor for LineCursor {
    fn length(&self) -> i32 {
        self.baseline.length
    }

    fn sample_forward(&mut self, distance: i32) -> Result<BaselineSample, BaselineError> {
        validate_distance(self.previous, distance, self.baseline.length)?;
        self.previous = Some(distance);
        Ok(BaselineSample {
            position: interpolate(
                self.baseline.start,
                self.baseline.end,
                distance,
                self.baseline.length,
            )?,
            unit_tangent: self.baseline.unit_tangent,
        })
    }
}

/// A borrowed piecewise-linear baseline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PolylineBaseline<'a> {
    points: &'a [FlowPoint],
    length: i32,
}

impl<'a> PolylineBaseline<'a> {
    pub fn new(points: &'a [FlowPoint]) -> Result<Self, BaselineError> {
        if points.len() < 2 {
            return Err(BaselineError::InvalidGeometry);
        }
        let mut length = 0i32;
        for segment in points.windows(2) {
            if segment[0] == segment[1] {
                continue;
            }
            let (segment_length, _) = segment_metrics(segment[0], segment[1])?;
            length = length
                .checked_add(segment_length)
                .ok_or(BaselineError::CoordinateOverflow)?;
        }
        if length == 0 {
            return Err(BaselineError::InvalidGeometry);
        }
        Ok(Self { points, length })
    }

    pub const fn points(self) -> &'a [FlowPoint] {
        self.points
    }
}

impl TextBaseline for PolylineBaseline<'_> {
    type Cursor<'a>
        = PolylineCursor<'a>
    where
        Self: 'a;

    fn length(&self) -> i32 {
        self.length
    }

    fn cursor(&self) -> Self::Cursor<'_> {
        PolylineCursor {
            baseline: *self,
            segment: 0,
            segment_start: 0,
            previous: None,
            cached_length: 0,
            cached_tangent: FlowPoint::default(),
        }
    }
}

/// Forward cursor returned by [`PolylineBaseline`].
pub struct PolylineCursor<'a> {
    baseline: PolylineBaseline<'a>,
    segment: usize,
    segment_start: i32,
    previous: Option<i32>,
    cached_length: i32,
    cached_tangent: FlowPoint,
}

impl BaselineCursor for PolylineCursor<'_> {
    fn length(&self) -> i32 {
        self.baseline.length
    }

    fn sample_forward(&mut self, distance: i32) -> Result<BaselineSample, BaselineError> {
        validate_distance(self.previous, distance, self.baseline.length)?;
        self.previous = Some(distance);
        loop {
            let start = self.baseline.points[self.segment];
            let end = self.baseline.points[self.segment + 1];
            let (length, unit_tangent) = if self.cached_length > 0 {
                (self.cached_length, self.cached_tangent)
            } else {
                if start == end {
                    self.segment = next_nonzero_segment(self.baseline.points, self.segment + 1)
                        .ok_or(BaselineError::InvalidGeometry)?;
                    continue;
                }
                let (length, unit_tangent) = segment_metrics(start, end)?;
                self.cached_length = length;
                self.cached_tangent = unit_tangent;
                (length, unit_tangent)
            };
            let segment_end = self
                .segment_start
                .checked_add(length)
                .ok_or(BaselineError::CoordinateOverflow)?;
            if distance >= segment_end {
                let Some(next) = next_nonzero_segment(self.baseline.points, self.segment + 1)
                else {
                    return Ok(BaselineSample {
                        position: end,
                        unit_tangent,
                    });
                };
                self.segment = next;
                self.segment_start = segment_end;
                self.cached_length = 0;
                continue;
            }
            let local = distance
                .checked_sub(self.segment_start)
                .ok_or(BaselineError::CoordinateOverflow)?;
            return Ok(BaselineSample {
                position: interpolate(start, end, local.min(length), length)?,
                unit_tangent,
            });
        }
    }
}

fn next_nonzero_segment(points: &[FlowPoint], mut segment: usize) -> Option<usize> {
    while segment + 1 < points.len() {
        if points[segment] != points[segment + 1] {
            return Some(segment);
        }
        segment += 1;
    }
    None
}

/// Per-glyph geometry paired by index with a positioned glyph.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GlyphFrame {
    pub local_origin: FlowPoint,
    pub unit_tangent: FlowPoint,
}

/// Per-caret geometry paired by index with a linear caret stop.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CaretFrame {
    pub local_origin: FlowPoint,
    pub unit_tangent: FlowPoint,
}

/// Caller storage required by one placement.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PlacementRequirements {
    pub glyphs: usize,
    pub carets: usize,
}

/// Caller-owned frame buffers used by [`BaselinePlacement::place_into`].
pub struct PlacementOutput<'a> {
    glyph_frames: &'a mut [GlyphFrame],
    caret_frames: Option<&'a mut [CaretFrame]>,
}

impl<'a> PlacementOutput<'a> {
    pub fn new(glyph_frames: &'a mut [GlyphFrame]) -> Self {
        Self {
            glyph_frames,
            caret_frames: None,
        }
    }

    pub fn with_carets(mut self, caret_frames: &'a mut [CaretFrame]) -> Self {
        self.caret_frames = Some(caret_frames);
        self
    }
}

/// Borrowed frame slices produced by path placement.
#[derive(Debug)]
pub struct PlacedText<'a> {
    glyph_frames: &'a [GlyphFrame],
    caret_frames: Option<&'a [CaretFrame]>,
}

impl<'a> PlacedText<'a> {
    pub const fn glyph_frames(&self) -> &[GlyphFrame] {
        self.glyph_frames
    }

    pub const fn caret_frames(&self) -> Option<&[CaretFrame]> {
        self.caret_frames
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlacementError {
    BaselineCount { required: usize, provided: usize },
    MissingBaseline { line: usize },
    InsufficientGlyphCapacity { required: usize },
    InsufficientCaretCapacity { required: usize },
    InvalidLayout,
    NegativeAdvance { glyph: usize },
    NonMonotonicGlyphs { glyph: usize },
    NonMonotonicCarets { caret: usize },
    CoordinateOverflow,
    Baseline { line: usize, error: BaselineError },
}

/// Validated placement operation for a paragraph and one baseline per line.
pub struct BaselinePlacement<'a, 'layout, P: ?Sized> {
    layout: &'a ParagraphLayout<'layout>,
    baselines: &'a P,
}

impl<'layout> ParagraphLayout<'layout> {
    pub fn place_on<'a, B>(&'a self, baselines: &'a [B]) -> BaselinePlacement<'a, 'layout, [B]>
    where
        B: TextBaseline,
    {
        BaselinePlacement {
            layout: self,
            baselines,
        }
    }

    pub fn place_with<'a, P>(&'a self, baselines: &'a P) -> BaselinePlacement<'a, 'layout, P>
    where
        P: BaselineProvider + ?Sized,
    {
        BaselinePlacement {
            layout: self,
            baselines,
        }
    }
}

impl<P> BaselinePlacement<'_, '_, P>
where
    P: BaselineProvider + ?Sized,
{
    pub const fn requirements(&self) -> PlacementRequirements {
        PlacementRequirements {
            glyphs: self.layout.glyphs().len(),
            carets: self.layout.carets().len(),
        }
    }

    pub fn preflight(&self) -> Result<PlacementRequirements, PlacementError> {
        self.validate(true)?;
        Ok(self.requirements())
    }

    pub fn place_into<'output>(
        &self,
        output: PlacementOutput<'output>,
    ) -> Result<PlacedText<'output>, PlacementError> {
        let required = self.requirements();
        if output.glyph_frames.len() < required.glyphs {
            return Err(PlacementError::InsufficientGlyphCapacity {
                required: required.glyphs,
            });
        }
        if let Some(carets) = output.caret_frames.as_ref() {
            if carets.len() < required.carets {
                return Err(PlacementError::InsufficientCaretCapacity {
                    required: required.carets,
                });
            }
        }
        let include_carets = output.caret_frames.is_some();
        self.validate(include_carets)?;

        let PlacementOutput {
            glyph_frames,
            caret_frames,
        } = output;
        self.write_glyphs(&mut glyph_frames[..required.glyphs])?;
        if let Some(carets) = caret_frames {
            self.write_carets(&mut carets[..required.carets])?;
            Ok(PlacedText {
                glyph_frames: &glyph_frames[..required.glyphs],
                caret_frames: Some(&carets[..required.carets]),
            })
        } else {
            Ok(PlacedText {
                glyph_frames: &glyph_frames[..required.glyphs],
                caret_frames: None,
            })
        }
    }

    /// Places only caret frames into caller-owned storage.
    pub fn place_carets_into<'output>(
        &self,
        output: &'output mut [CaretFrame],
    ) -> Result<&'output [CaretFrame], PlacementError> {
        let required = self.requirements().carets;
        if output.len() < required {
            return Err(PlacementError::InsufficientCaretCapacity { required });
        }
        self.validate_carets()?;
        self.write_carets(&mut output[..required])?;
        Ok(&output[..required])
    }

    fn validate(&self, include_carets: bool) -> Result<(), PlacementError> {
        if self.baselines.line_count() < self.layout.lines().len() {
            return Err(PlacementError::BaselineCount {
                required: self.layout.lines().len(),
                provided: self.baselines.line_count(),
            });
        }
        for (line_index, line) in self.layout.lines().iter().copied().enumerate() {
            let glyphs = self.line_glyphs(line)?;
            let mut cursor = self.cursor(line_index)?;
            validate_glyphs(line_index, glyphs, &mut cursor)?;
            if include_carets {
                let carets = self.line_carets(line)?;
                let mut cursor = self.cursor(line_index)?;
                validate_carets(line_index, carets, &mut cursor)?;
            }
        }
        Ok(())
    }

    fn validate_carets(&self) -> Result<(), PlacementError> {
        if self.baselines.line_count() < self.layout.lines().len() {
            return Err(PlacementError::BaselineCount {
                required: self.layout.lines().len(),
                provided: self.baselines.line_count(),
            });
        }
        for (line_index, line) in self.layout.lines().iter().copied().enumerate() {
            let carets = self.line_carets(line)?;
            let mut cursor = self.cursor(line_index)?;
            validate_carets(line_index, carets, &mut cursor)?;
        }
        Ok(())
    }

    fn write_glyphs(&self, output: &mut [GlyphFrame]) -> Result<(), PlacementError> {
        for (line_index, line) in self.layout.lines().iter().copied().enumerate() {
            let range = checked_range(line.glyphs(), self.layout.glyphs().len())?;
            let glyphs = &self.layout.glyphs()[range.clone()];
            let frames = &mut output[range];
            let mut cursor = self.cursor(line_index)?;
            for (line_glyph, (glyph, frame)) in glyphs.iter().zip(frames).enumerate() {
                *frame = place_glyph(line_index, line_glyph, line, glyph, &mut cursor)?;
            }
        }
        Ok(())
    }

    fn write_carets(&self, output: &mut [CaretFrame]) -> Result<(), PlacementError> {
        for (line_index, line) in self.layout.lines().iter().copied().enumerate() {
            let range = checked_range(line.carets(), self.layout.carets().len())?;
            let carets = &self.layout.carets()[range.clone()];
            let frames = &mut output[range];
            let mut cursor = self.cursor(line_index)?;
            for (line_caret, (caret, frame)) in carets.iter().zip(frames).enumerate() {
                *frame = place_caret(line_index, line_caret, line, caret, &mut cursor)?;
            }
        }
        Ok(())
    }

    fn line_glyphs(&self, line: LayoutLine) -> Result<&[PositionedGlyph], PlacementError> {
        let range = checked_range(line.glyphs(), self.layout.glyphs().len())?;
        Ok(&self.layout.glyphs()[range])
    }

    fn line_carets(&self, line: LayoutLine) -> Result<&[CaretStop], PlacementError> {
        let range = checked_range(line.carets(), self.layout.carets().len())?;
        Ok(&self.layout.carets()[range])
    }

    fn cursor(&self, line: usize) -> Result<P::Cursor<'_>, PlacementError> {
        self.baselines
            .cursor(line)
            .ok_or(PlacementError::MissingBaseline { line })
    }
}

fn validate_glyphs(
    line_index: usize,
    glyphs: &[PositionedGlyph],
    cursor: &mut impl BaselineCursor,
) -> Result<(), PlacementError> {
    let mut previous = None;
    for (glyph_index, glyph) in glyphs.iter().enumerate() {
        if glyph.advance.x < 0 {
            return Err(PlacementError::NegativeAdvance { glyph: glyph_index });
        }
        let distance = inline_distance(glyph.origin)?;
        if previous.is_some_and(|previous| distance < previous) {
            return Err(PlacementError::NonMonotonicGlyphs { glyph: glyph_index });
        }
        previous = Some(distance);
        let center = distance
            .checked_add(glyph.advance.x / 2)
            .ok_or(PlacementError::CoordinateOverflow)?;
        let _ = sample(line_index, cursor, distance)?;
        let _ = sample(line_index, cursor, center)?;
    }
    Ok(())
}

fn validate_carets(
    line_index: usize,
    carets: &[CaretStop],
    cursor: &mut impl BaselineCursor,
) -> Result<(), PlacementError> {
    let mut previous = None;
    for (caret_index, caret) in carets.iter().enumerate() {
        let distance = inline_distance(caret.position)?;
        if previous.is_some_and(|previous| distance < previous) {
            return Err(PlacementError::NonMonotonicCarets { caret: caret_index });
        }
        previous = Some(distance);
        let _ = sample(line_index, cursor, distance)?;
    }
    Ok(())
}

fn place_glyph(
    line_index: usize,
    glyph_index: usize,
    line: LayoutLine,
    glyph: &PositionedGlyph,
    cursor: &mut impl BaselineCursor,
) -> Result<GlyphFrame, PlacementError> {
    if glyph.advance.x < 0 {
        return Err(PlacementError::NegativeAdvance { glyph: glyph_index });
    }
    let distance = inline_distance(glyph.origin)?;
    let center = distance
        .checked_add(glyph.advance.x / 2)
        .ok_or(PlacementError::CoordinateOverflow)?;
    let origin = sample(line_index, cursor, distance)?;
    let center = sample(line_index, cursor, center)?;
    let normal = glyph
        .origin
        .y
        .checked_sub(line.origin().y)
        .and_then(|value| value.checked_add(glyph.offset.y))
        .ok_or(PlacementError::CoordinateOverflow)?;
    let local_origin =
        project_offset(origin.position, center.unit_tangent, glyph.offset.x, normal)?;
    Ok(GlyphFrame {
        local_origin,
        unit_tangent: center.unit_tangent,
    })
}

fn place_caret(
    line_index: usize,
    _caret_index: usize,
    line: LayoutLine,
    caret: &CaretStop,
    cursor: &mut impl BaselineCursor,
) -> Result<CaretFrame, PlacementError> {
    let distance = inline_distance(caret.position)?;
    let sample = sample(line_index, cursor, distance)?;
    let normal = caret
        .position
        .y
        .checked_sub(line.origin().y)
        .ok_or(PlacementError::CoordinateOverflow)?;
    Ok(CaretFrame {
        local_origin: project_offset(sample.position, sample.unit_tangent, 0, normal)?,
        unit_tangent: sample.unit_tangent,
    })
}

const fn inline_distance(point: FlowPoint) -> Result<i32, PlacementError> {
    Ok(point.x)
}

fn sample(
    line: usize,
    cursor: &mut impl BaselineCursor,
    distance: i32,
) -> Result<BaselineSample, PlacementError> {
    let sample = cursor
        .sample_forward(distance)
        .map_err(|error| PlacementError::Baseline { line, error })?;
    validate_unit(sample.unit_tangent).map_err(|error| PlacementError::Baseline { line, error })?;
    Ok(sample)
}

fn checked_range(
    range: crate::shaping::TextRange,
    len: usize,
) -> Result<core::ops::Range<usize>, PlacementError> {
    let (start, end) =
        checked_range_u32(range.start, range.end, len).ok_or(PlacementError::InvalidLayout)?;
    Ok(start..end)
}

fn project_offset(
    origin: FlowPoint,
    tangent: FlowPoint,
    inline: i32,
    normal: i32,
) -> Result<FlowPoint, PlacementError> {
    let (x, y) = project_offset_i32(origin.x, origin.y, tangent.x, tangent.y, inline, normal)
        .ok_or(PlacementError::CoordinateOverflow)?;
    Ok(FlowPoint { x, y })
}

fn validate_distance(
    previous: Option<i32>,
    distance: i32,
    length: i32,
) -> Result<(), BaselineError> {
    match validate_distance_bounds(previous, distance, length) {
        Ok(()) => Ok(()),
        Err(DistanceError::NonMonotonic {
            previous,
            requested,
        }) => Err(BaselineError::NonMonotonic {
            previous,
            requested,
        }),
        Err(DistanceError::OutOfRange { distance, length }) => {
            Err(BaselineError::OutOfRange { distance, length })
        }
    }
}

fn validate_unit(direction: FlowPoint) -> Result<(), BaselineError> {
    if !validate_unit_i32(direction.x, direction.y) {
        return Err(BaselineError::InvalidDirection);
    }
    Ok(())
}

fn segment_metrics(start: FlowPoint, end: FlowPoint) -> Result<(i32, FlowPoint), BaselineError> {
    if start == end {
        return Err(BaselineError::InvalidGeometry);
    }
    let (length, tx, ty) = segment_metrics_i32(start.x, start.y, end.x, end.y)
        .ok_or(BaselineError::CoordinateOverflow)?;
    let tangent = FlowPoint { x: tx, y: ty };
    validate_unit(tangent)?;
    Ok((length, tangent))
}

fn interpolate(
    start: FlowPoint,
    end: FlowPoint,
    distance: i32,
    length: i32,
) -> Result<FlowPoint, BaselineError> {
    let (x, y) = interpolate_i32(start.x, start.y, end.x, end.y, distance, length)
        .ok_or(BaselineError::CoordinateOverflow)?;
    Ok(FlowPoint { x, y })
}

#[cfg(test)]
#[path = "../tests/unit/placement.rs"]
mod tests;

#[cfg(kani)]
#[path = "../proofs/kani/placement.rs"]
mod kani_proofs;
