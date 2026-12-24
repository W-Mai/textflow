//! Pure shaping bitplane, glyph-buffer replacement, and Arabic joining kernels shared with Verus proofs.

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Flag bit indicating a glyph cluster start is unsafe to break across lines.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const UNSAFE_TO_BREAK_BIT: u16 = 1;

/// Mask of public output flags retained after complex shaping finishes.
#[cfg(any(feature = "complex-shaping", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const OUTPUT_FLAGS_MASK: u16 = UNSAFE_TO_BREAK_BIT;

/// Bit shift of the 15-bit `GlyphMask` plane inside `ShapedGlyph::flags`.
#[cfg(any(feature = "complex-shaping", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const GLYPH_MASK_SHIFT: u32 = 1;

/// Full 15-bit `GlyphMask` value (`0x7FFF`).
#[cfg(any(feature = "complex-shaping", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const GLYPH_MASK_ALL: u16 = u16::MAX >> GLYPH_MASK_SHIFT;

/// Arabic joining class: non-joining.
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ARABIC_JOINING_NONE: u8 = 0;
/// Arabic joining class: right-joining (joins previous only).
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ARABIC_JOINING_RIGHT: u8 = 1;
/// Arabic joining class: dual-joining (joins previous and next).
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ARABIC_JOINING_DUAL: u8 = 2;
/// Arabic joining class: transparent mark (skipped for joining context).
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ARABIC_JOINING_TRANSPARENT: u8 = 3;

/// Arabic shaping mask bitplane values (within the 15-bit `GlyphMask` domain).
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ARABIC_MASK_NONE: u16 = 0;
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ARABIC_MASK_ISOL: u16 = 1 << 0;
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ARABIC_MASK_INIT: u16 = 1 << 1;
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ARABIC_MASK_MEDI: u16 = 1 << 2;
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ARABIC_MASK_FINA: u16 = 1 << 3;

/// Pure error classification returned by [`glyph_buffer_replace_plan`].
#[cfg(any(feature = "complex-shaping", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReplacePlanError {
    InvalidRange,
    InsufficientCapacity { required: usize },
}

/// Checked signed 32-bit addition used for kerning adjustments.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            match ret {
                Some(r) => {
                    i32::MIN as int <= (lhs as int) + (rhs as int)
                        && (lhs as int) + (rhs as int) <= i32::MAX as int
                        && r as int == (lhs as int) + (rhs as int)
                },
                None => {
                    (lhs as int) + (rhs as int) < i32::MIN as int
                        || (lhs as int) + (rhs as int) > i32::MAX as int
                },
            },
))]
pub(crate) const fn checked_add_i32(lhs: i32, rhs: i32) -> Option<i32> {
    lhs.checked_add(rhs)
}

/// Reads the `unsafe_to_break` bit from `ShapedGlyph::flags`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_flags_get_unsafe(flags),
))]
pub(crate) const fn flags_get_unsafe(flags: u16) -> bool {
    (flags & UNSAFE_TO_BREAK_BIT) != 0
}

/// Updates the `unsafe_to_break` bit in `ShapedGlyph::flags` without modifying mask bits.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_flags_set_unsafe(flags, unsafe_to_break),
            verus_proofs::spec_flags_get_unsafe(ret) == unsafe_to_break,
            verus_proofs::spec_flags_get_mask(ret) == verus_proofs::spec_flags_get_mask(flags),
))]
pub(crate) const fn flags_set_unsafe(flags: u16, unsafe_to_break: bool) -> u16 {
    let out = if unsafe_to_break {
        flags | UNSAFE_TO_BREAK_BIT
    } else {
        flags & !UNSAFE_TO_BREAK_BIT
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_flags_set_unsafe_props(flags, unsafe_to_break);
    }
    out
}

/// Reads the 15-bit `GlyphMask` plane from `ShapedGlyph::flags`.
#[cfg(any(feature = "complex-shaping", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_flags_get_mask(flags),
            ret <= GLYPH_MASK_ALL,
))]
pub(crate) const fn flags_get_mask(flags: u16) -> u16 {
    let out = (flags >> GLYPH_MASK_SHIFT) & GLYPH_MASK_ALL;
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_flags_get_mask_bound(flags);
    }
    out
}

/// Writes the 15-bit `GlyphMask` plane into `ShapedGlyph::flags` without modifying output flags.
#[cfg(any(feature = "complex-shaping", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_flags_set_mask(flags, mask_bits),
            verus_proofs::spec_flags_get_unsafe(ret) == verus_proofs::spec_flags_get_unsafe(flags),
            verus_proofs::spec_flags_get_mask(ret) == (mask_bits & GLYPH_MASK_ALL),
))]
pub(crate) const fn flags_set_mask(flags: u16, mask_bits: u16) -> u16 {
    let out = (flags & OUTPUT_FLAGS_MASK) | ((mask_bits & GLYPH_MASK_ALL) << GLYPH_MASK_SHIFT);
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_flags_set_mask_props(flags, mask_bits);
    }
    out
}

/// Clears transient shaping mask bits while preserving public output flags.
#[cfg(any(feature = "complex-shaping", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_flags_finish(flags),
            verus_proofs::spec_flags_get_unsafe(ret) == verus_proofs::spec_flags_get_unsafe(flags),
            verus_proofs::spec_flags_get_mask(ret) == 0u16,
))]
pub(crate) const fn flags_finish(flags: u16) -> u16 {
    let out = flags & OUTPUT_FLAGS_MASK;
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_flags_finish_props(flags);
    }
    out
}

/// Validates an in-place slice replacement `start..end` with `replacement_len` elements
/// in a buffer of active length `len` and capacity `cap`, returning the new active length.
///
/// When `Ok(new_len)` is returned:
/// - `start <= end <= len <= cap`
/// - `start + replacement_len + (len - end) == new_len <= cap`
/// - `copy_within(end..len, start + replacement_len)` and `start..start + replacement_len`
///   are strictly in-bounds without overflow.
#[cfg(any(feature = "complex-shaping", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            match ret {
                Ok(req) => {
                    start <= end && end <= len && len <= cap
                        && req <= cap
                        && (req as int) == (len as int) - ((end as int) - (start as int)) + (replacement_len as int)
                        && (start as int) + (replacement_len as int) <= req as int
                        && (start as int) + (replacement_len as int) + ((len as int) - (end as int)) == req as int
                },
                Err(ReplacePlanError::InvalidRange) => start > end || end > len || len > cap,
                Err(ReplacePlanError::InsufficientCapacity { required }) => {
                    let exact = (len as int) - ((end as int) - (start as int)) + (replacement_len as int);
                    start <= end && end <= len && len <= cap
                        && exact > cap as int
                        && ((exact <= usize::MAX as int && required as int == exact)
                            || (exact > usize::MAX as int && required == usize::MAX))
                },
            },
))]
pub(crate) const fn glyph_buffer_replace_plan(
    len: usize,
    cap: usize,
    start: usize,
    end: usize,
    replacement_len: usize,
) -> Result<usize, ReplacePlanError> {
    if start > end || end > len || len > cap {
        return Err(ReplacePlanError::InvalidRange);
    }
    let removed = end - start;
    let remaining = len - removed;
    let Some(required) = remaining.checked_add(replacement_len) else {
        return Err(ReplacePlanError::InsufficientCapacity {
            required: usize::MAX,
        });
    };
    if required > cap {
        return Err(ReplacePlanError::InsufficientCapacity { required });
    }
    Ok(required)
}

/// Classifies a Unicode scalar value into its Arabic joining class (`ARABIC_JOINING_*`).
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_arabic_joining_u32(v),
            ret <= ARABIC_JOINING_TRANSPARENT,
))]
pub(crate) const fn arabic_joining_u32(v: u32) -> u8 {
    if matches!(
        v,
        0x0610..=0x061A | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06ED | 0x08D3..=0x08FF
    ) {
        return ARABIC_JOINING_TRANSPARENT;
    }
    if matches!(
        v,
        0x0622..=0x0625
            | 0x0627
            | 0x0629
            | 0x062F..=0x0632
            | 0x0648
            | 0x0671..=0x0673
            | 0x0675..=0x0677
            | 0x0688..=0x0699
            | 0x06C0
            | 0x06C3..=0x06CB
            | 0x06CD
            | 0x06CF
            | 0x06D2..=0x06D3
    ) {
        return ARABIC_JOINING_RIGHT;
    }
    if matches!(
        v,
        0x0626
            | 0x0628
            | 0x062A..=0x062E
            | 0x0633..=0x063A
            | 0x0641..=0x0647
            | 0x0649..=0x064A
            | 0x066E..=0x066F
            | 0x0678..=0x0687
            | 0x069A..=0x06BF
            | 0x06CC
            | 0x06CE
            | 0x06D0..=0x06D1
            | 0x06FA..=0x06FC
    ) {
        return ARABIC_JOINING_DUAL;
    }
    ARABIC_JOINING_NONE
}

/// Returns `true` if `class` can join to the logical previous letter.
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == (class == ARABIC_JOINING_RIGHT || class == ARABIC_JOINING_DUAL),
))]
pub(crate) const fn arabic_joining_joins_previous(class: u8) -> bool {
    class == ARABIC_JOINING_RIGHT || class == ARABIC_JOINING_DUAL
}

/// Returns `true` if `class` can join to the logical next letter.
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == (class == ARABIC_JOINING_DUAL),
))]
pub(crate) const fn arabic_joining_joins_next(class: u8) -> bool {
    class == ARABIC_JOINING_DUAL
}

/// Computes the Arabic positional-form mask (`ARABIC_MASK_*`) for `class`
/// given whether the nearest non-transparent neighbors join across the boundary.
#[cfg(any(feature = "script-arabic", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_arabic_joining_mask(prev_joins_next, next_joins_prev, class),
            ret <= GLYPH_MASK_ALL,
            class == ARABIC_JOINING_TRANSPARENT ==> ret == ARABIC_MASK_NONE,
            class == ARABIC_JOINING_NONE ==> ret == ARABIC_MASK_ISOL,
            class == ARABIC_JOINING_RIGHT ==> (
                ret == (if prev_joins_next { ARABIC_MASK_FINA } else { ARABIC_MASK_ISOL })
            ),
            ret == ARABIC_MASK_NONE
                || ret == ARABIC_MASK_ISOL
                || ret == ARABIC_MASK_INIT
                || ret == ARABIC_MASK_MEDI
                || ret == ARABIC_MASK_FINA,
))]
pub(crate) const fn arabic_joining_mask(
    prev_joins_next: bool,
    next_joins_prev: bool,
    class: u8,
) -> u16 {
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_shaping_const_values();
    }
    if class == ARABIC_JOINING_TRANSPARENT {
        return ARABIC_MASK_NONE;
    }
    let joins_prev = prev_joins_next && arabic_joining_joins_previous(class);
    let joins_next = next_joins_prev && arabic_joining_joins_next(class);
    match (joins_prev, joins_next) {
        (false, false) => ARABIC_MASK_ISOL,
        (false, true) => ARABIC_MASK_INIT,
        (true, true) => ARABIC_MASK_MEDI,
        (true, false) => ARABIC_MASK_FINA,
    }
}

#[cfg(verus_keep_ghost)]
#[path = "../proofs/verus/shaping_math.rs"]
mod verus_proofs;
