use vstd::prelude::*;

use super::{bidi_level_for, is_rtl_level, l2_level_bounds, next_level_span, utf8_bytes_ltr_safe};
use crate::unicode_math::{SCRIPT_ARABIC, SCRIPT_HEBREW};

verus! {

pub open spec fn spec_is_bidi_control(v: u32) -> bool {
    v == 0x061Cu32
        || (0x200Eu32 <= v && v <= 0x200Fu32)
        || (0x202Au32 <= v && v <= 0x202Eu32)
        || (0x2066u32 <= v && v <= 0x2069u32)
}

pub proof fn lemma_level_0_1_2_parity()
    ensures
        (0u8 & 1u8) == 0u8,
        (1u8 & 1u8) == 1u8,
        (2u8 & 1u8) == 0u8,
{
    assert((0u8 & 1u8) == 0u8 && (1u8 & 1u8) == 1u8 && (2u8 & 1u8) == 0u8) by (bit_vector);
}

pub proof fn lemma_l2_step(
    levels: &[u8],
    i: usize,
    level: u8,
    old_max: u8,
    old_min_odd: u8,
    old_has_odd: bool,
    new_max: u8,
    new_min_odd: u8,
    new_has_odd: bool,
)
    requires
        i < levels.len(),
        level == levels[i as int],
        spec_l2_loop_inv(levels, i, old_max, old_min_odd, old_has_odd),
        new_max == (if level > old_max { level } else { old_max }),
        new_min_odd == (if (level & 1u8) == 1u8 && (!old_has_odd || level < old_min_odd) {
            level
        } else {
            old_min_odd
        }),
        new_has_odd == (old_has_odd || (level & 1u8) == 1u8),
    ensures
        spec_l2_loop_inv(levels, (i + 1) as usize, new_max, new_min_odd, new_has_odd),
{
    if level > old_max {
        assert(levels[i as int] == new_max);
    } else if i == 0 {
        assert(level == 0u8 && new_max == 0u8 && levels[0] == new_max);
    } else {
        let k_max = choose|k: int| 0 <= k < i as int && levels[k] == old_max;
        assert(0 <= k_max < (i + 1) as int && levels[k_max] == new_max);
    }
    if (level & 1u8) == 1u8 {
        assert(0 <= (i as int) && (i as int) < (i + 1) as int && (levels[i as int] & 1u8) == 1u8);
        if !old_has_odd || level < old_min_odd {
            assert(levels[i as int] == new_min_odd);
        } else {
            let k_min = choose|k: int| 0 <= k < i as int && levels[k] == old_min_odd;
            assert(0 <= k_min < (i + 1) as int && levels[k_min] == new_min_odd);
        }
    } else if old_has_odd {
        let k_min = choose|k: int| 0 <= k < i as int && levels[k] == old_min_odd;
        assert(0 <= k_min < (i + 1) as int && levels[k_min] == new_min_odd);
        assert((levels[k_min] & 1u8) == 1u8);
    }
}

pub open spec fn spec_l2_loop_inv(
    levels: &[u8],
    i: usize,
    max_level: u8,
    min_odd: u8,
    has_odd: bool,
) -> bool {
    &&& (i == 0 ==> max_level == 0u8)
    &&& (forall|k: int| 0 <= k < i as int ==> #[trigger] levels[k] <= max_level)
    &&& (i > 0 ==> exists|k: int| 0 <= k < i as int && #[trigger] levels[k] == max_level)
    &&& (has_odd <==> exists|k: int| 0 <= k < i as int && (#[trigger] levels[k] & 1u8) == 1u8)
    &&& (has_odd ==> (min_odd & 1u8) == 1u8)
    &&& (has_odd ==> min_odd <= max_level)
    &&& (has_odd ==> exists|k: int| 0 <= k < i as int && #[trigger] levels[k] == min_odd)
    &&& (has_odd ==> forall|k: int|
        0 <= k < i as int && (#[trigger] levels[k] & 1u8) == 1u8 ==> min_odd <= levels[k])
}

pub open spec fn spec_l2_level_bounds_post(levels: Seq<u8>, ret: Option<(u8, u8)>) -> bool {
    match ret {
        Some((min_odd, max_lvl)) => {
            &&& (min_odd & 1u8) == 1u8
            &&& min_odd <= max_lvl
            &&& (exists|k: int| 0 <= k < levels.len() && #[trigger] levels[k] == min_odd)
            &&& (exists|k: int| 0 <= k < levels.len() && #[trigger] levels[k] == max_lvl)
            &&& (forall|k: int| 0 <= k < levels.len() ==> #[trigger] levels[k] <= max_lvl)
            &&& (forall|k: int|
                0 <= k < levels.len() && (#[trigger] levels[k] & 1u8) == 1u8
                    ==> min_odd <= levels[k])
        },
        None => forall|k: int| 0 <= k < levels.len() ==> (#[trigger] levels[k] & 1u8) != 1u8,
    }
}

pub open spec fn spec_all_lt_range(levels: &[u8], lo: usize, hi: usize, target: u8) -> bool {
    forall|k: int| lo as int <= k < hi as int ==> #[trigger] levels[k] < target
}

pub open spec fn spec_all_ge_range(levels: &[u8], lo: usize, hi: usize, target: u8) -> bool {
    forall|k: int| lo as int <= k < hi as int ==> #[trigger] levels[k] >= target
}

pub open spec fn spec_next_level_span_post(
    levels: Seq<u8>,
    from: usize,
    target: u8,
    ret: Option<(usize, usize)>,
) -> bool {
    match ret {
        Some((start, end)) => {
            &&& from <= start
            &&& start < end
            &&& end <= levels.len()
            &&& (forall|k: int| from as int <= k < start as int ==> #[trigger] levels[k] < target)
            &&& (forall|k: int| start as int <= k < end as int ==> #[trigger] levels[k] >= target)
            &&& (end == levels.len() || levels[end as int] < target)
        },
        None => forall|k: int| from as int <= k < levels.len() ==> #[trigger] levels[k] < target,
    }
}

pub open spec fn spec_utf8_byte_at_safe(bytes: Seq<u8>, i: int) -> bool {
    let b = bytes[i];
    if b < 0xD6u8 {
        true
    } else if (0xD6u8 <= b && b <= 0xDBu8) || b == 0xDDu8 {
        false
    } else if b == 0xE0u8 {
        i + 1 < bytes.len() && !(0xA2u8 <= bytes[i + 1] && bytes[i + 1] <= 0xA3u8)
    } else if b == 0xE2u8 {
        i + 2 < bytes.len()
            && !((bytes[i + 1] == 0x80u8
                && ((0x8Eu8 <= bytes[i + 2] && bytes[i + 2] <= 0x8Fu8)
                    || (0xAAu8 <= bytes[i + 2] && bytes[i + 2] <= 0xAEu8)))
                || (bytes[i + 1] == 0x81u8
                    && (0xA6u8 <= bytes[i + 2] && bytes[i + 2] <= 0xA9u8)))
    } else if b == 0xEFu8 {
        i + 1 < bytes.len() && bytes[i + 1] >= 0xBCu8
    } else {
        true
    }
}

pub open spec fn spec_utf8_bytes_ltr_safe_prefix(bytes: &[u8], limit: usize) -> bool {
    forall|k: int| 0 <= k < limit as int ==> #[trigger] spec_utf8_byte_at_safe(bytes@, k)
}

pub open spec fn spec_utf8_bytes_ltr_safe(bytes: Seq<u8>) -> bool {
    forall|k: int| 0 <= k < bytes.len() ==> #[trigger] spec_utf8_byte_at_safe(bytes, k)
}

/// For every ASCII (`< 0x80`), CJK/Han/Kana (`0x3000..=0x9FFF`), and Fullwidth (`0xFF00..=0xFFFF`)
/// scalar, there is neither an explicit UAX #9 bidi control nor Hebrew/Arabic script.
pub(crate) proof fn lemma_ltr_safe_ascii_and_cjk_no_rtl_or_control(v: u32)
    requires
        v < 0x80u32
            || (0x3000u32 <= v && v <= 0x9FFFu32)
            || (0xFF00u32 <= v && v <= 0xFFFFu32),
    ensures
        !spec_is_bidi_control(v),
        crate::unicode_math::verus_proofs::spec_script_reference(v) != SCRIPT_HEBREW,
        crate::unicode_math::verus_proofs::spec_script_reference(v) != SCRIPT_ARABIC,
{
}

/// Every Unicode scalar that is either an explicit bidi control or in the Hebrew/Arabic script
/// blocks has a valid UTF-8 encoding that is REJECTED by `spec_utf8_byte_at_safe`.
pub(crate) proof fn lemma_utf8_bytes_ltr_safe_sound_for_rtl_and_controls(v: u32)
    requires
        v <= 0x10FFFFu32,
        !(0xD800u32 <= v && v <= 0xDFFFu32),
        spec_is_bidi_control(v)
            || crate::unicode_math::verus_proofs::spec_script_reference(v) == SCRIPT_HEBREW
            || crate::unicode_math::verus_proofs::spec_script_reference(v) == SCRIPT_ARABIC,
    ensures
        // 2-byte UTF-8 scalars (U+0080..=U+07FF): lead byte is in 0xD6..=0xDB or 0xDD
        (0x0080u32 <= v && v <= 0x07FFu32 ==> {
            let b0 = (0xC0u32 | (v >> 6u32)) as u8;
            (0xD6u8 <= b0 && b0 <= 0xDBu8) || b0 == 0xDDu8
        }),
        // 3-byte UTF-8 scalars (U+0800..=U+FFFF): lead+continuation rejected by 0xE0 / 0xE2 / 0xEF arms
        (0x0800u32 <= v && v <= 0xFFFFu32 ==> {
            let b0 = (0xE0u32 | (v >> 12u32)) as u8;
            let b1 = (0x80u32 | ((v >> 6u32) & 0x3Fu32)) as u8;
            let b2 = (0x80u32 | (v & 0x3Fu32)) as u8;
            (b0 == 0xE0u8 && 0xA2u8 <= b1 && b1 <= 0xA3u8)
                || (b0 == 0xE2u8
                    && ((b1 == 0x80u8
                        && ((0x8Eu8 <= b2 && b2 <= 0x8Fu8) || (0xAAu8 <= b2 && b2 <= 0xAEu8)))
                        || (b1 == 0x81u8 && (0xA6u8 <= b2 && b2 <= 0xA9u8))))
                || (b0 == 0xEFu8 && b1 < 0xBCu8)
        }),
        // No 1-byte or 4-byte scalar is RTL or bidi control
        v >= 0x0590u32 && v <= 0xFEFFu32,
{
    assert(
        (0x0590u32 <= v && v <= 0x06FFu32)
            || (0x0750u32 <= v && v <= 0x077Fu32)
            || (0x08A0u32 <= v && v <= 0x08FFu32)
            || (0x200Eu32 <= v && v <= 0x200Fu32)
            || (0x202Au32 <= v && v <= 0x202Eu32)
            || (0x2066u32 <= v && v <= 0x2069u32)
            || (0xFB50u32 <= v && v <= 0xFDFFu32)
            || (0xFE70u32 <= v && v <= 0xFEFFu32)
    );
    if v <= 0x07FFu32 {
        assert({
            let b0: u8 = (0xC0u32 | (v >> 6u32)) as u8;
            ((0x0590u32 <= v && v <= 0x06FFu32) || (0x0750u32 <= v && v <= 0x077Fu32))
                ==> ((0xD6u8 <= b0 && b0 <= 0xDBu8) || b0 == 0xDDu8)
        }) by (bit_vector);
    } else {
        assert({
            let b0: u8 = (0xE0u32 | (v >> 12u32)) as u8;
            let b1: u8 = (0x80u32 | ((v >> 6u32) & 0x3Fu32)) as u8;
            let b2: u8 = (0x80u32 | (v & 0x3Fu32)) as u8;
            ((0x08A0u32 <= v && v <= 0x08FFu32)
                || (0x200Eu32 <= v && v <= 0x200Fu32)
                || (0x202Au32 <= v && v <= 0x202Eu32)
                || (0x2066u32 <= v && v <= 0x2069u32)
                || (0xFB50u32 <= v && v <= 0xFDFFu32)
                || (0xFE70u32 <= v && v <= 0xFEFFu32))
                ==> ((b0 == 0xE0u8 && 0xA2u8 <= b1 && b1 <= 0xA3u8)
                    || (b0 == 0xE2u8
                        && ((b1 == 0x80u8
                            && ((0x8Eu8 <= b2 && b2 <= 0x8Fu8) || (0xAAu8 <= b2 && b2 <= 0xAEu8)))
                            || (b1 == 0x81u8 && (0xA6u8 <= b2 && b2 <= 0xA9u8))))
                    || (b0 == 0xEFu8 && b1 < 0xBCu8))
        }) by (bit_vector);
    }
}

/// Executable composition check for parity, L2 bounds, and span progression.
pub(crate) fn verified_bidi_math_contracts(base_rtl: bool, run_rtl: bool, levels: &[u8], bytes: &[u8])
    requires
        bytes.len() <= isize::MAX as usize,
{
    let lvl = bidi_level_for(base_rtl, run_rtl);
    let is_rtl = is_rtl_level(lvl);
    assert(is_rtl == run_rtl);
    assert(lvl <= 2u8);

    if let Some((min_odd, max_lvl)) = l2_level_bounds(levels) {
        assert((min_odd & 1u8) == 1u8 && min_odd <= max_lvl);
        if let Some((start, end)) = next_level_span(levels, 0, min_odd) {
            assert(0 <= start && start < end && end <= levels.len());
        }
    }
    let _ = utf8_bytes_ltr_safe(bytes);
}

} // verus!
