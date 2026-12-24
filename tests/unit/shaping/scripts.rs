use super::*;
use crate::bidi::Direction;
use crate::shaping::{
    FlowPoint, FontAccessError, FontId, GlyphId, GlyphSource, ShapedGlyph, ShapingData,
};

struct Font;

impl GlyphSource for Font {
    fn id(&self) -> FontId {
        FontId::new(1)
    }
    fn metrics(&self) -> Result<super::super::FontMetrics, FontAccessError> {
        Ok(super::super::FontMetrics::default())
    }
    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
        Ok(Some(GlyphId::new(character as u16)))
    }
    fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
        Ok(FlowPoint { x: 10, y: 0 })
    }
}

#[cfg(any(feature = "script-arabic", feature = "script-thai"))]
struct Data;

#[cfg(any(feature = "script-arabic", feature = "script-thai"))]
impl ShapingData for Data {
    fn substitute(
        &self,
        request: LookupRequest<'_, '_>,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<LookupStatus, ShapeError> {
        for index in 0..glyphs.len() {
            if glyphs.mask(index).is_some_and(|mask| request.selects(mask)) {
                glyphs.set_glyph(index, GlyphId::new(100 + request.feature()[0] as u16))?;
            }
        }
        Ok(LookupStatus::Applied)
    }
    fn position(
        &self,
        _request: LookupRequest<'_, '_>,
        _glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<LookupStatus, ShapeError> {
        Ok(LookupStatus::Applied)
    }
}

struct MissingData;

impl ShapingData for MissingData {
    fn substitute(
        &self,
        _request: LookupRequest<'_, '_>,
        _glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<LookupStatus, ShapeError> {
        Ok(LookupStatus::NotFound)
    }

    fn position(
        &self,
        _request: LookupRequest<'_, '_>,
        _glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<LookupStatus, ShapeError> {
        Ok(LookupStatus::NotFound)
    }
}

#[cfg(feature = "script-devanagari")]
struct DevanagariData;

#[cfg(feature = "script-devanagari")]
impl ShapingData for DevanagariData {
    fn substitute(
        &self,
        _request: LookupRequest<'_, '_>,
        _glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<LookupStatus, ShapeError> {
        Ok(LookupStatus::Applied)
    }

    fn position(
        &self,
        _request: LookupRequest<'_, '_>,
        _glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<LookupStatus, ShapeError> {
        Ok(LookupStatus::Applied)
    }
}

#[cfg(feature = "script-arabic")]
struct FormData;

#[cfg(feature = "script-arabic")]
impl ShapingData for FormData {
    fn substitute(
        &self,
        request: LookupRequest<'_, '_>,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<LookupStatus, ShapeError> {
        let Some(form) = [*b"isol", *b"init", *b"medi", *b"fina"]
            .iter()
            .position(|tag| *tag == request.feature())
        else {
            return Ok(LookupStatus::NotFound);
        };
        for index in 0..glyphs.len() {
            if glyphs.mask(index).is_some_and(|mask| request.selects(mask)) {
                glyphs.set_glyph(index, GlyphId::new(200 + form as u16))?;
            }
        }
        Ok(LookupStatus::Applied)
    }

    fn position(
        &self,
        _request: LookupRequest<'_, '_>,
        _glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<LookupStatus, ShapeError> {
        Ok(LookupStatus::Applied)
    }
}

#[cfg(feature = "script-arabic")]
#[test]
fn arabic_assigns_contextual_forms_without_allocating() {
    let providers: [&dyn ScriptProvider; 1] = [&ARABIC];
    let face = super::super::ScriptTypeface::new(&Font, &Data).with_scripts(&providers);
    let text = "مرحبا";
    let request = ShapeRequest::new(text, 0..text.len(), Direction::RightToLeft, Script::Arabic);
    let mut output = [ShapedGlyph::default(); 5];
    let count = super::super::Typeface::shape_into(&face, &request, &mut output).unwrap();
    assert_eq!(count, 5);
    assert!(output
        .iter()
        .all(|glyph| glyph.glyph_id() == GlyphId::new(208)));
    assert!(output.iter().all(|glyph| glyph.unsafe_to_break()));
}

#[cfg(feature = "script-arabic")]
#[test]
fn arabic_joining_masks_skip_transparent_marks() {
    let text = "بَبب";
    let request = ShapeRequest::new(text, 0..text.len(), Direction::RightToLeft, Script::Arabic);
    let mut output = [ShapedGlyph::default(); 4];
    for (slot, (offset, character)) in output.iter_mut().zip(text.char_indices()) {
        *slot = ShapedGlyph::new(
            GlyphId::new(character as u16),
            TextRange::new(offset as u32, (offset + character.len_utf8()) as u32),
        );
    }
    let mut glyphs = GlyphBuffer::new(&mut output, 4).unwrap();

    assert!(assign_joining_masks(&request, &mut glyphs).unwrap());
    assert_eq!(glyphs.mask(0), Some(INIT));
    assert_eq!(glyphs.mask(1), Some(GlyphMask::NONE));
    assert_eq!(glyphs.mask(2), Some(MEDI));
    assert_eq!(glyphs.mask(3), Some(FINA));
}

#[cfg(feature = "script-arabic")]
#[test]
fn arabic_marks_do_not_receive_joining_forms() {
    let providers: [&dyn ScriptProvider; 1] = [&ARABIC];
    let face = super::super::ScriptTypeface::new(&Font, &FormData).with_scripts(&providers);
    let text = "بَب";
    let request = ShapeRequest::new(text, 0..text.len(), Direction::RightToLeft, Script::Arabic);
    let mut output = [ShapedGlyph::default(); 3];

    let count = super::super::Typeface::shape_into(&face, &request, &mut output).unwrap();

    assert_eq!(count, 3);
    assert_eq!(output[1].glyph_id(), GlyphId::new('\u{64e}' as u16));
    assert_ne!(output[0].cluster, output[1].cluster);
    assert_eq!(output[1].cluster, output[2].cluster);
}

#[cfg(feature = "script-arabic")]
#[test]
fn arabic_marks_require_positioning_data() {
    let providers: [&dyn ScriptProvider; 1] = [&ARABIC];
    let face = super::super::ScriptTypeface::new(&Font, &MissingData).with_scripts(&providers);
    let text = "بَ";
    let request = ShapeRequest::new(text, 0..text.len(), Direction::RightToLeft, Script::Arabic);
    let mut output = [ShapedGlyph::default(); 2];

    assert_eq!(
        super::super::Typeface::shape_into(&face, &request, &mut output),
        Err(ShapeError::ShapingUnavailable)
    );
}

#[cfg(feature = "script-thai")]
#[test]
fn thai_keeps_base_and_mark_in_one_cluster() {
    let providers: [&dyn ScriptProvider; 1] = [&THAI];
    let face = super::super::ScriptTypeface::new(&Font, &Data).with_scripts(&providers);
    let text = "กิ";
    let request = ShapeRequest::new(text, 0..text.len(), Direction::LeftToRight, Script::Thai);
    let mut output = [ShapedGlyph::default(); 2];
    let count = super::super::Typeface::shape_into(&face, &request, &mut output).unwrap();
    assert_eq!(count, 2);
    assert!(output
        .iter()
        .all(|glyph| glyph.glyph_id() == GlyphId::new(208)));
    assert_eq!(output[0].cluster, output[1].cluster);
    assert!(output.iter().all(|glyph| glyph.unsafe_to_break()));
}

#[cfg(feature = "script-thai")]
#[test]
fn thai_marks_require_positioning_data() {
    let providers: [&dyn ScriptProvider; 1] = [&THAI];
    let face = super::super::ScriptTypeface::new(&Font, &MissingData).with_scripts(&providers);
    let text = "กิ";
    let request = ShapeRequest::new(text, 0..text.len(), Direction::LeftToRight, Script::Thai);
    let mut output = [ShapedGlyph::default(); 2];

    assert_eq!(
        super::super::Typeface::shape_into(&face, &request, &mut output),
        Err(ShapeError::ShapingUnavailable)
    );
}

#[cfg(feature = "script-devanagari")]
#[test]
fn devanagari_reorders_prebase_matra_without_allocating() {
    let providers: [&dyn ScriptProvider; 1] = [&DEVANAGARI];
    let face = super::super::ScriptTypeface::new(&Font, &DevanagariData).with_scripts(&providers);
    let text = "कि";
    let request = ShapeRequest::new(
        text,
        0..text.len(),
        Direction::LeftToRight,
        Script::Devanagari,
    );
    let mut output = [ShapedGlyph::default(); 2];

    let count = super::super::Typeface::shape_into(&face, &request, &mut output).unwrap();

    assert_eq!(count, 2);
    assert_eq!(output[0].glyph_id(), GlyphId::new('\u{093F}' as u16));
    assert_eq!(output[1].glyph_id(), GlyphId::new('\u{0915}' as u16));
    assert_eq!(output[0].cluster, output[1].cluster);
    assert!(output.iter().all(|glyph| glyph.unsafe_to_break()));
}

#[cfg(feature = "script-devanagari")]
#[test]
fn devanagari_conjuncts_require_shaping_data() {
    let providers: [&dyn ScriptProvider; 1] = [&DEVANAGARI];
    let face = super::super::ScriptTypeface::new(&Font, &MissingData).with_scripts(&providers);
    let text = "क्ष";
    let request = ShapeRequest::new(
        text,
        0..text.len(),
        Direction::LeftToRight,
        Script::Devanagari,
    );
    let mut output = [ShapedGlyph::default(); 3];

    assert_eq!(
        super::super::Typeface::shape_into(&face, &request, &mut output),
        Err(ShapeError::ShapingUnavailable)
    );
}

#[cfg(feature = "script-devanagari")]
#[test]
fn devanagari_marks_require_positioning_data() {
    let providers: [&dyn ScriptProvider; 1] = [&DEVANAGARI];
    let face = super::super::ScriptTypeface::new(&Font, &MissingData).with_scripts(&providers);
    let text = "कि";
    let request = ShapeRequest::new(
        text,
        0..text.len(),
        Direction::LeftToRight,
        Script::Devanagari,
    );
    let mut output = [ShapedGlyph::default(); 2];

    assert_eq!(
        super::super::Typeface::shape_into(&face, &request, &mut output),
        Err(ShapeError::ShapingUnavailable)
    );
}

#[cfg(feature = "script-arabic")]
#[test]
fn arabic_joining_masks_single_pass_handles_transparent_runs_right_joining_and_invalid_cluster() {
    // Dual + 3 transparent marks + Right + 2 transparent marks + Dual + non-joining '!'
    let text = "بَُِاَُب!";
    let request = ShapeRequest::new(text, 0..text.len(), Direction::RightToLeft, Script::Arabic);
    let mut output = [ShapedGlyph::default(); 9];
    let mut count = 0;
    for (offset, character) in text.char_indices() {
        output[count] = ShapedGlyph::new(
            GlyphId::new(character as u16),
            TextRange::new(offset as u32, (offset + character.len_utf8()) as u32),
        );
        count += 1;
    }
    let mut glyphs = GlyphBuffer::new(&mut output, count).unwrap();
    assert!(assign_joining_masks(&request, &mut glyphs).unwrap());
    assert_eq!(glyphs.mask(0), Some(INIT)); // ب joins next ا
    assert!(glyphs.get(0).unwrap().unsafe_to_break());
    assert_eq!(glyphs.mask(1), Some(GlyphMask::NONE));
    assert_eq!(glyphs.mask(2), Some(GlyphMask::NONE));
    assert_eq!(glyphs.mask(3), Some(GlyphMask::NONE));
    assert_eq!(glyphs.mask(4), Some(FINA)); // ا is right-joining: joins prev ب, not next ب
    assert!(glyphs.get(4).unwrap().unsafe_to_break());
    assert_eq!(glyphs.mask(5), Some(GlyphMask::NONE));
    assert_eq!(glyphs.mask(6), Some(GlyphMask::NONE));
    assert_eq!(glyphs.mask(7), Some(ISOL)); // ب after ا and before '!' is isolated
    assert!(!glyphs.get(7).unwrap().unsafe_to_break());
    assert_eq!(glyphs.mask(8), Some(ISOL)); // '!' is non-joining
    assert!(!glyphs.get(8).unwrap().unsafe_to_break());

    // Invalid cluster offset returns Err without panicking.
    let mut bad = [ShapedGlyph::new(GlyphId::new(1), TextRange::new(999, 1000))];
    let mut bad_buf = GlyphBuffer::new(&mut bad, 1).unwrap();
    assert_eq!(
        assign_joining_masks(&request, &mut bad_buf),
        Err(ShapeError::InvalidGlyphRange)
    );
}

#[cfg(feature = "script-devanagari")]
#[test]
fn devanagari_cursor_reorders_consecutive_matras_conjuncts_and_fallback_clusters() {
    let providers: [&dyn ScriptProvider; 1] = [&DEVANAGARI];
    let face = super::super::ScriptTypeface::new(&Font, &DevanagariData).with_scripts(&providers);

    // Consecutive pre-base matras after one base must preserve relative matra order: [I1, I2, KA].
    let double_matra = "किि";
    let req = ShapeRequest::new(
        double_matra,
        0..double_matra.len(),
        Direction::LeftToRight,
        Script::Devanagari,
    );
    let mut out3 = [ShapedGlyph::default(); 3];
    assert_eq!(
        super::super::Typeface::shape_into(&face, &req, &mut out3),
        Ok(3)
    );
    assert_eq!(out3[0].glyph_id(), GlyphId::new('\u{093F}' as u16));
    assert_eq!(out3[1].glyph_id(), GlyphId::new('\u{093F}' as u16));
    assert_eq!(out3[2].glyph_id(), GlyphId::new('\u{0915}' as u16));
    assert_eq!(out3[0].cluster, out3[2].cluster);
    assert!(out3.iter().all(|g| g.unsafe_to_break()));

    // Consonant + virama + RA + matra I keeps KA as base: [I, KA, VIRAMA, RA].
    let kri = "क्रि";
    let req_kri = ShapeRequest::new(
        kri,
        0..kri.len(),
        Direction::LeftToRight,
        Script::Devanagari,
    );
    let mut out4 = [ShapedGlyph::default(); 4];
    assert_eq!(
        super::super::Typeface::shape_into(&face, &req_kri, &mut out4),
        Ok(4)
    );
    assert_eq!(out4[0].glyph_id(), GlyphId::new('\u{093F}' as u16));
    assert_eq!(out4[1].glyph_id(), GlyphId::new('\u{0915}' as u16));
    assert_eq!(out4[2].glyph_id(), GlyphId::new('\u{094D}' as u16));
    assert_eq!(out4[3].glyph_id(), GlyphId::new('\u{0930}' as u16));

    // Cross-grapheme reordering ("क ि", where UAX #29 groups " ि" as 3..7) splits
    // cluster 3..7 around cluster 0..3, exercising normalize_clusters_fallback.
    let spaced = "क ि";
    let req_spaced = ShapeRequest::new(
        spaced,
        0..spaced.len(),
        Direction::LeftToRight,
        Script::Devanagari,
    );
    let mut out_spaced = [ShapedGlyph::default(); 3];
    assert_eq!(
        super::super::Typeface::shape_into(&face, &req_spaced, &mut out_spaced),
        Ok(3)
    );
    assert_eq!(out_spaced[0].glyph_id(), GlyphId::new('\u{093F}' as u16));
    assert_eq!(out_spaced[0].cluster, TextRange::new(3, 7));
    assert!(out_spaced[0].unsafe_to_break());
    assert_eq!(out_spaced[1].glyph_id(), GlyphId::new('\u{0915}' as u16));
    assert_eq!(out_spaced[1].cluster, TextRange::new(0, 3));
    assert!(!out_spaced[1].unsafe_to_break());
    assert_eq!(out_spaced[2].glyph_id(), GlyphId::new(' ' as u16));
    assert_eq!(out_spaced[2].cluster, TextRange::new(3, 7));
    assert!(out_spaced[2].unsafe_to_break());
}
