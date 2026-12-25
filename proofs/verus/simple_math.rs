use vstd::prelude::*;

use super::{
    allows_simple_break_u32, cluster_spacing_i32, ellipsis_fit_step_i64,
    ellipsis_three_dot_advance_i32, hard_break_len_bytes, is_simple_cjk_wide_u32,
    is_simple_close_punct_u32, is_simple_open_punct_u32, is_simple_space_u32,
    is_simple_whitespace_u32, is_unsupported_simple_scalar_u32, range_add_safe_i32, EllipsisStep,
};
use crate::bidi_math::verus_proofs::spec_is_bidi_control;
use crate::unicode_math::verus_proofs::{
    spec_grapheme_class_u32, spec_is_extend_scalar, spec_script_reference,
};
use crate::unicode_math::{
    GraphemeClass, SCRIPT_ARABIC, SCRIPT_DEVANAGARI, SCRIPT_HEBREW, SCRIPT_THAI,
};

verus! {

pub open spec fn spec_is_unsupported_simple_scalar(v: u32) -> bool {
    if v < 0x80u32 {
        v == 0x0Bu32 || v == 0x0Cu32
    } else {
        v == 0x0085u32
            || v == 0x00ADu32
            || (0x0300u32 <= v && v <= 0x036Fu32)
            || (0x0483u32 <= v && v <= 0x0489u32)
            || (0x0590u32 <= v && v <= 0x109Fu32)
            || (0x1100u32 <= v && v <= 0x11FFu32)
            || (0x135Du32 <= v && v <= 0x135Fu32)
            || (0x1700u32 <= v && v <= 0x1C7Fu32)
            || (0x1CC0u32 <= v && v <= 0x1CFFu32)
            || (0x1DC0u32 <= v && v <= 0x1DFFu32)
            || (0x200Bu32 <= v && v <= 0x200Fu32)
            || (0x2028u32 <= v && v <= 0x202Eu32)
            || (0x2060u32 <= v && v <= 0x206Fu32)
            || (0x20D0u32 <= v && v <= 0x20FFu32)
            || (0x2CEFu32 <= v && v <= 0x2CF1u32)
            || v == 0x2D7Fu32
            || (0x2DE0u32 <= v && v <= 0x2DFFu32)
            || (0x302Au32 <= v && v <= 0x302Fu32)
            || (0x3099u32 <= v && v <= 0x309Au32)
            || (0xA66Fu32 <= v && v <= 0xA672u32)
            || (0xA674u32 <= v && v <= 0xA67Du32)
            || (0xA69Eu32 <= v && v <= 0xA69Fu32)
            || (0xA6F0u32 <= v && v <= 0xA6F1u32)
            || (0xA800u32 <= v && v <= 0xAAFFu32)
            || (0xABC0u32 <= v && v <= 0xABFFu32)
            || (0xD7B0u32 <= v && v <= 0xD7FFu32)
            || (0xFB1Du32 <= v && v <= 0xFDFFu32)
            || (0xFE00u32 <= v && v <= 0xFE0Fu32)
            || (0xFE20u32 <= v && v <= 0xFE2Fu32)
            || (0xFE70u32 <= v && v <= 0xFEFFu32)
            || (0xFFF9u32 <= v && v <= 0xFFFBu32)
            || (0x10800u32 <= v && v <= 0x11FFFu32)
            || (0x16100u32 <= v && v <= 0x1613Fu32)
            || (0x16AF0u32 <= v && v <= 0x16AF4u32)
            || (0x16B30u32 <= v && v <= 0x16B36u32)
            || (0x16D40u32 <= v && v <= 0x16D7Fu32)
            || v == 0x16F4Fu32
            || (0x16F8Fu32 <= v && v <= 0x16F92u32)
            || (0x1BCA0u32 <= v && v <= 0x1BCA3u32)
            || (0x1D165u32 <= v && v <= 0x1D1ADu32)
            || (0x1DA00u32 <= v && v <= 0x1DA8Bu32)
            || (0x1E000u32 <= v && v <= 0x1E02Fu32)
            || (0x1E800u32 <= v && v <= 0x1EEFFu32)
            || (0x1F1E6u32 <= v && v <= 0x1F1FFu32)
            || (0x1F3FBu32 <= v && v <= 0x1F3FFu32)
            || (0xE0000u32 <= v && v <= 0xE01EFu32)
    }
}

pub open spec fn spec_is_simple_space(v: u32) -> bool {
    v == 0x0020u32
        || v == 0x0009u32
        || v == 0x00A0u32
        || (0x2000u32 <= v && v <= 0x200Au32)
        || v == 0x3000u32
}

pub open spec fn spec_is_simple_whitespace(v: u32) -> bool {
    v == 0x0020u32
        || v == 0x0009u32
        || v == 0x00A0u32
        || v == 0x1680u32
        || (0x2000u32 <= v && v <= 0x200Au32)
        || v == 0x202Fu32
        || v == 0x205Fu32
        || v == 0x3000u32
}

pub open spec fn spec_is_simple_cjk_wide(v: u32) -> bool {
    (0x2E80u32 <= v && v <= 0x303Eu32)
        || (0x3040u32 <= v && v <= 0xA4CFu32)
        || (0xAC00u32 <= v && v <= 0xD7A3u32)
        || (0xF900u32 <= v && v <= 0xFAFFu32)
        || (0xFE10u32 <= v && v <= 0xFE19u32)
        || (0xFE30u32 <= v && v <= 0xFE6Fu32)
        || (0xFF00u32 <= v && v <= 0xFF60u32)
        || (0xFFE0u32 <= v && v <= 0xFFE6u32)
        || (0x20000u32 <= v && v <= 0x3FFFDu32)
}

pub open spec fn spec_is_simple_open_punct(v: u32) -> bool {
    v == 0x0028u32
        || v == 0x003Cu32
        || v == 0x005Bu32
        || v == 0x007Bu32
        || v == 0x2018u32
        || v == 0x201Cu32
        || v == 0x27E8u32
        || v == 0x2997u32
        || v == 0x3008u32
        || v == 0x300Au32
        || v == 0x300Cu32
        || v == 0x300Eu32
        || v == 0x3010u32
        || v == 0x3014u32
        || v == 0xFF08u32
}

pub open spec fn spec_is_simple_close_punct(v: u32) -> bool {
    v == 0x0021u32
        || v == 0x0029u32
        || v == 0x002Cu32
        || v == 0x002Eu32
        || v == 0x002Fu32
        || v == 0x003Au32
        || v == 0x003Bu32
        || v == 0x003Eu32
        || v == 0x003Fu32
        || v == 0x005Du32
        || v == 0x007Cu32
        || v == 0x007Du32
        || v == 0x00B7u32
        || v == 0x2014u32
        || v == 0x2019u32
        || v == 0x201Du32
        || v == 0x27E9u32
        || v == 0x2998u32
        || v == 0x3001u32
        || v == 0x3002u32
        || v == 0x3009u32
        || v == 0x300Bu32
        || v == 0x300Du32
        || v == 0x300Fu32
        || v == 0x3011u32
        || v == 0x3015u32
        || v == 0xFF01u32
        || v == 0xFF09u32
        || v == 0xFF0Cu32
        || v == 0xFF1Au32
        || v == 0xFF1Bu32
        || v == 0xFF1Fu32
        || v == 0xFF5Cu32
        || v == 0xFF5Eu32
}

pub open spec fn spec_allows_simple_break(prev: u32, next: u32) -> bool {
    if spec_is_simple_space(prev) {
        !spec_is_simple_space(next)
    } else if prev == 0x002Du32 || prev == 0x002Fu32 || prev == 0x2010u32 || prev == 0x2013u32 {
        true
    } else if prev < 0x80u32 && next < 0x80u32 {
        false
    } else {
        !spec_is_simple_open_punct(prev)
            && !spec_is_simple_close_punct(next)
            && (spec_is_simple_cjk_wide(prev) || spec_is_simple_cjk_wide(next))
    }
}

pub open spec fn spec_hard_break_len_bytes(bytes: Seq<u8>, pos: int) -> usize {
    if pos < 0 || pos >= bytes.len() {
        0usize
    } else if bytes[pos] == 10u8 {
        1usize
    } else if bytes[pos] == 13u8 {
        if pos + 1 < bytes.len() && bytes[pos + 1] == 10u8 {
            2usize
        } else {
            1usize
        }
    } else {
        0usize
    }
}

/// Theorem 1: Every UAX #9 explicit bidi control scalar is rejected by `textflow::simple`.
pub proof fn lemma_simple_rejects_all_bidi_controls(v: u32)
    requires
        spec_is_bidi_control(v),
    ensures
        spec_is_unsupported_simple_scalar(v),
{
}

/// Theorem 2: Every RTL or complex-script scalar recognized by `textflow` (Hebrew, Arabic,
/// Thai, Devanagari) is rejected by `textflow::simple`.
pub(crate) proof fn lemma_simple_rejects_all_rtl_and_complex_scripts(v: u32)
    requires
        spec_script_reference(v) == SCRIPT_HEBREW
            || spec_script_reference(v) == SCRIPT_ARABIC
            || spec_script_reference(v) == SCRIPT_THAI
            || spec_script_reference(v) == SCRIPT_DEVANAGARI,
    ensures
        spec_is_unsupported_simple_scalar(v),
{
}

/// Theorem 3: Every UAX #29 extend, ZWJ, regional indicator, prepend, spacing mark, or
/// decomposed Hangul Jamo (L/V/T) scalar is rejected by `textflow::simple`.
/// Hence every non-CRLF grapheme cluster in accepted input is a single Unicode scalar.
pub(crate) proof fn lemma_simple_rejects_all_multi_scalar_grapheme_triggers(v: u32)
    requires
        spec_is_extend_scalar(v)
            || match spec_grapheme_class_u32(v) {
                GraphemeClass::Extend
                | GraphemeClass::Zwj
                | GraphemeClass::Regional
                | GraphemeClass::Prepend
                | GraphemeClass::SpacingMark
                | GraphemeClass::L
                | GraphemeClass::V
                | GraphemeClass::T => true,
                _ => false,
            },
    ensures
        spec_is_unsupported_simple_scalar(v),
{
}

/// Theorem 4: All special fail-closed scalars (Unicode hard breaks, soft hyphen, invisible
/// formatters, variation selectors, emoji tags, skin-tone modifiers, keycap, decomposed
/// Hangul Jamo blocks, and Hebrew/Arabic Presentation Forms) are rejected.
pub proof fn lemma_simple_rejects_required_special_scalars(v: u32)
    requires
        v == 0x000Bu32
            || v == 0x000Cu32
            || v == 0x0085u32
            || v == 0x2028u32
            || v == 0x2029u32
            || v == 0x00ADu32
            || v == 0x034Fu32
            || v == 0x200Cu32
            || v == 0x200Du32
            || v == 0x2060u32
            || v == 0x20E3u32
            || (0x1100u32 <= v && v <= 0x11FFu32)
            || (0x135Du32 <= v && v <= 0x135Fu32)
            || (0x1CC0u32 <= v && v <= 0x1CFFu32)
            || (0x2CEFu32 <= v && v <= 0x2CF1u32)
            || v == 0x2D7Fu32
            || (0xA6F0u32 <= v && v <= 0xA6F1u32)
            || (0xA960u32 <= v && v <= 0xA97Fu32)
            || (0xD7B0u32 <= v && v <= 0xD7FFu32)
            || (0xFB1Du32 <= v && v <= 0xFDFFu32)
            || (0xFE00u32 <= v && v <= 0xFE0Fu32)
            || (0xFE70u32 <= v && v <= 0xFEFFu32)
            || (0x16100u32 <= v && v <= 0x1613Fu32)
            || (0x16AF0u32 <= v && v <= 0x16AF4u32)
            || (0x16B30u32 <= v && v <= 0x16B36u32)
            || (0x16D40u32 <= v && v <= 0x16D7Fu32)
            || v == 0x16F4Fu32
            || (0x16F8Fu32 <= v && v <= 0x16F92u32)
            || (0x1BCA0u32 <= v && v <= 0x1BCA3u32)
            || (0x1D165u32 <= v && v <= 0x1D1ADu32)
            || (0x1DA00u32 <= v && v <= 0x1DA8Bu32)
            || (0x1E000u32 <= v && v <= 0x1E02Fu32)
            || (0x1F1E6u32 <= v && v <= 0x1F1FFu32)
            || (0x1F3FBu32 <= v && v <= 0x1F3FFu32)
            || (0xE0020u32 <= v && v <= 0xE007Fu32)
            || (0xE0100u32 <= v && v <= 0xE01EFu32),
    ensures
        spec_is_unsupported_simple_scalar(v),
{
}

/// Theorem 5: Core LTR scripts and symbols (printable ASCII, LF/CR/TAB, Latin-1 letters,
/// Greek, base Cyrillic, CJK Unified Ideographs, precomposed Hangul Syllables, and ellipsis)
/// are never spuriously rejected.
pub proof fn lemma_simple_accepts_core_scripts(v: u32)
    requires
        (0x0020u32 <= v && v <= 0x007Eu32)
            || v == 0x0009u32
            || v == 0x000Au32
            || v == 0x000Du32
            || (0x00C0u32 <= v && v <= 0x00FFu32)
            || (0x0370u32 <= v && v <= 0x03FFu32)
            || (0x0400u32 <= v && v <= 0x0482u32)
            || (0x4E00u32 <= v && v <= 0x9FFFu32)
            || (0xAC00u32 <= v && v <= 0xD7A3u32)
            || v == 0x2026u32,
    ensures
        !spec_is_unsupported_simple_scalar(v),
{
}

/// Theorem 6: Adjacent CJK Han ideographs always allow an inter-character break, while
/// opening/closing punctuation prevents kinsoku violations.
pub proof fn lemma_simple_cjk_break_and_kinsoku(prev: u32, next: u32)
    ensures
        (0x4E00u32 <= prev && prev <= 0x9FFFu32 && 0x4E00u32 <= next && next <= 0x9FFFu32)
            ==> spec_allows_simple_break(prev, next),
        (spec_is_simple_open_punct(prev) && !spec_is_simple_space(prev))
            ==> !spec_allows_simple_break(prev, next),
        (spec_is_simple_close_punct(next)
            && !spec_is_simple_space(prev)
            && prev != 0x002Du32
            && prev != 0x002Fu32
            && prev != 0x2010u32
            && prev != 0x2013u32)
            ==> !spec_allows_simple_break(prev, next),
{
}

/// Theorem 7: If both endpoints of `[min_x, max_x]` stay in `i32` after adding `offset`,
/// every `x` in `[min_x, max_x]` stays in `i32` after adding `offset`.
pub proof fn lemma_range_add_safe_monotonic(min_x: i32, x: i32, max_x: i32, offset: i32)
    requires
        min_x <= x && x <= max_x,
        i32::MIN as int <= (min_x as int) + (offset as int),
        (min_x as int) + (offset as int) <= i32::MAX as int,
        i32::MIN as int <= (max_x as int) + (offset as int),
        (max_x as int) + (offset as int) <= i32::MAX as int,
    ensures
        i32::MIN as int <= (x as int) + (offset as int),
        (x as int) + (offset as int) <= i32::MAX as int,
{
}

/// Executable composition check for `simple_math` contracts.
pub(crate) fn verified_simple_math_contracts(
    v: u32,
    next: u32,
    bytes: &[u8],
    pos: usize,
    min_x: i32,
    max_x: i32,
    offset: i32,
    dot_adv: i32,
    dot_kern: i32,
    letter: i32,
    word: i32,
) {
    let _ = is_unsupported_simple_scalar_u32(v);
    let sp = is_simple_space_u32(v);
    let ws = is_simple_whitespace_u32(v);
    assert(sp ==> ws);
    let _ = is_simple_cjk_wide_u32(v);
    let _ = is_simple_open_punct_u32(v);
    let _ = is_simple_close_punct_u32(v);
    let _ = allows_simple_break_u32(v, next);
    let brk = hard_break_len_bytes(bytes, pos);
    assert(brk <= 2usize);
    let _ = cluster_spacing_i32(ws, letter, word);
    let _ = ellipsis_three_dot_advance_i32(dot_adv, dot_kern, letter);
    let step = ellipsis_fit_step_i64(0, dot_kern, 0, dot_adv, letter, dot_adv, Some(10));
    if let EllipsisStep::Fit(np) = step {
        assert((np as int) + (letter as int) + (dot_adv as int) <= 10int);
    }
    if min_x <= max_x {
        let safe = range_add_safe_i32(min_x, max_x, offset);
        if safe {
            assert(i32::MIN as int <= (min_x as int) + (offset as int));
            assert((max_x as int) + (offset as int) <= i32::MAX as int);
        }
    }
}

} // verus!
