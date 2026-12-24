use crate::shaping::{GlyphId, TextRange};
use crate::shaping_math::flags_get_mask;

use super::{GlyphBuffer, GlyphMask, ShapeError, ShapedGlyph};

#[kani::proof]
#[kani::unwind(3)]
fn proof_glyph_mask_and_unsafe_orthogonal() {
    let mut storage = [ShapedGlyph::new(GlyphId::new(1), TextRange::new(0, 1))];
    let mut buffer = GlyphBuffer::new(&mut storage, 1).unwrap();

    let raw_mask_a: u16 = kani::any();
    let raw_mask_b: u16 = kani::any();
    let unsafe_a: bool = kani::any();
    let unsafe_b: bool = kani::any();

    let mask_a = GlyphMask::new(raw_mask_a);
    let mask_b = GlyphMask::new(raw_mask_b);
    assert_eq!(mask_a.bits(), raw_mask_a & GlyphMask::ALL.bits());
    assert_eq!(mask_b.bits(), raw_mask_b & GlyphMask::ALL.bits());

    buffer.get_mut(0).unwrap().set_unsafe_to_break(unsafe_a);
    buffer.set_mask(0, mask_a).unwrap();
    assert_eq!(buffer.get(0).unwrap().unsafe_to_break(), unsafe_a);
    assert_eq!(buffer.mask(0), Some(mask_a));

    buffer.get_mut(0).unwrap().set_unsafe_to_break(unsafe_b);
    assert_eq!(buffer.get(0).unwrap().unsafe_to_break(), unsafe_b);
    assert_eq!(buffer.mask(0), Some(mask_a));

    buffer.set_mask(0, mask_b).unwrap();
    assert_eq!(buffer.get(0).unwrap().unsafe_to_break(), unsafe_b);
    assert_eq!(buffer.mask(0), Some(mask_b));

    let count = buffer.finish();
    assert_eq!(count, 1);
    assert_eq!(storage[0].unsafe_to_break(), unsafe_b);
    assert_eq!(flags_get_mask(storage[0].flags), 0);
}

fn check_replace_exact(
    cap: usize,
    len: usize,
    start: usize,
    end: usize,
    rep_len: usize,
    base_id: u16,
    rep_id: u16,
) {
    let mut storage = [ShapedGlyph::default(); 3];
    for i in 0..3 {
        storage[i] = if i < len {
            ShapedGlyph::new(
                GlyphId::new(base_id.wrapping_add(i as u16)),
                TextRange::new(i as u32, i as u32 + 1),
            )
        } else {
            ShapedGlyph::new(GlyphId::new(999), TextRange::new(90, 91))
        };
    }
    let before = storage;

    let mut replacements = [ShapedGlyph::default(); 3];
    for j in 0..rep_len {
        replacements[j] = ShapedGlyph::new(
            GlyphId::new(rep_id.wrapping_add(j as u16)),
            TextRange::new(50, 51),
        );
    }

    let mut buffer = GlyphBuffer::new(&mut storage[..cap], len).unwrap();
    match buffer.replace(start..end, &replacements[..rep_len]) {
        Ok(()) => {
            assert!(start <= end && end <= len);
            let expected_len = len - (end - start) + rep_len;
            assert!(expected_len <= cap);
            assert_eq!(buffer.len(), expected_len);

            let glyphs = buffer.glyphs();
            for i in 0..start {
                assert_eq!(glyphs[i], before[i]);
            }
            for j in 0..rep_len {
                assert_eq!(glyphs[start + j], replacements[j]);
            }
            let suffix_len = len - end;
            for k in 0..suffix_len {
                assert_eq!(glyphs[start + rep_len + k], before[end + k]);
            }
        }
        Err(ShapeError::InvalidGlyphRange) => {
            assert!(start > end || end > len);
            assert_eq!(buffer.len(), len);
            for i in 0..cap {
                assert_eq!(buffer.storage[i], before[i]);
            }
        }
        Err(ShapeError::InsufficientCapacity { required }) => {
            assert!(start <= end && end <= len);
            let expected_req = len - (end - start) + rep_len;
            assert!(expected_req > cap && required == expected_req);
            assert_eq!(buffer.len(), len);
            for i in 0..cap {
                assert_eq!(buffer.storage[i], before[i]);
            }
        }
        Err(_) => unreachable!("replace only returns InvalidGlyphRange or InsufficientCapacity"),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_glyph_buffer_replace_errors_and_in_place() {
    let cap: usize = kani::any();
    let len: usize = kani::any();
    let start: usize = kani::any();
    let end: usize = kani::any();
    let rep_len: usize = kani::any();
    kani::assume(cap <= 3 && len <= cap && start <= 4 && end <= 4 && rep_len <= 3);
    // Cover all invalid-range, insufficient-capacity, and equal-length in-place
    // cases symbolically (cases that reach `copy_within` byte memmove are verified
    // with exact unbounded memmove unwinding in `proof_glyph_buffer_replace_atomic_and_exact`).
    let reaches_copy_within = start <= end
        && end <= len
        && rep_len != (end - start)
        && (len - (end - start) + rep_len) <= cap;
    kani::assume(!reaches_copy_within);

    check_replace_exact(cap, len, start, end, rep_len, kani::any(), kani::any());
}

#[kani::proof]
fn proof_glyph_buffer_replace_atomic_and_exact() {
    let base_id: u16 = kani::any();
    let rep_id: u16 = kani::any();
    let tag: u8 = kani::any();
    kani::assume(tag < 10);
    // Exercises every `copy_within` shift direction (left/right), suffix count (0/1/2),
    // and boundary position with symbolic payloads and exact memmove unwinding.
    match tag {
        0 => check_replace_exact(2, 2, 0, 1, 0, base_id, rep_id), // delete prefix, shift left 1
        1 => check_replace_exact(3, 3, 0, 1, 0, base_id, rep_id), // delete prefix, shift left 2
        2 => check_replace_exact(3, 3, 0, 2, 1, base_id, rep_id), // shrink middle, shift left 1
        3 => check_replace_exact(3, 3, 1, 2, 0, base_id, rep_id), // delete middle, shift left 1
        4 => check_replace_exact(3, 1, 0, 0, 1, base_id, rep_id), // insert prefix, shift right 1
        5 => check_replace_exact(3, 2, 0, 0, 1, base_id, rep_id), // insert prefix, shift right 2
        6 => check_replace_exact(3, 2, 0, 1, 2, base_id, rep_id), // expand prefix, shift right 1
        7 => check_replace_exact(3, 2, 1, 1, 1, base_id, rep_id), // insert middle, shift right 1
        8 => check_replace_exact(3, 2, 1, 2, 0, base_id, rep_id), // delete tail, zero suffix
        _ => check_replace_exact(3, 1, 1, 1, 2, base_id, rep_id), // append tail, zero suffix
    }
}
