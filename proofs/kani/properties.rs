use super::{
    is_box_or_braille, single_scalar_cell_width, AmbiguousWidth, CellWidth, WidthStability,
};
use crate::unicode_math::is_wide_single_scalar_u32;

fn pick_cluster_scalar(tag: u8) -> &'static str {
    match tag & 0x0F {
        0 => "a",
        1 => " ",
        2 => "\n",
        3 => "\u{0301}",
        4 => "\u{200D}",
        5 => "\u{FE0E}",
        6 => "\u{FE0F}",
        7 => "\u{20E3}",
        8 => "\u{1F3FD}",
        9 => "\u{1F1E8}",
        10 => "中",
        11 => "\u{1F44D}",
        12 => "─",
        13 => "⣿",
        14 => "★",
        _ => "\u{0308}",
    }
}

fn append_scalar_12(buf: &mut [u8; 12], len: &mut usize, piece: &str) {
    let b = piece.as_bytes();
    let l = *len;
    match b.len() {
        1 => buf[l] = b[0],
        2 => {
            buf[l] = b[0];
            buf[l + 1] = b[1];
        }
        3 => {
            buf[l] = b[0];
            buf[l + 1] = b[1];
            buf[l + 2] = b[2];
        }
        4 => {
            buf[l] = b[0];
            buf[l + 1] = b[1];
            buf[l + 2] = b[2];
            buf[l + 3] = b[3];
        }
        _ => {}
    }
    *len = l + b.len();
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_cell_width_single_scalar_unrestricted() {
    assert_eq!(CellWidth::of(""), CellWidth::ZERO);
    assert_eq!(
        CellWidth::of_with("", AmbiguousWidth::Wide),
        CellWidth::ZERO
    );

    let ch: char = kani::any();
    let mut buf = [0u8; 4];
    let s = ch.encode_utf8(&mut buf);

    let narrow = CellWidth::of(s);
    let wide = CellWidth::of_with(s, AmbiguousWidth::Wide);

    assert!(narrow.cols() <= 2);
    assert!(wide.cols() <= 2);
    assert!(narrow.cols() <= wide.cols());

    // ASCII fast path must agree identically with `single_scalar_cell_width`.
    assert_eq!(narrow, single_scalar_cell_width(ch, AmbiguousWidth::Narrow));
    assert_eq!(wide, single_scalar_cell_width(ch, AmbiguousWidth::Wide));

    // Narrow policy width == 2 agrees with `unicode_math::is_wide_single_scalar_u32`.
    assert_eq!(narrow.cols() == 2, is_wide_single_scalar_u32(ch as u32));

    // Box-drawing and Braille are unconditionally 1-column Stable under both policies.
    if is_box_or_braille(ch) {
        assert_eq!(narrow, CellWidth::NARROW);
        assert_eq!(wide, CellWidth::NARROW);
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn proof_cell_width_multi_scalar_rules() {
    let three_scalars: bool = kani::any();

    let mut buf = [0u8; 12];
    let mut len = 0usize;
    let mut has_box_or_braille = false;
    let mut has_vs16 = false;
    let mut has_zwj = false;
    let mut has_keycap = false;
    let mut has_skin_tone = false;
    let mut regional_count = 0u8;

    let mut push = |tag: u8| {
        let piece = pick_cluster_scalar(tag);
        match tag & 0x0F {
            4 => has_zwj = true,
            6 => has_vs16 = true,
            7 => has_keycap = true,
            8 => has_skin_tone = true,
            9 => regional_count += 1,
            12 | 13 => has_box_or_braille = true,
            _ => {}
        }
        append_scalar_12(&mut buf, &mut len, piece);
    };

    push(kani::any());
    push(kani::any());
    if three_scalars {
        push(kani::any());
    }

    let cluster = core::str::from_utf8(&buf[..len]).unwrap();
    let narrow = CellWidth::of(cluster);
    let wide = CellWidth::of_with(cluster, AmbiguousWidth::Wide);

    assert!(narrow.cols() <= 2);
    assert!(wide.cols() <= 2);
    assert!(narrow.cols() <= wide.cols());

    if has_box_or_braille && !has_vs16 && !has_zwj {
        assert_eq!(narrow, CellWidth::NARROW);
        assert_eq!(wide, CellWidth::NARROW);
    } else if has_zwj || has_keycap || regional_count >= 2 || has_skin_tone || has_vs16 {
        assert_eq!(narrow.cols(), 2);
        assert_eq!(wide.cols(), 2);
        assert_eq!(narrow.stability(), WidthStability::TerminalDependent);
        assert_eq!(wide.stability(), WidthStability::TerminalDependent);
        assert!(narrow.is_terminal_dependent());
    }
}
