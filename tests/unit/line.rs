use super::*;
use std::prelude::v1::*;

fn slices(text: &str, width: usize) -> Vec<&str> {
    Lines::new(text, width, TabStops::uniform(4))
        .map(|line| line.text())
        .collect()
}

#[test]
fn preserves_text_across_emergency_breaks() {
    let text = "an \"apple\" tree";

    for width in 0..=text.len() {
        let mut rendered = String::new();
        let mut count = 0;
        for line in Lines::new(text, width, TabStops::uniform(4)) {
            rendered.push_str(line.text());
            count += 1;
        }
        assert!(count <= text.chars().count());
        assert_eq!(
            rendered
                .chars()
                .filter(|character| !character.is_whitespace())
                .collect::<String>(),
            text.chars()
                .filter(|character| !character.is_whitespace())
                .collect::<String>()
        );
    }
}

#[test]
fn respects_graphemes_and_mandatory_breaks() {
    assert_eq!(slices("a\u{301}b", 1), ["a\u{301}", "b"]);
    assert_eq!(slices("a\r\n\r\nb", 8), ["a", "", "b"]);
}

#[test]
fn reports_visible_range_and_width() {
    let line = Lines::new("ab  cd", 3, TabStops::uniform(4))
        .next()
        .unwrap();

    assert_eq!(line.text(), "ab");
    assert_eq!(line.range(), 0..2);
    assert_eq!(line.width(), 2);
}

#[test]
fn aligns_tabs_to_pen_aware_tab_stops() {
    // "a" (col 1) + '\t' (jumps 3 -> col 4) + "b" (col 5)
    let line = Lines::new("a\tb", 8, TabStops::uniform(4)).next().unwrap();
    assert_eq!(line.text(), "a\tb");
    assert_eq!(line.width(), 5);

    // "abcd" (col 4) + '\t' (jumps 4 -> col 8) + "e" (col 9 -> wraps at max_width 8)
    let lines: Vec<_> = Lines::new("abcd\te", 8, TabStops::uniform(4))
        .map(|l| (l.text(), l.width()))
        .collect();
    assert_eq!(lines, [("abcd", 4), ("e", 1)]);
}
