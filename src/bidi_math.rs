//! Pure bidirectional level and UAX #9 L2 span-reversal kernels shared with Verus proofs.

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Whether `v` is an explicit UAX #9 bidi control scalar rejected by the bounded resolver.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_bidi_control(v),
))]
#[inline]
pub(crate) const fn is_bidi_control_u32(v: u32) -> bool {
    matches!(
        v,
        0x061C | 0x200E..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069
    )
}

/// Resolved embedding level (`0`, `1`, or `2`) for a run under paragraph direction `base_rtl`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <= 2u8,
            ((ret & 1u8) == 1u8) == run_rtl,
            (!base_rtl && !run_rtl) ==> ret == 0u8,
            run_rtl ==> ret == 1u8,
            (base_rtl && !run_rtl) ==> ret == 2u8,
))]
#[inline]
pub(crate) const fn bidi_level_for(base_rtl: bool, run_rtl: bool) -> u8 {
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_level_0_1_2_parity();
    }
    match (base_rtl, run_rtl) {
        (false, false) => 0,
        (false, true) | (true, true) => 1,
        (true, false) => 2,
    }
}

/// Whether embedding `level` runs right-to-left (odd parity).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == ((level & 1u8) == 1u8),
))]
#[inline]
pub(crate) const fn is_rtl_level(level: u8) -> bool {
    level & 1 == 1
}

/// Returns `(min_odd, max_level)` over `levels` when at least one odd level is present,
/// or `None` when UAX #9 L2 requires no span reversals (pure Verus/test verification model).
#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            verus_proofs::spec_l2_level_bounds_post(levels@, ret),
))]
pub(crate) const fn l2_level_bounds(levels: &[u8]) -> Option<(u8, u8)> {
    let mut i = 0;
    let mut max_level = 0u8;
    let mut min_odd = 0u8;
    let mut has_odd = false;
    while i < levels.len() {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            i <= levels.len(),
            verus_proofs::spec_l2_loop_inv(levels, i, max_level, min_odd, has_odd),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(levels.len() - i);
        #[cfg(verus_keep_ghost_body)]
        let ghost_old_max = max_level;
        #[cfg(verus_keep_ghost_body)]
        let ghost_old_min_odd = min_odd;
        #[cfg(verus_keep_ghost_body)]
        let ghost_old_has_odd = has_odd;
        let level = levels[i];
        if level > max_level {
            max_level = level;
        }
        if is_rtl_level(level) && (!has_odd || level < min_odd) {
            min_odd = level;
            has_odd = true;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            verus_proofs::lemma_l2_step(
                levels,
                i,
                level,
                ghost_old_max,
                ghost_old_min_odd,
                ghost_old_has_odd,
                max_level,
                min_odd,
                has_odd,
            );
        }
        i += 1;
    }
    if has_odd {
        Some((min_odd, max_level))
    } else {
        None
    }
}

/// Finds the next maximal contiguous span `start..end` at or after `from` where every
/// entry satisfies `levels[k] >= target` (pure Verus/test verification model).
#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            verus_proofs::spec_next_level_span_post(levels@, from, target, ret),
))]
pub(crate) const fn next_level_span(
    levels: &[u8],
    from: usize,
    target: u8,
) -> Option<(usize, usize)> {
    let mut start = from;
    while start < levels.len() && levels[start] < target {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            from <= start,
            from > levels.len() || start <= levels.len(),
            verus_proofs::spec_all_lt_range(levels, from, start, target),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(if start <= levels.len() {
            levels.len() - start
        } else {
            0
        });
        start += 1;
    }
    if start >= levels.len() {
        return None;
    }
    let mut end = start + 1;
    while end < levels.len() && levels[end] >= target {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            from <= start,
            start < end,
            end <= levels.len(),
            verus_proofs::spec_all_lt_range(levels, from, start, target),
            verus_proofs::spec_all_ge_range(levels, start, end, target),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(levels.len() - end);
        end += 1;
    }
    Some((start, end))
}

/// Single-pass UTF-8 byte check proving that valid UTF-8 `bytes` contains neither an explicit
/// bidi-control scalar nor any right-to-left (`Hebrew` / `Arabic`) scalar.
///
/// Covers ASCII, Latin-1 (`·`, `°`, accented Latin), Greek, Cyrillic, Thai, Devanagari,
/// Hangul, Kana, CJK, emoji, box-drawing/Braille, and fullwidth punctuation (`0xEF 0xBC..=0xBF`)
/// without UTF-8 scalar decoding.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        requires
            bytes.len() <= isize::MAX as usize,
        ensures
            ret <==> verus_proofs::spec_utf8_bytes_ltr_safe(bytes@),
))]
pub(crate) const fn utf8_bytes_ltr_safe(bytes: &[u8]) -> bool {
    let mut i = 0;
    while i < bytes.len() {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            i <= bytes.len(),
            bytes.len() <= isize::MAX as usize,
            verus_proofs::spec_utf8_bytes_ltr_safe_prefix(bytes, i),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(bytes.len() - i);
        let b = bytes[i];
        if b < 0xD6 {
            i += 1;
            continue;
        }
        match b {
            // Hebrew (`U+0590..=U+05FF`: `0xD6..=0xD7`),
            // Arabic + ALM `U+061C` (`U+0600..=U+06FF`: `0xD8..=0xDB`),
            // Arabic Supplement (`U+0750..=U+077F`: `0xDD`).
            0xD6..=0xDB | 0xDD => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(!verus_proofs::spec_utf8_byte_at_safe(bytes@, i as int));
                }
                return false;
            }
            // Arabic Extended-A (`U+08A0..=U+08FF`: `0xE0 0xA2..=0xA3`).
            0xE0 if i + 1 >= bytes.len() || matches!(bytes[i + 1], 0xA2..=0xA3) => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(!verus_proofs::spec_utf8_byte_at_safe(bytes@, i as int));
                }
                return false;
            }
            // Explicit bidi controls in `U+200E..=U+200F` (`0xE2 0x80 0x8E..=0x8F`),
            // `U+202A..=U+202E` (`0xE2 0x80 0xAA..=0xAE`), and
            // `U+2066..=U+2069` (`0xE2 0x81 0xA6..=0xA9`).
            0xE2 => {
                if i + 2 >= bytes.len() {
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        assert(!verus_proofs::spec_utf8_byte_at_safe(bytes@, i as int));
                    }
                    return false;
                }
                let b1 = bytes[i + 1];
                let b2 = bytes[i + 2];
                if (b1 == 0x80 && matches!(b2, 0x8E..=0x8F | 0xAA..=0xAE))
                    || (b1 == 0x81 && matches!(b2, 0xA6..=0xA9))
                {
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        assert(!verus_proofs::spec_utf8_byte_at_safe(bytes@, i as int));
                    }
                    return false;
                }
            }
            // Arabic Presentation Forms-A/B (`U+FB50..=U+FDFF`: `0xEF 0xAD..=0xB7`,
            // `U+FE70..=U+FEFF`: `0xEF 0xB9..=0xBB`). Fullwidth forms start at `0xEF 0xBC`.
            0xEF if i + 1 >= bytes.len() || bytes[i + 1] < 0xBC => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(!verus_proofs::spec_utf8_byte_at_safe(bytes@, i as int));
                }
                return false;
            }
            _ => {}
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(verus_proofs::spec_utf8_byte_at_safe(bytes@, i as int));
        }
        i += 1;
    }
    true
}

#[cfg(verus_keep_ghost)]
#[path = "../proofs/verus/bidi_math.rs"]
pub(crate) mod verus_proofs;
