use super::*;
use std::prelude::v1::*;

fn slots<const N: usize>() -> [BidiRun; N] {
    core::array::from_fn(|_| BidiRun::empty())
}

#[test]
fn resolves_common_mixed_runs_without_allocation() {
    let text = "abc אבג 123";
    let mut logical = slots::<8>();
    let bidi = BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut logical).unwrap();

    assert_eq!(bidi.direction(), Direction::LeftToRight);
    assert_eq!(bidi.logical_runs().len(), 3);
    assert_eq!(&text[bidi.logical_runs()[0].text.clone()], "abc ");
    assert_eq!(&text[bidi.logical_runs()[1].text.clone()], "אבג");
    assert_eq!(&text[bidi.logical_runs()[2].text.clone()], " 123");
}

#[test]
fn reorders_rtl_runs_into_visual_order() {
    let text = "אבג abc";
    let mut logical = slots::<8>();
    let bidi = BidiText::resolve(
        text,
        0..text.len(),
        BaseDirection::RightToLeft,
        &mut logical,
    )
    .unwrap();
    let mut visual = slots::<8>();
    let visual = bidi.visual_runs_into(&mut visual).unwrap();

    assert_eq!(&text[visual[0].text.clone()], "abc");
    assert_eq!(visual[0].level, 2);
    assert_eq!(&text[visual[1].text.clone()], "אבג ");
    assert_eq!(visual[1].level, 1);
}

#[test]
fn keeps_arabic_indic_numbers_ltr_inside_rtl_text() {
    let text = "مرحبا ١٢٣ عالم";
    let mut logical = slots::<8>();
    let bidi = BidiText::resolve(text, 0..text.len(), BaseDirection::Auto, &mut logical).unwrap();

    assert_eq!(bidi.direction(), Direction::RightToLeft);
    assert_eq!(bidi.logical_runs().len(), 3);
    assert_eq!(bidi.logical_runs()[0].direction, Direction::RightToLeft);
    assert_eq!(&text[bidi.logical_runs()[1].text.clone()], "١٢٣");
    assert_eq!(bidi.logical_runs()[1].direction, Direction::LeftToRight);
    assert_eq!(bidi.logical_runs()[2].direction, Direction::RightToLeft);

    let mut visual = slots::<8>();
    let visual = bidi.visual_runs_into(&mut visual).unwrap();
    assert_eq!(&text[visual[0].text.clone()], " عالم");
    assert_eq!(&text[visual[1].text.clone()], "١٢٣");
    assert_eq!(&text[visual[2].text.clone()], "مرحبا ");
}

#[test]
fn reports_capacity_and_unsupported_controls() {
    let mut one = slots::<1>();
    let mixed = "abc אבג";
    assert_eq!(
        BidiText::resolve(mixed, 0..mixed.len(), BaseDirection::Auto, &mut one)
            .err()
            .unwrap(),
        BidiError::InsufficientCapacity { required: 2 }
    );
    let controlled = "abc\u{202E}def";
    assert_eq!(
        BidiText::resolve(
            controlled,
            0..controlled.len(),
            BaseDirection::Auto,
            &mut one
        )
        .err()
        .unwrap(),
        BidiError::UnsupportedControl { offset: 3 }
    );
}

#[test]
fn empty_range_preserves_explicit_rtl_direction() {
    let mut buf = slots::<2>();
    let rtl = BidiText::resolve("", 0..0, BaseDirection::RightToLeft, &mut buf).unwrap();
    assert_eq!(rtl.direction(), Direction::RightToLeft);
    assert!(rtl.logical_runs().is_empty());

    let auto = BidiText::resolve("", 0..0, BaseDirection::Auto, &mut buf).unwrap();
    assert_eq!(auto.direction(), Direction::LeftToRight);
    assert!(auto.logical_runs().is_empty());
}

#[test]
fn ascii_fast_paths_handle_ltr_rtl_and_zero_capacity() {
    let mut empty = [];
    assert_eq!(
        BidiText::resolve("hello", 0..5, BaseDirection::Auto, &mut empty)
            .err()
            .unwrap(),
        BidiError::InsufficientCapacity { required: 1 }
    );

    let mut buf = slots::<4>();
    let ltr = BidiText::resolve("hello 123!", 0..10, BaseDirection::Auto, &mut buf).unwrap();
    assert_eq!(ltr.direction(), Direction::LeftToRight);
    assert_eq!(ltr.logical_runs().len(), 1);
    assert_eq!(ltr.logical_runs()[0].level, 0);
    assert_eq!(ltr.logical_runs()[0].text, 0..10);

    let rtl = BidiText::resolve("abc 123", 0..7, BaseDirection::RightToLeft, &mut buf).unwrap();
    assert_eq!(rtl.direction(), Direction::RightToLeft);
    assert_eq!(rtl.logical_runs().len(), 1);
    assert_eq!(rtl.logical_runs()[0].level, 2);
    assert_eq!(rtl.logical_runs()[0].direction, Direction::LeftToRight);

    // RTL ASCII with leading & trailing neutral punctuation produces 3 runs.
    let rtl_punct =
        BidiText::resolve("! abc !", 0..7, BaseDirection::RightToLeft, &mut buf).unwrap();
    assert_eq!(rtl_punct.direction(), Direction::RightToLeft);
    assert_eq!(rtl_punct.logical_runs().len(), 3);
    assert_eq!(rtl_punct.logical_runs()[0].text, 0..2);
    assert_eq!(rtl_punct.logical_runs()[0].level, 1);
    assert_eq!(
        rtl_punct.logical_runs()[0].direction,
        Direction::RightToLeft
    );
    assert_eq!(rtl_punct.logical_runs()[1].text, 2..5);
    assert_eq!(rtl_punct.logical_runs()[1].level, 2);
    assert_eq!(
        rtl_punct.logical_runs()[1].direction,
        Direction::LeftToRight
    );
    assert_eq!(rtl_punct.logical_runs()[2].text, 5..7);
    assert_eq!(rtl_punct.logical_runs()[2].level, 1);
    assert_eq!(
        rtl_punct.logical_runs()[2].direction,
        Direction::RightToLeft
    );

    // RTL ASCII with only neutral punctuation produces 1 RTL run.
    let rtl_neutral = BidiText::resolve("---", 0..3, BaseDirection::RightToLeft, &mut buf).unwrap();
    assert_eq!(rtl_neutral.direction(), Direction::RightToLeft);
    assert_eq!(rtl_neutral.logical_runs().len(), 1);
    assert_eq!(rtl_neutral.logical_runs()[0].text, 0..3);
    assert_eq!(rtl_neutral.logical_runs()[0].level, 1);
    assert_eq!(
        rtl_neutral.logical_runs()[0].direction,
        Direction::RightToLeft
    );
}

#[test]
fn utf8_bytes_ltr_safe_soundness_across_all_unicode_scalars() {
    let mut buf = [0u8; 4];
    for code in 0u32..=0x10_FFFF {
        let Some(ch) = char::from_u32(code) else {
            continue;
        };
        let s = ch.encode_utf8(&mut buf);
        let needs_slow =
            is_bidi_control(ch) || strong_direction(ch) == Some(Direction::RightToLeft);
        if needs_slow {
            assert!(
                !utf8_bytes_ltr_safe(s.as_bytes()),
                "false positive on U+{code:04X}"
            );
        }
    }

    // Common LTR scripts, Latin-1, CJK, fullwidth punct, smart quotes/dashes, emoji, and box-drawing stay fast.
    for fast in [
        "Hello, world! 123",
        "25°C · café résumé — “quoted”",
        "你好，世界！：？",
        "日本語ひらがなカタカナ",
        "한국어 테스트",
        "ภาษาไทย देवनागरी",
        "Привет Ελληνικά",
        "👍🏽👨‍👩‍👧‍👦─⣿",
    ] {
        assert!(
            utf8_bytes_ltr_safe(fast.as_bytes()),
            "expected fast: {fast:?}"
        );
        let mut runs = slots::<4>();
        let resolved =
            BidiText::resolve(fast, 0..fast.len(), BaseDirection::Auto, &mut runs).unwrap();
        assert_eq!(resolved.direction(), Direction::LeftToRight);
        assert_eq!(resolved.logical_runs().len(), 1);
        assert_eq!(resolved.logical_runs()[0].text, 0..fast.len());
        assert_eq!(resolved.logical_runs()[0].level, 0);
    }

    // Neutral-only text containing 0xEF 0xB8 (VS16) exercises the fallback neutral-only path.
    let mut runs = slots::<4>();
    let neutral_fallback = "\u{FE0F} --- \u{FE0F}";
    assert!(!utf8_bytes_ltr_safe(neutral_fallback.as_bytes()));
    let resolved = BidiText::resolve(
        neutral_fallback,
        0..neutral_fallback.len(),
        BaseDirection::Auto,
        &mut runs,
    )
    .unwrap();
    assert_eq!(resolved.direction(), Direction::LeftToRight);
    assert_eq!(resolved.logical_runs().len(), 1);
    assert_eq!(resolved.logical_runs()[0].text, 0..neutral_fallback.len());

    // Bidi control takes precedence over capacity overflow on the fused fallback path.
    let mut tiny = slots::<1>();
    let mixed_ctrl = "abc אבג \u{202E}def";
    let expected_offset = mixed_ctrl.find('\u{202E}').unwrap();
    assert_eq!(
        BidiText::resolve(
            mixed_ctrl,
            0..mixed_ctrl.len(),
            BaseDirection::Auto,
            &mut tiny
        )
        .err()
        .unwrap(),
        BidiError::UnsupportedControl {
            offset: expected_offset
        }
    );
    assert_eq!(
        BidiText::resolve(
            mixed_ctrl,
            0..mixed_ctrl.len(),
            BaseDirection::RightToLeft,
            &mut tiny
        )
        .err()
        .unwrap(),
        BidiError::UnsupportedControl {
            offset: expected_offset
        }
    );
}

#[test]
fn bidi_math_l2_bounds_and_spans() {
    use crate::bidi_math::{l2_level_bounds, next_level_span};

    assert_eq!(l2_level_bounds(&[]), None);
    assert_eq!(l2_level_bounds(&[0, 2, 0]), None);
    assert_eq!(l2_level_bounds(&[1]), Some((1, 1)));
    assert_eq!(l2_level_bounds(&[2, 1, 0, 2]), Some((1, 2)));
    assert_eq!(l2_level_bounds(&[0, 3, 2, 1]), Some((1, 3)));

    let levels = [0, 1, 2, 0, 1, 2];
    assert_eq!(next_level_span(&levels, 0, 1), Some((1, 3)));
    assert_eq!(next_level_span(&levels, 3, 1), Some((4, 6)));
    assert_eq!(next_level_span(&levels, 6, 1), None);
    assert_eq!(next_level_span(&levels, 0, 2), Some((2, 3)));
    assert_eq!(next_level_span(&levels, 3, 2), Some((5, 6)));
    assert_eq!(next_level_span(&levels, 0, 3), None);
}
