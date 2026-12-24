use crate::properties::{is_close_punctuation, is_open_punctuation};

use super::{
    allows_wide_cluster_break, cluster_is_wide, graphemes, line_breaks, next_cluster_end,
    next_cluster_end_slow, LineBreak, LineBreakKind,
};
#[cfg(feature = "unicode")]
use super::{
    ceil_grapheme_boundary, floor_grapheme_boundary, is_grapheme_boundary, next_grapheme_boundary,
    prev_grapheme_boundary,
};

fn pick_representative_cluster<'a>(buf: &'a mut [u8; 4]) -> &'a str {
    let kind: u8 = kani::any();
    kani::assume(kind < 3);
    match kind {
        0 => "",
        1 => {
            // Full unrestricted Unicode scalar domain (`U+0000..=U+10FFFF`) via
            // zero-loop UTF-8 encoding (subsumes ASCII, Latin-1, Han/Yijing, fullwidth).
            let ch: char = kani::any();
            ch.encode_utf8(buf)
        }
        _ => {
            let tag: u8 = kani::any();
            kani::assume(tag < 7);
            match tag {
                0 => "a\u{0301}",
                1 => "👍🏽",
                2 => "✅\u{FE0E}",
                3 => "─",
                4 => "—",
                5 => "“",
                _ => "”",
            }
        }
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_next_cluster_end_fast_path_eq_slow() {
    let bytes: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    let Ok(text) = core::str::from_utf8(&bytes[..len]) else {
        return;
    };

    let limit: usize = kani::any();
    let start: usize = kani::any();
    kani::assume(limit <= len);
    kani::assume(start <= len + 1);
    kani::assume(text.is_char_boundary(limit));
    kani::assume(start >= limit || text.is_char_boundary(start));

    let fast = next_cluster_end(text, start, limit);
    let slow = next_cluster_end_slow(text, start, limit);
    assert_eq!(fast, slow);

    if start < limit {
        assert!(fast > start && fast <= limit);
        assert!(text.is_char_boundary(fast));
    } else {
        assert_eq!(fast, start);
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_allows_wide_cluster_break_fast_path_eq_reference() {
    let mut prev_buf = [0u8; 4];
    let mut next_buf = [0u8; 4];
    let prev = pick_representative_cluster(&mut prev_buf);
    let next = pick_representative_cluster(&mut next_buf);

    let expected = match (prev.chars().next(), next.chars().next()) {
        (Some(prev_ch), Some(next_ch)) => {
            !is_open_punctuation(prev_ch)
                && !is_close_punctuation(next_ch)
                && (cluster_is_wide(prev) || cluster_is_wide(next))
        }
        _ => false,
    };

    assert_eq!(allows_wide_cluster_break(prev, next), expected);
}

fn check_graphemes_fwd_and_rev(text: &str) {
    let len = text.len();
    let mut fwd = [(0usize, 0usize); 4];
    let mut fwd_len = 0usize;
    let mut cursor = 0usize;
    let mut iter = graphemes(text);
    for cluster in iter.by_ref() {
        assert_eq!(cluster.range.start, cursor);
        assert!(cluster.range.start < cluster.range.end);
        assert!(cluster.range.end <= len);
        assert!(text.is_char_boundary(cluster.range.start));
        assert!(text.is_char_boundary(cluster.range.end));
        assert_eq!(
            cluster.text.as_ptr(),
            text.as_bytes()[cluster.range.start..].as_ptr()
        );
        assert_eq!(cluster.text.len(), cluster.range.len());
        fwd[fwd_len] = (cluster.range.start, cluster.range.end);
        fwd_len += 1;
        cursor = cluster.range.end;
    }
    assert_eq!(cursor, len);
    assert_eq!(iter.next(), None);

    let mut rev = [(0usize, 0usize); 4];
    let mut rev_len = 0usize;
    let mut rev_iter = graphemes(text).rev();
    for cluster in rev_iter.by_ref() {
        rev[rev_len] = (cluster.range.start, cluster.range.end);
        rev_len += 1;
    }
    assert_eq!(rev_iter.next(), None);
    assert_eq!(rev_len, fwd_len);
    for i in 0..fwd_len {
        assert_eq!(rev[i], fwd[fwd_len - 1 - i]);
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_graphemes_rev_and_boundary_fns_consistent() {
    let tag: u8 = kani::any();
    kani::assume(tag < 7);
    match tag {
        0 => check_graphemes_fwd_and_rev(""),
        1 => check_graphemes_fwd_and_rev("a b"),
        2 => check_graphemes_fwd_and_rev("a\tb"),
        3 => check_graphemes_fwd_and_rev("\r\na"),
        4 => check_graphemes_fwd_and_rev("\ra\n"),
        5 => check_graphemes_fwd_and_rev("a\u{0301}b"),
        _ => check_graphemes_fwd_and_rev("(中)"),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_graphemes_rev_complex_clusters_consistent() {
    let tag: u8 = kani::any();
    kani::assume(tag < 7);
    match tag {
        0 => check_graphemes_fwd_and_rev("\u{1F1E8}\u{1F1E8}\u{1F1E8}"),
        1 => check_graphemes_fwd_and_rev("\u{1F44D}\u{200D}\u{1F44D}"),
        2 => check_graphemes_fwd_and_rev("\u{1F44D}\u{1F3FD}"),
        3 => check_graphemes_fwd_and_rev("\u{0915}\u{094D}\u{0915}"),
        4 => check_graphemes_fwd_and_rev("\u{0915}\u{093F}a"),
        5 => check_graphemes_fwd_and_rev("\u{1100}\u{1161}\u{11A8}"),
        _ => check_graphemes_fwd_and_rev("\u{0600}a"),
    }
}

#[cfg(feature = "unicode")]
#[inline(always)]
fn assert_grapheme_bounds(text: &str, expected: &[usize]) {
    let mut i = 1usize;
    for cluster in graphemes(text) {
        assert_eq!(cluster.range.end, expected[i]);
        i += 1;
    }
    assert_eq!(i, expected.len());
}

#[cfg(feature = "unicode")]
#[inline(always)]
fn check_boundary_pos_all5(
    text: &str,
    pos: usize,
    exp_is: bool,
    exp_floor: usize,
    exp_ceil: usize,
    exp_prev: Option<usize>,
    exp_next: Option<usize>,
) {
    assert_eq!(is_grapheme_boundary(text, pos), exp_is);
    assert_eq!(floor_grapheme_boundary(text, pos), exp_floor);
    assert_eq!(ceil_grapheme_boundary(text, pos), exp_ceil);
    assert_eq!(prev_grapheme_boundary(text, pos), exp_prev);
    assert_eq!(next_grapheme_boundary(text, pos), exp_next);
}

#[cfg(feature = "unicode")]
#[inline(always)]
fn check_boundary_oob_all5(text: &str) {
    let len = text.len();
    let oob: usize = kani::any();
    kani::assume(oob > len);
    let exp_prev = if len == 0 { None } else { Some(len) };
    assert!(!is_grapheme_boundary(text, oob));
    assert_eq!(floor_grapheme_boundary(text, oob), len);
    assert_eq!(ceil_grapheme_boundary(text, oob), len);
    assert_eq!(prev_grapheme_boundary(text, oob), exp_prev);
    assert_eq!(next_grapheme_boundary(text, oob), None);
}

#[cfg(feature = "unicode")]
#[kani::proof]
#[kani::unwind(1)]
fn proof_grapheme_boundary_oob_all_usize() {
    let text = if kani::any() { "" } else { "a b" };
    // `unwind(1)` with unwinding assertions proves all 5 boundary functions return
    // in O(1) without entering any loop for every `oob > text.len()` up to `usize::MAX`.
    check_boundary_oob_all5(text);
}

#[cfg(feature = "unicode")]
#[kani::proof]
#[kani::unwind(5)]
fn proof_grapheme_boundary_fns_consistent() {
    let tag: u8 = kani::any();
    kani::assume(tag < 9);
    match tag {
        0 => check_boundary_pos_all5("", 0, true, 0, 0, None, None),
        1 => check_boundary_pos_all5("a b", 0, true, 0, 0, None, Some(1)),
        2 => check_boundary_pos_all5("a b", 1, true, 1, 1, Some(0), Some(2)),
        3 => check_boundary_pos_all5("a b", 2, true, 2, 2, Some(1), Some(3)),
        4 => check_boundary_pos_all5("a b", 3, true, 3, 3, Some(2), None),
        5 => check_boundary_pos_all5("\r\na", 0, true, 0, 0, None, Some(2)),
        6 => check_boundary_pos_all5("\r\na", 1, false, 0, 2, Some(0), Some(2)),
        7 => check_boundary_pos_all5("\r\na", 2, true, 2, 2, Some(0), Some(3)),
        _ => check_boundary_pos_all5("\r\na", 3, true, 3, 3, Some(2), None),
    }
}

#[cfg(feature = "unicode")]
#[kani::proof]
#[kani::unwind(4)]
fn proof_grapheme_boundary_fns_combining_and_cjk_consistent() {
    let tag: u8 = kani::any();
    kani::assume(tag < 8);
    match tag {
        0 => assert_grapheme_bounds("a\u{0301}b", &[0, 3, 4]),
        1 => check_boundary_pos_all5("a\u{0301}b", 1, false, 0, 3, Some(0), Some(3)),
        2 => check_boundary_pos_all5("a\u{0301}b", 2, false, 0, 3, Some(0), Some(3)),
        3 => check_boundary_pos_all5("a\u{0301}b", 3, true, 3, 3, Some(0), Some(4)),
        4 => assert_grapheme_bounds("(中)", &[0, 1, 4, 5]),
        5 => check_boundary_pos_all5("(中)", 1, true, 1, 1, Some(0), Some(4)),
        6 => check_boundary_pos_all5("(中)", 2, false, 1, 4, Some(1), Some(4)),
        _ => check_boundary_pos_all5("(中)", 4, true, 4, 4, Some(1), Some(5)),
    }
}

#[cfg(feature = "unicode")]
#[kani::proof]
#[kani::unwind(4)]
fn proof_grapheme_boundary_fns_complex_consistent() {
    let tag: u8 = kani::any();
    kani::assume(tag < 6);
    match tag {
        0 => assert_grapheme_bounds("\u{1F1E8}\u{1F1E8}\u{1F1E8}", &[0, 8, 12]),
        1 => check_boundary_pos_all5(
            "\u{1F1E8}\u{1F1E8}\u{1F1E8}",
            1,
            false,
            0,
            8,
            Some(0),
            Some(8),
        ),
        2 => check_boundary_pos_all5(
            "\u{1F1E8}\u{1F1E8}\u{1F1E8}",
            4,
            false,
            0,
            8,
            Some(0),
            Some(8),
        ),
        3 => check_boundary_pos_all5(
            "\u{1F1E8}\u{1F1E8}\u{1F1E8}",
            8,
            true,
            8,
            8,
            Some(0),
            Some(12),
        ),
        4 => check_boundary_pos_all5(
            "\u{1F1E8}\u{1F1E8}\u{1F1E8}",
            9,
            false,
            8,
            12,
            Some(8),
            Some(12),
        ),
        _ => check_boundary_pos_all5(
            "\u{1F1E8}\u{1F1E8}\u{1F1E8}",
            12,
            true,
            12,
            12,
            Some(8),
            None,
        ),
    }
}

#[cfg(feature = "unicode")]
#[kani::proof]
#[kani::unwind(4)]
fn proof_grapheme_boundary_fns_indic_consistent() {
    let tag: u8 = kani::any();
    kani::assume(tag < 5);
    match tag {
        0 => assert_grapheme_bounds("\u{0915}\u{094D}\u{0915}", &[0, 9]),
        1 => check_boundary_pos_all5("\u{0915}\u{094D}\u{0915}", 1, false, 0, 9, Some(0), Some(9)),
        2 => check_boundary_pos_all5("\u{0915}\u{094D}\u{0915}", 3, false, 0, 9, Some(0), Some(9)),
        3 => check_boundary_pos_all5("\u{0915}\u{094D}\u{0915}", 6, false, 0, 9, Some(0), Some(9)),
        _ => check_boundary_pos_all5("\u{0915}\u{094D}\u{0915}", 9, true, 9, 9, Some(0), None),
    }
}

fn check_line_breaks_compact(text: &str) {
    let len = text.len();
    let mut bounds = [0usize; 5];
    let mut bound_count = 1usize;
    for cluster in graphemes(text) {
        bounds[bound_count] = cluster.range.end;
        bound_count += 1;
    }

    let mut iter = line_breaks(text);
    let mut prev_offset: Option<usize> = None;
    let mut last_break: Option<LineBreak> = None;
    let mut steps = 0usize;

    for brk in iter.by_ref() {
        steps += 1;
        assert!(steps <= bound_count);
        assert!(brk.offset <= len);
        if let Some(prev) = prev_offset {
            assert!(brk.offset > prev);
        }
        assert!(bounds[..bound_count].contains(&brk.offset));
        prev_offset = Some(brk.offset);
        last_break = Some(brk);
    }

    assert_eq!(iter.next(), None);
    assert_eq!(
        last_break,
        Some(LineBreak {
            offset: len,
            kind: LineBreakKind::Mandatory,
        })
    );
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_line_breaks_compact_matches_grapheme_boundaries() {
    let tag: u8 = kani::any();
    kani::assume(tag < 7);
    match tag {
        0 => check_line_breaks_compact(""),
        1 => check_line_breaks_compact("a b"),
        2 => check_line_breaks_compact("a  b"),
        3 => check_line_breaks_compact("a\tb"),
        4 => check_line_breaks_compact("\r\na"),
        5 => check_line_breaks_compact("a-b"),
        _ => check_line_breaks_compact("a/b"),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_line_breaks_unicode_matches_grapheme_boundaries() {
    let tag: u8 = kani::any();
    kani::assume(tag < 7);
    match tag {
        0 => check_line_breaks_compact("a\u{200B}b"),
        1 => check_line_breaks_compact("a\u{0301}b"),
        2 => check_line_breaks_compact("\u{1F1E8}\u{1F1E8}\u{1F1E8}"),
        3 => check_line_breaks_compact("\u{0915}\u{094D}\u{0915}"),
        4 => check_line_breaks_compact("(中)"),
        5 => check_line_breaks_compact("中。a"),
        _ => check_line_breaks_compact("👍🏽中"),
    }
}
