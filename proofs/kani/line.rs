use super::Lines;
use crate::TabStops;

fn check_lines_invariants(text: &str, max_width: usize, tab_stops: TabStops) {
    let len = text.len();
    let mut expected_non_ws = ['\0'; 4];
    let mut expected_len = 0usize;
    for ch in text.chars() {
        if !ch.is_whitespace() {
            expected_non_ws[expected_len] = ch;
            expected_len += 1;
        }
    }

    let mut actual_non_ws = ['\0'; 4];
    let mut actual_len = 0usize;
    let mut line_count = 0usize;
    let mut prev_end = 0usize;

    for line in Lines::new(text, max_width, tab_stops) {
        line_count += 1;
        assert!(line_count <= len + 1);

        let range = line.range();
        assert!(range.start >= prev_end);
        assert!(range.start <= range.end);
        assert!(range.end <= len);
        assert!(text.is_char_boundary(range.start));
        assert!(text.is_char_boundary(range.end));
        assert_eq!(
            line.text().as_ptr(),
            text.as_bytes()[range.start..].as_ptr()
        );
        assert_eq!(line.text().len(), range.len());
        prev_end = range.end;

        for ch in line.text().chars() {
            if !ch.is_whitespace() {
                assert!(actual_len < expected_len);
                actual_non_ws[actual_len] = ch;
                actual_len += 1;
            }
        }
    }

    assert_eq!(actual_len, expected_len);
    for i in 0..expected_len {
        assert_eq!(actual_non_ws[i], expected_non_ws[i]);
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_lines_terminates_partitions_and_preserves_non_whitespace() {
    let tag: u8 = kani::any();
    kani::assume(tag < 6);
    match tag {
        0 => check_lines_invariants("", 0, TabStops::None),
        1 => check_lines_invariants("a b", 0, TabStops::None),
        2 => check_lines_invariants("a b", 1, TabStops::None),
        3 => check_lines_invariants("a b", 2, TabStops::None),
        4 => check_lines_invariants("a\r\nb", 2, TabStops::None),
        _ => check_lines_invariants("a-b", 2, TabStops::None),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_lines_tabs_and_leading_spaces_invariants() {
    let tag: u8 = kani::any();
    kani::assume(tag < 6);
    match tag {
        0 => check_lines_invariants("a b", 4, TabStops::None),
        1 => check_lines_invariants("  a", 1, TabStops::None),
        2 => check_lines_invariants("a\tb", 2, TabStops::None),
        3 => check_lines_invariants("a\tb", 2, TabStops::uniform(2)),
        4 => check_lines_invariants("a\tb", 3, TabStops::uniform(3)),
        _ => check_lines_invariants("a\tb", 4, TabStops::uniform(4)),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_lines_unicode_clusters_preserve_non_whitespace() {
    let tag: u8 = kani::any();
    kani::assume(tag < 3);
    match tag {
        0 => check_lines_invariants("(中)", 1, TabStops::None),
        1 => check_lines_invariants("(中)", 2, TabStops::None),
        _ => check_lines_invariants("(中)", 4, TabStops::None),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_lines_cjk_punctuation_preserve_non_whitespace() {
    let tag: u8 = kani::any();
    kani::assume(tag < 3);
    match tag {
        0 => check_lines_invariants("中。a", 2, TabStops::None),
        1 => check_lines_invariants("a中b", 2, TabStops::None),
        _ => check_lines_invariants("中文。", 3, TabStops::None),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_lines_complex_clusters_preserve_non_whitespace() {
    let tag: u8 = kani::any();
    kani::assume(tag < 2);
    match tag {
        0 => check_lines_invariants("a\u{0301}b", 1, TabStops::None),
        _ => check_lines_invariants("\u{1F1E8}\u{1F1E8}\u{1F1E8}", 2, TabStops::None),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_lines_zwj_and_indic_clusters_preserve_non_whitespace() {
    if kani::any() {
        check_lines_invariants("\u{1F44D}\u{200D}\u{1F44D}", 1, TabStops::None);
    } else {
        check_lines_invariants("\u{0915}\u{094D}\u{0915}a", 1, TabStops::None);
    }
}
