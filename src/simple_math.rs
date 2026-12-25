//! Pure scalar classification, break, and checked arithmetic kernels for
//! `textflow::simple`, shared with Verus proofs.

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Returns `true` if Unicode scalar `v` requires capabilities outside
/// `textflow::simple` (bidirectional reordering, complex script shaping,
/// multi-scalar grapheme composition, combining marks, invisible formatters,
/// or non-LF/CR Unicode hard breaks).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_unsupported_simple_scalar(v),
))]
#[inline]
pub(crate) const fn is_unsupported_simple_scalar_u32(v: u32) -> bool {
    if v < 0x80 {
        return v == 0x0B || v == 0x0C;
    }
    matches!(
        v,
        // Unicode hard breaks (NEL), soft hyphen
        0x0085
            | 0x00AD
            // Combining Diacritical Marks (includes CGJ U+034F)
            | 0x0300..=0x036F
            // Cyrillic combining marks
            | 0x0483..=0x0489
            // RTL scripts (Hebrew, Arabic, Syriac, Thaana, NKo, Samaritan, Mandaic;
            // includes ALM U+061C and Arabic/Syriac Prepend scalars) and
            // BMP Indic / Southeast Asian / Tibetan / Myanmar complex scripts
            | 0x0590..=0x109F
            // Decomposed Hangul Jamo (L/V/T)
            | 0x1100..=0x11FF
            // Ethiopic combining marks
            | 0x135D..=0x135F
            // Philippine, Khmer, Mongolian, Tai, Balinese, Sundanese, Batak, Lepcha,
            // Ol Chiki, and Combining Diacritical Marks Extended (U+1AB0..=U+1AFF)
            | 0x1700..=0x1C7F
            // Sundanese Supplement and Vedic Extensions
            | 0x1CC0..=0x1CFF
            // Combining Diacritical Marks Supplement
            | 0x1DC0..=0x1DFF
            // ZWSP, ZWNJ, ZWJ, LRM, RLM
            | 0x200B..=0x200F
            // Line/Paragraph Separators (U+2028..=U+2029) and Bidi embeddings/overrides
            | 0x2028..=0x202E
            // Word Joiner (U+2060), invisible formatters, and Bidi isolates (U+2066..=U+2069)
            | 0x2060..=0x206F
            // Combining Diacritical Marks for Symbols (includes Keycap U+20E3)
            | 0x20D0..=0x20FF
            // Coptic combining marks
            | 0x2CEF..=0x2CF1
            // Tifinagh Consonant Joiner
            | 0x2D7F
            // Cyrillic Extended-A combining letters
            | 0x2DE0..=0x2DFF
            // CJK combining tone marks and Kana combining voiced sound marks
            | 0x302A..=0x302F
            | 0x3099..=0x309A
            // Cyrillic Extended-B combining marks
            | 0xA66F..=0xA672
            | 0xA674..=0xA67D
            | 0xA69E..=0xA69F
            // Bamum combining marks
            | 0xA6F0..=0xA6F1
            // Indic/SEA extended scripts, Devanagari Extended (U+A8E0..=U+A8FF),
            // and Hangul Jamo Extended-A (U+A960..=U+A97F)
            | 0xA800..=0xAAFF
            // Meetei Mayek
            | 0xABC0..=0xABFF
            // Hangul Jamo Extended-B
            | 0xD7B0..=0xD7FF
            // Hebrew Presentation Forms and Arabic Presentation Forms-A
            | 0xFB1D..=0xFDFF
            // Variation Selectors
            | 0xFE00..=0xFE0F
            // Combining Half Marks
            | 0xFE20..=0xFE2F
            // Arabic Presentation Forms-B and BOM / ZWNBSP (U+FEFF)
            | 0xFE70..=0xFEFF
            // Interlinear annotation formatters
            | 0xFFF9..=0xFFFB
            // SMP RTL scripts and SMP Brahmic/Indic complex scripts
            | 0x10800..=0x11FFF
            // SMP complex scripts and combining marks (Gurung Khema, Bassa Vah, Pahawh Hmong,
            // Kirat Rai, Miao)
            | 0x16100..=0x1613F
            | 0x16AF0..=0x16AF4
            | 0x16B30..=0x16B36
            | 0x16D40..=0x16D7F
            | 0x16F4F
            | 0x16F8F..=0x16F92
            // Shorthand Format Controls
            | 0x1BCA0..=0x1BCA3
            // Musical Symbols combining marks and format controls
            | 0x1D165..=0x1D1AD
            // Sutton SignWriting combining marks
            | 0x1DA00..=0x1DA8B
            // Glagolitic Supplement combining letters
            | 0x1E000..=0x1E02F
            // SMP RTL scripts and Arabic Mathematical Alphabetic Symbols
            | 0x1E800..=0x1EEFF
            // Regional Indicator Symbols
            | 0x1F1E6..=0x1F1FF
            // Emoji Skin-Tone Modifiers
            | 0x1F3FB..=0x1F3FF
            // Tags (includes Emoji Tag chars U+E0020..=U+E007F) and Variation Selectors Supplement
            | 0xE0000..=0xE01EF
    )
}

/// Space characters that create a line-break opportunity at the end of a space run.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_simple_space(v),
))]
#[inline]
pub(crate) const fn is_simple_space_u32(v: u32) -> bool {
    matches!(v, 0x0020 | 0x0009 | 0x00A0 | 0x2000..=0x200A | 0x3000)
}

/// Non-hard-break Unicode `White_Space` scalars (for word spacing and ellipsis trimming).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_simple_whitespace(v),
            verus_proofs::spec_is_simple_space(v) ==> ret,
))]
#[inline]
pub(crate) const fn is_simple_whitespace_u32(v: u32) -> bool {
    matches!(
        v,
        0x0020 | 0x0009 | 0x00A0 | 0x1680 | 0x2000..=0x200A | 0x202F | 0x205F | 0x3000
    )
}

/// CJK, Kana, precomposed Hangul, and Fullwidth scalars that allow inter-character breaks.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_simple_cjk_wide(v),
))]
#[inline]
pub(crate) const fn is_simple_cjk_wide_u32(v: u32) -> bool {
    matches!(
        v,
        0x2E80..=0x303E
            | 0x3040..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x20000..=0x3FFFD
    )
}

/// Opening punctuation that prevents an inter-character CJK break immediately after it.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_simple_open_punct(v),
))]
#[inline]
pub(crate) const fn is_simple_open_punct_u32(v: u32) -> bool {
    matches!(
        v,
        0x0028
            | 0x003C
            | 0x005B
            | 0x007B
            | 0x2018
            | 0x201C
            | 0x27E8
            | 0x2997
            | 0x3008
            | 0x300A
            | 0x300C
            | 0x300E
            | 0x3010
            | 0x3014
            | 0xFF08
    )
}

/// Closing punctuation that prevents an inter-character CJK break immediately before it.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_simple_close_punct(v),
))]
#[inline]
pub(crate) const fn is_simple_close_punct_u32(v: u32) -> bool {
    matches!(
        v,
        0x0021
            | 0x0029
            | 0x002C
            | 0x002E
            | 0x002F
            | 0x003A
            | 0x003B
            | 0x003E
            | 0x003F
            | 0x005D
            | 0x007C
            | 0x007D
            | 0x00B7
            | 0x2014
            | 0x2019
            | 0x201D
            | 0x27E9
            | 0x2998
            | 0x3001
            | 0x3002
            | 0x3009
            | 0x300B
            | 0x300D
            | 0x300F
            | 0x3011
            | 0x3015
            | 0xFF01
            | 0xFF09
            | 0xFF0C
            | 0xFF1A
            | 0xFF1B
            | 0xFF1F
            | 0xFF5C
            | 0xFF5E
    )
}

/// Returns `true` when an optional line break is allowed between adjacent scalars `prev` and `next`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_allows_simple_break(prev, next),
            (verus_proofs::spec_is_simple_space(prev) && verus_proofs::spec_is_simple_space(next)) ==> !ret,
            (prev < 0x80u32 && next < 0x80u32 && !verus_proofs::spec_is_simple_space(prev) && prev != 0x002Du32 && prev != 0x002Fu32) ==> !ret,
))]
#[inline]
pub(crate) const fn allows_simple_break_u32(prev: u32, next: u32) -> bool {
    if is_simple_space_u32(prev) {
        return !is_simple_space_u32(next);
    }
    if matches!(prev, 0x002D | 0x002F | 0x2010 | 0x2013) {
        return true;
    }
    if prev < 0x80 && next < 0x80 {
        return false;
    }
    !is_simple_open_punct_u32(prev)
        && !is_simple_close_punct_u32(next)
        && (is_simple_cjk_wide_u32(prev) || is_simple_cjk_wide_u32(next))
}

/// Length in bytes (`0`, `1`, or `2`) of a normalized `\r\n`, `\n`, or `\r` hard break at `pos`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <= 2usize,
            pos >= bytes.len() ==> ret == 0usize,
            pos < bytes.len() ==> pos + ret <= bytes.len(),
            ret == verus_proofs::spec_hard_break_len_bytes(bytes@, pos as int),
))]
#[inline]
pub(crate) const fn hard_break_len_bytes(bytes: &[u8], pos: usize) -> usize {
    if pos >= bytes.len() {
        return 0;
    }
    let b = bytes[pos];
    if b == b'\n' {
        1
    } else if b == b'\r' {
        if bytes.len() - pos >= 2 && bytes[pos + 1] == b'\n' {
            2
        } else {
            1
        }
    } else {
        0
    }
}

/// Extra inline spacing after a single scalar (`letter + word` for whitespace, else `letter`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            match ret {
                Some(extra) => {
                    let expected = (letter as int) + (if is_whitespace { word as int } else { 0int });
                    i32::MIN as int <= expected && expected <= i32::MAX as int
                        && extra as int == expected
                },
                None => {
                    is_whitespace
                        && ((letter as int) + (word as int) < i32::MIN as int
                            || (letter as int) + (word as int) > i32::MAX as int)
                },
            },
))]
#[inline]
pub(crate) const fn cluster_spacing_i32(
    is_whitespace: bool,
    letter: i32,
    word: i32,
) -> Option<i32> {
    if is_whitespace {
        letter.checked_add(word)
    } else {
        Some(letter)
    }
}

/// Computes `(step, total)` for a three-dot `"..."` fallback ellipsis, where dots 0 and 1
/// each advance by `step = dot_advance + dot_kern + letter_spacing` and dot 2 advances by `dot_advance`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            match ret {
                Some((step, total)) => {
                    let s1 = (dot_advance as int) + (dot_kern as int);
                    let s = s1 + (letter_spacing as int);
                    let s2 = s + s;
                    let t = s2 + (dot_advance as int);
                    i32::MIN as int <= s1 && s1 <= i32::MAX as int
                        && i32::MIN as int <= s && s <= i32::MAX as int
                        && i32::MIN as int <= s2 && s2 <= i32::MAX as int
                        && i32::MIN as int <= t && t <= i32::MAX as int
                        && step as int == s
                        && total as int == t
                },
                None => {
                    let s1 = (dot_advance as int) + (dot_kern as int);
                    let s = s1 + (letter_spacing as int);
                    let s2 = s + s;
                    let t = s2 + (dot_advance as int);
                    s1 < i32::MIN as int || s1 > i32::MAX as int
                        || s < i32::MIN as int || s > i32::MAX as int
                        || s2 < i32::MIN as int || s2 > i32::MAX as int
                        || t < i32::MIN as int || t > i32::MAX as int
                },
            },
))]
#[inline]
pub(crate) const fn ellipsis_three_dot_advance_i32(
    dot_advance: i32,
    dot_kern: i32,
    letter_spacing: i32,
) -> Option<(i32, i32)> {
    let Some(kerned) = dot_advance.checked_add(dot_kern) else {
        return None;
    };
    let Some(step) = kerned.checked_add(letter_spacing) else {
        return None;
    };
    let Some(two_steps) = step.checked_add(step) else {
        return None;
    };
    let Some(total) = two_steps.checked_add(dot_advance) else {
        return None;
    };
    Some((step, total))
}

/// Outcome of evaluating one candidate character against an ellipsis width budget in `i64`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum EllipsisStep {
    /// Candidate fits within the width budget; updated prefix pen is valid `i32`.
    Fit(i32),
    /// Candidate exceeds an explicit `Some(target_width)` budget (stop without error).
    ExceedsWidth,
    /// Prefix or total width underflowed `i32::MIN` or overflowed `i32::MAX` without a target cap.
    Overflow,
}

/// Evaluates whether extending prefix `pen` by `(kern, prev_spacing, raw_adv)` plus trailing
/// `(ch_spacing, suffix_advance)` fits within `target_width`, avoiding spurious `i32` overflow
/// when an explicit width cap is exceeded.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            match ret {
                EllipsisStep::Fit(next_pen) => {
                    let np = (pen as int) + (kern as int) + (prev_spacing as int) + (raw_adv as int);
                    let total = np + (ch_spacing as int) + (suffix_advance as int);
                    i32::MIN as int <= np && np <= i32::MAX as int
                        && i32::MIN as int <= total && total <= i32::MAX as int
                        && next_pen as int == np
                        && match target_width {
                            Some(w) => total <= w as int,
                            None => true,
                        }
                },
                EllipsisStep::ExceedsWidth => {
                    let np = (pen as int) + (kern as int) + (prev_spacing as int) + (raw_adv as int);
                    let total = np + (ch_spacing as int) + (suffix_advance as int);
                    match target_width {
                        Some(w) => np >= i32::MIN as int && total >= i32::MIN as int && total > w as int,
                        None => false,
                    }
                },
                EllipsisStep::Overflow => {
                    let np = (pen as int) + (kern as int) + (prev_spacing as int) + (raw_adv as int);
                    let total = np + (ch_spacing as int) + (suffix_advance as int);
                    np < i32::MIN as int
                        || total < i32::MIN as int
                        || match target_width {
                            Some(w) => total <= w as int && np > i32::MAX as int,
                            None => np > i32::MAX as int || total > i32::MAX as int,
                        }
                },
            },
))]
#[inline]
pub(crate) const fn ellipsis_fit_step_i64(
    pen: i32,
    kern: i32,
    prev_spacing: i32,
    raw_adv: i32,
    ch_spacing: i32,
    suffix_advance: i32,
    target_width: Option<i32>,
) -> EllipsisStep {
    let next_pen = (pen as i64) + (kern as i64) + (prev_spacing as i64) + (raw_adv as i64);
    let total = next_pen + (ch_spacing as i64) + (suffix_advance as i64);
    if next_pen < i32::MIN as i64 || total < i32::MIN as i64 {
        return EllipsisStep::Overflow;
    }
    match target_width {
        Some(width) => {
            if total > width as i64 {
                EllipsisStep::ExceedsWidth
            } else if next_pen > i32::MAX as i64 {
                EllipsisStep::Overflow
            } else {
                EllipsisStep::Fit(next_pen as i32)
            }
        }
        None => {
            if next_pen > i32::MAX as i64 || total > i32::MAX as i64 {
                EllipsisStep::Overflow
            } else {
                EllipsisStep::Fit(next_pen as i32)
            }
        }
    }
}

/// Returns `true` iff adding `offset` to every `x` in `min_x..=max_x` stays within `i32`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        requires
            min_x <= max_x,
        ensures
            ret <==> (
                i32::MIN as int <= (min_x as int) + (offset as int)
                    && (min_x as int) + (offset as int) <= i32::MAX as int
                    && i32::MIN as int <= (max_x as int) + (offset as int)
                    && (max_x as int) + (offset as int) <= i32::MAX as int
            ),
))]
#[inline]
pub(crate) const fn range_add_safe_i32(min_x: i32, max_x: i32, offset: i32) -> bool {
    min_x.checked_add(offset).is_some() && max_x.checked_add(offset).is_some()
}

#[cfg(verus_keep_ghost)]
#[path = "../proofs/verus/simple_math.rs"]
pub(crate) mod verus_proofs;
