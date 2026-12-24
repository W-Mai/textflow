use vstd::prelude::*;

use super::{
    arabic_joining_mask, checked_add_i32, flags_finish, flags_get_mask, flags_get_unsafe,
    flags_set_mask, flags_set_unsafe, glyph_buffer_replace_plan, ARABIC_JOINING_DUAL,
    ARABIC_JOINING_NONE, ARABIC_JOINING_RIGHT, ARABIC_JOINING_TRANSPARENT, ARABIC_MASK_FINA,
    ARABIC_MASK_INIT, ARABIC_MASK_ISOL, ARABIC_MASK_MEDI, ARABIC_MASK_NONE, GLYPH_MASK_ALL,
    GLYPH_MASK_SHIFT, OUTPUT_FLAGS_MASK, UNSAFE_TO_BREAK_BIT,
};

verus! {

pub(crate) open spec fn spec_flags_get_unsafe(flags: u16) -> bool {
    (flags & UNSAFE_TO_BREAK_BIT) != 0u16
}

pub(crate) open spec fn spec_flags_set_unsafe(flags: u16, unsafe_to_break: bool) -> u16 {
    if unsafe_to_break {
        flags | UNSAFE_TO_BREAK_BIT
    } else {
        flags & !UNSAFE_TO_BREAK_BIT
    }
}

pub(crate) open spec fn spec_flags_get_mask(flags: u16) -> u16 {
    (flags >> GLYPH_MASK_SHIFT) & GLYPH_MASK_ALL
}

pub(crate) open spec fn spec_flags_set_mask(flags: u16, mask_bits: u16) -> u16 {
    (flags & OUTPUT_FLAGS_MASK) | ((mask_bits & GLYPH_MASK_ALL) << GLYPH_MASK_SHIFT)
}

pub(crate) open spec fn spec_flags_finish(flags: u16) -> u16 {
    flags & OUTPUT_FLAGS_MASK
}

pub(crate) open spec fn spec_arabic_joining_u32(v: u32) -> u8 {
    if (0x0610u32 <= v && v <= 0x061Au32)
        || (0x064Bu32 <= v && v <= 0x065Fu32)
        || v == 0x0670u32
        || (0x06D6u32 <= v && v <= 0x06EDu32)
        || (0x08D3u32 <= v && v <= 0x08FFu32)
    {
        ARABIC_JOINING_TRANSPARENT
    } else if (0x0622u32 <= v && v <= 0x0625u32)
        || v == 0x0627u32
        || v == 0x0629u32
        || (0x062Fu32 <= v && v <= 0x0632u32)
        || v == 0x0648u32
        || (0x0671u32 <= v && v <= 0x0673u32)
        || (0x0675u32 <= v && v <= 0x0677u32)
        || (0x0688u32 <= v && v <= 0x0699u32)
        || v == 0x06C0u32
        || (0x06C3u32 <= v && v <= 0x06CBu32)
        || v == 0x06CDu32
        || v == 0x06CFu32
        || (0x06D2u32 <= v && v <= 0x06D3u32)
    {
        ARABIC_JOINING_RIGHT
    } else if v == 0x0626u32
        || v == 0x0628u32
        || (0x062Au32 <= v && v <= 0x062Eu32)
        || (0x0633u32 <= v && v <= 0x063Au32)
        || (0x0641u32 <= v && v <= 0x0647u32)
        || (0x0649u32 <= v && v <= 0x064Au32)
        || (0x066Eu32 <= v && v <= 0x066Fu32)
        || (0x0678u32 <= v && v <= 0x0687u32)
        || (0x069Au32 <= v && v <= 0x06BFu32)
        || v == 0x06CCu32
        || v == 0x06CEu32
        || (0x06D0u32 <= v && v <= 0x06D1u32)
        || (0x06FAu32 <= v && v <= 0x06FCu32)
    {
        ARABIC_JOINING_DUAL
    } else {
        ARABIC_JOINING_NONE
    }
}

pub(crate) open spec fn spec_arabic_joining_mask(
    prev_joins_next: bool,
    next_joins_prev: bool,
    class: u8,
) -> u16 {
    if class == ARABIC_JOINING_TRANSPARENT {
        ARABIC_MASK_NONE
    } else {
        let joins_prev = prev_joins_next
            && (class == ARABIC_JOINING_RIGHT || class == ARABIC_JOINING_DUAL);
        let joins_next = next_joins_prev && (class == ARABIC_JOINING_DUAL);
        match (joins_prev, joins_next) {
            (false, false) => ARABIC_MASK_ISOL,
            (false, true) => ARABIC_MASK_INIT,
            (true, true) => ARABIC_MASK_MEDI,
            (true, false) => ARABIC_MASK_FINA,
        }
    }
}

pub(crate) proof fn lemma_shaping_const_values()
    ensures
        GLYPH_MASK_ALL == 0x7FFFu16,
        ARABIC_MASK_NONE == 0u16,
        ARABIC_MASK_ISOL == 1u16,
        ARABIC_MASK_INIT == 2u16,
        ARABIC_MASK_MEDI == 4u16,
        ARABIC_MASK_FINA == 8u16,
{
    assert(
        (u16::MAX >> 1u32) == 0x7FFFu16
            && (1u16 << 0u32) == 1u16
            && (1u16 << 1u32) == 2u16
            && (1u16 << 2u32) == 4u16
            && (1u16 << 3u32) == 8u16
    ) by (bit_vector);
}

pub(crate) proof fn lemma_flags_set_unsafe_props(flags: u16, unsafe_to_break: bool)
    ensures
        spec_flags_get_unsafe(spec_flags_set_unsafe(flags, unsafe_to_break)) == unsafe_to_break,
        spec_flags_get_mask(spec_flags_set_unsafe(flags, unsafe_to_break))
            == spec_flags_get_mask(flags),
{
    lemma_shaping_const_values();
    assert(
        ((((flags | 1u16) & 1u16) != 0u16)
            && ((((flags | 1u16) >> 1u32) & 0x7FFFu16) == ((flags >> 1u32) & 0x7FFFu16))
            && ((((flags & !1u16) & 1u16) == 0u16))
            && ((((flags & !1u16) >> 1u32) & 0x7FFFu16) == ((flags >> 1u32) & 0x7FFFu16)))
    ) by (bit_vector);
}

pub(crate) proof fn lemma_flags_get_mask_bound(flags: u16)
    ensures
        spec_flags_get_mask(flags) <= GLYPH_MASK_ALL,
{
    lemma_shaping_const_values();
    assert(((flags >> 1u32) & 0x7FFFu16) <= 0x7FFFu16) by (bit_vector);
}

pub(crate) proof fn lemma_flags_set_mask_props(flags: u16, mask_bits: u16)
    ensures
        spec_flags_get_unsafe(spec_flags_set_mask(flags, mask_bits))
            == spec_flags_get_unsafe(flags),
        spec_flags_get_mask(spec_flags_set_mask(flags, mask_bits)) == (mask_bits & GLYPH_MASK_ALL),
{
    lemma_shaping_const_values();
    assert({
        let out: u16 = (flags & 1u16) | ((mask_bits & 0x7FFFu16) << 1u32);
        ((out & 1u16) != 0u16) == ((flags & 1u16) != 0u16)
            && ((out >> 1u32) & 0x7FFFu16) == (mask_bits & 0x7FFFu16)
    }) by (bit_vector);
}

pub(crate) proof fn lemma_flags_finish_props(flags: u16)
    ensures
        spec_flags_get_unsafe(spec_flags_finish(flags)) == spec_flags_get_unsafe(flags),
        spec_flags_get_mask(spec_flags_finish(flags)) == 0u16,
{
    lemma_shaping_const_values();
    assert({
        let out: u16 = flags & 1u16;
        ((out & 1u16) != 0u16) == ((flags & 1u16) != 0u16)
            && ((out >> 1u32) & 0x7FFFu16) == 0u16
    }) by (bit_vector);
}

/// Complete bitplane orthogonality, commutativity, idempotence, and exact reconstruction
/// between the 1-bit `UNSAFE_TO_BREAK_BIT` plane and the 15-bit `GlyphMask` plane.
pub(crate) proof fn lemma_flags_bitplane_orthogonality(flags: u16, u: bool, m: u16)
    ensures
        spec_flags_set_mask(spec_flags_set_unsafe(flags, u), m)
            == spec_flags_set_unsafe(spec_flags_set_mask(flags, m), u),
        spec_flags_finish(spec_flags_finish(flags)) == spec_flags_finish(flags),
        spec_flags_set_mask(
            spec_flags_set_unsafe(0u16, spec_flags_get_unsafe(flags)),
            spec_flags_get_mask(flags),
        ) == flags,
{
    lemma_shaping_const_values();
    assert({
        let f_u1: u16 = flags | 1u16;
        let f_u0: u16 = flags & !1u16;
        let f_m: u16 = (flags & 1u16) | ((m & 0x7FFFu16) << 1u32);
        let um1: u16 = (f_u1 & 1u16) | ((m & 0x7FFFu16) << 1u32);
        let um0: u16 = (f_u0 & 1u16) | ((m & 0x7FFFu16) << 1u32);
        let mu1: u16 = f_m | 1u16;
        let mu0: u16 = f_m & !1u16;
        let fin1: u16 = flags & 1u16;
        let fin2: u16 = fin1 & 1u16;
        let u_bit: u16 = if (flags & 1u16) != 0u16 { 0u16 | 1u16 } else { 0u16 & !1u16 };
        let m_plane: u16 = (flags >> 1u32) & 0x7FFFu16;
        let rebuilt: u16 = (u_bit & 1u16) | ((m_plane & 0x7FFFu16) << 1u32);
        um1 == mu1 && um0 == mu0 && fin2 == fin1 && rebuilt == flags
    }) by (bit_vector);
}

/// The 4 Arabic joining form masks `{ISOL, INIT, MEDI, FINA}` are non-zero, pairwise disjoint,
/// and strictly contained inside `GLYPH_MASK_ALL` (`0x7FFF`).
pub(crate) proof fn lemma_arabic_masks_pairwise_disjoint()
    ensures
        ARABIC_MASK_ISOL != 0u16,
        ARABIC_MASK_INIT != 0u16,
        ARABIC_MASK_MEDI != 0u16,
        ARABIC_MASK_FINA != 0u16,
        (ARABIC_MASK_ISOL & ARABIC_MASK_INIT) == 0u16,
        (ARABIC_MASK_ISOL & ARABIC_MASK_MEDI) == 0u16,
        (ARABIC_MASK_ISOL & ARABIC_MASK_FINA) == 0u16,
        (ARABIC_MASK_INIT & ARABIC_MASK_MEDI) == 0u16,
        (ARABIC_MASK_INIT & ARABIC_MASK_FINA) == 0u16,
        (ARABIC_MASK_MEDI & ARABIC_MASK_FINA) == 0u16,
        (ARABIC_MASK_ISOL & !GLYPH_MASK_ALL) == 0u16,
        (ARABIC_MASK_INIT & !GLYPH_MASK_ALL) == 0u16,
        (ARABIC_MASK_MEDI & !GLYPH_MASK_ALL) == 0u16,
        (ARABIC_MASK_FINA & !GLYPH_MASK_ALL) == 0u16,
{
    lemma_shaping_const_values();
    assert(
        (1u16 & 2u16) == 0u16
            && (1u16 & 4u16) == 0u16
            && (1u16 & 8u16) == 0u16
            && (2u16 & 4u16) == 0u16
            && (2u16 & 8u16) == 0u16
            && (4u16 & 8u16) == 0u16
            && (1u16 & !0x7FFFu16) == 0u16
            && (2u16 & !0x7FFFu16) == 0u16
            && (4u16 & !0x7FFFu16) == 0u16
            && (8u16 & !0x7FFFu16) == 0u16
    ) by (bit_vector);
}

/// Transparent Arabic marks yield `ARABIC_MASK_NONE` (`0`); non-joining characters never join
/// (`ARABIC_MASK_ISOL`); right-joining never initiates (`ISOL` or `FINA` only); dual-joining
/// spans all 4 pairwise-disjoint joining forms.
pub(crate) proof fn lemma_arabic_joining_mask_classification(
    prev_joins_next: bool,
    next_joins_prev: bool,
    class: u8,
)
    ensures
        ({
            let m = spec_arabic_joining_mask(prev_joins_next, next_joins_prev, class);
            &&& (m & !GLYPH_MASK_ALL) == 0u16
            &&& (class == ARABIC_JOINING_TRANSPARENT ==> m == ARABIC_MASK_NONE)
            &&& (class == ARABIC_JOINING_NONE ==> m == ARABIC_MASK_ISOL)
            &&& (class == ARABIC_JOINING_RIGHT ==> (m == ARABIC_MASK_ISOL || m == ARABIC_MASK_FINA))
            &&& (class == ARABIC_JOINING_DUAL && !prev_joins_next && !next_joins_prev
                ==> m == ARABIC_MASK_ISOL)
            &&& (class == ARABIC_JOINING_DUAL && !prev_joins_next && next_joins_prev
                ==> m == ARABIC_MASK_INIT)
            &&& (class == ARABIC_JOINING_DUAL && prev_joins_next && next_joins_prev
                ==> m == ARABIC_MASK_MEDI)
            &&& (class == ARABIC_JOINING_DUAL && prev_joins_next && !next_joins_prev
                ==> m == ARABIC_MASK_FINA)
        }),
{
    lemma_shaping_const_values();
    lemma_arabic_masks_pairwise_disjoint();
    assert((0u16 & !0x7FFFu16) == 0u16) by (bit_vector);
}

/// Executable composition check over shaping bitplanes, replace plan, and Arabic masks.
pub(crate) fn verified_shaping_math_contracts(
    flags: u16,
    u: bool,
    m: u16,
    len: usize,
    cap: usize,
    start: usize,
    end: usize,
    replacement_len: usize,
) {
    let f1 = flags_set_mask(flags_set_unsafe(flags, u), m);
    let u1 = flags_get_unsafe(f1);
    let m1 = flags_get_mask(f1);
    assert(u1 == u);
    assert(m1 == (m & GLYPH_MASK_ALL));
    let f2 = flags_finish(f1);
    let u2 = flags_get_unsafe(f2);
    let m2 = flags_get_mask(f2);
    assert(u2 == u);
    assert(m2 == 0u16);

    if let Ok(new_len) = glyph_buffer_replace_plan(len, cap, start, end, replacement_len) {
        assert(start <= end && end <= len && len <= cap);
        assert(start + replacement_len <= new_len && new_len <= cap);
    }

    let _sum = checked_add_i32(10, -3);
    assert(_sum == Some(7i32));
    let m_trans = arabic_joining_mask(true, true, ARABIC_JOINING_TRANSPARENT);
    assert(m_trans == ARABIC_MASK_NONE);
}

} // verus!
