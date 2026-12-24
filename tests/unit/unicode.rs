use super::*;
use std::prelude::v1::*;

#[test]
fn grapheme_ranges_preserve_common_clusters() {
    let text = "a\u{301}👩‍🚀🇨🇳👍🏽👨‍👩‍👧‍👦❤️1️⃣";
    let clusters = graphemes(text).collect::<Vec<_>>();

    assert_eq!(clusters.len(), 7);
    assert_eq!(clusters[0].as_ref(), "a\u{301}");
    assert_eq!(clusters[1].as_ref(), "👩‍🚀");
    assert_eq!(clusters[2].as_ref(), "🇨🇳");
    assert_eq!(clusters[3].as_ref(), "👍🏽");
    assert_eq!(clusters[4].as_ref(), "👨‍👩‍👧‍👦");
    assert_eq!(clusters[5].as_ref(), "❤️");
    assert_eq!(clusters[6].as_ref(), "1️⃣");
}

#[test]
fn graphemes_double_ended_matches_forward_across_complex_sequences() {
    let samples = [
        "",
        "hello",
        "你好，世界！",
        "🇺🇸🇨🇳🇯🇵🇬🇧",
        "a\u{301}👍🏽👨‍👩‍👧‍👦🇨🇳🇺🇸❤️1️⃣\r\nক্ষ",
        "क्षत्रिय",
        "\r\n\r\n",
    ];
    for text in samples {
        let forward: Vec<_> = graphemes(text).collect();
        let mut backward: Vec<_> = graphemes(text).rev().collect();
        backward.reverse();
        assert_eq!(forward, backward, "rev mismatch for {text:?}");

        // Alternating front/back consumption.
        let mut iter = graphemes(text);
        let mut mixed_front = Vec::new();
        let mut mixed_back = Vec::new();
        let mut flip = true;
        while let Some(item) = if flip { iter.next() } else { iter.next_back() } {
            if flip {
                mixed_front.push(item);
            } else {
                mixed_back.push(item);
            }
            flip = !flip;
        }
        mixed_back.reverse();
        mixed_front.extend(mixed_back);
        assert_eq!(forward, mixed_front, "alternating mismatch for {text:?}");
    }
}

#[test]
fn boundary_clamping_and_stepping_match_graphemes() {
    let text = "A中👍🏽👨‍👩‍👧‍👦🇨🇳🇺🇸\r\n1️⃣";
    let expected: Vec<usize> = core::iter::once(0)
        .chain(graphemes(text).map(|g| g.range.end))
        .collect();

    for pos in 0..=text.len() {
        assert_eq!(
            is_grapheme_boundary(text, pos),
            expected.contains(&pos),
            "is_grapheme_boundary({pos})"
        );
        let floored = floor_grapheme_boundary(text, pos);
        let expected_floor = *expected.iter().rfind(|&&b| b <= pos).unwrap();
        assert_eq!(floored, expected_floor, "floor({pos})");

        let ceiled = ceil_grapheme_boundary(text, pos);
        let expected_ceil = *expected.iter().find(|&&b| b >= pos).unwrap();
        assert_eq!(ceiled, expected_ceil, "ceil({pos})");
    }

    // Forward stepping with Option terminates cleanly without infinite loop.
    let mut stepped = vec![0];
    let mut pos = 0;
    while let Some(next) = next_grapheme_boundary(text, pos) {
        stepped.push(next);
        pos = next;
    }
    assert_eq!(stepped, expected);

    // Backward stepping with Option terminates cleanly.
    let mut rev_stepped = vec![text.len()];
    let mut pos = text.len();
    while let Some(prev) = prev_grapheme_boundary(text, pos) {
        rev_stepped.push(prev);
        pos = prev;
    }
    rev_stepped.reverse();
    assert_eq!(rev_stepped, expected);
}

#[test]
fn boundary_functions_handle_multibyte_leading_clusters_and_out_of_bounds() {
    for text in ["", "你好", "👍🏽", "🇨🇳🇺🇸", "👨‍👩‍👧‍👦a", "e\u{0301}"]
    {
        let expected: Vec<usize> = core::iter::once(0)
            .chain(graphemes(text).map(|g| g.range.end))
            .collect();
        for pos in 0..=text.len() + 2 {
            let is_b = is_grapheme_boundary(text, pos);
            assert_eq!(
                is_b,
                pos <= text.len() && expected.contains(&pos),
                "is_grapheme_boundary({text:?}, {pos})"
            );
            let floored = floor_grapheme_boundary(text, pos);
            let expected_floor = *expected.iter().rfind(|&&b| b <= pos).unwrap();
            assert_eq!(floored, expected_floor, "floor({text:?}, {pos})");

            let ceiled = ceil_grapheme_boundary(text, pos);
            let expected_ceil = expected
                .iter()
                .copied()
                .find(|&b| b >= pos)
                .unwrap_or(text.len());
            assert_eq!(ceiled, expected_ceil, "ceil({text:?}, {pos})");

            let prev = prev_grapheme_boundary(text, pos);
            let expected_prev = if pos == 0 || text.is_empty() {
                None
            } else {
                expected.iter().copied().rfind(|&b| b < pos)
            };
            assert_eq!(prev, expected_prev, "prev({text:?}, {pos})");

            let next = next_grapheme_boundary(text, pos);
            let expected_next = expected.iter().copied().find(|&b| b > pos);
            assert_eq!(next, expected_next, "next({text:?}, {pos})");
        }
    }
}

#[test]
fn cell_width_handles_cjk_fullwidth_emoji_ambiguous_and_box_drawing() {
    assert_eq!(CellWidth::of("a"), CellWidth::NARROW);
    assert_eq!(CellWidth::of("中"), CellWidth::WIDE);
    assert_eq!(CellWidth::of("，"), CellWidth::WIDE);
    assert_eq!(CellWidth::of("！"), CellWidth::WIDE);
    assert_eq!(CellWidth::of("Ａ"), CellWidth::WIDE);
    assert_eq!(CellWidth::of("a\u{0301}"), CellWidth::NARROW);
    assert_eq!(CellWidth::of("\u{0301}"), CellWidth::ZERO);
    assert_eq!(CellWidth::of("\n"), CellWidth::ZERO);
    assert_eq!(CellWidth::of("\r\n"), CellWidth::ZERO);
    assert_eq!(CellWidth::of("\t"), CellWidth::ZERO);
    assert_eq!(CellWidth::of("中\u{FE0E}"), CellWidth::WIDE);
    assert_eq!(crate::TabStops::uniform(0), crate::TabStops::None);
    assert_eq!(crate::TabStops::None.advance_from(3), None);

    // Emoji & terminal-dependent clusters.
    assert_eq!(CellWidth::of("👍🏽").cols(), 2);
    assert!(CellWidth::of("👍🏽").is_terminal_dependent());
    assert_eq!(CellWidth::of("👨‍👩‍👧‍👦").cols(), 2);
    assert!(CellWidth::of("👨‍👩‍👧‍👦").is_terminal_dependent());
    assert_eq!(CellWidth::of("🇨🇳").cols(), 2);
    assert!(CellWidth::of("🇨🇳").is_terminal_dependent());
    assert_eq!(CellWidth::of("❤️").cols(), 2);
    assert!(CellWidth::of("❤️").is_terminal_dependent());
    assert_eq!(CellWidth::of("❤\u{FE0E}").cols(), 1);
    assert!(CellWidth::of("❤\u{FE0E}").is_terminal_dependent());
    assert_eq!(CellWidth::of("1️⃣").cols(), 2);
    assert!(CellWidth::of("1️⃣").is_terminal_dependent());
    assert_eq!(CellWidth::of("✅").cols(), 2);

    // Box-drawing & Braille ALWAYS stay 1 column even under AmbiguousWidth::Wide.
    for ch in ["─", "│", "┌", "┼", "▀", "⣿", "⠀"] {
        assert_eq!(
            CellWidth::of_with(ch, AmbiguousWidth::Narrow),
            CellWidth::NARROW
        );
        assert_eq!(
            CellWidth::of_with(ch, AmbiguousWidth::Wide),
            CellWidth::NARROW
        );
    }

    // East Asian Ambiguous respects policy.
    assert_eq!(CellWidth::of_with("★", AmbiguousWidth::Narrow).cols(), 1);
    assert_eq!(CellWidth::of_with("★", AmbiguousWidth::Wide).cols(), 2);
    assert_eq!(CellWidth::of("a").stability(), WidthStability::Stable);
    let first_cluster = graphemes("★").next().unwrap();
    assert_eq!(first_cluster.cell_width().cols(), 1);
    assert_eq!(
        first_cluster.cell_width_with(AmbiguousWidth::Wide).cols(),
        2
    );
    assert_eq!(display_width("Hi，世界！👍🏽"), 2 + 2 + 4 + 2 + 2);
    assert_eq!(display_width_with("★─", AmbiguousWidth::Wide), 3);
}

#[test]
fn line_breaks_never_split_zwj_or_skin_tone_clusters() {
    let text = "👨‍👩‍👧‍👦👍🏽🇨🇳";
    for brk in line_breaks(text) {
        assert!(
            is_grapheme_boundary(text, brk.offset),
            "line break at {} split a grapheme cluster",
            brk.offset
        );
    }
}

#[test]
fn thai_marks_stay_with_their_base() {
    let text = "กิ่";
    let clusters = graphemes(text).collect::<Vec<_>>();

    assert_eq!(clusters.len(), 1);
    assert_eq!(clusters[0].text, text);
}

#[test]
fn devanagari_linkers_keep_conjuncts_in_one_cluster() {
    let text = "क्षत्रिय";
    let clusters = graphemes(text).collect::<Vec<_>>();

    assert_eq!(clusters.len(), 3);
    assert_eq!(clusters[0].text, "क्ष");
    assert_eq!(clusters[1].text, "त्रि");
    assert_eq!(clusters[2].text, "य");
}

#[cfg(feature = "unicode")]
#[test]
fn thai_has_a_stable_script_identity() {
    assert_eq!(Script::of('ก'), Script::Thai);
    assert_eq!(Script::Thai.iso15924_tag(), *b"Thai");

    let runs = script_runs("กิ่ ภาษา").collect::<Vec<_>>();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].script, Script::Thai);
}

#[test]
fn line_breaks_preserve_words_and_cjk_punctuation() {
    let latin = line_breaks("hello world").collect::<Vec<_>>();
    let cjk = line_breaks("你好，世界").collect::<Vec<_>>();

    assert!(latin.contains(&LineBreak {
        offset: 6,
        kind: LineBreakKind::Allowed,
    }));
    assert!(!cjk
        .iter()
        .any(|line_break| line_break.offset == "你好".len()));
    assert_eq!(cjk.last().unwrap().kind, LineBreakKind::Mandatory);
}

#[test]
fn zero_width_space_is_an_explicit_break() {
    let text = "ภาษา\u{200B}ไทย";
    let breaks = line_breaks(text).collect::<Vec<_>>();

    assert!(breaks.contains(&LineBreak {
        offset: "ภาษา\u{200B}".len(),
        kind: LineBreakKind::Allowed,
    }));
}

#[test]
fn line_breaks_keep_bracket_edges_together() {
    let text = "《文字》〉";
    let offsets = line_breaks(text)
        .filter(|line_break| line_break.kind == LineBreakKind::Allowed)
        .map(|line_break| line_break.offset)
        .collect::<Vec<_>>();

    assert_eq!(offsets, ["《文".len()]);
}

#[cfg(feature = "unicode")]
#[test]
fn neutral_prefix_joins_the_first_strong_script() {
    let text = "(العربية) Latin";
    let runs = script_runs(text).collect::<Vec<_>>();

    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].script, Script::Arabic);
    assert_eq!(&text[runs[0].text.clone()], "(العربية) ");
    assert_eq!(runs[1].script, Script::Latin);
}

#[cfg(feature = "unicode")]
#[test]
fn script_fast_path_matches_reference_across_bmp_prefix() {
    use crate::unicode_math::is_extend_scalar_u32;

    fn reference_script(character: char) -> Script {
        let value = character as u32;
        match value {
            _ if is_extend_scalar_u32(value) => Script::Inherited,
            0x0041..=0x005A | 0x0061..=0x007A | 0x00C0..=0x024F | 0x1E00..=0x1EFF => Script::Latin,
            0x0370..=0x03FF | 0x1F00..=0x1FFF => Script::Greek,
            0x0400..=0x052F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => Script::Cyrillic,
            0x0590..=0x05FF => Script::Hebrew,
            0x0600..=0x06FF
            | 0x0750..=0x077F
            | 0x08A0..=0x08FF
            | 0xFB50..=0xFDFF
            | 0xFE70..=0xFEFF => Script::Arabic,
            0x0E00..=0x0E7F => Script::Thai,
            0x0900..=0x097F | 0xA8E0..=0xA8FF => Script::Devanagari,
            0x3040..=0x309F => Script::Hiragana,
            0x30A0..=0x30FF | 0x31F0..=0x31FF => Script::Katakana,
            0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => Script::Hangul,
            0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x323AF => Script::Han,
            0x0000..=0x00BF
            | 0x2000..=0x206F
            | 0x20A0..=0x20CF
            | 0x2100..=0x214F
            | 0x2190..=0x2BFF
            | 0x1F000..=0x1FAFF => Script::Common,
            _ => Script::Unknown,
        }
    }

    for code in 0x0000u32..=0xFFFF {
        if let Some(ch) = char::from_u32(code) {
            assert_eq!(Script::of(ch), reference_script(ch), "U+{code:04X}");
        }
    }
    assert_eq!(Script::of('\u{4DC0}'), Script::Unknown);
    assert_eq!(Script::of('\u{4DFF}'), Script::Unknown);
    assert_eq!(Script::of('\u{4E00}'), Script::Han);
    assert_eq!(Script::of('\u{20000}'), Script::Han);
    assert_eq!(Script::of('·'), Script::Common);
    assert_eq!(Script::of('°'), Script::Common);
    assert_eq!(Script::of('é'), Script::Latin);
}

#[test]
fn fast_cluster_end_and_wide_break_match_reference() {
    fn ref_allows_wide_cluster_break(previous: &str, next: &str) -> bool {
        let Some(prev_char) = previous.chars().next() else {
            return false;
        };
        let Some(next_char) = next.chars().next() else {
            return false;
        };
        !is_open_punctuation(prev_char)
            && !is_close_punctuation(next_char)
            && (cluster_is_wide(previous) || cluster_is_wide(next))
    }

    // Guard: start >= limit must return start without panic.
    assert_eq!(next_cluster_end("abc", 3, 3), 3);
    assert_eq!(next_cluster_end("abc", 5, 3), 5);

    let samples = [
        "Hello, world!",
        "你好世界，测试中英Mixed123文本！·25°C café",
        "a\u{0301}中\u{0301}文\u{FE0F}字\u{E0100}x",
        "a\r\nb\nc\rd",
        "👨‍👩‍👧‍👦中文🇺🇸a",
        "《文字》〉(中文)[test]",
        "क्षत्रिय中A",
        "©\u{FE0F}®a\u{0085}\u{0301}〰\u{200D}〰",
        "\u{4DC0}中文a\u{4DC0}!",
    ];
    for s in samples {
        for (idx, _) in s.char_indices() {
            assert_eq!(
                next_cluster_end(s, idx, s.len()),
                next_cluster_end_slow(s, idx, s.len()),
                "sample={s:?} idx={idx}"
            );
        }
    }

    // Exhaustive BMP 0x0000..=0xFFFF as lead scalar paired with followers across every byte class.
    let mut buf = std::string::String::new();
    let followers = [
        'a',
        '\n',
        '\u{0085}',
        '·',
        'é',
        '\u{0301}',
        '\u{200D}',
        '。',
        '〰',
        '中',
        '\u{FE0F}',
        '，',
        '\u{1F1E8}',
        '\u{1F3FD}',
    ];
    for code in 0x0000u32..=0xFFFF {
        let Some(ch) = char::from_u32(code) else {
            continue;
        };
        buf.clear();
        buf.push(ch);
        assert_eq!(
            next_cluster_end(&buf, 0, buf.len()),
            next_cluster_end_slow(&buf, 0, buf.len()),
            "single U+{code:04X}"
        );
        for follower in followers {
            buf.clear();
            buf.push(ch);
            buf.push(follower);
            assert_eq!(
                next_cluster_end(&buf, 0, buf.len()),
                next_cluster_end_slow(&buf, 0, buf.len()),
                "U+{code:04X} + {follower:?}"
            );
        }
    }

    // Exhaustive BMP 0x0000..=0xFFFF as follower after every fast-path lead byte class.
    let leads = ['a', '·', '©', 'é', '。', '〰', '中', '，', '\u{FFFF}'];
    for lead in leads {
        for code in 0x0000u32..=0xFFFF {
            let Some(ch) = char::from_u32(code) else {
                continue;
            };
            buf.clear();
            buf.push(lead);
            buf.push(ch);
            assert_eq!(
                next_cluster_end(&buf, 0, buf.len()),
                next_cluster_end_slow(&buf, 0, buf.len()),
                "{lead:?} + U+{code:04X}"
            );
        }
    }

    // Explicit Yijing U+4DC0 (0xE4 0xB7) check plus symmetric ASCII <-> Han and punctuation pairs.
    assert!(!is_single_han_utf8("\u{4DC0}".as_bytes()));
    assert!(!is_single_han_utf8("\u{4DFF}".as_bytes()));
    assert!(is_single_han_utf8("\u{4DBF}".as_bytes()));
    assert!(is_single_han_utf8("\u{4E00}".as_bytes()));

    let clusters = [
        "",
        "a",
        " ",
        "(",
        ")",
        ",",
        "中",
        "文",
        "\u{4DC0}",
        "\u{4DBF}",
        "\u{4E00}",
        "《",
        "》",
        "！",
        "·",
        "é",
        "😀",
        "a\u{0301}",
        "✅\u{FE0E}",
        "─",
    ];
    for prev in clusters {
        for next in clusters {
            assert_eq!(
                allows_wide_cluster_break(prev, next),
                ref_allows_wide_cluster_break(prev, next),
                "prev={prev:?} next={next:?}"
            );
        }
    }
}

#[test]
fn cluster_is_wide_matches_cell_width_across_single_and_multi_scalars() {
    let mut buf = [0u8; 4];
    for code in 0u32..=0x10_FFFF {
        let Some(ch) = char::from_u32(code) else {
            continue;
        };
        let s = ch.encode_utf8(&mut buf);
        assert_eq!(
            cluster_is_wide(s),
            CellWidth::of(s).cols() == 2,
            "single scalar U+{code:04X}"
        );
    }

    let clusters = [
        "",
        "a",
        "\n",
        "\r\n",
        "a\u{0301}",
        "中\u{0301}",
        "中\u{FE0E}",
        "👍🏽",
        "👨‍👩‍👧‍👦",
        "🇨🇳",
        "🇨\u{FE0E}",
        "🇨🇳\u{FE0E}",
        "❤️",
        "❤\u{FE0E}",
        "✅\u{FE0E}",
        "✅\u{FE0F}",
        "1️⃣",
        "─\u{0301}",
        "─\u{FE0F}",
        "─\u{200D}─",
        "⣿\u{0301}",
        "★\u{0301}",
        "★\u{FE0F}",
    ];
    for cluster in clusters {
        assert_eq!(
            cluster_is_wide(cluster),
            CellWidth::of(cluster).cols() == 2,
            "cluster={cluster:?}"
        );
    }
}

#[test]
fn compact_line_breaks_size_and_equivalence_with_reference() {
    assert_eq!(
        core::mem::size_of::<LineBreaks<'_>>(),
        4 * core::mem::size_of::<usize>()
    );

    fn ref_line_breaks(text: &str) -> Vec<LineBreak> {
        let mut out = Vec::new();
        let mut clusters = graphemes(text).peekable();
        let mut emitted_end = false;
        while let Some(cluster) = clusters.next() {
            let offset = cluster.range.end;
            let next_cluster = clusters.peek();
            let first = cluster.text.chars().next().unwrap();
            let separator = hard_break_len(cluster.text);
            let kind = if separator != 0 && separator == cluster.text.len() {
                Some(LineBreakKind::Mandatory)
            } else if first == '\u{200B}' {
                Some(LineBreakKind::Allowed)
            } else if is_space(first) {
                (!next_cluster.is_some_and(|n| n.text.chars().next().is_some_and(is_space)))
                    .then_some(LineBreakKind::Allowed)
            } else if matches!(first, '-' | '/' | '\u{2010}' | '\u{2013}')
                || next_cluster
                    .is_some_and(|next| allows_wide_cluster_break(cluster.text, next.text))
            {
                Some(LineBreakKind::Allowed)
            } else {
                None
            };
            if let Some(kind) = kind {
                if offset == text.len() {
                    emitted_end = true;
                    out.push(LineBreak {
                        offset,
                        kind: LineBreakKind::Mandatory,
                    });
                } else {
                    out.push(LineBreak { offset, kind });
                }
            }
        }
        if !emitted_end {
            out.push(LineBreak {
                offset: text.len(),
                kind: LineBreakKind::Mandatory,
            });
        }
        out
    }

    let samples = [
        "",
        "a",
        " ",
        "   ",
        "a ",
        "hello world",
        "hello   world\t\tfoo",
        "foo-bar/baz\u{2010}qux\u{2013}end",
        "a\r\nb\nc\rd\r\n",
        "你好，世界！Mixed123中文(括号)《文字》〉",
        "ภาษา\u{200B}ไทย",
        " \u{00A0} \u{3000}a",
        " \u{0301} b",
        "👨‍👩‍👧‍👦👍🏽🇨🇳a",
        "\u{4DC0}a中\u{4DC0}",
    ];
    for text in samples {
        let mut iter = line_breaks(text);
        let actual: Vec<_> = iter.by_ref().collect();
        assert_eq!(actual, ref_line_breaks(text), "text={text:?}");
        // Verify FusedIterator returns None repeatedly after exhaustion.
        assert_eq!(iter.next(), None);
        assert_eq!(iter.next(), None);
    }
}

#[test]
fn unicode_math_tab_advance_and_grapheme_break_u8() {
    use crate::unicode_math::{grapheme_break_u8, tab_advance_usize};

    assert_eq!(tab_advance_usize(4, 0), 4);
    assert_eq!(tab_advance_usize(4, 1), 3);
    assert_eq!(tab_advance_usize(4, 4), 4);
    assert_eq!(tab_advance_usize(8, 5), 3);

    for prev in 0u8..=15 {
        for next in 0u8..=15 {
            for ri in 0..=3 {
                assert_eq!(
                    grapheme_break_u8(prev, next, ri),
                    grapheme_break(
                        crate::unicode_math::grapheme_class_from_u8(prev),
                        crate::unicode_math::grapheme_class_from_u8(next),
                        ri
                    )
                );
            }
        }
    }
}
