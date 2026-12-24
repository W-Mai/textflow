use super::*;
use crate::shaping::{FlowPoint, TextRange};

struct Font;

impl GlyphSource for Font {
    fn id(&self) -> FontId {
        FontId::new(7)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics::default())
    }

    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
        Ok(Some(GlyphId::new(character as u16)))
    }

    fn glyph_advance(&self, glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
        Ok(FlowPoint {
            x: i32::from(glyph.value()),
            y: 0,
        })
    }
}

struct Data;

impl ShapingData for Data {
    fn substitute(
        &self,
        request: LookupRequest<'_, '_>,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<LookupStatus, ShapeError> {
        if request.feature() != *b"test" {
            return Ok(LookupStatus::NotFound);
        }
        glyphs.set_glyph(0, GlyphId::new(9)).unwrap();
        Ok(LookupStatus::Applied)
    }

    fn position(
        &self,
        request: LookupRequest<'_, '_>,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<LookupStatus, ShapeError> {
        if request.feature() != *b"mark" {
            return Ok(LookupStatus::NotFound);
        }
        glyphs.get_mut(1).unwrap().offset.y = -3;
        Ok(LookupStatus::Applied)
    }
}

struct Provider;

impl ScriptProvider for Provider {
    fn script(&self) -> Script {
        Script::Thai
    }

    fn substitute(
        &self,
        request: &ShapeRequest<'_>,
        font: &dyn ShapingData,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<(), ShapeError> {
        glyphs.set_mask(0, GlyphMask::new(1))?;
        font.substitute(
            LookupRequest::new(request, *b"test", GlyphMask::new(1)),
            glyphs,
        )?;
        Ok(())
    }

    fn position(
        &self,
        request: &ShapeRequest<'_>,
        font: &dyn ShapingData,
        glyphs: &mut GlyphBuffer<'_>,
    ) -> Result<(), ShapeError> {
        font.position(
            LookupRequest::new(request, *b"mark", GlyphMask::ALL),
            glyphs,
        )?;
        Ok(())
    }
}

#[test]
fn glyph_buffer_replaces_in_place_and_reports_capacity() {
    let mut storage = [ShapedGlyph::default(); 3];
    storage[0] = ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 1));
    storage[1] = ShapedGlyph::new(GlyphId::new(2), TextRange::new(1, 2));
    let mut buffer = GlyphBuffer::new(&mut storage, 2).unwrap();
    let replacements = [
        ShapedGlyph::new(GlyphId::new(3), TextRange::new(0, 1)),
        ShapedGlyph::new(GlyphId::new(4), TextRange::new(0, 1)),
    ];
    buffer.replace(0..1, &replacements).unwrap();
    assert_eq!(buffer.len(), 3);
    assert_eq!(buffer.get(2).unwrap().glyph_id(), GlyphId::new(2));

    let before = *buffer.get(0).unwrap();
    assert_eq!(
        buffer.replace(0..1, &replacements),
        Err(ShapeError::InsufficientCapacity { required: 4 })
    );
    assert_eq!(*buffer.get(0).unwrap(), before);
}

#[test]
fn glyph_buffer_builds_variable_replacements_in_caller_storage() {
    let mut storage = [ShapedGlyph::default(); 4];
    storage[0] = ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 1));
    storage[1] = ShapedGlyph::new(GlyphId::new(2), TextRange::new(1, 2));
    let mut buffer = GlyphBuffer::new(&mut storage, 2).unwrap();

    buffer
        .replace_with(0..1, 3, |index| {
            ShapedGlyph::new(GlyphId::new(10 + index as u16), TextRange::new(0, 1))
        })
        .unwrap();

    assert_eq!(buffer.len(), 4);
    assert_eq!(buffer.get(0).unwrap().glyph_id(), GlyphId::new(10));
    assert_eq!(buffer.get(1).unwrap().glyph_id(), GlyphId::new(11));
    assert_eq!(buffer.get(2).unwrap().glyph_id(), GlyphId::new(12));
    assert_eq!(buffer.get(3).unwrap().glyph_id(), GlyphId::new(2));
}

#[test]
fn all_lookup_mask_selects_unmarked_glyphs() {
    let shape = ShapeRequest::new("a", 0..1, Direction::LeftToRight, Script::Latin);
    let all = LookupRequest::new(&shape, *b"ccmp", GlyphMask::ALL);
    let form = LookupRequest::new(&shape, *b"init", GlyphMask::new(1));

    assert!(all.selects(GlyphMask::NONE));
    assert!(form.selects(GlyphMask::new(1)));
    assert!(!form.selects(GlyphMask::NONE));
}

#[test]
fn script_typeface_runs_provider_without_heap_storage() {
    let providers: [&dyn ScriptProvider; 1] = [&Provider];
    let face = ScriptTypeface::new(&Font, &Data).with_scripts(&providers);
    let text = "กิ";
    let request = ShapeRequest::new(text, 0..text.len(), Direction::LeftToRight, Script::Thai);
    let mut output = [ShapedGlyph::default(); 2];

    let count = face.shape_into(&request, &mut output).unwrap();

    assert_eq!(count, 2);
    assert_eq!(output[0].glyph_id(), GlyphId::new(9));
    assert_eq!(output[0].advance.x, 9);
    assert_eq!(output[1].offset.y, -3);
}

#[test]
fn map_into_avoids_eager_notdef_and_uses_upper_bound_capacity_check() {
    use core::cell::Cell;

    struct LazyNotdefFont {
        glyph_calls: Cell<usize>,
        notdef_calls: Cell<usize>,
    }

    impl GlyphSource for LazyNotdefFont {
        fn id(&self) -> FontId {
            FontId::new(8)
        }

        fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
            Ok(FontMetrics::default())
        }

        fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
            self.glyph_calls.set(self.glyph_calls.get() + 1);
            if character == '!' {
                Ok(None)
            } else {
                Ok(Some(GlyphId::new(character as u16)))
            }
        }

        fn notdef_glyph(&self) -> Result<Option<GlyphId>, FontAccessError> {
            self.notdef_calls.set(self.notdef_calls.get() + 1);
            Ok(Some(GlyphId::new(0)))
        }

        fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
            Ok(FlowPoint { x: 10, y: 0 })
        }
    }

    let font = LazyNotdefFont {
        glyph_calls: Cell::new(0),
        notdef_calls: Cell::new(0),
    };
    let providers: [&dyn ScriptProvider; 1] = [&Provider];
    let face = ScriptTypeface::new(&font, &Data).with_scripts(&providers);

    // 1. Multi-byte text "กิ" (6 bytes, 2 chars) with buffer len 1 fails before any source calls.
    let text = "กิ";
    let request = ShapeRequest::new(text, 0..text.len(), Direction::LeftToRight, Script::Thai);
    let mut small = [ShapedGlyph::default(); 1];
    assert_eq!(
        face.shape_into(&request, &mut small),
        Err(ShapeError::InsufficientCapacity { required: 2 })
    );
    assert_eq!(font.glyph_calls.get(), 0);
    assert_eq!(font.notdef_calls.get(), 0);

    // 2. Exact buffer len 2 (< text.len() == 6) succeeds without ever calling notdef_glyph().
    let mut exact = [ShapedGlyph::default(); 2];
    assert_eq!(face.shape_into(&request, &mut exact), Ok(2));
    assert_eq!(font.glyph_calls.get(), 2);
    assert_eq!(font.notdef_calls.get(), 0);

    // 3. Ample buffer len >= text.len() skips char count pre-scan and only calls notdef on None.
    let missing_text = "ก!";
    let missing_req = ShapeRequest::new(
        missing_text,
        0..missing_text.len(),
        Direction::LeftToRight,
        Script::Thai,
    );
    let mut ample = [ShapedGlyph::default(); 8];
    assert_eq!(face.shape_into(&missing_req, &mut ample), Ok(2));
    assert_eq!(font.notdef_calls.get(), 1);
}

#[test]
fn glyph_mask_and_unsafe_to_break_bitplanes_are_orthogonal() {
    let mut storage = [ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 1))];
    let mut buffer = GlyphBuffer::new(&mut storage, 1).unwrap();
    buffer.get_mut(0).unwrap().set_unsafe_to_break(true);
    buffer.set_mask(0, GlyphMask::ALL).unwrap();
    assert!(buffer.get(0).unwrap().unsafe_to_break());
    assert_eq!(buffer.mask(0), Some(GlyphMask::ALL));

    buffer.get_mut(0).unwrap().set_unsafe_to_break(false);
    assert!(!buffer.get(0).unwrap().unsafe_to_break());
    assert_eq!(buffer.mask(0), Some(GlyphMask::ALL));

    buffer.get_mut(0).unwrap().set_unsafe_to_break(true);
    assert_eq!(buffer.finish(), 1);
    assert!(storage[0].unsafe_to_break());
    assert_eq!(crate::shaping_math::flags_get_mask(storage[0].flags), 0);
}
