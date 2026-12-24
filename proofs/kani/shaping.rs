use core::cell::Cell;

use crate::unicode::Script;

use super::{
    CaretStop, Direction, FlowPoint, FontAccessError, FontId, FontMetrics, GlyphId, GlyphSource,
    PositionError, PositionedGlyph, ShapeError, ShapeRequest, ShapedGlyph, ShapedRun,
    SimpleTypeface, TextRange, Typeface,
};

struct SymbolicSource {
    glyph_calls: Cell<usize>,
    kern_calls: Cell<usize>,
    has_kern: bool,
    advance_x: i32,
    kern_val: i32,
}

impl GlyphSource for SymbolicSource {
    fn id(&self) -> FontId {
        FontId::new(1)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics::default())
    }

    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
        self.glyph_calls.set(self.glyph_calls.get() + 1);
        Ok(Some(GlyphId::new(character as u16)))
    }

    fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
        Ok(FlowPoint {
            x: self.advance_x,
            y: 0,
        })
    }

    fn has_kerning(&self) -> bool {
        self.has_kern
    }

    fn kerning(&self, _left: GlyphId, _right: GlyphId) -> Result<i32, FontAccessError> {
        self.kern_calls.set(self.kern_calls.get() + 1);
        Ok(self.kern_val)
    }
}

fn check_simple_typeface_invariants(text: &str, cap: usize, direction: Direction) {
    let len = text.len();
    let has_kern: bool = kani::any();
    let advance_x: i32 = kani::any();
    let kern_val: i32 = kani::any();

    let source = SymbolicSource {
        glyph_calls: Cell::new(0),
        kern_calls: Cell::new(0),
        has_kern,
        advance_x,
        kern_val,
    };
    let face = SimpleTypeface::new(&source);
    let request = ShapeRequest::new(text, 0..len, direction, Script::Latin);

    let sentinel = ShapedGlyph::new(GlyphId::new(0xBEEF), TextRange::new(77, 88));
    let mut output = [sentinel; 3];

    match face.shape_into(&request, &mut output[..cap]) {
        Ok(count) => {
            assert!(count <= cap);
            if !has_kern {
                assert_eq!(source.kern_calls.get(), 0);
            }
            if count >= 2 && has_kern {
                assert!(advance_x.checked_add(kern_val).is_some());
            }
            for i in 0..3 {
                if i < count {
                    let glyph = output[i];
                    assert!(glyph.cluster.start < glyph.cluster.end);
                    assert!((glyph.cluster.end as usize) <= len);
                    assert!(text.is_char_boundary(glyph.cluster.start as usize));
                    assert!(text.is_char_boundary(glyph.cluster.end as usize));
                } else {
                    assert_eq!(output[i], sentinel);
                }
            }
        }
        Err(ShapeError::InsufficientCapacity { required }) => {
            assert!(required > cap);
            assert_eq!(source.glyph_calls.get(), 0);
            assert_eq!(source.kern_calls.get(), 0);
            for slot in &output {
                assert_eq!(*slot, sentinel);
            }
        }
        Err(ShapeError::CoordinateOverflow) => {
            assert!(has_kern);
            assert!(advance_x.checked_add(kern_val).is_none());
        }
        Err(ShapeError::UnsupportedCluster { offset }) => {
            assert!(offset < len);
            assert!(text.is_char_boundary(offset));
        }
        Err(_) => unreachable!("unexpected error from SymbolicSource"),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_simple_typeface_capacity_atomic_and_kerning_overflow() {
    let tag: u8 = kani::any();
    kani::assume(tag < 8);
    match tag {
        0 => check_simple_typeface_invariants("", 0, Direction::LeftToRight),
        1 => check_simple_typeface_invariants("a", 0, Direction::LeftToRight),
        2 => check_simple_typeface_invariants("ab", 1, Direction::LeftToRight),
        3 => check_simple_typeface_invariants("ab", 3, Direction::LeftToRight),
        4 => check_simple_typeface_invariants("ab", 2, Direction::RightToLeft),
        5 => check_simple_typeface_invariants("\r\n", 1, Direction::LeftToRight),
        6 => check_simple_typeface_invariants("a\r\n", 1, Direction::LeftToRight),
        _ => check_simple_typeface_invariants("a\r\n", 2, Direction::LeftToRight),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_simple_typeface_unicode_capacity_atomic_and_clusters() {
    let tag: u8 = kani::any();
    kani::assume(tag < 6);
    match tag {
        0 => check_simple_typeface_invariants("中", 0, Direction::LeftToRight),
        1 => check_simple_typeface_invariants("a中", 1, Direction::LeftToRight),
        2 => check_simple_typeface_invariants("a中", 3, Direction::LeftToRight),
        3 => check_simple_typeface_invariants("a中", 2, Direction::RightToLeft),
        4 => check_simple_typeface_invariants("a\u{0301}", 1, Direction::LeftToRight),
        _ => check_simple_typeface_invariants("👍", 2, Direction::LeftToRight),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_positioned_run_carets_single_and_two_pass_exact() {
    let len: usize = kani::any();
    kani::assume(len <= 3);
    let rtl: bool = kani::any();
    let bidi_level: u8 = if rtl { 1 } else { 0 };

    let run_start: u32 = kani::any();
    kani::assume(run_start <= 16);

    let mut logical_clusters = [TextRange::default(); 3];
    let mut cursor = run_start;
    for i in 0..len {
        let same_as_prev: bool = i > 0 && kani::any();
        if same_as_prev {
            logical_clusters[i] = logical_clusters[i - 1];
        } else {
            let delta: u32 = kani::any();
            kani::assume((1..=3).contains(&delta));
            logical_clusters[i] = TextRange::new(cursor, cursor + delta);
            cursor += delta;
        }
    }
    let run_end = cursor;

    let mut glyphs = [ShapedGlyph::default(); 3];
    for i in 0..len {
        let cluster = if rtl {
            logical_clusters[len - 1 - i]
        } else {
            logical_clusters[i]
        };
        let mut g = ShapedGlyph::new(GlyphId::new(i as u16 + 1), cluster);
        let adv: i32 = kani::any();
        kani::assume((0..=16).contains(&adv));
        g.advance = FlowPoint { x: adv, y: 0 };
        glyphs[i] = g;
    }

    let origin_x: i32 = kani::any();
    let origin_y: i32 = kani::any();
    kani::assume((-128..=128).contains(&origin_x) && (-128..=128).contains(&origin_y));
    let origin = FlowPoint {
        x: origin_x,
        y: origin_y,
    };

    let run = ShapedRun::new(
        FontId::new(1),
        TextRange::new(run_start, run_end),
        bidi_level,
        &glyphs[..len],
    );
    let mut pos_buf = [PositionedGlyph::default(); 3];
    let positioned = run.position_into(origin, &mut pos_buf[..len]).unwrap();

    // Guaranteed 1-pass fast path (`4 > 3 >= len`).
    let mut ample_buf = [CaretStop::default(); 4];
    let expected = positioned.carets_into(&mut ample_buf).unwrap();

    assert!(!expected.is_empty());
    assert!(expected.len() <= len + 1);
    for i in 1..expected.len() {
        assert_ne!(expected[i - 1].text_offset, expected[i].text_offset);
        assert!(expected[i - 1].position.x <= expected[i].position.x);
    }

    // Symbolic capacity exercising both 2-pass (`out_cap <= len`) and 1-pass (`out_cap > len`).
    let out_cap: usize = kani::any();
    kani::assume(out_cap <= 4);
    let sentinel = CaretStop {
        text_offset: 0xDEAD,
        position: FlowPoint { x: -999, y: -888 },
        bidi_level: 7,
    };
    let mut out_buf = [sentinel; 4];

    match positioned.carets_into(&mut out_buf[..out_cap]) {
        Ok(carets) => {
            assert!(out_cap >= expected.len());
            assert_eq!(carets, expected);
            let count = carets.len();
            for slot in &out_buf[count..] {
                assert_eq!(*slot, sentinel);
            }
        }
        Err(PositionError::InsufficientCapacity { required }) => {
            assert!(out_cap < expected.len());
            assert_eq!(required, expected.len());
            for slot in &out_buf {
                assert_eq!(*slot, sentinel);
            }
        }
        Err(PositionError::CoordinateOverflow) => {
            unreachable!("carets_into cannot overflow coordinates")
        }
    }
}
