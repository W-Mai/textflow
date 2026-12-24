use super::*;
use crate::unicode_math::is_wide_single_scalar_u32;

#[test]
fn open_and_close_punctuation_u32_tables_match_char_sets() {
    let open_chars = [
        '(', '[', '{', '<', '（', '「', '『', '【', '〔', '〈', '《', '⦗', '⟨', '‘', '“',
    ];
    let close_chars = [
        '.', ',', ';', ':', '!', '?', '。', '，', '、', '？', '！', '：', '；', ')', ']', '}', '>',
        '）', '」', '』', '】', '〕', '〉', '》', '⦘', '⟩', '’', '”', '|', '｜', '·', '/', '—',
        '～',
    ];
    for code in 0u32..=0x10_FFFF {
        let Some(ch) = char::from_u32(code) else {
            continue;
        };
        assert_eq!(
            is_open_punctuation(ch),
            open_chars.contains(&ch),
            "open punctuation mismatch for U+{code:04X}"
        );
        assert_eq!(
            is_close_punctuation(ch),
            close_chars.contains(&ch),
            "close punctuation mismatch for U+{code:04X}"
        );
    }
}

#[test]
fn wide_single_scalar_matches_narrow_cell_width_across_unicode() {
    let mut buf = [0u8; 4];
    for code in 0u32..=0x10_FFFF {
        let Some(ch) = char::from_u32(code) else {
            continue;
        };
        let s = ch.encode_utf8(&mut buf);
        assert_eq!(
            is_wide_single_scalar_u32(code),
            CellWidth::of(s).cols() == 2,
            "wide single scalar mismatch for U+{code:04X}"
        );
    }
}
