use crate::bidi::Direction;
use crate::shaping_math::{checked_add_i32, flags_get_unsafe, flags_set_unsafe};
use crate::unicode::{graphemes, line_breaks, LineBreak, LineBreaks, Script};
use core::ops::Range;

#[cfg(feature = "complex-shaping")]
mod complex;
#[cfg(feature = "complex-shaping")]
pub use complex::{
    GlyphBuffer, GlyphMask, LookupRequest, LookupStatus, ScriptProvider, ScriptTypeface,
    ShapingData,
};

#[cfg(any(
    feature = "script-arabic",
    feature = "script-thai",
    feature = "script-devanagari"
))]
pub mod scripts;

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct FontId(u64);

impl FontId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn value(self) -> u64 {
        self.0
    }
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct GlyphId(u16);

impl GlyphId {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub const fn value(self) -> u16 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FlowPoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FontMetrics {
    pub units_per_em: u16,
    pub ascender: i32,
    pub descender: i32,
    pub line_gap: i32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TextRange {
    pub start: u32,
    pub end: u32,
}

impl TextRange {
    pub const fn new(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    pub const fn len(self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FontFeature {
    pub tag: [u8; 4],
    pub value: u32,
    pub range: TextRange,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LineEdges(u8);

impl LineEdges {
    pub const NONE: Self = Self(0);
    pub const START: Self = Self(1);
    pub const END: Self = Self(2);
    pub const BOTH: Self = Self(3);

    pub const fn has_start(self) -> bool {
        self.0 & Self::START.0 != 0
    }

    pub const fn has_end(self) -> bool {
        self.0 & Self::END.0 != 0
    }
}

impl FontFeature {
    pub const fn new(tag: [u8; 4], value: u32) -> Self {
        Self {
            tag,
            value,
            range: TextRange::new(0, u32::MAX),
        }
    }

    pub const fn with_range(mut self, range: TextRange) -> Self {
        self.range = range;
        self
    }
}

pub struct ShapeRequest<'a> {
    pub text: &'a str,
    pub range: Range<usize>,
    pub direction: Direction,
    pub script: Script,
    pub language: Option<&'a str>,
    pub features: &'a [FontFeature],
    pub line_edges: LineEdges,
}

impl<'a> ShapeRequest<'a> {
    pub fn new(text: &'a str, range: Range<usize>, direction: Direction, script: Script) -> Self {
        Self {
            text,
            range,
            direction,
            script,
            language: None,
            features: &[],
            line_edges: LineEdges::NONE,
        }
    }

    pub fn with_language(mut self, language: &'a str) -> Self {
        self.language = Some(language);
        self
    }

    pub fn with_features(mut self, features: &'a [FontFeature]) -> Self {
        self.features = features;
        self
    }

    pub fn with_line_edges(mut self, edges: LineEdges) -> Self {
        self.line_edges = edges;
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShapeError {
    InvalidTextRange,
    InvalidGlyphRange,
    TextTooLong,
    InsufficientCapacity {
        required: usize,
    },
    UnsupportedScript {
        script: Script,
    },
    UnsupportedFeature {
        tag: [u8; 4],
    },
    UnsupportedCluster {
        offset: usize,
    },
    MissingGlyph {
        offset: usize,
    },
    /// Adding kerning or advancing coordinates overflowed signed 32-bit layout units.
    CoordinateOverflow,
    ShapingUnavailable,
    Source(FontAccessError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FontAccessError {
    Unavailable,
    Malformed,
    Unsupported,
}

impl From<FontAccessError> for ShapeError {
    fn from(error: FontAccessError) -> Self {
        Self::Source(error)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ShapedGlyph {
    glyph_id: GlyphId,
    flags: u16,
    pub cluster: TextRange,
    pub advance: FlowPoint,
    pub offset: FlowPoint,
}

impl ShapedGlyph {
    pub const fn new(glyph_id: GlyphId, cluster: TextRange) -> Self {
        Self {
            glyph_id,
            flags: 0,
            cluster,
            advance: FlowPoint { x: 0, y: 0 },
            offset: FlowPoint { x: 0, y: 0 },
        }
    }

    pub const fn glyph_id(self) -> GlyphId {
        self.glyph_id
    }

    pub const fn unsafe_to_break(self) -> bool {
        flags_get_unsafe(self.flags)
    }

    pub fn set_unsafe_to_break(&mut self, unsafe_to_break: bool) {
        self.flags = flags_set_unsafe(self.flags, unsafe_to_break);
    }
}

pub struct ShapedRun<'a> {
    font_id: FontId,
    text: TextRange,
    bidi_level: u8,
    glyphs: &'a [ShapedGlyph],
}

impl<'a> ShapedRun<'a> {
    pub const fn new(
        font_id: FontId,
        text: TextRange,
        bidi_level: u8,
        glyphs: &'a [ShapedGlyph],
    ) -> Self {
        Self {
            font_id,
            text,
            bidi_level,
            glyphs,
        }
    }

    pub const fn font_id(&self) -> FontId {
        self.font_id
    }

    pub const fn text(&self) -> TextRange {
        self.text
    }

    pub const fn direction(&self) -> Direction {
        Direction::from_level(self.bidi_level)
    }

    pub const fn bidi_level(&self) -> u8 {
        self.bidi_level
    }

    pub const fn glyphs(&self) -> &[ShapedGlyph] {
        self.glyphs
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

    pub fn line_breaks<'text, 'run>(
        &'run self,
        text: &'text str,
    ) -> Result<SafeLineBreaks<'text, 'run, 'a>, ShapeError> {
        let start = self.text.start as usize;
        let end = self.text.end as usize;
        if start > end
            || end > text.len()
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
        {
            return Err(ShapeError::InvalidTextRange);
        }
        Ok(SafeLineBreaks {
            inner: line_breaks(&text[start..end]),
            run: self,
            base: self.text.start,
        })
    }

    pub fn position_into<'output>(
        &self,
        origin: FlowPoint,
        output: &'output mut [PositionedGlyph],
    ) -> Result<PositionedRun<'output>, PositionError> {
        if output.len() < self.glyphs.len() {
            return Err(PositionError::InsufficientCapacity {
                required: self.glyphs.len(),
            });
        }
        let mut pen = origin;
        for (slot, glyph) in output.iter_mut().zip(self.glyphs) {
            *slot = PositionedGlyph {
                glyph_id: glyph.glyph_id(),
                cluster: glyph.cluster,
                origin: pen,
                advance: glyph.advance,
                offset: glyph.offset,
                bidi_level: self.bidi_level,
            };
            pen.x = pen
                .x
                .checked_add(glyph.advance.x)
                .ok_or(PositionError::CoordinateOverflow)?;
            pen.y = pen
                .y
                .checked_add(glyph.advance.y)
                .ok_or(PositionError::CoordinateOverflow)?;
        }
        Ok(PositionedRun {
            font_id: self.font_id,
            text: self.text,
            direction: self.direction(),
            bidi_level: self.bidi_level,
            end: pen,
            glyphs: &output[..self.glyphs.len()],
        })
    }
}

pub struct SafeLineBreaks<'text, 'run, 'glyph> {
    inner: LineBreaks<'text>,
    run: &'run ShapedRun<'glyph>,
    base: u32,
}

impl Iterator for SafeLineBreaks<'_, '_, '_> {
    type Item = LineBreak;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let mut next = self.inner.next()?;
            next.offset += self.base as usize;
            if self.run.is_safe_break(next.offset as u32) {
                return Some(next);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PositionError {
    InsufficientCapacity { required: usize },
    CoordinateOverflow,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PositionedGlyph {
    glyph_id: GlyphId,
    pub cluster: TextRange,
    pub origin: FlowPoint,
    pub advance: FlowPoint,
    pub offset: FlowPoint,
    pub bidi_level: u8,
}

impl PositionedGlyph {
    pub const fn new(glyph_id: GlyphId, origin: FlowPoint) -> Self {
        Self {
            glyph_id,
            cluster: TextRange::new(0, 0),
            origin,
            advance: FlowPoint { x: 0, y: 0 },
            offset: FlowPoint { x: 0, y: 0 },
            bidi_level: 0,
        }
    }

    pub const fn glyph_id(self) -> GlyphId {
        self.glyph_id
    }

    pub const fn with_cluster(mut self, cluster: TextRange) -> Self {
        self.cluster = cluster;
        self
    }

    pub const fn with_advance(mut self, advance: FlowPoint) -> Self {
        self.advance = advance;
        self
    }

    pub const fn with_offset(mut self, offset: FlowPoint) -> Self {
        self.offset = offset;
        self
    }

    pub const fn with_bidi_level(mut self, bidi_level: u8) -> Self {
        self.bidi_level = bidi_level;
        self
    }
}

pub struct PositionedRun<'a> {
    font_id: FontId,
    text: TextRange,
    direction: Direction,
    bidi_level: u8,
    end: FlowPoint,
    glyphs: &'a [PositionedGlyph],
}

impl PositionedRun<'_> {
    pub const fn font_id(&self) -> FontId {
        self.font_id
    }

    pub const fn text(&self) -> TextRange {
        self.text
    }

    pub const fn direction(&self) -> Direction {
        self.direction
    }

    pub const fn end(&self) -> FlowPoint {
        self.end
    }

    pub const fn glyphs(&self) -> &[PositionedGlyph] {
        self.glyphs
    }

    pub fn carets_into<'output>(
        &self,
        output: &'output mut [CaretStop],
    ) -> Result<&'output [CaretStop], PositionError> {
        let rtl = self.direction == Direction::RightToLeft;
        // Exact upper bound: at most one caret per glyph plus one trailing caret (`len + 1`).
        // When `output.len() > self.glyphs.len()`, capacity is guaranteed and we write in one pass.
        if output.len() <= self.glyphs.len() {
            let required = count_carets(self.glyphs, self.text, rtl);
            if output.len() < required {
                return Err(PositionError::InsufficientCapacity { required });
            }
        }
        let count = write_carets(
            self.glyphs,
            self.text,
            self.end,
            self.bidi_level,
            rtl,
            output,
        );
        Ok(&output[..count])
    }
}

fn count_carets(glyphs: &[PositionedGlyph], text: TextRange, rtl: bool) -> usize {
    let mut required = 0usize;
    let mut previous: Option<u32> = None;
    if rtl {
        for glyph in glyphs {
            let text_offset = glyph.cluster.end;
            if previous != Some(text_offset) {
                required += 1;
                previous = Some(text_offset);
            }
        }
        if previous != Some(text.start) {
            required += 1;
        }
    } else {
        for glyph in glyphs {
            let text_offset = glyph.cluster.start;
            if previous != Some(text_offset) {
                required += 1;
                previous = Some(text_offset);
            }
        }
        if previous != Some(text.end) {
            required += 1;
        }
    }
    required
}

fn write_carets(
    glyphs: &[PositionedGlyph],
    text: TextRange,
    end: FlowPoint,
    bidi_level: u8,
    rtl: bool,
    output: &mut [CaretStop],
) -> usize {
    let mut count = 0usize;
    let mut previous: Option<u32> = None;
    let mut slots = output.iter_mut();
    if rtl {
        for glyph in glyphs {
            let text_offset = glyph.cluster.end;
            if previous != Some(text_offset) {
                if let Some(slot) = slots.next() {
                    *slot = CaretStop {
                        text_offset,
                        position: glyph.origin,
                        bidi_level,
                    };
                }
                previous = Some(text_offset);
                count += 1;
            }
        }
        if previous != Some(text.start) {
            if let Some(slot) = slots.next() {
                *slot = CaretStop {
                    text_offset: text.start,
                    position: end,
                    bidi_level,
                };
            }
            count += 1;
        }
    } else {
        for glyph in glyphs {
            let text_offset = glyph.cluster.start;
            if previous != Some(text_offset) {
                if let Some(slot) = slots.next() {
                    *slot = CaretStop {
                        text_offset,
                        position: glyph.origin,
                        bidi_level,
                    };
                }
                previous = Some(text_offset);
                count += 1;
            }
        }
        if previous != Some(text.end) {
            if let Some(slot) = slots.next() {
                *slot = CaretStop {
                    text_offset: text.end,
                    position: end,
                    bidi_level,
                };
            }
            count += 1;
        }
    }
    count
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CaretStop {
    pub text_offset: u32,
    pub position: FlowPoint,
    pub bidi_level: u8,
}

/// Font coverage and glyph shaping for drawable text spans.
///
/// Paragraph layout handles LF, CR and CRLF without passing those separator spans to providers.
pub trait Typeface {
    fn id(&self) -> FontId;
    fn metrics(&self) -> Result<FontMetrics, FontAccessError>;
    fn covers(&self, grapheme: &str) -> Result<bool, FontAccessError>;
    /// Returns `true` if shaping may depend on [`ShapeRequest::line_edges`] or apply
    /// complex cross-cluster contextual substitutions/positioning.
    ///
    /// Returning `false` certifies that shaping output is independent of `line_edges`
    /// and that paragraph layout may reuse pass-1 shaped glyphs directly when a run
    /// is unbroken (or across line splits when `has_kerning()` is `false` or kerning
    /// is disabled across the run by a covering `b"kern" = 0` feature with no
    /// subsequent non-zero `b"kern"` feature).
    fn supports_complex_shaping(&self) -> bool {
        true
    }
    /// Returns `false` when shaping output is context-independent across adjacent glyphs
    /// (no kerning or cross-glyph advance adjustments).
    ///
    /// Only consulted when [`Self::supports_complex_shaping`] returns `false`.
    fn has_kerning(&self) -> bool {
        true
    }
    fn shape_into(
        &self,
        request: &ShapeRequest<'_>,
        output: &mut [ShapedGlyph],
    ) -> Result<usize, ShapeError>;
}

pub trait GlyphSource {
    fn id(&self) -> FontId;
    fn metrics(&self) -> Result<FontMetrics, FontAccessError>;
    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError>;
    fn glyph_advance(&self, glyph: GlyphId) -> Result<FlowPoint, FontAccessError>;

    fn notdef_glyph(&self) -> Result<Option<GlyphId>, FontAccessError> {
        Ok(Some(GlyphId::new(0)))
    }

    /// Returns `false` when [`Self::kerning`] is guaranteed to return `Ok(0)` for all glyph pairs.
    fn has_kerning(&self) -> bool {
        true
    }

    fn kerning(&self, _left: GlyphId, _right: GlyphId) -> Result<i32, FontAccessError> {
        Ok(0)
    }
}

pub struct SimpleTypeface<'a, T: ?Sized> {
    source: &'a T,
}

impl<'a, T: ?Sized> SimpleTypeface<'a, T> {
    pub const fn new(source: &'a T) -> Self {
        Self { source }
    }
}

impl<T: ?Sized> SimpleTypeface<'_, T>
where
    T: GlyphSource,
{
    fn shape_ascii_into(
        &self,
        bytes: &[u8],
        base: usize,
        kern: bool,
        output: &mut [ShapedGlyph],
    ) -> Result<usize, ShapeError> {
        if output.len() < bytes.len() {
            // In pure ASCII, `\r\n` is the only multi-byte extended grapheme cluster.
            let crlf = bytes.windows(2).filter(|pair| pair == b"\r\n").count();
            let required = bytes.len() - crlf;
            if output.len() < required {
                return Err(ShapeError::InsufficientCapacity { required });
            }
        }

        let mut count = 0usize;
        let mut previous: Option<(GlyphId, &mut ShapedGlyph)> = None;
        for (offset, (&byte, slot)) in bytes.iter().zip(output.iter_mut()).enumerate() {
            if byte == b'\r' && bytes.get(offset + 1) == Some(&b'\n') {
                return Err(ShapeError::UnsupportedCluster {
                    offset: base + offset,
                });
            }
            let start = base + offset;
            let glyph_id = match self.source.glyph_for(byte as char)? {
                Some(glyph) => glyph,
                None => self
                    .source
                    .notdef_glyph()?
                    .ok_or(ShapeError::MissingGlyph { offset: start })?,
            };
            *slot = ShapedGlyph {
                glyph_id,
                flags: 0,
                cluster: TextRange::new(start as u32, (start + 1) as u32),
                advance: self.source.glyph_advance(glyph_id)?,
                offset: FlowPoint::default(),
            };
            if kern {
                if let Some((previous_glyph, previous_slot)) = previous {
                    let kerning = self.source.kerning(previous_glyph, glyph_id)?;
                    previous_slot.advance.x = checked_add_i32(previous_slot.advance.x, kerning)
                        .ok_or(ShapeError::CoordinateOverflow)?;
                }
                previous = Some((glyph_id, slot));
            }
            count += 1;
        }
        Ok(count)
    }

    fn shape_unicode_into(
        &self,
        text: &str,
        base: usize,
        kern: bool,
        output: &mut [ShapedGlyph],
    ) -> Result<usize, ShapeError> {
        // 2-tier exact upper-bound capacity pre-check: `graphemes <= scalars <= bytes`.
        // Preserves zero output mutation and zero `GlyphSource` calls on `InsufficientCapacity`,
        // while keeping normal CJK and multi-byte calls strictly single-pass over `graphemes(text)`.
        let guaranteed_fit = output.len() >= text.len()
            || output.len() >= text.bytes().filter(|&b| (b & 0xC0) != 0x80).count();
        if !guaranteed_fit {
            let required = graphemes(text).count();
            if output.len() < required {
                return Err(ShapeError::InsufficientCapacity { required });
            }
        }

        let mut count = 0usize;
        let mut previous: Option<(GlyphId, &mut ShapedGlyph)> = None;
        for (cluster, slot) in graphemes(text).zip(output.iter_mut()) {
            let Some(character) = cluster.text.chars().next() else {
                continue;
            };
            if character.len_utf8() != cluster.text.len() {
                return Err(ShapeError::UnsupportedCluster {
                    offset: base + cluster.range.start,
                });
            }
            let start = base + cluster.range.start;
            let end = base + cluster.range.end;
            let glyph_id = match self.source.glyph_for(character)? {
                Some(glyph) => glyph,
                None => self
                    .source
                    .notdef_glyph()?
                    .ok_or(ShapeError::MissingGlyph { offset: start })?,
            };
            *slot = ShapedGlyph {
                glyph_id,
                flags: 0,
                cluster: TextRange::new(start as u32, end as u32),
                advance: self.source.glyph_advance(glyph_id)?,
                offset: FlowPoint::default(),
            };
            if kern {
                if let Some((previous_glyph, previous_slot)) = previous {
                    let kerning = self.source.kerning(previous_glyph, glyph_id)?;
                    previous_slot.advance.x = checked_add_i32(previous_slot.advance.x, kerning)
                        .ok_or(ShapeError::CoordinateOverflow)?;
                }
                previous = Some((glyph_id, slot));
            }
            count += 1;
        }
        Ok(count)
    }
}

impl<T: ?Sized> Typeface for SimpleTypeface<'_, T>
where
    T: GlyphSource,
{
    fn id(&self) -> FontId {
        self.source.id()
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        self.source.metrics()
    }

    fn covers(&self, grapheme: &str) -> Result<bool, FontAccessError> {
        let mut characters = grapheme.chars();
        let Some(character) = characters.next() else {
            return Ok(false);
        };
        if characters.next().is_some() {
            return Ok(false);
        }
        Ok(self.source.glyph_for(character)?.is_some())
    }

    fn supports_complex_shaping(&self) -> bool {
        false
    }

    fn has_kerning(&self) -> bool {
        self.source.has_kerning()
    }

    fn shape_into(
        &self,
        request: &ShapeRequest<'_>,
        output: &mut [ShapedGlyph],
    ) -> Result<usize, ShapeError> {
        validate_request(request)?;
        if matches!(request.script, Script::Arabic | Script::Devanagari) {
            return Err(ShapeError::UnsupportedScript {
                script: request.script,
            });
        }
        let kern = kerning_enabled(request.features)? && self.source.has_kerning();
        let text = &request.text[request.range.clone()];
        let base = request.range.start;

        let count = if text.is_ascii() {
            self.shape_ascii_into(text.as_bytes(), base, kern, output)?
        } else {
            self.shape_unicode_into(text, base, kern, output)?
        };
        if request.direction == Direction::RightToLeft {
            output[..count].reverse();
        }
        Ok(count)
    }
}

fn validate_request(request: &ShapeRequest<'_>) -> Result<(), ShapeError> {
    if request.range.start > request.range.end
        || request.range.end > request.text.len()
        || !request.text.is_char_boundary(request.range.start)
        || !request.text.is_char_boundary(request.range.end)
    {
        return Err(ShapeError::InvalidTextRange);
    }
    if request.text.len() > u32::MAX as usize {
        return Err(ShapeError::TextTooLong);
    }
    Ok(())
}

fn kerning_enabled(features: &[FontFeature]) -> Result<bool, ShapeError> {
    let mut enabled = true;
    for feature in features {
        if feature.tag == *b"kern" {
            enabled = feature.value != 0;
        } else {
            return Err(ShapeError::UnsupportedFeature { tag: feature.tag });
        }
    }
    Ok(enabled)
}

#[cfg(test)]
#[path = "../tests/unit/shaping.rs"]
mod tests;

#[cfg(kani)]
#[path = "../proofs/kani/shaping.rs"]
mod kani_proofs;
