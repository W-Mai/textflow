use crate::bidi_math::utf8_bytes_ltr_safe;

use super::{resolve_runs, BaseDirection, BidiError, BidiRun, BidiText, Direction, RunWriter};

fn check_bidi_resolve(text: &str, base_dir: BaseDirection, cap: usize, first_ctrl: Option<usize>) {
    let len = text.len();
    let mut output = [const { BidiRun::empty() }; 4];

    match BidiText::resolve(text, 0..len, base_dir, &mut output[..cap]) {
        Ok(bidi) => {
            assert!(first_ctrl.is_none());
            assert_eq!(bidi.text(), 0..len);
            let runs = bidi.logical_runs();
            assert!(runs.len() <= cap);

            if len == 0 {
                assert!(runs.is_empty());
            } else {
                assert!(!runs.is_empty());
                assert_eq!(runs[0].text.start, 0);
                let mut cursor = 0usize;
                for i in 0..runs.len() {
                    let run = &runs[i];
                    assert_eq!(run.text.start, cursor);
                    assert!(run.text.start < run.text.end);
                    assert!(run.text.end <= len);
                    assert!(text.is_char_boundary(run.text.start));
                    assert!(text.is_char_boundary(run.text.end));
                    assert!(run.level <= 2);
                    assert_eq!(Direction::from_level(run.level), run.direction);
                    if i > 0 {
                        // Maximally coalesced: adjacent logical runs must alternate direction.
                        assert_ne!(runs[i - 1].direction, run.direction);
                    }
                    cursor = run.text.end;
                }
                assert_eq!(cursor, len);

                // When the LTR byte fast path fires, confirm exact equivalence with general `resolve_runs`.
                if base_dir != BaseDirection::RightToLeft && utf8_bytes_ltr_safe(text.as_bytes()) {
                    let mut general_buf = [const { BidiRun::empty() }; 4];
                    let mut writer = RunWriter::new(&mut general_buf, Direction::LeftToRight);
                    resolve_runs(text, 0..len, Direction::LeftToRight, &mut writer).unwrap();
                    let general_runs = writer.finish().unwrap();
                    assert_eq!(runs, general_runs);
                }
            }
        }
        Err(BidiError::UnsupportedControl { offset }) => {
            assert_eq!(Some(offset), first_ctrl);
        }
        Err(BidiError::InsufficientCapacity { required }) => {
            assert!(first_ctrl.is_none());
            assert!(required > cap && required <= 4);
            let mut exact = [const { BidiRun::empty() }; 4];
            let bidi = BidiText::resolve(text, 0..len, base_dir, &mut exact[..required]).unwrap();
            assert_eq!(bidi.logical_runs().len(), required);
        }
        Err(BidiError::InvalidTextRange) => unreachable!("0..len is always a valid range"),
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn proof_bidi_ltr_fast_path_eq_general() {
    let dir_tag: u8 = kani::any();
    kani::assume(dir_tag < 3);
    let base_dir = match dir_tag {
        0 => BaseDirection::Auto,
        1 => BaseDirection::LeftToRight,
        _ => BaseDirection::RightToLeft,
    };

    let cap: usize = kani::any();
    kani::assume(cap <= 4);

    let tag: u8 = kani::any();
    kani::assume(tag < 6);
    match tag {
        0 => check_bidi_resolve("", base_dir, cap, None),
        1 => check_bidi_resolve("a 1", base_dir, cap, None),
        2 => check_bidi_resolve("·°", base_dir, cap, None),
        3 => check_bidi_resolve("中a", base_dir, cap, None),
        4 => check_bidi_resolve("א", base_dir, cap, None),
        _ => check_bidi_resolve("aא", base_dir, cap, None),
    }
}

#[kani::proof]
#[kani::unwind(7)]
fn proof_bidi_rtl_and_controls_invariants() {
    let dir_tag: u8 = kani::any();
    kani::assume(dir_tag < 3);
    let base_dir = match dir_tag {
        0 => BaseDirection::Auto,
        1 => BaseDirection::LeftToRight,
        _ => BaseDirection::RightToLeft,
    };

    let cap: usize = kani::any();
    kani::assume(cap <= 4);

    let tag: u8 = kani::any();
    kani::assume(tag < 6);
    match tag {
        0 => check_bidi_resolve("אa", base_dir, cap, None),
        1 => check_bidi_resolve("a א", base_dir, cap, None),
        2 => check_bidi_resolve("א 1", base_dir, cap, None),
        3 => check_bidi_resolve("\u{0628}\u{0661}", base_dir, cap, None),
        4 => check_bidi_resolve("a\u{202E}b", base_dir, cap, Some(1)),
        _ => check_bidi_resolve("a\u{FE0F}א", base_dir, cap, None),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_bidi_invalid_text_range_rejected() {
    let text = "a中א";
    let len = text.len();
    let dir_tag: u8 = kani::any();
    kani::assume(dir_tag < 3);
    let base_dir = match dir_tag {
        0 => BaseDirection::Auto,
        1 => BaseDirection::LeftToRight,
        _ => BaseDirection::RightToLeft,
    };

    let start: usize = kani::any();
    let end: usize = kani::any();
    kani::assume(start <= len + 1 && end <= len + 1);
    let invalid =
        start > end || end > len || !text.is_char_boundary(start) || !text.is_char_boundary(end);
    kani::assume(invalid);

    let mut scratch = [const { BidiRun::empty() }; 1];
    assert_eq!(
        BidiText::resolve(text, start..end, base_dir, &mut scratch)
            .err()
            .unwrap(),
        BidiError::InvalidTextRange
    );
}

fn check_bidi_visual_reorder(levels: &[u8], cap: usize) {
    let n = levels.len();
    let mut logical = [const { BidiRun::empty() }; 4];
    let mut has_odd = false;
    for i in 0..n {
        let lvl = levels[i];
        if lvl & 1 == 1 {
            has_odd = true;
        }
        logical[i] = BidiRun {
            text: i..(i + 1),
            level: lvl,
            direction: Direction::from_level(lvl),
        };
    }

    let bidi = BidiText {
        text: 0..n,
        direction: Direction::LeftToRight,
        runs: &logical[..n],
    };

    let mut visual_buf = [const { BidiRun::empty() }; 4];
    match bidi.visual_runs_into(&mut visual_buf[..cap]) {
        Ok(visual) => {
            assert!(cap >= n);
            assert_eq!(visual.len(), n);
            let mut seen = [false; 4];
            for run in visual {
                let idx = run.text.start;
                assert!(idx < n);
                assert!(!seen[idx]);
                seen[idx] = true;
                assert_eq!(*run, logical[idx]);
            }
            for i in 0..n {
                assert!(seen[i]);
            }
            if !has_odd {
                assert_eq!(visual, &logical[..n]);
            }
        }
        Err(BidiError::InsufficientCapacity { required }) => {
            assert!(cap < n);
            assert_eq!(required, n);
        }
        Err(_) => unreachable!("visual_runs_into only fails on capacity"),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_bidi_visual_reorder_permutation_and_capacity() {
    let cap: usize = kani::any();
    kani::assume(cap <= 4);

    let tag: u8 = kani::any();
    kani::assume(tag < 10);
    match tag {
        0 => check_bidi_visual_reorder(&[], cap),
        1 => check_bidi_visual_reorder(&[0], cap),
        2 => check_bidi_visual_reorder(&[1], cap),
        3 => check_bidi_visual_reorder(&[0, 2, 0], cap),
        4 => check_bidi_visual_reorder(&[1, 1], cap),
        5 => check_bidi_visual_reorder(&[0, 1, 0], cap),
        6 => check_bidi_visual_reorder(&[1, 0, 1], cap),
        7 => check_bidi_visual_reorder(&[1, 2, 1], cap),
        8 => check_bidi_visual_reorder(&[2, 1, 2], cap),
        _ => check_bidi_visual_reorder(&[0, 1, 2, 1], cap),
    }
}
