use super::{
    FontFeature, GlyphBuffer, GlyphMask, LookupRequest, LookupStatus, ScriptProvider, ShapeError,
    ShapeRequest, ShapedGlyph, TextRange,
};
#[cfg(feature = "script-arabic")]
use crate::shaping_math;
use crate::unicode::{graphemes, Script};

const ALL: GlyphMask = GlyphMask::ALL;

fn enabled(request: &ShapeRequest<'_>, tag: [u8; 4], default: bool) -> bool {
    request
        .features
        .iter()
        .filter(|feature| feature.tag == tag && overlaps(feature, request))
        .fold(default, |_, feature| feature.value != 0)
}

fn overlaps(feature: &FontFeature, request: &ShapeRequest<'_>) -> bool {
    feature.range.end > request.range.start as u32 && feature.range.start < request.range.end as u32
}

fn substitute(
    request: &ShapeRequest<'_>,
    font: &dyn super::ShapingData,
    glyphs: &mut GlyphBuffer<'_>,
    tag: [u8; 4],
    mask: GlyphMask,
    default: bool,
) -> Result<LookupStatus, ShapeError> {
    if !enabled(request, tag, default) {
        return Ok(LookupStatus::NotFound);
    }
    font.substitute(LookupRequest::new(request, tag, mask), glyphs)
}

#[inline(never)]
fn substitute_tags(
    request: &ShapeRequest<'_>,
    font: &dyn super::ShapingData,
    glyphs: &mut GlyphBuffer<'_>,
    tags: &[[u8; 4]],
) -> Result<usize, ShapeError> {
    let mut applied = 0usize;
    for &tag in tags {
        if substitute(request, font, glyphs, tag, ALL, true)? == LookupStatus::Applied {
            applied += 1;
        }
    }
    Ok(applied)
}

fn position(
    request: &ShapeRequest<'_>,
    font: &dyn super::ShapingData,
    glyphs: &mut GlyphBuffer<'_>,
    tag: [u8; 4],
    default: bool,
) -> Result<LookupStatus, ShapeError> {
    if !enabled(request, tag, default) {
        return Ok(LookupStatus::NotFound);
    }
    font.position(LookupRequest::new(request, tag, ALL), glyphs)
}

#[inline(never)]
fn position_tags(
    request: &ShapeRequest<'_>,
    font: &dyn super::ShapingData,
    glyphs: &mut GlyphBuffer<'_>,
    tags: &[[u8; 4]],
) -> Result<usize, ShapeError> {
    let mut applied = 0usize;
    for &tag in tags {
        if position(request, font, glyphs, tag, true)? == LookupStatus::Applied {
            applied += 1;
        }
    }
    Ok(applied)
}

fn normalize_clusters(request: &ShapeRequest<'_>, glyphs: &mut GlyphBuffer<'_>) {
    let text = &request.text[request.range.clone()];
    let base = request.range.start;
    let slice = glyphs.glyphs_mut();
    let mut cursor = 0usize;
    let mut unordered = false;

    for cluster in graphemes(text) {
        let range = TextRange::new(
            (base + cluster.range.start) as u32,
            (base + cluster.range.end) as u32,
        );
        let start = cursor;
        while cursor < slice.len() {
            let cluster_start = slice[cursor].cluster.start;
            if cluster_start < range.start {
                unordered = true;
                break;
            }
            if cluster_start >= range.end {
                break;
            }
            slice[cursor].cluster = range;
            cursor += 1;
        }
        if unordered {
            break;
        }
        if cursor - start > 1 {
            for glyph in &mut slice[start..cursor] {
                glyph.set_unsafe_to_break(true);
            }
        }
    }

    if unordered || cursor < slice.len() {
        normalize_clusters_fallback(text, base, slice);
    }
}

#[cold]
fn normalize_clusters_fallback(text: &str, base: usize, slice: &mut [ShapedGlyph]) {
    for cluster in graphemes(text) {
        let range = TextRange::new(
            (base + cluster.range.start) as u32,
            (base + cluster.range.end) as u32,
        );
        let mut matched = 0usize;
        for glyph in slice.iter_mut() {
            if glyph.cluster.start >= range.start && glyph.cluster.start < range.end {
                glyph.cluster = range;
                matched += 1;
            }
        }
        if matched > 1 {
            for glyph in slice.iter_mut() {
                if glyph.cluster == range {
                    glyph.set_unsafe_to_break(true);
                }
            }
        }
    }
}

#[cfg(feature = "script-arabic")]
/// Built-in Arabic script provider.
pub const ARABIC: Arabic = Arabic;

#[cfg(feature = "script-arabic")]
/// Applies Arabic joining forms, ligatures, cursive attachment, and mark positioning.
pub struct Arabic;

#[cfg(feature = "script-arabic")]
const ISOL: GlyphMask = GlyphMask::new(shaping_math::ARABIC_MASK_ISOL);
#[cfg(feature = "script-arabic")]
const INIT: GlyphMask = GlyphMask::new(shaping_math::ARABIC_MASK_INIT);
#[cfg(feature = "script-arabic")]
const MEDI: GlyphMask = GlyphMask::new(shaping_math::ARABIC_MASK_MEDI);
#[cfg(feature = "script-arabic")]
const FINA: GlyphMask = GlyphMask::new(shaping_math::ARABIC_MASK_FINA);

#[cfg(feature = "script-arabic")]
fn character_at(
    request: &ShapeRequest<'_>,
    glyphs: &GlyphBuffer<'_>,
    index: usize,
) -> Option<char> {
    let start = usize::try_from(glyphs.get(index)?.cluster.start).ok()?;
    request.text.get(start..)?.chars().next()
}

#[cfg(feature = "script-arabic")]
fn apply_joining_mask(
    glyphs: &mut GlyphBuffer<'_>,
    index: usize,
    prev_joins_next: bool,
    next_joins_prev: bool,
    class: u8,
) -> Result<bool, ShapeError> {
    let mask_bits = shaping_math::arabic_joining_mask(prev_joins_next, next_joins_prev, class);
    let is_joined =
        mask_bits != shaping_math::ARABIC_MASK_NONE && mask_bits != shaping_math::ARABIC_MASK_ISOL;
    if is_joined {
        glyphs
            .get_mut(index)
            .ok_or(ShapeError::InvalidGlyphRange)?
            .set_unsafe_to_break(true);
    }
    glyphs.set_mask(index, GlyphMask::new(mask_bits))?;
    Ok(is_joined)
}

#[cfg(feature = "script-arabic")]
fn assign_joining_masks(
    request: &ShapeRequest<'_>,
    glyphs: &mut GlyphBuffer<'_>,
) -> Result<bool, ShapeError> {
    let mut joined = false;
    let mut pending: Option<(usize, u8, bool)> = None;
    for index in 0..glyphs.len() {
        let character =
            character_at(request, glyphs, index).ok_or(ShapeError::InvalidGlyphRange)?;
        let class = shaping_math::arabic_joining_u32(character as u32);
        if class == shaping_math::ARABIC_JOINING_TRANSPARENT {
            glyphs.set_mask(index, GlyphMask::NONE)?;
            continue;
        }
        let next_joins_prev = shaping_math::arabic_joining_joins_previous(class);
        let prev_joins_next = if let Some((prev_index, prev_class, prev_prev_joins_next)) = pending
        {
            joined |= apply_joining_mask(
                glyphs,
                prev_index,
                prev_prev_joins_next,
                next_joins_prev,
                prev_class,
            )?;
            shaping_math::arabic_joining_joins_next(prev_class)
        } else {
            false
        };
        pending = Some((index, class, prev_joins_next));
    }
    if let Some((last_index, last_class, last_prev_joins_next)) = pending {
        joined |= apply_joining_mask(glyphs, last_index, last_prev_joins_next, false, last_class)?;
    }
    Ok(joined)
}

#[cfg(feature = "script-arabic")]
impl ScriptProvider for Arabic {
    fn script(&self) -> Script {
        Script::Arabic
    }

    fn substitute(
        &self,
        request: &ShapeRequest<'_>,
        font: &dyn super::ShapingData,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<(), ShapeError> {
        let joined = assign_joining_masks(request, glyphs)?;
        normalize_clusters(request, glyphs);
        substitute_tags(request, font, glyphs, &[*b"ccmp", *b"locl"])?;
        let mut forms = 0;
        for (tag, mask) in [
            (*b"isol", ISOL),
            (*b"fina", FINA),
            (*b"medi", MEDI),
            (*b"init", INIT),
        ] {
            forms += usize::from(
                substitute(request, font, glyphs, tag, mask, true)? == LookupStatus::Applied,
            );
        }
        if joined && forms == 0 {
            return Err(ShapeError::ShapingUnavailable);
        }
        substitute_tags(request, font, glyphs, &[*b"rlig", *b"calt", *b"liga"])?;
        Ok(())
    }

    fn position(
        &self,
        request: &ShapeRequest<'_>,
        font: &dyn super::ShapingData,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<(), ShapeError> {
        position_tags(request, font, glyphs, &[*b"curs", *b"kern"])?;
        let has_marks = request.text[request.range.clone()]
            .chars()
            .any(|character| {
                shaping_math::arabic_joining_u32(character as u32)
                    == shaping_math::ARABIC_JOINING_TRANSPARENT
            });
        let applied = position_tags(request, font, glyphs, &[*b"mark", *b"mkmk"])?;
        if has_marks && applied == 0 {
            return Err(ShapeError::ShapingUnavailable);
        }
        Ok(())
    }
}

#[cfg(feature = "script-thai")]
/// Built-in Thai script provider.
pub const THAI: Thai = Thai;

#[cfg(feature = "script-thai")]
/// Applies Thai cluster substitutions and mark positioning.
pub struct Thai;

#[cfg(feature = "script-thai")]
fn thai_mark(character: char) -> bool {
    matches!(character as u32, 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E)
}

#[cfg(feature = "script-thai")]
impl ScriptProvider for Thai {
    fn script(&self) -> Script {
        Script::Thai
    }

    fn substitute(
        &self,
        request: &ShapeRequest<'_>,
        font: &dyn super::ShapingData,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<(), ShapeError> {
        normalize_clusters(request, glyphs);
        substitute_tags(request, font, glyphs, &[*b"ccmp", *b"locl", *b"liga"])?;
        Ok(())
    }

    fn position(
        &self,
        request: &ShapeRequest<'_>,
        font: &dyn super::ShapingData,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<(), ShapeError> {
        position_tags(request, font, glyphs, &[*b"kern"])?;
        let has_marks = request.text[request.range.clone()].chars().any(thai_mark);
        let applied = position_tags(request, font, glyphs, &[*b"mark", *b"mkmk"])?;
        if has_marks && applied == 0 {
            return Err(ShapeError::ShapingUnavailable);
        }
        Ok(())
    }
}

#[cfg(feature = "script-devanagari")]
/// Built-in Devanagari script provider.
pub const DEVANAGARI: Devanagari = Devanagari;

#[cfg(feature = "script-devanagari")]
/// Applies Devanagari conjunct forms, pre-base reordering, and mark positioning.
pub struct Devanagari;

#[cfg(feature = "script-devanagari")]
fn devanagari_consonant(character: char) -> bool {
    crate::unicode_math::is_devanagari_consonant_scalar_u32(character as u32)
}

#[cfg(feature = "script-devanagari")]
fn devanagari_mark(character: char) -> bool {
    matches!(
        character as u32,
        0x0900..=0x0903
            | 0x093A..=0x094C
            | 0x094E..=0x0957
            | 0x0962..=0x0963
            | 0xA8E0..=0xA8F1
    )
}

#[cfg(feature = "script-devanagari")]
fn glyph_at_text_offset(slice: &[ShapedGlyph], offset: u32) -> Option<usize> {
    slice
        .iter()
        .position(|glyph| glyph.cluster.start <= offset && offset < glyph.cluster.end)
}

#[cfg(feature = "script-devanagari")]
fn find_from_cursor(slice: &[ShapedGlyph], cursor: &mut usize, offset: u32) -> Option<usize> {
    while *cursor < slice.len() && slice[*cursor].cluster.end <= offset {
        *cursor += 1;
    }
    let index = *cursor;
    let glyph = slice.get(index)?;
    (glyph.cluster.start <= offset && offset < glyph.cluster.end).then_some(index)
}

#[cfg(feature = "script-devanagari")]
fn reorder_devanagari_prebase_matra(request: &ShapeRequest<'_>, glyphs: &mut GlyphBuffer<'_>) {
    let slice = glyphs.glyphs_mut();
    let mut monotonic = slice.windows(2).all(|pair| {
        pair[0].cluster.start <= pair[1].cluster.start && pair[0].cluster.end <= pair[1].cluster.end
    });
    let mut cursor = 0usize;
    let mut base_offset: Option<u32> = None;
    let mut base_index: Option<usize> = None;
    let mut previous = None;
    for (relative, character) in request.text[request.range.clone()].char_indices() {
        let offset = (request.range.start + relative) as u32;
        if devanagari_consonant(character) {
            if character != '\u{0930}' || previous != Some('\u{094D}') {
                base_offset = Some(offset);
                if monotonic {
                    base_index = find_from_cursor(slice, &mut cursor, offset);
                }
            }
            previous = Some(character);
            continue;
        }
        if character != '\u{093F}' {
            previous = Some(character);
            continue;
        }
        let (resolved_base, resolved_matra) = if monotonic {
            (base_index, find_from_cursor(slice, &mut cursor, offset))
        } else {
            (
                base_offset.and_then(|base| glyph_at_text_offset(slice, base)),
                glyph_at_text_offset(slice, offset),
            )
        };
        let (Some(b_idx), Some(m_idx)) = (resolved_base, resolved_matra) else {
            continue;
        };
        if b_idx < m_idx {
            let matra_end = slice[m_idx].cluster.end;
            slice[b_idx..=m_idx].rotate_right(1);
            if monotonic {
                base_index = Some(b_idx + 1);
                cursor = m_idx + 1;
                if matra_end > offset.saturating_add('\u{093F}'.len_utf8() as u32) {
                    monotonic = false;
                }
            }
        }
        previous = Some(character);
    }
}

#[cfg(feature = "script-devanagari")]
impl ScriptProvider for Devanagari {
    fn script(&self) -> Script {
        Script::Devanagari
    }

    fn substitute(
        &self,
        request: &ShapeRequest<'_>,
        font: &dyn super::ShapingData,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<(), ShapeError> {
        substitute_tags(request, font, glyphs, &[*b"locl", *b"ccmp", *b"nukt"])?;
        reorder_devanagari_prebase_matra(request, glyphs);

        let conjunct_forms = substitute_tags(
            request,
            font,
            glyphs,
            &[
                *b"akhn", *b"rphf", *b"rkrf", *b"pref", *b"blwf", *b"half", *b"pstf", *b"vatu",
                *b"abvf", *b"cjct",
            ],
        )?;
        if request.text[request.range.clone()].contains('\u{094D}') && conjunct_forms == 0 {
            return Err(ShapeError::ShapingUnavailable);
        }
        substitute_tags(
            request,
            font,
            glyphs,
            &[*b"init", *b"pres", *b"abvs", *b"blws", *b"psts", *b"haln"],
        )?;
        normalize_clusters(request, glyphs);
        Ok(())
    }

    fn position(
        &self,
        request: &ShapeRequest<'_>,
        font: &dyn super::ShapingData,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<(), ShapeError> {
        position_tags(request, font, glyphs, &[*b"kern", *b"dist"])?;
        let has_marks = request.text[request.range.clone()]
            .chars()
            .any(devanagari_mark);
        let applied = position_tags(
            request,
            font,
            glyphs,
            &[*b"abvm", *b"blwm", *b"mark", *b"mkmk"],
        )?;
        if has_marks && applied == 0 {
            return Err(ShapeError::ShapingUnavailable);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/shaping/scripts.rs"]
mod tests;

#[cfg(kani)]
#[path = "../../proofs/kani/shaping/scripts.rs"]
mod kani_proofs;
