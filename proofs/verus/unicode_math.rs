use vstd::arithmetic::div_mod::lemma_mod_multiples_basic;
use vstd::prelude::*;

use super::{
    grapheme_break, grapheme_class_u32, is_box_or_braille_scalar_u32,
    is_close_punctuation_scalar_u32, is_extend_scalar_u32, is_extended_pictographic_scalar_u32,
    is_open_punctuation_scalar_u32, is_wide_single_scalar_u32, script_u32, tab_advance_usize,
    GraphemeClass, SCRIPT_ARABIC, SCRIPT_COMMON, SCRIPT_CYRILLIC, SCRIPT_DEVANAGARI, SCRIPT_GREEK,
    SCRIPT_HAN, SCRIPT_HANGUL, SCRIPT_HEBREW, SCRIPT_HIRAGANA, SCRIPT_INHERITED, SCRIPT_KATAKANA,
    SCRIPT_LATIN, SCRIPT_THAI, SCRIPT_UNKNOWN,
};

verus! {

/// Proves `tab_advance_usize(step, pen)` yields a step in `1..=step` landing on an exact multiple of `step`.
pub proof fn lemma_tab_advance_usize(step: usize, pen: usize)
    requires
        step >= 1,
    ensures
        ({
            let rem = (pen as int) % (step as int);
            let adv = (step as int) - rem;
            &&& 0 <= rem && rem < step as int
            &&& 1 <= adv && adv <= step as int
            &&& ((pen as int) + adv) % (step as int) == 0
        }),
{
    let s = step as int;
    let p = pen as int;
    let q = p / s;
    let r = p % s;
    assert(0 <= r && r < s && p == q * s + r && p + (s - r) == (q + 1) * s) by (nonlinear_arith)
        requires
            s >= 1,
            p >= 0,
            q == p / s,
            r == p % s,
    ;
    lemma_mod_multiples_basic(q + 1, s);
}

pub open spec fn spec_is_extend_scalar(v: u32) -> bool {
    (0x0300u32 <= v && v <= 0x036Fu32)
        || (0x0483u32 <= v && v <= 0x0489u32)
        || (0x0591u32 <= v && v <= 0x05BDu32)
        || v == 0x05BFu32
        || (0x05C1u32 <= v && v <= 0x05C2u32)
        || (0x0610u32 <= v && v <= 0x061Au32)
        || (0x064Bu32 <= v && v <= 0x065Fu32)
        || v == 0x0670u32
        || (0x06D6u32 <= v && v <= 0x06EDu32)
        || (0x0900u32 <= v && v <= 0x0902u32)
        || v == 0x093Au32
        || v == 0x093Cu32
        || (0x0941u32 <= v && v <= 0x0948u32)
        || v == 0x094Du32
        || (0x0951u32 <= v && v <= 0x0957u32)
        || v == 0x0E31u32
        || (0x0E34u32 <= v && v <= 0x0E3Au32)
        || (0x0E47u32 <= v && v <= 0x0E4Eu32)
        || (0x1AB0u32 <= v && v <= 0x1AFFu32)
        || (0x1DC0u32 <= v && v <= 0x1DFFu32)
        || (0x20D0u32 <= v && v <= 0x20FFu32)
        || (0xFE00u32 <= v && v <= 0xFE0Fu32)
        || (0xFE20u32 <= v && v <= 0xFE2Fu32)
        || (0x1F3FBu32 <= v && v <= 0x1F3FFu32)
        || (0xE0020u32 <= v && v <= 0xE007Fu32)
        || (0xE0100u32 <= v && v <= 0xE01EFu32)
}

pub open spec fn spec_is_devanagari_consonant_scalar(v: u32) -> bool {
    (0x0915u32 <= v && v <= 0x0939u32)
        || (0x0958u32 <= v && v <= 0x095Fu32)
        || (0x0978u32 <= v && v <= 0x097Fu32)
}

pub open spec fn spec_is_extended_pictographic_scalar(v: u32) -> bool {
    v == 0x00A9u32
        || v == 0x00AEu32
        || v == 0x203Cu32
        || v == 0x2049u32
        || v == 0x2122u32
        || v == 0x2139u32
        || (0x2194u32 <= v && v <= 0x21AAu32)
        || (0x231Au32 <= v && v <= 0x231Bu32)
        || v == 0x2328u32
        || v == 0x23CFu32
        || (0x23E9u32 <= v && v <= 0x23FAu32)
        || v == 0x24C2u32
        || (0x25AAu32 <= v && v <= 0x25FEu32)
        || (0x2600u32 <= v && v <= 0x27BFu32)
        || (0x2934u32 <= v && v <= 0x2935u32)
        || (0x2B05u32 <= v && v <= 0x2B55u32)
        || v == 0x3030u32
        || v == 0x303Du32
        || v == 0x3297u32
        || v == 0x3299u32
        || (0x1F000u32 <= v && v <= 0x1F3FAu32)
        || (0x1F400u32 <= v && v <= 0x1FAFFu32)
}

pub open spec fn spec_is_box_or_braille_scalar(v: u32) -> bool {
    (0x2500u32 <= v && v <= 0x259Fu32) || (0x2800u32 <= v && v <= 0x28FFu32)
}

pub open spec fn spec_is_zero_width_scalar(v: u32) -> bool {
    (0x0000u32 <= v && v <= 0x001Fu32)
        || (0x007Fu32 <= v && v <= 0x009Fu32)
        || v == 0x00ADu32
        || v == 0x034Fu32
        || (0x1160u32 <= v && v <= 0x11FFu32)
        || (0x200Bu32 <= v && v <= 0x200Fu32)
        || (0x202Au32 <= v && v <= 0x202Eu32)
        || (0x2060u32 <= v && v <= 0x206Fu32)
        || v == 0xFEFFu32
        || (0xE0000u32 <= v && v <= 0xE01EFu32)
        || spec_is_extend_scalar(v)
}

pub open spec fn spec_is_wide_non_emoji_scalar(v: u32) -> bool {
    (0x1100u32 <= v && v <= 0x115Fu32)
        || (0x2329u32 <= v && v <= 0x232Au32)
        || (0x2E80u32 <= v && v <= 0x303Eu32)
        || (0x3040u32 <= v && v <= 0xA4CFu32)
        || (0xA960u32 <= v && v <= 0xA97Cu32)
        || (0xAC00u32 <= v && v <= 0xD7A3u32)
        || (0xF900u32 <= v && v <= 0xFAFFu32)
        || (0xFE10u32 <= v && v <= 0xFE19u32)
        || (0xFE30u32 <= v && v <= 0xFE6Fu32)
        || (0xFF00u32 <= v && v <= 0xFF60u32)
        || (0xFFE0u32 <= v && v <= 0xFFE6u32)
        || (0x16FE0u32 <= v && v <= 0x16FE4u32)
        || (0x17000u32 <= v && v <= 0x187F7u32)
        || (0x18800u32 <= v && v <= 0x18CD5u32)
        || (0x1B000u32 <= v && v <= 0x1B122u32)
        || (0x1B150u32 <= v && v <= 0x1B152u32)
        || (0x1B164u32 <= v && v <= 0x1B167u32)
        || (0x1B170u32 <= v && v <= 0x1B2FBu32)
        || (0x20000u32 <= v && v <= 0x3FFFDu32)
}

pub open spec fn spec_is_emoji_presentation_scalar(v: u32) -> bool {
    (0x231Au32 <= v && v <= 0x231Bu32)
        || (0x23E9u32 <= v && v <= 0x23ECu32)
        || v == 0x23F0u32
        || v == 0x23F3u32
        || (0x25FDu32 <= v && v <= 0x25FEu32)
        || (0x2614u32 <= v && v <= 0x2615u32)
        || (0x2648u32 <= v && v <= 0x2653u32)
        || v == 0x267Fu32
        || v == 0x2693u32
        || v == 0x26A1u32
        || (0x26AAu32 <= v && v <= 0x26ABu32)
        || (0x26BDu32 <= v && v <= 0x26BEu32)
        || (0x26C4u32 <= v && v <= 0x26C5u32)
        || v == 0x26CEu32
        || v == 0x26D4u32
        || v == 0x26EAu32
        || (0x26F2u32 <= v && v <= 0x26F3u32)
        || v == 0x26F5u32
        || v == 0x26FAu32
        || v == 0x26FDu32
        || v == 0x2705u32
        || (0x270Au32 <= v && v <= 0x270Bu32)
        || v == 0x2728u32
        || v == 0x274Cu32
        || v == 0x274Eu32
        || (0x2753u32 <= v && v <= 0x2755u32)
        || v == 0x2757u32
        || (0x2795u32 <= v && v <= 0x2797u32)
        || v == 0x27B0u32
        || v == 0x27BFu32
        || (0x2B1Bu32 <= v && v <= 0x2B1Cu32)
        || v == 0x2B50u32
        || v == 0x2B55u32
        || v == 0x1F004u32
        || v == 0x1F0CFu32
        || v == 0x1F18Eu32
        || (0x1F191u32 <= v && v <= 0x1F19Au32)
        || v == 0x1F201u32
        || v == 0x1F21Au32
        || v == 0x1F22Fu32
        || (0x1F232u32 <= v && v <= 0x1F236u32)
        || (0x1F238u32 <= v && v <= 0x1F23Au32)
        || (0x1F250u32 <= v && v <= 0x1F251u32)
        || (0x1F300u32 <= v && v <= 0x1F3FAu32)
        || (0x1F400u32 <= v && v <= 0x1F6FFu32)
        || (0x1F7E0u32 <= v && v <= 0x1F7EBu32)
        || v == 0x1F7F0u32
        || (0x1F900u32 <= v && v <= 0x1FAFFu32)
}

pub open spec fn spec_is_ambiguous_scalar(v: u32) -> bool {
    if spec_is_box_or_braille_scalar(v) {
        false
    } else {
        v == 0x00A1u32
            || v == 0x00A4u32
            || (0x00A7u32 <= v && v <= 0x00A8u32)
            || v == 0x00AAu32
            || v == 0x00AEu32
            || (0x00B0u32 <= v && v <= 0x00B4u32)
            || (0x00B6u32 <= v && v <= 0x00BAu32)
            || (0x00BCu32 <= v && v <= 0x00BFu32)
            || v == 0x00D7u32
            || v == 0x00F7u32
            || v == 0x2010u32
            || (0x2013u32 <= v && v <= 0x2016u32)
            || (0x2018u32 <= v && v <= 0x2019u32)
            || (0x201Cu32 <= v && v <= 0x201Du32)
            || (0x2020u32 <= v && v <= 0x2022u32)
            || (0x2024u32 <= v && v <= 0x2027u32)
            || v == 0x2030u32
            || (0x2032u32 <= v && v <= 0x2033u32)
            || v == 0x2035u32
            || v == 0x203Bu32
            || v == 0x203Eu32
            || v == 0x2103u32
            || v == 0x2105u32
            || v == 0x2109u32
            || v == 0x2113u32
            || v == 0x2116u32
            || (0x2121u32 <= v && v <= 0x2122u32)
            || v == 0x212Bu32
            || (0x2153u32 <= v && v <= 0x2154u32)
            || (0x215Bu32 <= v && v <= 0x215Eu32)
            || (0x2160u32 <= v && v <= 0x216Bu32)
            || (0x2170u32 <= v && v <= 0x2179u32)
            || (0x2190u32 <= v && v <= 0x2199u32)
            || (0x21B8u32 <= v && v <= 0x21B9u32)
            || v == 0x21D2u32
            || v == 0x21D4u32
            || v == 0x21E7u32
            || v == 0x2200u32
            || (0x2202u32 <= v && v <= 0x2203u32)
            || (0x2207u32 <= v && v <= 0x2208u32)
            || v == 0x220Bu32
            || v == 0x220Fu32
            || v == 0x2211u32
            || v == 0x2215u32
            || v == 0x221Au32
            || (0x221Du32 <= v && v <= 0x2220u32)
            || v == 0x2223u32
            || v == 0x2225u32
            || (0x2227u32 <= v && v <= 0x222Cu32)
            || v == 0x222Eu32
            || (0x2234u32 <= v && v <= 0x2237u32)
            || (0x223Cu32 <= v && v <= 0x223Du32)
            || v == 0x2248u32
            || v == 0x224Cu32
            || v == 0x2252u32
            || (0x2260u32 <= v && v <= 0x2261u32)
            || (0x2264u32 <= v && v <= 0x2267u32)
            || (0x226Au32 <= v && v <= 0x226Bu32)
            || (0x226Eu32 <= v && v <= 0x226Fu32)
            || (0x2282u32 <= v && v <= 0x2283u32)
            || (0x2286u32 <= v && v <= 0x2287u32)
            || v == 0x2295u32
            || v == 0x2299u32
            || v == 0x22A5u32
            || v == 0x22BFu32
            || v == 0x2312u32
            || (0x2460u32 <= v && v <= 0x24E9u32)
            || (0x24EBu32 <= v && v <= 0x24FFu32)
            || (0x25A0u32 <= v && v <= 0x25A1u32)
            || (0x25A3u32 <= v && v <= 0x25A9u32)
            || (0x25B2u32 <= v && v <= 0x25B3u32)
            || (0x25B6u32 <= v && v <= 0x25B7u32)
            || (0x25BCu32 <= v && v <= 0x25BDu32)
            || (0x25C0u32 <= v && v <= 0x25C1u32)
            || (0x25C6u32 <= v && v <= 0x25C8u32)
            || v == 0x25CBu32
            || (0x25CEu32 <= v && v <= 0x25D1u32)
            || (0x25E2u32 <= v && v <= 0x25E5u32)
            || v == 0x25EFu32
            || (0x2605u32 <= v && v <= 0x2606u32)
            || v == 0x2609u32
            || (0x260Eu32 <= v && v <= 0x260Fu32)
            || v == 0x261Cu32
            || v == 0x261Eu32
            || v == 0x2640u32
            || v == 0x2642u32
            || (0x2660u32 <= v && v <= 0x2661u32)
            || (0x2663u32 <= v && v <= 0x2665u32)
            || (0x2667u32 <= v && v <= 0x266Au32)
            || (0x266Cu32 <= v && v <= 0x266Du32)
            || v == 0x266Fu32
            || v == 0x273Du32
            || (0x2776u32 <= v && v <= 0x277Fu32)
            || v == 0xFFFDu32
    }
}

pub open spec fn spec_is_open_punctuation_scalar(v: u32) -> bool {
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

pub open spec fn spec_is_close_punctuation_scalar(v: u32) -> bool {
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

pub open spec fn spec_is_wide_single_scalar(v: u32) -> bool {
    spec_is_wide_non_emoji_scalar(v)
        || spec_is_emoji_presentation_scalar(v)
        || (0x1F1E6u32 <= v && v <= 0x1F1FFu32)
}

pub(crate) open spec fn spec_grapheme_class_from_u8(raw: u8) -> GraphemeClass {
    match raw {
        1u8 => GraphemeClass::Cr,
        2u8 => GraphemeClass::Lf,
        3u8 => GraphemeClass::Control,
        4u8 => GraphemeClass::Extend,
        5u8 => GraphemeClass::Zwj,
        6u8 => GraphemeClass::Regional,
        7u8 => GraphemeClass::Prepend,
        8u8 => GraphemeClass::SpacingMark,
        9u8 => GraphemeClass::L,
        10u8 => GraphemeClass::V,
        11u8 => GraphemeClass::T,
        12u8 => GraphemeClass::Lv,
        13u8 => GraphemeClass::Lvt,
        14u8 => GraphemeClass::ExtendedPictographic,
        _ => GraphemeClass::Other,
    }
}

pub(crate) open spec fn spec_grapheme_class_u32(v: u32) -> GraphemeClass {
    if 0x0020u32 <= v && v <= 0x007Eu32 {
        GraphemeClass::Other
    } else if v == 0x000Du32 {
        GraphemeClass::Cr
    } else if v == 0x000Au32 {
        GraphemeClass::Lf
    } else if (0x0000u32 <= v && v <= 0x001Fu32) || (0x007Fu32 <= v && v <= 0x009Fu32) {
        GraphemeClass::Control
    } else if v == 0x200Du32 {
        GraphemeClass::Zwj
    } else if 0x1F1E6u32 <= v && v <= 0x1F1FFu32 {
        GraphemeClass::Regional
    } else if (0x0600u32 <= v && v <= 0x0605u32) || v == 0x06DDu32 || v == 0x070Fu32 || v == 0x08E2u32 {
        GraphemeClass::Prepend
    } else if v == 0x0903u32
        || (0x093Bu32 <= v && v <= 0x0940u32)
        || (0x0949u32 <= v && v <= 0x094Cu32)
        || (0x0982u32 <= v && v <= 0x0983u32)
    {
        GraphemeClass::SpacingMark
    } else if (0x1100u32 <= v && v <= 0x115Fu32) || (0xA960u32 <= v && v <= 0xA97Cu32) {
        GraphemeClass::L
    } else if (0x1160u32 <= v && v <= 0x11A7u32) || (0xD7B0u32 <= v && v <= 0xD7C6u32) {
        GraphemeClass::V
    } else if (0x11A8u32 <= v && v <= 0x11FFu32) || (0xD7CBu32 <= v && v <= 0xD7FBu32) {
        GraphemeClass::T
    } else if 0xAC00u32 <= v && v <= 0xD7A3u32 {
        if ((v as int) - 0xAC00int) % 28 == 0 {
            GraphemeClass::Lv
        } else {
            GraphemeClass::Lvt
        }
    } else if spec_is_extend_scalar(v) {
        GraphemeClass::Extend
    } else if spec_is_extended_pictographic_scalar(v) {
        GraphemeClass::ExtendedPictographic
    } else {
        GraphemeClass::Other
    }
}

pub(crate) open spec fn spec_grapheme_break(
    previous: GraphemeClass,
    next: GraphemeClass,
    regional_count: usize,
) -> bool {
    if matches!((previous, next), (GraphemeClass::Cr, GraphemeClass::Lf)) {
        false
    } else if matches!(
        previous,
        GraphemeClass::Cr | GraphemeClass::Lf | GraphemeClass::Control
    ) || matches!(
        next,
        GraphemeClass::Cr | GraphemeClass::Lf | GraphemeClass::Control
    ) {
        true
    } else if matches!(
        (previous, next),
        (
            GraphemeClass::L,
            GraphemeClass::L | GraphemeClass::V | GraphemeClass::Lv | GraphemeClass::Lvt
        ) | (
            GraphemeClass::Lv | GraphemeClass::V,
            GraphemeClass::V | GraphemeClass::T
        ) | (GraphemeClass::Lvt | GraphemeClass::T, GraphemeClass::T)
    ) {
        false
    } else if matches!(
        next,
        GraphemeClass::Extend | GraphemeClass::Zwj | GraphemeClass::SpacingMark
    ) || matches!(previous, GraphemeClass::Prepend)
        || matches!(
            (previous, next),
            (GraphemeClass::Zwj, GraphemeClass::ExtendedPictographic)
        )
    {
        false
    } else {
        !(matches!(
            (previous, next),
            (GraphemeClass::Regional, GraphemeClass::Regional)
        ) && regional_count % 2 == 1)
    }
}

/// Fast-path script classification (matches `script_u32`).
pub(crate) open spec fn spec_script_u32(v: u32) -> u8 {
    if v < 0x0300u32 {
        if (0x0041u32 <= v && v <= 0x005Au32)
            || (0x0061u32 <= v && v <= 0x007Au32)
            || (0x00C0u32 <= v && v <= 0x024Fu32)
        {
            SCRIPT_LATIN
        } else if v <= 0x00BFu32 {
            SCRIPT_COMMON
        } else {
            SCRIPT_UNKNOWN
        }
    } else if (0x4E00u32 <= v && v <= 0x9FFFu32) || (0x3400u32 <= v && v <= 0x4DBFu32) {
        SCRIPT_HAN
    } else if spec_is_extend_scalar(v) {
        SCRIPT_INHERITED
    } else if 0x1E00u32 <= v && v <= 0x1EFFu32 {
        SCRIPT_LATIN
    } else if (0x0370u32 <= v && v <= 0x03FFu32) || (0x1F00u32 <= v && v <= 0x1FFFu32) {
        SCRIPT_GREEK
    } else if (0x0400u32 <= v && v <= 0x052Fu32)
        || (0x2DE0u32 <= v && v <= 0x2DFFu32)
        || (0xA640u32 <= v && v <= 0xA69Fu32)
    {
        SCRIPT_CYRILLIC
    } else if 0x0590u32 <= v && v <= 0x05FFu32 {
        SCRIPT_HEBREW
    } else if (0x0600u32 <= v && v <= 0x06FFu32)
        || (0x0750u32 <= v && v <= 0x077Fu32)
        || (0x08A0u32 <= v && v <= 0x08FFu32)
        || (0xFB50u32 <= v && v <= 0xFDFFu32)
        || (0xFE70u32 <= v && v <= 0xFEFFu32)
    {
        SCRIPT_ARABIC
    } else if 0x0E00u32 <= v && v <= 0x0E7Fu32 {
        SCRIPT_THAI
    } else if (0x0900u32 <= v && v <= 0x097Fu32) || (0xA8E0u32 <= v && v <= 0xA8FFu32) {
        SCRIPT_DEVANAGARI
    } else if 0x3040u32 <= v && v <= 0x309Fu32 {
        SCRIPT_HIRAGANA
    } else if (0x30A0u32 <= v && v <= 0x30FFu32) || (0x31F0u32 <= v && v <= 0x31FFu32) {
        SCRIPT_KATAKANA
    } else if (0x1100u32 <= v && v <= 0x11FFu32)
        || (0x3130u32 <= v && v <= 0x318Fu32)
        || (0xAC00u32 <= v && v <= 0xD7AFu32)
    {
        SCRIPT_HANGUL
    } else if (0xF900u32 <= v && v <= 0xFAFFu32) || (0x20000u32 <= v && v <= 0x323AFu32) {
        SCRIPT_HAN
    } else if (0x2000u32 <= v && v <= 0x206Fu32)
        || (0x20A0u32 <= v && v <= 0x20CFu32)
        || (0x2100u32 <= v && v <= 0x214Fu32)
        || (0x2190u32 <= v && v <= 0x2BFFu32)
        || (0x1F000u32 <= v && v <= 0x1FAFFu32)
    {
        SCRIPT_COMMON
    } else {
        SCRIPT_UNKNOWN
    }
}

/// Full unoptimized reference script table (no `< 0x0300` or Han fast paths).
pub(crate) open spec fn spec_script_reference(v: u32) -> u8 {
    if spec_is_extend_scalar(v) {
        SCRIPT_INHERITED
    } else if (0x0041u32 <= v && v <= 0x005Au32)
        || (0x0061u32 <= v && v <= 0x007Au32)
        || (0x00C0u32 <= v && v <= 0x024Fu32)
        || (0x1E00u32 <= v && v <= 0x1EFFu32)
    {
        SCRIPT_LATIN
    } else if (0x0370u32 <= v && v <= 0x03FFu32) || (0x1F00u32 <= v && v <= 0x1FFFu32) {
        SCRIPT_GREEK
    } else if (0x0400u32 <= v && v <= 0x052Fu32)
        || (0x2DE0u32 <= v && v <= 0x2DFFu32)
        || (0xA640u32 <= v && v <= 0xA69Fu32)
    {
        SCRIPT_CYRILLIC
    } else if 0x0590u32 <= v && v <= 0x05FFu32 {
        SCRIPT_HEBREW
    } else if (0x0600u32 <= v && v <= 0x06FFu32)
        || (0x0750u32 <= v && v <= 0x077Fu32)
        || (0x08A0u32 <= v && v <= 0x08FFu32)
        || (0xFB50u32 <= v && v <= 0xFDFFu32)
        || (0xFE70u32 <= v && v <= 0xFEFFu32)
    {
        SCRIPT_ARABIC
    } else if 0x0E00u32 <= v && v <= 0x0E7Fu32 {
        SCRIPT_THAI
    } else if (0x0900u32 <= v && v <= 0x097Fu32) || (0xA8E0u32 <= v && v <= 0xA8FFu32) {
        SCRIPT_DEVANAGARI
    } else if 0x3040u32 <= v && v <= 0x309Fu32 {
        SCRIPT_HIRAGANA
    } else if (0x30A0u32 <= v && v <= 0x30FFu32) || (0x31F0u32 <= v && v <= 0x31FFu32) {
        SCRIPT_KATAKANA
    } else if (0x1100u32 <= v && v <= 0x11FFu32)
        || (0x3130u32 <= v && v <= 0x318Fu32)
        || (0xAC00u32 <= v && v <= 0xD7AFu32)
    {
        SCRIPT_HANGUL
    } else if (0x3400u32 <= v && v <= 0x4DBFu32)
        || (0x4E00u32 <= v && v <= 0x9FFFu32)
        || (0xF900u32 <= v && v <= 0xFAFFu32)
        || (0x20000u32 <= v && v <= 0x323AFu32)
    {
        SCRIPT_HAN
    } else if v <= 0x00BFu32
        || (0x2000u32 <= v && v <= 0x206Fu32)
        || (0x20A0u32 <= v && v <= 0x20CFu32)
        || (0x2100u32 <= v && v <= 0x214Fu32)
        || (0x2190u32 <= v && v <= 0x2BFFu32)
        || (0x1F000u32 <= v && v <= 0x1FAFFu32)
    {
        SCRIPT_COMMON
    } else {
        SCRIPT_UNKNOWN
    }
}

/// Fast-path `script_u32` (`< 0x0300` and Han short-circuits) equals the full reference table
/// across the entire Unicode scalar domain `0..=0x10FFFF` (and in fact all `u32`).
pub(crate) proof fn lemma_script_fast_path_eq_reference(v: u32)
    ensures
        spec_script_u32(v) == spec_script_reference(v),
{
}

/// `is_extend_scalar_u32` and `is_extended_pictographic_scalar_u32` are disjoint across all `u32`
/// (in particular, Emoji Skin-Tone Modifiers `0x1F3FB..=0x1F3FF` are never shadowed).
pub proof fn lemma_extend_and_pictographic_disjoint(v: u32)
    ensures
        !(spec_is_extend_scalar(v) && spec_is_extended_pictographic_scalar(v)),
{
}

/// Box-Drawing and Braille scalars (`0x2500..=0x259F | 0x2800..=0x28FF`) are disjoint from
/// zero-width, East Asian Wide, Emoji_Presentation, Extended_Pictographic, and Ambiguous sets.
pub proof fn lemma_box_or_braille_disjoint_from_wide_and_zw(v: u32)
    requires
        spec_is_box_or_braille_scalar(v),
    ensures
        !spec_is_zero_width_scalar(v),
        !spec_is_wide_non_emoji_scalar(v),
        !spec_is_emoji_presentation_scalar(v),
        !spec_is_extended_pictographic_scalar(v),
        !spec_is_ambiguous_scalar(v),
        !spec_is_wide_single_scalar(v),
{
}

/// Every lead scalar `v0` in the UTF-8 fast cluster ranges and every follow scalar `v1` in the
/// UTF-8 fast follow ranges unconditionally satisfy `grapheme_break == true` and
/// `!is_devanagari_consonant_scalar_u32(v0)`.
pub(crate) proof fn lemma_utf8_fast_cluster_end_sound(v0: u32, v1: u32, rc: usize)
    requires
        (0x0020u32 <= v0 && v0 <= 0x007Eu32)
            || (0x00A0u32 <= v0 && v0 <= 0x00FFu32)
            || (0x3000u32 <= v0 && v0 <= 0x9FFFu32)
            || (0xFF00u32 <= v0 && v0 <= 0xFFFFu32),
        v1 <= 0x00FFu32
            || (0x3000u32 <= v1 && v1 <= 0x9FFFu32)
            || (0xFF00u32 <= v1 && v1 <= 0xFFFFu32),
    ensures
        spec_grapheme_break(spec_grapheme_class_u32(v0), spec_grapheme_class_u32(v1), rc),
        !spec_is_devanagari_consonant_scalar(v0),
{
    let c0 = spec_grapheme_class_u32(v0);
    let c1 = spec_grapheme_class_u32(v1);
    assert(matches!(c0, GraphemeClass::Other | GraphemeClass::ExtendedPictographic));
    assert(matches!(
        c1,
        GraphemeClass::Other
            | GraphemeClass::ExtendedPictographic
            | GraphemeClass::Cr
            | GraphemeClass::Lf
            | GraphemeClass::Control
    ));
}

/// Every scalar in `(0x4000..=0x4DBF) | (0x4E00..=0x9FFF)` (exact UTF-8 `0xE4..=0xE9` excluding
/// `0xE4 0xB7`) is wide and neither opening nor closing punctuation.
pub proof fn lemma_han_wide_break_sound(v: u32)
    requires
        (0x4000u32 <= v && v <= 0x4DBFu32) || (0x4E00u32 <= v && v <= 0x9FFFu32),
    ensures
        spec_is_wide_single_scalar(v),
        !spec_is_open_punctuation_scalar(v),
        !spec_is_close_punctuation_scalar(v),
{
}

/// UTF-8 3-byte decode bridge for the Han fast-path range: any valid 3-byte UTF-8 sequence with
/// `b0 in 0xE4..=0xE9`, `b1, b2 in 0x80..=0xBF`, excluding `(b0 == 0xE4 && b1 == 0xB7)` decodes
/// strictly into `(0x4000..=0x4DBF) | (0x4E00..=0x9FFF)`.
pub proof fn lemma_han_utf8_bytes_in_wide_break_range(b0: u8, b1: u8, b2: u8)
    requires
        0xE4u8 <= b0 && b0 <= 0xE9u8,
        0x80u8 <= b1 && b1 <= 0xBFu8,
        0x80u8 <= b2 && b2 <= 0xBFu8,
        !(b0 == 0xE4u8 && b1 == 0xB7u8),
    ensures
        ({
            let v: u32 = (((b0 & 0x0Fu8) as u32) << 12u32)
                | (((b1 & 0x3Fu8) as u32) << 6u32)
                | ((b2 & 0x3Fu8) as u32);
            ((0x4000u32 <= v && v <= 0x4DBFu32) || (0x4E00u32 <= v && v <= 0x9FFFu32))
                && spec_is_wide_single_scalar(v)
                && !spec_is_open_punctuation_scalar(v)
                && !spec_is_close_punctuation_scalar(v)
        }),
{
    assert({
        let v: u32 = (((b0 & 0x0Fu8) as u32) << 12u32)
            | (((b1 & 0x3Fu8) as u32) << 6u32)
            | ((b2 & 0x3Fu8) as u32);
        (0xE4u8 <= b0 && b0 <= 0xE9u8
            && 0x80u8 <= b1 && b1 <= 0xBFu8
            && 0x80u8 <= b2 && b2 <= 0xBFu8
            && !(b0 == 0xE4u8 && b1 == 0xB7u8))
            ==> ((0x4000u32 <= v && v <= 0x4DBFu32) || (0x4E00u32 <= v && v <= 0x9FFFu32))
    }) by (bit_vector);
}

/// Executable composition check over Unicode scalar classifiers and tab stops.
pub(crate) fn verified_unicode_math_contracts(v: u32, step: usize, pen: usize)
    requires
        step >= 1,
{
    let adv = tab_advance_usize(step, pen);
    assert(1 <= adv && adv <= step);
    let _sc = script_u32(v);
    let is_ext = is_extend_scalar_u32(v);
    let is_ep = is_extended_pictographic_scalar_u32(v);
    assert(!(is_ext && is_ep));
    let is_bb = is_box_or_braille_scalar_u32(v);
    let is_ws = is_wide_single_scalar_u32(v);
    if is_bb {
        assert(!is_ws);
    }
    let is_op = is_open_punctuation_scalar_u32(v);
    let is_cp = is_close_punctuation_scalar_u32(v);
    if (0x4000u32 <= v && v <= 0x4DBFu32) || (0x4E00u32 <= v && v <= 0x9FFFu32) {
        assert(is_ws);
        assert(!is_op);
        assert(!is_cp);
    }
    let g = grapheme_break(grapheme_class_u32(0x41u32), grapheme_class_u32(0x42u32), 0);
    assert(g);
}

} // verus!
