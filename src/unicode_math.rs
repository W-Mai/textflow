//! Pure Unicode, grapheme, script, cell-width, and tab-stop kernels shared with Verus proofs.

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_COMMON: u8 = 0;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_INHERITED: u8 = 1;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_LATIN: u8 = 2;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_GREEK: u8 = 3;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_CYRILLIC: u8 = 4;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_HEBREW: u8 = 5;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_ARABIC: u8 = 6;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_THAI: u8 = 7;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_DEVANAGARI: u8 = 8;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_HAN: u8 = 9;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_HIRAGANA: u8 = 10;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_KATAKANA: u8 = 11;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_HANGUL: u8 = 12;
#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SCRIPT_UNKNOWN: u8 = 13;

/// Advance from inline pen offset `pen` to the next uniform tab stop (`step >= 1`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        requires
            step >= 1,
        ensures
            1 <= ret && ret <= step,
            ret as int == (step as int) - ((pen as int) % (step as int)),
            ((pen as int) + (ret as int)) % (step as int) == 0,
))]
#[inline]
pub(crate) const fn tab_advance_usize(step: usize, pen: usize) -> usize {
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_tab_advance_usize(step, pen);
    }
    step - (pen % step)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_extend_scalar(v),
))]
#[inline]
pub(crate) const fn is_extend_scalar_u32(v: u32) -> bool {
    matches!(
        v,
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06ED
            | 0x0900..=0x0902
            | 0x093A
            | 0x093C
            | 0x0941..=0x0948
            | 0x094D
            | 0x0951..=0x0957
            | 0x0E31
            | 0x0E34..=0x0E3A
            | 0x0E47..=0x0E4E
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0x1F3FB..=0x1F3FF
            | 0xE0020..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_devanagari_consonant_scalar(v),
))]
#[inline]
pub(crate) const fn is_devanagari_consonant_scalar_u32(v: u32) -> bool {
    matches!(v, 0x0915..=0x0939 | 0x0958..=0x095F | 0x0978..=0x097F)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_extended_pictographic_scalar(v),
))]
#[inline]
pub(crate) const fn is_extended_pictographic_scalar_u32(v: u32) -> bool {
    matches!(
        v,
        0x00A9
            | 0x00AE
            | 0x203C
            | 0x2049
            | 0x2122
            | 0x2139
            | 0x2194..=0x21AA
            | 0x231A..=0x231B
            | 0x2328
            | 0x23CF
            | 0x23E9..=0x23FA
            | 0x24C2
            | 0x25AA..=0x25FE
            | 0x2600..=0x27BF
            | 0x2934..=0x2935
            | 0x2B05..=0x2B55
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
            // Exclude Emoji Skin-Tone Modifiers (`0x1F3FB..=0x1F3FF`), which are `Extend`.
            | 0x1F000..=0x1F3FA
            | 0x1F400..=0x1FAFF
    )
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_box_or_braille_scalar(v),
))]
#[inline]
pub(crate) const fn is_box_or_braille_scalar_u32(v: u32) -> bool {
    matches!(v, 0x2500..=0x259F | 0x2800..=0x28FF)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_zero_width_scalar(v),
))]
#[inline]
pub(crate) const fn is_zero_width_scalar_u32(v: u32) -> bool {
    matches!(
        v,
        0x0000..=0x001F
            | 0x007F..=0x009F
            | 0x00AD
            | 0x034F
            | 0x1160..=0x11FF
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0xFEFF
            | 0xE0000..=0xE01EF
    ) || is_extend_scalar_u32(v)
}

/// East Asian Wide / Fullwidth scalars excluding Emoji (`ExtendedPictographic`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_wide_non_emoji_scalar(v),
))]
#[inline]
pub(crate) const fn is_wide_non_emoji_scalar_u32(v: u32) -> bool {
    matches!(
        v,
        0x1100..=0x115F
            | 0x2329..=0x232A
            | 0x2E80..=0x303E
            | 0x3040..=0xA4CF
            | 0xA960..=0xA97C
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x16FE0..=0x16FE4
            | 0x17000..=0x187F7
            | 0x18800..=0x18CD5
            | 0x1B000..=0x1B122
            | 0x1B150..=0x1B152
            | 0x1B164..=0x1B167
            | 0x1B170..=0x1B2FB
            | 0x20000..=0x3FFFD
    )
}

/// Unicode `Emoji_Presentation=Yes` scalars (default 2-column emoji even without VS16).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_emoji_presentation_scalar(v),
))]
#[inline]
pub(crate) const fn is_emoji_presentation_scalar_u32(v: u32) -> bool {
    matches!(
        v,
        0x231A..=0x231B
            | 0x23E9..=0x23EC
            | 0x23F0
            | 0x23F3
            | 0x25FD..=0x25FE
            | 0x2614..=0x2615
            | 0x2648..=0x2653
            | 0x267F
            | 0x2693
            | 0x26A1
            | 0x26AA..=0x26AB
            | 0x26BD..=0x26BE
            | 0x26C4..=0x26C5
            | 0x26CE
            | 0x26D4
            | 0x26EA
            | 0x26F2..=0x26F3
            | 0x26F5
            | 0x26FA
            | 0x26FD
            | 0x2705
            | 0x270A..=0x270B
            | 0x2728
            | 0x274C
            | 0x274E
            | 0x2753..=0x2755
            | 0x2757
            | 0x2795..=0x2797
            | 0x27B0
            | 0x27BF
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
            | 0x1F004
            | 0x1F0CF
            | 0x1F18E
            | 0x1F191..=0x1F19A
            | 0x1F201
            | 0x1F21A
            | 0x1F22F
            | 0x1F232..=0x1F236
            | 0x1F238..=0x1F23A
            | 0x1F250..=0x1F251
            | 0x1F300..=0x1F3FA
            | 0x1F400..=0x1F6FF
            | 0x1F7E0..=0x1F7EB
            | 0x1F7F0
            | 0x1F900..=0x1FAFF
    )
}

/// Common East Asian Ambiguous symbols (explicitly excluding Box-Drawing & Braille).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_ambiguous_scalar(v),
))]
#[inline]
pub(crate) const fn is_ambiguous_scalar_u32(v: u32) -> bool {
    if is_box_or_braille_scalar_u32(v) {
        return false;
    }
    matches!(
        v,
        0x00A1
            | 0x00A4
            | 0x00A7..=0x00A8
            | 0x00AA
            | 0x00AE
            | 0x00B0..=0x00B4
            | 0x00B6..=0x00BA
            | 0x00BC..=0x00BF
            | 0x00D7
            | 0x00F7
            | 0x2010
            | 0x2013..=0x2016
            | 0x2018..=0x2019
            | 0x201C..=0x201D
            | 0x2020..=0x2022
            | 0x2024..=0x2027
            | 0x2030
            | 0x2032..=0x2033
            | 0x2035
            | 0x203B
            | 0x203E
            | 0x2103
            | 0x2105
            | 0x2109
            | 0x2113
            | 0x2116
            | 0x2121..=0x2122
            | 0x212B
            | 0x2153..=0x2154
            | 0x215B..=0x215E
            | 0x2160..=0x216B
            | 0x2170..=0x2179
            | 0x2190..=0x2199
            | 0x21B8..=0x21B9
            | 0x21D2
            | 0x21D4
            | 0x21E7
            | 0x2200
            | 0x2202..=0x2203
            | 0x2207..=0x2208
            | 0x220B
            | 0x220F
            | 0x2211
            | 0x2215
            | 0x221A
            | 0x221D..=0x2220
            | 0x2223
            | 0x2225
            | 0x2227..=0x222C
            | 0x222E
            | 0x2234..=0x2237
            | 0x223C..=0x223D
            | 0x2248
            | 0x224C
            | 0x2252
            | 0x2260..=0x2261
            | 0x2264..=0x2267
            | 0x226A..=0x226B
            | 0x226E..=0x226F
            | 0x2282..=0x2283
            | 0x2286..=0x2287
            | 0x2295
            | 0x2299
            | 0x22A5
            | 0x22BF
            | 0x2312
            | 0x2460..=0x24E9
            | 0x24EB..=0x24FF
            | 0x25A0..=0x25A1
            | 0x25A3..=0x25A9
            | 0x25B2..=0x25B3
            | 0x25B6..=0x25B7
            | 0x25BC..=0x25BD
            | 0x25C0..=0x25C1
            | 0x25C6..=0x25C8
            | 0x25CB
            | 0x25CE..=0x25D1
            | 0x25E2..=0x25E5
            | 0x25EF
            | 0x2605..=0x2606
            | 0x2609
            | 0x260E..=0x260F
            | 0x261C
            | 0x261E
            | 0x2640
            | 0x2642
            | 0x2660..=0x2661
            | 0x2663..=0x2665
            | 0x2667..=0x266A
            | 0x266C..=0x266D
            | 0x266F
            | 0x273D
            | 0x2776..=0x277F
            | 0xFFFD
    )
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_open_punctuation_scalar(v),
))]
#[inline]
pub(crate) const fn is_open_punctuation_scalar_u32(v: u32) -> bool {
    matches!(
        v,
        0x0028 // '('
            | 0x003C // '<'
            | 0x005B // '['
            | 0x007B // '{'
            | 0x2018 // '‘'
            | 0x201C // '“'
            | 0x27E8 // '⟨'
            | 0x2997 // '⦗'
            | 0x3008 // '〈'
            | 0x300A // '《'
            | 0x300C // '「'
            | 0x300E // '『'
            | 0x3010 // '【'
            | 0x3014 // '〔'
            | 0xFF08 // '（'
    )
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_close_punctuation_scalar(v),
))]
#[inline]
pub(crate) const fn is_close_punctuation_scalar_u32(v: u32) -> bool {
    matches!(
        v,
        0x0021 // '!'
            | 0x0029 // ')'
            | 0x002C // ','
            | 0x002E // '.'
            | 0x002F // '/'
            | 0x003A // ':'
            | 0x003B // ';'
            | 0x003E // '>'
            | 0x003F // '?'
            | 0x005D // ']'
            | 0x007C // '|'
            | 0x007D // '}'
            | 0x00B7 // '·'
            | 0x2014 // '—'
            | 0x2019 // '’'
            | 0x201D // '”'
            | 0x27E9 // '⟩'
            | 0x2998 // '⦘'
            | 0x3001 // '、'
            | 0x3002 // '。'
            | 0x3009 // '〉'
            | 0x300B // '》'
            | 0x300D // '」'
            | 0x300F // '』'
            | 0x3011 // '】'
            | 0x3015 // '〕'
            | 0xFF01 // '！'
            | 0xFF09 // '）'
            | 0xFF0C // '，'
            | 0xFF1A // '：'
            | 0xFF1B // '；'
            | 0xFF1F // '？'
            | 0xFF5C // '｜'
            | 0xFF5E // '～'
    )
}

/// Whether a single scalar has narrow-policy cell width 2, decoupled from `AmbiguousWidth`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_is_wide_single_scalar(v),
))]
#[inline]
pub(crate) const fn is_wide_single_scalar_u32(v: u32) -> bool {
    is_wide_non_emoji_scalar_u32(v)
        || is_emoji_presentation_scalar_u32(v)
        || matches!(v, 0x1F1E6..=0x1F1FF)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GraphemeClass {
    Other = 0,
    Cr = 1,
    Lf = 2,
    Control = 3,
    Extend = 4,
    Zwj = 5,
    Regional = 6,
    Prepend = 7,
    SpacingMark = 8,
    L = 9,
    V = 10,
    T = 11,
    Lv = 12,
    Lvt = 13,
    ExtendedPictographic = 14,
}

/// Verus/test-only byte-tag decoding model for [`GraphemeClass`].
#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_grapheme_class_from_u8(raw),
))]
#[inline]
pub(crate) const fn grapheme_class_from_u8(raw: u8) -> GraphemeClass {
    match raw {
        1 => GraphemeClass::Cr,
        2 => GraphemeClass::Lf,
        3 => GraphemeClass::Control,
        4 => GraphemeClass::Extend,
        5 => GraphemeClass::Zwj,
        6 => GraphemeClass::Regional,
        7 => GraphemeClass::Prepend,
        8 => GraphemeClass::SpacingMark,
        9 => GraphemeClass::L,
        10 => GraphemeClass::V,
        11 => GraphemeClass::T,
        12 => GraphemeClass::Lv,
        13 => GraphemeClass::Lvt,
        14 => GraphemeClass::ExtendedPictographic,
        _ => GraphemeClass::Other,
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_grapheme_class_u32(value),
))]
#[inline]
pub(crate) const fn grapheme_class_u32(value: u32) -> GraphemeClass {
    match value {
        0x0020..=0x007E => GraphemeClass::Other,
        0x000D => GraphemeClass::Cr,
        0x000A => GraphemeClass::Lf,
        0x0000..=0x001F | 0x007F..=0x009F => GraphemeClass::Control,
        0x200D => GraphemeClass::Zwj,
        0x1F1E6..=0x1F1FF => GraphemeClass::Regional,
        0x0600..=0x0605 | 0x06DD | 0x070F | 0x08E2 => GraphemeClass::Prepend,
        0x0903 | 0x093B..=0x0940 | 0x0949..=0x094C | 0x0982..=0x0983 => GraphemeClass::SpacingMark,
        0x1100..=0x115F | 0xA960..=0xA97C => GraphemeClass::L,
        0x1160..=0x11A7 | 0xD7B0..=0xD7C6 => GraphemeClass::V,
        0x11A8..=0x11FF | 0xD7CB..=0xD7FB => GraphemeClass::T,
        0xAC00..=0xD7A3 if (value - 0xAC00) % 28 == 0 => GraphemeClass::Lv,
        0xAC00..=0xD7A3 => GraphemeClass::Lvt,
        // Check `is_extend_scalar_u32` BEFORE `ExtendedPictographic` so Emoji Skin-Tone
        // Modifiers (`0x1F3FB..=0x1F3FF`) are never shadowed.
        _ if is_extend_scalar_u32(value) => GraphemeClass::Extend,
        _ if is_extended_pictographic_scalar_u32(value) => GraphemeClass::ExtendedPictographic,
        _ => GraphemeClass::Other,
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_grapheme_break(previous, next, regional_count),
))]
#[inline]
pub(crate) const fn grapheme_break(
    previous: GraphemeClass,
    next: GraphemeClass,
    regional_count: usize,
) -> bool {
    if matches!((previous, next), (GraphemeClass::Cr, GraphemeClass::Lf)) {
        return false;
    }
    if matches!(
        previous,
        GraphemeClass::Cr | GraphemeClass::Lf | GraphemeClass::Control
    ) || matches!(
        next,
        GraphemeClass::Cr | GraphemeClass::Lf | GraphemeClass::Control
    ) {
        return true;
    }
    if matches!(
        (previous, next),
        (
            GraphemeClass::L,
            GraphemeClass::L | GraphemeClass::V | GraphemeClass::Lv | GraphemeClass::Lvt
        ) | (
            GraphemeClass::Lv | GraphemeClass::V,
            GraphemeClass::V | GraphemeClass::T
        ) | (GraphemeClass::Lvt | GraphemeClass::T, GraphemeClass::T)
    ) {
        return false;
    }
    if matches!(
        next,
        GraphemeClass::Extend | GraphemeClass::Zwj | GraphemeClass::SpacingMark
    ) || matches!(previous, GraphemeClass::Prepend)
        || matches!(
            (previous, next),
            (GraphemeClass::Zwj, GraphemeClass::ExtendedPictographic)
        )
    {
        return false;
    }
    !(matches!(
        (previous, next),
        (GraphemeClass::Regional, GraphemeClass::Regional)
    ) && regional_count % 2 == 1)
}

/// Verus/test-only byte-tag wrapper for [`grapheme_break`].
#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_grapheme_break(
                verus_proofs::spec_grapheme_class_from_u8(previous),
                verus_proofs::spec_grapheme_class_from_u8(next),
                regional_count,
            ),
))]
#[inline]
pub(crate) const fn grapheme_break_u8(previous: u8, next: u8, regional_count: usize) -> bool {
    grapheme_break(
        grapheme_class_from_u8(previous),
        grapheme_class_from_u8(next),
        regional_count,
    )
}

#[cfg(any(feature = "unicode", verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_script_u32(value),
            ret == verus_proofs::spec_script_reference(value),
))]
#[inline]
pub(crate) const fn script_u32(value: u32) -> u8 {
    // No `is_extend_scalar_u32` scalar lies below `0x0300`, so ASCII, Latin-1, and
    // Latin Extended-A/B bypass the 26-arm extend check completely.
    if value < 0x0300 {
        return match value {
            0x0041..=0x005A | 0x0061..=0x007A | 0x00C0..=0x024F => SCRIPT_LATIN,
            0x0000..=0x00BF => SCRIPT_COMMON,
            _ => SCRIPT_UNKNOWN,
        };
    }
    if matches!(value, 0x4E00..=0x9FFF | 0x3400..=0x4DBF) {
        return SCRIPT_HAN;
    }
    match value {
        _ if is_extend_scalar_u32(value) => SCRIPT_INHERITED,
        0x1E00..=0x1EFF => SCRIPT_LATIN,
        0x0370..=0x03FF | 0x1F00..=0x1FFF => SCRIPT_GREEK,
        0x0400..=0x052F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => SCRIPT_CYRILLIC,
        0x0590..=0x05FF => SCRIPT_HEBREW,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => {
            SCRIPT_ARABIC
        }
        0x0E00..=0x0E7F => SCRIPT_THAI,
        0x0900..=0x097F | 0xA8E0..=0xA8FF => SCRIPT_DEVANAGARI,
        0x3040..=0x309F => SCRIPT_HIRAGANA,
        0x30A0..=0x30FF | 0x31F0..=0x31FF => SCRIPT_KATAKANA,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => SCRIPT_HANGUL,
        0xF900..=0xFAFF | 0x20000..=0x323AF => SCRIPT_HAN,
        0x2000..=0x206F
        | 0x20A0..=0x20CF
        | 0x2100..=0x214F
        | 0x2190..=0x2BFF
        | 0x1F000..=0x1FAFF => SCRIPT_COMMON,
        _ => SCRIPT_UNKNOWN,
    }
}

#[cfg(verus_keep_ghost)]
#[path = "../proofs/verus/unicode_math.rs"]
pub(crate) mod verus_proofs;
