use super::{
    validate_request, FontAccessError, FontId, FontMetrics, GlyphId, GlyphSource, ShapeError,
    ShapeRequest, ShapedGlyph, SimpleTypeface, Typeface,
};
use crate::bidi::Direction;
use crate::shaping_math::{
    flags_finish, flags_get_mask, flags_set_mask, glyph_buffer_replace_plan, ReplacePlanError,
    GLYPH_MASK_ALL,
};
use crate::unicode::Script;
use core::ops::Range;

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GlyphMask(u16);

impl GlyphMask {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self(GLYPH_MASK_ALL);

    pub const fn new(bits: u16) -> Self {
        Self(bits & Self::ALL.0)
    }

    pub const fn bits(self) -> u16 {
        self.0
    }

    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

pub struct GlyphBuffer<'a> {
    storage: &'a mut [ShapedGlyph],
    len: usize,
}

impl<'a> GlyphBuffer<'a> {
    pub fn new(storage: &'a mut [ShapedGlyph], len: usize) -> Result<Self, ShapeError> {
        if len > storage.len() {
            return Err(ShapeError::InsufficientCapacity { required: len });
        }
        Ok(Self { storage, len })
    }

    pub const fn len(&self) -> usize {
        self.len
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub const fn capacity(&self) -> usize {
        self.storage.len()
    }

    pub fn get(&self, index: usize) -> Option<&ShapedGlyph> {
        self.storage.get(index).filter(|_| index < self.len)
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut ShapedGlyph> {
        if index >= self.len {
            return None;
        }
        self.storage.get_mut(index)
    }

    pub fn glyphs(&self) -> &[ShapedGlyph] {
        &self.storage[..self.len]
    }

    pub fn glyphs_mut(&mut self) -> &mut [ShapedGlyph] {
        &mut self.storage[..self.len]
    }

    pub fn mask(&self, index: usize) -> Option<GlyphMask> {
        self.get(index)
            .map(|glyph| GlyphMask::new(flags_get_mask(glyph.flags)))
    }

    pub fn set_mask(&mut self, index: usize, mask: GlyphMask) -> Result<(), ShapeError> {
        let glyph = self.get_mut(index).ok_or(ShapeError::InvalidGlyphRange)?;
        glyph.flags = flags_set_mask(glyph.flags, mask.bits());
        Ok(())
    }

    pub fn set_glyph(&mut self, index: usize, glyph_id: GlyphId) -> Result<(), ShapeError> {
        let glyph = self.get_mut(index).ok_or(ShapeError::InvalidGlyphRange)?;
        glyph.glyph_id = glyph_id;
        Ok(())
    }

    pub fn replace(
        &mut self,
        range: Range<usize>,
        replacements: &[ShapedGlyph],
    ) -> Result<(), ShapeError> {
        self.replace_with(range, replacements.len(), |index| replacements[index])
    }

    pub fn replace_with(
        &mut self,
        range: Range<usize>,
        replacement_len: usize,
        mut replacement: impl FnMut(usize) -> ShapedGlyph,
    ) -> Result<(), ShapeError> {
        let required = match glyph_buffer_replace_plan(
            self.len,
            self.storage.len(),
            range.start,
            range.end,
            replacement_len,
        ) {
            Ok(required) => required,
            Err(ReplacePlanError::InvalidRange) => return Err(ShapeError::InvalidGlyphRange),
            Err(ReplacePlanError::InsufficientCapacity { required }) => {
                return Err(ShapeError::InsufficientCapacity { required });
            }
        };
        let removed = range.end - range.start;
        if replacement_len != removed {
            self.storage
                .copy_within(range.end..self.len, range.start + replacement_len);
        }
        for index in 0..replacement_len {
            self.storage[range.start + index] = replacement(index);
        }
        self.len = required;
        Ok(())
    }

    fn finish(&mut self) -> usize {
        for glyph in &mut self.storage[..self.len] {
            glyph.flags = flags_finish(glyph.flags);
        }
        self.len
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LookupStatus {
    NotFound,
    Applied,
}

#[derive(Clone, Copy)]
pub struct LookupRequest<'a, 'text> {
    shape: &'a ShapeRequest<'text>,
    feature: [u8; 4],
    mask: GlyphMask,
}

impl<'a, 'text> LookupRequest<'a, 'text> {
    pub const fn new(shape: &'a ShapeRequest<'text>, feature: [u8; 4], mask: GlyphMask) -> Self {
        Self {
            shape,
            feature,
            mask,
        }
    }

    pub const fn shape(self) -> &'a ShapeRequest<'text> {
        self.shape
    }

    pub const fn feature(self) -> [u8; 4] {
        self.feature
    }

    pub const fn mask(self) -> GlyphMask {
        self.mask
    }

    pub const fn selects(self, glyph_mask: GlyphMask) -> bool {
        self.mask.bits() == GlyphMask::ALL.bits() || self.mask.intersects(glyph_mask)
    }
}

pub trait ShapingData {
    fn substitute(
        &self,
        request: LookupRequest<'_, '_>,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<LookupStatus, ShapeError>;

    fn position(
        &self,
        request: LookupRequest<'_, '_>,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<LookupStatus, ShapeError>;
}

pub trait ScriptProvider {
    fn script(&self) -> Script;

    fn substitute(
        &self,
        request: &ShapeRequest<'_>,
        font: &dyn ShapingData,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<(), ShapeError>;

    fn position(
        &self,
        request: &ShapeRequest<'_>,
        font: &dyn ShapingData,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<(), ShapeError>;
}

pub struct ScriptTypeface<'a> {
    glyphs: &'a dyn GlyphSource,
    shaping: &'a dyn ShapingData,
    scripts: &'a [&'a dyn ScriptProvider],
}

impl<'a> ScriptTypeface<'a> {
    pub const fn new(glyphs: &'a dyn GlyphSource, shaping: &'a dyn ShapingData) -> Self {
        Self {
            glyphs,
            shaping,
            scripts: &[],
        }
    }

    pub const fn with_scripts(mut self, scripts: &'a [&'a dyn ScriptProvider]) -> Self {
        self.scripts = scripts;
        self
    }

    fn provider(&self, script: Script) -> Option<&dyn ScriptProvider> {
        self.scripts
            .iter()
            .copied()
            .find(|provider| provider.script() == script)
    }

    fn map_into(
        &self,
        request: &ShapeRequest<'_>,
        output: &mut [ShapedGlyph],
    ) -> Result<usize, ShapeError> {
        let text = &request.text[request.range.clone()];
        if output.len() < text.len() {
            let required = text.chars().count();
            if output.len() < required {
                return Err(ShapeError::InsufficientCapacity { required });
            }
        }
        let mut count = 0usize;
        for (slot, (offset, character)) in output.iter_mut().zip(text.char_indices()) {
            let start = request.range.start + offset;
            let end = start + character.len_utf8();
            let glyph = match self.glyphs.glyph_for(character)? {
                Some(glyph) => glyph,
                None => self
                    .glyphs
                    .notdef_glyph()?
                    .ok_or(ShapeError::MissingGlyph { offset: start })?,
            };
            *slot = ShapedGlyph::new(glyph, super::TextRange::new(start as u32, end as u32));
            count += 1;
        }
        Ok(count)
    }
}

impl Typeface for ScriptTypeface<'_> {
    fn id(&self) -> FontId {
        self.glyphs.id()
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        self.glyphs.metrics()
    }

    fn covers(&self, grapheme: &str) -> Result<bool, FontAccessError> {
        for character in grapheme.chars() {
            if self.glyphs.glyph_for(character)?.is_none() {
                return Ok(false);
            }
        }
        Ok(!grapheme.is_empty())
    }

    fn supports_complex_shaping(&self) -> bool {
        true
    }

    fn shape_into(
        &self,
        request: &ShapeRequest<'_>,
        output: &mut [ShapedGlyph],
    ) -> Result<usize, ShapeError> {
        validate_request(request)?;
        let Some(provider) = self.provider(request.script) else {
            return SimpleTypeface::new(self.glyphs).shape_into(request, output);
        };
        let count = self.map_into(request, output)?;
        let mut glyphs = GlyphBuffer::new(output, count)?;
        provider.substitute(request, self.shaping, &mut glyphs)?;
        for glyph in glyphs.glyphs_mut() {
            glyph.advance = self.glyphs.glyph_advance(glyph.glyph_id())?;
        }
        provider.position(request, self.shaping, &mut glyphs)?;
        let count = glyphs.finish();
        if request.direction == Direction::RightToLeft {
            output[..count].reverse();
        }
        Ok(count)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/shaping/complex.rs"]
mod tests;

#[cfg(kani)]
#[path = "../../proofs/kani/shaping/complex.rs"]
mod kani_proofs;
