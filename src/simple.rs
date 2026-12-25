//! Lightweight, zero-scratch left-to-right paragraph layout directly over [`GlyphSource`].
//!
//! [`layout_into`] writes positioned glyphs, visual runs, lines, and optional caret stops
//! directly into caller-owned slices with zero intermediate buffers, zero heap allocations,
//! and no Unicode, bidi, or complex-shaping lookup tables.
//!
//! Unsupported paragraph options and Unicode scalar ranges that require bidirectional
//! reordering, complex script shaping, or multi-scalar grapheme composition fail closed
//! with [`SimpleLayoutError::UnsupportedCapability`].

use crate::bidi::BaseDirection;
use crate::layout::{
    Alignment, LayoutLine, LineWidthProvider, Overflow, ParagraphLayout, TextSpacing, VisualRun,
    WrapMode,
};
use crate::layout_math;
use crate::shaping::{
    CaretStop, FlowPoint, FontAccessError, FontFeature, GlyphId, GlyphSource, PositionedGlyph,
    TextRange,
};
use crate::shaping_math::checked_add_i32;
use crate::simple_math::{
    allows_simple_break_u32, cluster_spacing_i32, ellipsis_fit_step_i64,
    ellipsis_three_dot_advance_i32, hard_break_len_bytes, is_simple_whitespace_u32,
    is_unsupported_simple_scalar_u32, range_add_safe_i32, EllipsisStep,
};
use crate::TabStops;

/// Configuration for [`layout_into`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SimpleLayoutOptions {
    max_width: i32,
    width: Option<i32>,
    origin: FlowPoint,
    line_height: i32,
    wrap: WrapMode,
    alignment: Alignment,
    overflow: Overflow,
    spacing: TextSpacing,
    max_lines: usize,
    direction: BaseDirection,
    tab_stops: TabStops,
    has_features: bool,
    has_line_widths: bool,
}

impl SimpleLayoutOptions {
    /// Creates default options with `width = Some(max_width)`, [`WrapMode::Word`],
    /// [`Alignment::Start`], and [`Overflow::Clip`].
    #[inline]
    #[must_use]
    pub const fn new(max_width: i32, line_height: i32) -> Self {
        Self {
            max_width,
            width: Some(max_width),
            origin: FlowPoint { x: 0, y: 0 },
            line_height,
            wrap: WrapMode::Word,
            alignment: Alignment::Start,
            overflow: Overflow::Clip,
            spacing: TextSpacing { letter: 0, word: 0 },
            max_lines: usize::MAX,
            direction: BaseDirection::Auto,
            tab_stops: TabStops::None,
            has_features: false,
            has_line_widths: false,
        }
    }

    /// Sets the alignment and overflow width independently of wrapping `max_width`.
    #[inline]
    #[must_use]
    pub const fn with_width(mut self, width: i32) -> Self {
        self.width = Some(width);
        self
    }

    /// Sets or clears the alignment and overflow width directly from an `Option<i32>`.
    #[inline]
    #[must_use]
    pub const fn with_optional_width(mut self, width: Option<i32>) -> Self {
        self.width = width;
        self
    }

    /// Clears the alignment and overflow width.
    #[inline]
    #[must_use]
    pub const fn without_width(mut self) -> Self {
        self.width = None;
        self
    }

    /// Sets the origin of the first line.
    #[inline]
    #[must_use]
    pub const fn with_origin(mut self, origin: FlowPoint) -> Self {
        self.origin = origin;
        self
    }

    /// Sets the wrapping mode.
    #[inline]
    #[must_use]
    pub const fn with_wrap(mut self, wrap: WrapMode) -> Self {
        self.wrap = wrap;
        self
    }

    /// Sets the horizontal alignment.
    #[inline]
    #[must_use]
    pub const fn with_alignment(mut self, alignment: Alignment) -> Self {
        self.alignment = alignment;
        self
    }

    /// Sets the overflow policy.
    #[inline]
    #[must_use]
    pub const fn with_overflow(mut self, overflow: Overflow) -> Self {
        self.overflow = overflow;
        self
    }

    /// Sets letter and word spacing.
    #[inline]
    #[must_use]
    pub const fn with_spacing(mut self, spacing: TextSpacing) -> Self {
        self.spacing = spacing;
        self
    }

    /// Caps the maximum number of laid-out lines.
    #[inline]
    #[must_use]
    pub const fn with_max_lines(mut self, max_lines: usize) -> Self {
        self.max_lines = max_lines;
        self
    }

    /// Sets the base paragraph direction (`RightToLeft` fails closed).
    #[inline]
    #[must_use]
    pub const fn with_direction(mut self, direction: BaseDirection) -> Self {
        self.direction = direction;
        self
    }

    /// Sets tab-stop handling (`Uniform` fails closed when the text contains `\t`).
    #[inline]
    #[must_use]
    pub const fn with_tab_stops(mut self, tab_stops: TabStops) -> Self {
        self.tab_stops = tab_stops;
        self
    }

    /// Records OpenType font features (`!features.is_empty()` fails closed).
    #[inline]
    #[must_use]
    pub const fn with_features(mut self, features: &[FontFeature]) -> Self {
        self.has_features = !features.is_empty();
        self
    }

    /// Records a variable per-line width provider (always fails closed in [`layout_into`]).
    #[inline]
    #[must_use]
    pub const fn with_line_widths(mut self, _provider: &dyn LineWidthProvider) -> Self {
        self.has_line_widths = true;
        self
    }

    /// Configured wrapping inline extent.
    #[inline]
    #[must_use]
    pub const fn max_width(self) -> i32 {
        self.max_width
    }

    /// Configured optional alignment and overflow extent.
    #[inline]
    #[must_use]
    pub const fn width(self) -> Option<i32> {
        self.width
    }

    /// Configured origin of the first line.
    #[inline]
    #[must_use]
    pub const fn origin(self) -> FlowPoint {
        self.origin
    }

    /// Configured vertical distance between consecutive line origins.
    #[inline]
    #[must_use]
    pub const fn line_height(self) -> i32 {
        self.line_height
    }

    /// Configured wrapping mode.
    #[inline]
    #[must_use]
    pub const fn wrap(self) -> WrapMode {
        self.wrap
    }

    /// Configured horizontal line alignment.
    #[inline]
    #[must_use]
    pub const fn alignment(self) -> Alignment {
        self.alignment
    }

    /// Configured overflow handling.
    #[inline]
    #[must_use]
    pub const fn overflow(self) -> Overflow {
        self.overflow
    }

    /// Configured letter and word spacing.
    #[inline]
    #[must_use]
    pub const fn spacing(self) -> TextSpacing {
        self.spacing
    }

    /// Configured maximum number of emitted lines.
    #[inline]
    #[must_use]
    pub const fn max_lines(self) -> usize {
        self.max_lines
    }

    /// Configured base paragraph direction.
    #[inline]
    #[must_use]
    pub const fn direction(self) -> BaseDirection {
        self.direction
    }

    /// Configured tab-stop handling.
    #[inline]
    #[must_use]
    pub const fn tab_stops(self) -> TabStops {
        self.tab_stops
    }
}

/// Errors returned by [`layout_into`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SimpleLayoutError {
    /// Caller's `glyphs_out` slice was smaller than the exact required glyph count.
    InsufficientGlyphCapacity { required: usize },
    /// Caller's `runs_out` slice was smaller than the exact required visual run count.
    InsufficientRunCapacity { required: usize },
    /// Caller's `lines_out` slice was smaller than the exact required line count.
    InsufficientLineCapacity { required: usize },
    /// Caller's `carets_out` slice was smaller than the exact required caret stop count.
    InsufficientCaretCapacity { required: usize },
    /// Input text or paragraph options require capabilities outside `textflow::simple`.
    UnsupportedCapability,
    /// Layout coordinates or range indices overflowed `i32` / `u32`.
    CoordinateOverflow,
    /// `max_width` or `width` was negative.
    InvalidWidth,
    /// `line_height` was negative.
    InvalidLineHeight,
    /// A [`GlyphSource`] method returned an access error.
    Font(FontAccessError),
    /// `sources` was empty.
    NoGlyphSource,
    /// No source covered the character at byte `offset` and `sources[0].notdef_glyph()` returned `None`.
    MissingGlyph { offset: usize },
}

impl From<FontAccessError> for SimpleLayoutError {
    #[inline]
    fn from(error: FontAccessError) -> Self {
        Self::Font(error)
    }
}

/// Lays out single-scalar LTR text directly into caller-owned slices with zero
/// heap allocation and zero intermediate scratch buffers.
///
/// When `carets_out` is `None`, no caret stops are emitted: the returned
/// [`ParagraphLayout::carets`] is empty and every [`LayoutLine::carets`] is `0..0`.
pub fn layout_into<'a>(
    text: &str,
    sources: &[&dyn GlyphSource],
    options: &SimpleLayoutOptions,
    glyphs_out: &'a mut [PositionedGlyph],
    runs_out: &'a mut [VisualRun],
    lines_out: &'a mut [LayoutLine],
    carets_out: Option<&'a mut [CaretStop]>,
) -> Result<ParagraphLayout<'a>, SimpleLayoutError> {
    validate_options(options, sources, text.len())?;
    validate_text(text, options.tab_stops)?;

    if text.is_empty() || options.max_lines == 0 {
        let carets = match carets_out {
            Some(buf) => &buf[..0],
            None => &[],
        };
        return Ok(ParagraphLayout::from_parts(
            &lines_out[..0],
            &runs_out[..0],
            &glyphs_out[..0],
            carets,
        ));
    }

    let mut writer = SimpleWriter::new(glyphs_out, runs_out, lines_out, carets_out);
    let mut line_start = 0usize;
    let mut trailing_empty_line = false;

    while line_start < text.len() {
        let line_index = writer.line_count;
        let scanned = scan_line(text, line_start, sources, options)?;
        let at_line_cap = line_index + 1 == options.max_lines;
        let has_more_after = scanned.line_end < text.len()
            || (scanned.ended_by_hard_break && scanned.line_end == text.len());
        let truncated_more_lines = at_line_cap && has_more_after;

        if truncated_more_lines && options.overflow == Overflow::Ellipsis {
            emit_ellipsized_line(
                &mut writer,
                text,
                line_start,
                scanned.drawable_end,
                line_index,
                sources,
                options,
            )?;
            break;
        }

        let saved_lines = writer.line_count;
        let saved_counts = writer.checkpoint();
        let line_advance = emit_line_range(
            &mut writer,
            text,
            line_start,
            scanned.drawable_end,
            scanned.line_end,
            line_index,
            sources,
            options,
            None,
        )?;

        let is_final_line = at_line_cap || !has_more_after;
        if options.overflow == Overflow::Ellipsis
            && is_final_line
            && options.width.is_some_and(|w| line_advance > w)
        {
            writer.line_count = saved_lines;
            writer.rollback(saved_counts);
            emit_ellipsized_line(
                &mut writer,
                text,
                line_start,
                scanned.drawable_end,
                line_index,
                sources,
                options,
            )?;
        }

        if at_line_cap {
            break;
        }
        line_start = scanned.line_end;
        if line_start == text.len() && scanned.ended_by_hard_break {
            trailing_empty_line = true;
        }
    }

    if trailing_empty_line {
        let line_index = writer.line_count;
        emit_line_range(
            &mut writer,
            text,
            text.len(),
            text.len(),
            text.len(),
            line_index,
            sources,
            options,
            None,
        )?;
    }

    writer.finish()
}

fn validate_options(
    options: &SimpleLayoutOptions,
    sources: &[&dyn GlyphSource],
    text_len: usize,
) -> Result<(), SimpleLayoutError> {
    if options.direction == BaseDirection::RightToLeft
        || options.has_features
        || options.alignment == Alignment::Justify
        || options.has_line_widths
    {
        return Err(SimpleLayoutError::UnsupportedCapability);
    }
    if options.max_width < 0 || options.width.is_some_and(|w| w < 0) {
        return Err(SimpleLayoutError::InvalidWidth);
    }
    if options.line_height < 0 {
        return Err(SimpleLayoutError::InvalidLineHeight);
    }
    if sources.is_empty() {
        return Err(SimpleLayoutError::NoGlyphSource);
    }
    if sources.len() > u16::MAX as usize {
        return Err(SimpleLayoutError::UnsupportedCapability);
    }
    if text_len > u32::MAX as usize {
        return Err(SimpleLayoutError::CoordinateOverflow);
    }
    Ok(())
}

fn validate_text(text: &str, tab_stops: TabStops) -> Result<(), SimpleLayoutError> {
    let reject_tab = tab_stops != TabStops::None;
    let bytes = text.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let b = bytes[pos];
        if b < 0x80 {
            if b == 0x0B || b == 0x0C || (reject_tab && b == b'\t') {
                return Err(SimpleLayoutError::UnsupportedCapability);
            }
            pos += 1;
            continue;
        }
        let Some(ch) = text[pos..].chars().next() else {
            break;
        };
        if is_unsupported_simple_scalar_u32(ch as u32) {
            return Err(SimpleLayoutError::UnsupportedCapability);
        }
        pos += ch.len_utf8();
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct ScannedLine {
    line_end: usize,
    drawable_end: usize,
    ended_by_hard_break: bool,
}

#[derive(Clone, Copy)]
struct EllipsisSuffix {
    source_index: usize,
    glyph_id: GlyphId,
    count: u8,
    glyph_advance: FlowPoint,
    step_x: i32,
    total_advance_x: i32,
}

fn lookup_glyph(
    ch: char,
    offset: usize,
    sources: &[&dyn GlyphSource],
) -> Result<(usize, GlyphId, FlowPoint), SimpleLayoutError> {
    if sources.len() == 1 {
        let source = sources[0];
        let gid = match source.glyph_for(ch)? {
            Some(gid) => gid,
            None => source
                .notdef_glyph()?
                .ok_or(SimpleLayoutError::MissingGlyph { offset })?,
        };
        let adv = source.glyph_advance(gid)?;
        return Ok((0, gid, adv));
    }
    for (idx, source) in sources.iter().enumerate() {
        if let Some(gid) = source.glyph_for(ch)? {
            let adv = source.glyph_advance(gid)?;
            return Ok((idx, gid, adv));
        }
    }
    let fallback = sources[0];
    let gid = fallback
        .notdef_glyph()?
        .ok_or(SimpleLayoutError::MissingGlyph { offset })?;
    let adv = fallback.glyph_advance(gid)?;
    Ok((0, gid, adv))
}

fn scan_line(
    text: &str,
    line_start: usize,
    sources: &[&dyn GlyphSource],
    options: &SimpleLayoutOptions,
) -> Result<ScannedLine, SimpleLayoutError> {
    let bytes = text.as_bytes();
    let initial_brk = hard_break_len_bytes(bytes, line_start);
    if initial_brk != 0 {
        return Ok(ScannedLine {
            line_end: line_start + initial_brk,
            drawable_end: line_start,
            ended_by_hard_break: true,
        });
    }

    if options.wrap == WrapMode::NoWrap || options.max_width == i32::MAX {
        let mut pos = line_start;
        while pos < bytes.len() {
            let brk = hard_break_len_bytes(bytes, pos);
            if brk != 0 {
                return Ok(ScannedLine {
                    line_end: pos + brk,
                    drawable_end: pos,
                    ended_by_hard_break: true,
                });
            }
            pos += 1;
        }
        return Ok(ScannedLine {
            line_end: bytes.len(),
            drawable_end: bytes.len(),
            ended_by_hard_break: false,
        });
    }

    let has_spacing = options.spacing.letter != 0 || options.spacing.word != 0;
    let check_allowed = matches!(options.wrap, WrapMode::Word | WrapMode::WordOrGrapheme);
    let mut width = 0i32;
    let mut last_allowed: Option<usize> = None;
    let mut prev_glyph: Option<(usize, GlyphId)> = None;

    for (rel, ch) in text[line_start..].char_indices() {
        let pos = line_start + rel;
        let brk = hard_break_len_bytes(bytes, pos);
        if brk != 0 {
            return Ok(ScannedLine {
                line_end: pos + brk,
                drawable_end: pos,
                ended_by_hard_break: true,
            });
        }

        let char_end = pos + ch.len_utf8();
        let (src_idx, gid, raw_adv) = lookup_glyph(ch, pos, sources)?;
        let kern = match prev_glyph {
            Some((prev_src, prev_gid)) if prev_src == src_idx && sources[src_idx].has_kerning() => {
                sources[src_idx].kerning(prev_gid, gid)?
            }
            _ => 0,
        };
        let next_brk = hard_break_len_bytes(bytes, char_end);
        let spacing_extra = if has_spacing && char_end < bytes.len() && next_brk == 0 {
            cluster_spacing_i32(
                is_simple_whitespace_u32(ch as u32),
                options.spacing.letter,
                options.spacing.word,
            )
            .ok_or(SimpleLayoutError::CoordinateOverflow)?
        } else {
            0
        };

        let width_before = width;
        let with_kern =
            checked_add_i32(width, kern).ok_or(SimpleLayoutError::CoordinateOverflow)?;
        let with_adv =
            checked_add_i32(with_kern, raw_adv.x).ok_or(SimpleLayoutError::CoordinateOverflow)?;
        width = checked_add_i32(with_adv, spacing_extra)
            .ok_or(SimpleLayoutError::CoordinateOverflow)?;

        if width > options.max_width {
            match options.wrap {
                WrapMode::NoWrap => {}
                WrapMode::Word => {
                    if let Some(break_off) = last_allowed {
                        return Ok(ScannedLine {
                            line_end: break_off,
                            drawable_end: break_off,
                            ended_by_hard_break: false,
                        });
                    }
                }
                WrapMode::WordOrGrapheme => {
                    if let Some(break_off) = last_allowed {
                        return Ok(ScannedLine {
                            line_end: break_off,
                            drawable_end: break_off,
                            ended_by_hard_break: false,
                        });
                    }
                    if width_before > 0 && pos > line_start {
                        return Ok(ScannedLine {
                            line_end: pos,
                            drawable_end: pos,
                            ended_by_hard_break: false,
                        });
                    }
                    if pos == line_start && next_brk == 0 {
                        return Ok(ScannedLine {
                            line_end: char_end,
                            drawable_end: char_end,
                            ended_by_hard_break: false,
                        });
                    }
                }
                WrapMode::Grapheme => {
                    if width_before > 0 && pos > line_start {
                        return Ok(ScannedLine {
                            line_end: pos,
                            drawable_end: pos,
                            ended_by_hard_break: false,
                        });
                    }
                    if pos == line_start && next_brk == 0 {
                        return Ok(ScannedLine {
                            line_end: char_end,
                            drawable_end: char_end,
                            ended_by_hard_break: false,
                        });
                    }
                }
            }
        }

        if check_allowed && char_end < bytes.len() {
            if let Some(next_ch) = text[char_end..].chars().next() {
                if allows_simple_break_u32(ch as u32, next_ch as u32) {
                    if width > options.max_width {
                        return Ok(ScannedLine {
                            line_end: char_end,
                            drawable_end: char_end,
                            ended_by_hard_break: false,
                        });
                    }
                    last_allowed = Some(char_end);
                }
            }
        }

        prev_glyph = Some((src_idx, gid));
    }

    Ok(ScannedLine {
        line_end: bytes.len(),
        drawable_end: bytes.len(),
        ended_by_hard_break: false,
    })
}

fn resolve_ellipsis(
    sources: &[&dyn GlyphSource],
    anchor: usize,
    letter_spacing: i32,
) -> Result<EllipsisSuffix, SimpleLayoutError> {
    for (idx, source) in sources.iter().enumerate() {
        if let Some(gid) = source.glyph_for('\u{2026}')? {
            let adv = source.glyph_advance(gid)?;
            return Ok(EllipsisSuffix {
                source_index: idx,
                glyph_id: gid,
                count: 1,
                glyph_advance: adv,
                step_x: adv.x,
                total_advance_x: adv.x,
            });
        }
    }
    for (idx, source) in sources.iter().enumerate() {
        if let Some(gid) = source.glyph_for('.')? {
            let adv = source.glyph_advance(gid)?;
            let dot_kern = if source.has_kerning() {
                source.kerning(gid, gid)?
            } else {
                0
            };
            let (step_x, total_advance_x) =
                ellipsis_three_dot_advance_i32(adv.x, dot_kern, letter_spacing)
                    .ok_or(SimpleLayoutError::CoordinateOverflow)?;
            return Ok(EllipsisSuffix {
                source_index: idx,
                glyph_id: gid,
                count: 3,
                glyph_advance: adv,
                step_x,
                total_advance_x,
            });
        }
    }
    let fallback = sources[0];
    let gid = fallback
        .notdef_glyph()?
        .ok_or(SimpleLayoutError::MissingGlyph { offset: anchor })?;
    let adv = fallback.glyph_advance(gid)?;
    Ok(EllipsisSuffix {
        source_index: 0,
        glyph_id: gid,
        count: 1,
        glyph_advance: adv,
        step_x: adv.x,
        total_advance_x: adv.x,
    })
}

fn find_ellipsis_cutoff(
    text: &str,
    line_start: usize,
    drawable_end: usize,
    sources: &[&dyn GlyphSource],
    options: &SimpleLayoutOptions,
    target_width: Option<i32>,
    suffix_advance: i32,
) -> Result<usize, SimpleLayoutError> {
    let has_spacing = options.spacing.letter != 0 || options.spacing.word != 0;
    let mut pen = 0i32;
    let mut best_cutoff = line_start;
    let mut prev: Option<(usize, GlyphId, i32)> = None;

    for (rel, ch) in text[line_start..drawable_end].char_indices() {
        let pos = line_start + rel;
        let char_end = pos + ch.len_utf8();
        let (src_idx, gid, raw_adv) = lookup_glyph(ch, pos, sources)?;
        let (kern, prev_spacing) = match prev {
            Some((prev_src, prev_gid, prev_spacing)) => {
                let kern = if prev_src == src_idx && sources[src_idx].has_kerning() {
                    sources[src_idx].kerning(prev_gid, gid)?
                } else {
                    0
                };
                (kern, prev_spacing)
            }
            None => (0, 0),
        };
        let ch_ws = is_simple_whitespace_u32(ch as u32);
        let ch_spacing = if has_spacing {
            cluster_spacing_i32(ch_ws, options.spacing.letter, options.spacing.word)
                .ok_or(SimpleLayoutError::CoordinateOverflow)?
        } else {
            0
        };
        match ellipsis_fit_step_i64(
            pen,
            kern,
            prev_spacing,
            raw_adv.x,
            ch_spacing,
            suffix_advance,
            target_width,
        ) {
            EllipsisStep::Fit(next_pen) => {
                pen = next_pen;
                if !ch_ws {
                    best_cutoff = char_end;
                }
                prev = Some((src_idx, gid, ch_spacing));
            }
            EllipsisStep::ExceedsWidth => break,
            EllipsisStep::Overflow => return Err(SimpleLayoutError::CoordinateOverflow),
        }
    }

    Ok(best_cutoff)
}

#[cold]
#[inline(never)]
fn emit_ellipsized_line(
    writer: &mut SimpleWriter<'_>,
    text: &str,
    line_start: usize,
    drawable_end: usize,
    line_index: usize,
    sources: &[&dyn GlyphSource],
    options: &SimpleLayoutOptions,
) -> Result<(), SimpleLayoutError> {
    let suffix = resolve_ellipsis(sources, line_start, options.spacing.letter)?;
    let cutoff = find_ellipsis_cutoff(
        text,
        line_start,
        drawable_end,
        sources,
        options,
        options.width,
        suffix.total_advance_x,
    )?;
    let _ = emit_line_range(
        writer,
        text,
        line_start,
        cutoff,
        cutoff,
        line_index,
        sources,
        options,
        Some(suffix),
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn emit_line_range(
    writer: &mut SimpleWriter<'_>,
    text: &str,
    range_start: usize,
    range_end: usize,
    line_end: usize,
    line_index: usize,
    sources: &[&dyn GlyphSource],
    options: &SimpleLayoutOptions,
    ellipsis: Option<EllipsisSuffix>,
) -> Result<i32, SimpleLayoutError> {
    let origin_y =
        layout_math::line_origin_y_i32(options.origin.y, options.line_height, line_index)
            .ok_or(SimpleLayoutError::CoordinateOverflow)?;
    let origin = FlowPoint {
        x: options.origin.x,
        y: origin_y,
    };
    let line_run_start = writer.run_count;
    let line_glyph_start = writer.glyph_count;
    let line_caret_start = writer.caret_count;

    let mut pen = origin;
    let mut line_min_x = origin.x;
    let mut line_max_x = origin.x;
    let has_spacing = options.spacing.letter != 0 || options.spacing.word != 0;
    let followed_by_ellipsis = ellipsis.is_some();

    let mut active_run: Option<ActiveRun> = None;

    for (rel, ch) in text[range_start..range_end].char_indices() {
        let start = range_start + rel;
        let end = start + ch.len_utf8();
        let (src_idx, gid, raw_adv) = lookup_glyph(ch, start, sources)?;

        if let Some(run) = active_run {
            if run.source_index != src_idx {
                active_run = None;
                close_active_run(writer, run, pen, &mut line_min_x, &mut line_max_x)?;
            }
        }

        if let Some(run) = active_run.as_mut() {
            if let Some(prev) = run.prev_glyph {
                if sources[src_idx].has_kerning() {
                    let kern = sources[src_idx].kerning(prev.glyph_id, gid)?;
                    if kern != 0 {
                        let kerned = checked_add_i32(prev.raw_adv_x, kern)
                            .ok_or(SimpleLayoutError::CoordinateOverflow)?;
                        let final_adv = checked_add_i32(kerned, prev.spacing_extra)
                            .ok_or(SimpleLayoutError::CoordinateOverflow)?;
                        pen.x = checked_add_i32(prev.origin_x, final_adv)
                            .ok_or(SimpleLayoutError::CoordinateOverflow)?;
                        writer.set_glyph_advance_x(prev.glyph_slot, final_adv);
                    }
                }
            }
        } else {
            active_run = Some(ActiveRun {
                source_index: src_idx,
                font_id: sources[src_idx].id(),
                text_start: start as u32,
                text_end: start as u32,
                glyph_start: writer.glyph_count as u32,
                prev_glyph: None,
            });
        }

        track_x(&mut line_min_x, &mut line_max_x, pen.x);
        if writer.has_carets() {
            writer.push_caret(CaretStop {
                text_offset: start as u32,
                position: pen,
                bidi_level: 0,
            })?;
        }

        let spacing_extra = if has_spacing && (end < range_end || followed_by_ellipsis) {
            cluster_spacing_i32(
                is_simple_whitespace_u32(ch as u32),
                options.spacing.letter,
                options.spacing.word,
            )
            .ok_or(SimpleLayoutError::CoordinateOverflow)?
        } else {
            0
        };
        let adv_x = checked_add_i32(raw_adv.x, spacing_extra)
            .ok_or(SimpleLayoutError::CoordinateOverflow)?;
        let glyph_origin = pen;
        let glyph_slot = writer.push_glyph(
            PositionedGlyph::new(gid, glyph_origin)
                .with_cluster(TextRange::new(start as u32, end as u32))
                .with_advance(FlowPoint {
                    x: adv_x,
                    y: raw_adv.y,
                }),
        )?;

        pen.x = checked_add_i32(pen.x, adv_x).ok_or(SimpleLayoutError::CoordinateOverflow)?;
        pen.y = checked_add_i32(pen.y, raw_adv.y).ok_or(SimpleLayoutError::CoordinateOverflow)?;

        if let Some(run) = active_run.as_mut() {
            run.text_end = end as u32;
            run.prev_glyph = Some(PrevRunGlyph {
                glyph_id: gid,
                glyph_slot,
                origin_x: glyph_origin.x,
                raw_adv_x: raw_adv.x,
                spacing_extra,
            });
        }
    }

    if let Some(run) = active_run.take() {
        close_active_run(writer, run, pen, &mut line_min_x, &mut line_max_x)?;
    }

    if let Some(suffix) = ellipsis {
        let ell_glyph_start = writer.glyph_count as u32;
        let anchor = TextRange::new(range_end as u32, range_end as u32);
        let mut idx = 0u8;
        while idx < suffix.count {
            let adv_x = if idx + 1 < suffix.count {
                suffix.step_x
            } else {
                suffix.glyph_advance.x
            };
            track_x(&mut line_min_x, &mut line_max_x, pen.x);
            let _ = writer.push_glyph(
                PositionedGlyph::new(suffix.glyph_id, pen)
                    .with_cluster(anchor)
                    .with_advance(FlowPoint {
                        x: adv_x,
                        y: suffix.glyph_advance.y,
                    }),
            )?;
            pen.x = checked_add_i32(pen.x, adv_x).ok_or(SimpleLayoutError::CoordinateOverflow)?;
            pen.y = checked_add_i32(pen.y, suffix.glyph_advance.y)
                .ok_or(SimpleLayoutError::CoordinateOverflow)?;
            idx += 1;
        }
        writer.push_run(VisualRun::from_parts(
            anchor,
            TextRange::new(ell_glyph_start, writer.glyph_count as u32),
            sources[suffix.source_index].id(),
            suffix.source_index as u16,
            0,
            true,
        ))?;
    } else if writer.caret_count == line_caret_start && writer.has_carets() {
        track_x(&mut line_min_x, &mut line_max_x, origin.x);
        writer.push_caret(CaretStop {
            text_offset: range_start as u32,
            position: origin,
            bidi_level: 0,
        })?;
    }

    let advance = pen
        .x
        .checked_sub(origin.x)
        .ok_or(SimpleLayoutError::CoordinateOverflow)?;

    let offset = match options.width {
        None => 0,
        Some(width) => {
            let align_code = match options.alignment {
                Alignment::Start => layout_math::ALIGN_START,
                Alignment::Center => layout_math::ALIGN_CENTER,
                Alignment::End => layout_math::ALIGN_END,
                Alignment::Justify => return Err(SimpleLayoutError::UnsupportedCapability),
            };
            layout_math::alignment_offset_i32(align_code, false, width, advance, false)
                .ok_or(SimpleLayoutError::CoordinateOverflow)?
        }
    };

    let aligned_origin = FlowPoint {
        x: origin
            .x
            .checked_add(offset)
            .ok_or(SimpleLayoutError::CoordinateOverflow)?,
        y: origin.y,
    };
    if offset != 0 {
        writer.translate_line_x(
            line_glyph_start,
            line_caret_start,
            line_min_x,
            line_max_x,
            offset,
        )?;
    }

    let line_carets = if writer.has_carets() {
        TextRange::new(line_caret_start as u32, writer.caret_count as u32)
    } else {
        TextRange::new(0, 0)
    };
    writer.push_line(LayoutLine::from_parts(
        TextRange::new(range_start as u32, line_end as u32),
        TextRange::new(line_run_start as u32, writer.run_count as u32),
        TextRange::new(line_glyph_start as u32, writer.glyph_count as u32),
        line_carets,
        aligned_origin,
        advance,
    ))?;

    Ok(advance)
}

#[derive(Clone, Copy)]
struct PrevRunGlyph {
    glyph_id: GlyphId,
    glyph_slot: usize,
    origin_x: i32,
    raw_adv_x: i32,
    spacing_extra: i32,
}

#[derive(Clone, Copy)]
struct ActiveRun {
    source_index: usize,
    font_id: crate::shaping::FontId,
    text_start: u32,
    text_end: u32,
    glyph_start: u32,
    prev_glyph: Option<PrevRunGlyph>,
}

fn close_active_run(
    writer: &mut SimpleWriter<'_>,
    run: ActiveRun,
    end_pen: FlowPoint,
    line_min_x: &mut i32,
    line_max_x: &mut i32,
) -> Result<(), SimpleLayoutError> {
    if writer.has_carets() {
        track_x(line_min_x, line_max_x, end_pen.x);
        writer.push_caret(CaretStop {
            text_offset: run.text_end,
            position: end_pen,
            bidi_level: 0,
        })?;
    }
    writer.push_run(VisualRun::from_parts(
        TextRange::new(run.text_start, run.text_end),
        TextRange::new(run.glyph_start, writer.glyph_count as u32),
        run.font_id,
        run.source_index as u16,
        0,
        false,
    ))
}

#[inline]
fn track_x(min_x: &mut i32, max_x: &mut i32, x: i32) {
    if x < *min_x {
        *min_x = x;
    }
    if x > *max_x {
        *max_x = x;
    }
}

struct SimpleWriter<'a> {
    glyphs: &'a mut [PositionedGlyph],
    runs: &'a mut [VisualRun],
    lines: &'a mut [LayoutLine],
    carets: Option<&'a mut [CaretStop]>,
    glyph_count: usize,
    run_count: usize,
    line_count: usize,
    caret_count: usize,
}

impl<'a> SimpleWriter<'a> {
    fn new(
        glyphs: &'a mut [PositionedGlyph],
        runs: &'a mut [VisualRun],
        lines: &'a mut [LayoutLine],
        carets: Option<&'a mut [CaretStop]>,
    ) -> Self {
        Self {
            glyphs,
            runs,
            lines,
            carets,
            glyph_count: 0,
            run_count: 0,
            line_count: 0,
            caret_count: 0,
        }
    }

    #[inline]
    const fn has_carets(&self) -> bool {
        self.carets.is_some()
    }

    #[inline]
    const fn checkpoint(&self) -> (usize, usize, usize) {
        (self.run_count, self.glyph_count, self.caret_count)
    }

    #[inline]
    fn rollback(&mut self, cp: (usize, usize, usize)) {
        (self.run_count, self.glyph_count, self.caret_count) = cp;
    }

    fn push_glyph(&mut self, glyph: PositionedGlyph) -> Result<usize, SimpleLayoutError> {
        let idx = self.glyph_count;
        let next = idx
            .checked_add(1)
            .ok_or(SimpleLayoutError::CoordinateOverflow)?;
        if next > u32::MAX as usize {
            return Err(SimpleLayoutError::CoordinateOverflow);
        }
        if idx < self.glyphs.len() {
            self.glyphs[idx] = glyph;
        }
        self.glyph_count = next;
        Ok(idx)
    }

    #[inline]
    fn set_glyph_advance_x(&mut self, slot: usize, advance_x: i32) {
        if slot < self.glyphs.len() {
            self.glyphs[slot].advance.x = advance_x;
        }
    }

    fn push_run(&mut self, run: VisualRun) -> Result<(), SimpleLayoutError> {
        let idx = self.run_count;
        let next = idx
            .checked_add(1)
            .ok_or(SimpleLayoutError::CoordinateOverflow)?;
        if next > u32::MAX as usize {
            return Err(SimpleLayoutError::CoordinateOverflow);
        }
        if idx < self.runs.len() {
            self.runs[idx] = run;
        }
        self.run_count = next;
        Ok(())
    }

    fn push_line(&mut self, line: LayoutLine) -> Result<(), SimpleLayoutError> {
        let idx = self.line_count;
        let next = idx
            .checked_add(1)
            .ok_or(SimpleLayoutError::CoordinateOverflow)?;
        if next > u32::MAX as usize {
            return Err(SimpleLayoutError::CoordinateOverflow);
        }
        if idx < self.lines.len() {
            self.lines[idx] = line;
        }
        self.line_count = next;
        Ok(())
    }

    fn push_caret(&mut self, caret: CaretStop) -> Result<(), SimpleLayoutError> {
        let Some(buf) = self.carets.as_deref_mut() else {
            return Ok(());
        };
        let idx = self.caret_count;
        let next = idx
            .checked_add(1)
            .ok_or(SimpleLayoutError::CoordinateOverflow)?;
        if next > u32::MAX as usize {
            return Err(SimpleLayoutError::CoordinateOverflow);
        }
        if idx < buf.len() {
            buf[idx] = caret;
        }
        self.caret_count = next;
        Ok(())
    }

    fn translate_line_x(
        &mut self,
        glyph_start: usize,
        caret_start: usize,
        min_x: i32,
        max_x: i32,
        offset: i32,
    ) -> Result<(), SimpleLayoutError> {
        if !range_add_safe_i32(min_x, max_x, offset) {
            return Err(SimpleLayoutError::CoordinateOverflow);
        }
        let g_start = glyph_start.min(self.glyphs.len());
        let g_end = self.glyph_count.min(self.glyphs.len());
        for glyph in &mut self.glyphs[g_start..g_end] {
            glyph.origin.x = glyph
                .origin
                .x
                .checked_add(offset)
                .ok_or(SimpleLayoutError::CoordinateOverflow)?;
        }
        if let Some(buf) = self.carets.as_deref_mut() {
            let c_start = caret_start.min(buf.len());
            let c_end = self.caret_count.min(buf.len());
            for caret in &mut buf[c_start..c_end] {
                caret.position.x = caret
                    .position
                    .x
                    .checked_add(offset)
                    .ok_or(SimpleLayoutError::CoordinateOverflow)?;
            }
        }
        Ok(())
    }

    fn finish(self) -> Result<ParagraphLayout<'a>, SimpleLayoutError> {
        if self.line_count > self.lines.len() {
            return Err(SimpleLayoutError::InsufficientLineCapacity {
                required: self.line_count,
            });
        }
        if self.run_count > self.runs.len() {
            return Err(SimpleLayoutError::InsufficientRunCapacity {
                required: self.run_count,
            });
        }
        if self.glyph_count > self.glyphs.len() {
            return Err(SimpleLayoutError::InsufficientGlyphCapacity {
                required: self.glyph_count,
            });
        }
        let carets = match self.carets {
            Some(buf) => {
                if self.caret_count > buf.len() {
                    return Err(SimpleLayoutError::InsufficientCaretCapacity {
                        required: self.caret_count,
                    });
                }
                &buf[..self.caret_count]
            }
            None => &[],
        };
        Ok(ParagraphLayout::from_parts(
            &self.lines[..self.line_count],
            &self.runs[..self.run_count],
            &self.glyphs[..self.glyph_count],
            carets,
        ))
    }
}

#[cfg(test)]
#[path = "../tests/unit/simple.rs"]
mod tests;

#[cfg(kani)]
#[path = "../proofs/kani/simple.rs"]
mod kani_proofs;
