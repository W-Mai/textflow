use crate::unicode::{graphemes, is_extend_scalar};

/// Column-width policy for East Asian Ambiguous characters (such as `★`, `…`, `※`).
///
/// Box-drawing (`U+2500..=U+259F`) and Braille (`U+2800..=U+28FF`) always measure
/// as 1 column regardless of this policy so borders and Braille plots never skew.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum AmbiguousWidth {
    #[default]
    Narrow,
    Wide,
}

impl AmbiguousWidth {
    /// Column width assigned to an East Asian Ambiguous scalar (`1` or `2`).
    #[inline]
    #[must_use]
    pub const fn cols(self) -> u8 {
        match self {
            Self::Narrow => 1,
            Self::Wide => 2,
        }
    }
}

/// Whether terminal emulators reliably agree on a grapheme cluster's rendered width.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum WidthStability {
    /// Universally agreed across terminals (ASCII, CJK ideographs, fullwidth, box-drawing, Braille).
    Stable,
    /// Terminals may disagree without Unicode Mode 2027 (ZWJ, VS15/VS16, flags, keycaps, skin tone).
    TerminalDependent,
}

/// Monospace / terminal cell width and cross-terminal agreement stability of one grapheme cluster.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct CellWidth {
    cols: u8,
    stability: WidthStability,
}

impl CellWidth {
    /// Zero-column control or combining-only cluster.
    pub const ZERO: Self = Self {
        cols: 0,
        stability: WidthStability::Stable,
    };

    /// Single-column stable cluster (printable ASCII, narrow scripts, box-drawing, Braille).
    pub const NARROW: Self = Self {
        cols: 1,
        stability: WidthStability::Stable,
    };

    /// Double-column stable cluster (CJK ideographs, kana, Hangul, fullwidth forms).
    pub const WIDE: Self = Self {
        cols: 2,
        stability: WidthStability::Stable,
    };

    /// Measure one extended grapheme cluster with the default [`AmbiguousWidth::Narrow`] policy.
    #[inline]
    #[must_use]
    pub fn of(cluster: &str) -> Self {
        Self::of_with(cluster, AmbiguousWidth::Narrow)
    }

    /// Measure one extended grapheme cluster under an explicit [`AmbiguousWidth`] policy.
    #[must_use]
    pub fn of_with(cluster: &str, policy: AmbiguousWidth) -> Self {
        let bytes = cluster.as_bytes();
        if bytes.is_empty() {
            return Self::ZERO;
        }
        // O(1) ASCII fast path.
        if bytes.len() == 1 {
            let b = bytes[0];
            return if (0x20..0x7F).contains(&b) {
                Self::NARROW
            } else {
                Self::ZERO
            };
        }

        let mut chars = cluster.chars();
        let Some(first) = chars.next() else {
            return Self::ZERO;
        };

        // Single-scalar non-ASCII fast path.
        if first.len_utf8() == cluster.len() {
            return single_scalar_cell_width(first, policy);
        }

        // Multi-scalar grapheme cluster inspection.
        let mut has_zwj = false;
        let mut has_vs15 = false;
        let mut has_vs16 = false;
        let mut has_keycap = false;
        let mut has_skin_tone = false;
        let mut regional_count = 0u8;
        let mut has_wide = false;
        let mut has_emoji_pres = false;
        let mut has_box_or_braille = false;
        let mut has_ambiguous = false;
        let mut has_visible_base = false;

        for ch in cluster.chars() {
            let v = ch as u32;
            match v {
                0x200D => has_zwj = true,
                0xFE0E => has_vs15 = true,
                0xFE0F => has_vs16 = true,
                0x20E3 => has_keycap = true,
                0x1F3FB..=0x1F3FF => has_skin_tone = true,
                0x1F1E6..=0x1F1FF => regional_count = regional_count.saturating_add(1),
                _ => {}
            }
            if is_box_or_braille(ch) {
                has_box_or_braille = true;
                has_visible_base = true;
            } else if is_emoji_presentation(ch) {
                has_emoji_pres = true;
                has_visible_base = true;
            } else if is_wide_non_emoji(ch) {
                has_wide = true;
                has_visible_base = true;
            } else if is_ambiguous(ch) {
                has_ambiguous = true;
                has_visible_base = true;
            } else if !is_zero_width_scalar(ch) {
                has_visible_base = true;
            }
        }

        // Box-drawing & Braille stay 1 column unless explicitly promoted by VS16.
        if has_box_or_braille && !has_vs16 && !has_zwj {
            return Self::NARROW;
        }
        // ZWJ sequences, keycaps, flag pairs, skin-tone emoji, and VS16 emoji presentation.
        if has_zwj || has_keycap || regional_count >= 2 || has_skin_tone || has_vs16 {
            return Self {
                cols: 2,
                stability: WidthStability::TerminalDependent,
            };
        }
        if has_wide {
            return Self::WIDE;
        }
        // Text presentation selector (VS15) without ZWJ narrows emoji to 1 column.
        if has_vs15 {
            return Self {
                cols: 1,
                stability: WidthStability::TerminalDependent,
            };
        }
        if has_emoji_pres || regional_count == 1 {
            return Self {
                cols: 2,
                stability: WidthStability::TerminalDependent,
            };
        }
        if has_ambiguous {
            return Self {
                cols: policy.cols(),
                stability: WidthStability::Stable,
            };
        }
        if has_visible_base {
            Self::NARROW
        } else {
            Self::ZERO
        }
    }

    /// Number of monospace columns occupied (`0`, `1`, or `2`).
    #[inline]
    #[must_use]
    pub const fn cols(self) -> u8 {
        self.cols
    }

    /// Cross-terminal width agreement classification.
    #[inline]
    #[must_use]
    pub const fn stability(self) -> WidthStability {
        self.stability
    }

    /// Returns `true` when terminals may disagree on column width without Mode 2027.
    #[inline]
    #[must_use]
    pub const fn is_terminal_dependent(self) -> bool {
        matches!(self.stability, WidthStability::TerminalDependent)
    }
}

fn single_scalar_cell_width(ch: char, policy: AmbiguousWidth) -> CellWidth {
    if is_zero_width_scalar(ch) {
        return CellWidth::ZERO;
    }
    if is_box_or_braille(ch) {
        return CellWidth::NARROW;
    }
    if is_wide_non_emoji(ch) {
        return CellWidth::WIDE;
    }
    if is_emoji_presentation(ch) || matches!(ch as u32, 0x1F1E6..=0x1F1FF) {
        return CellWidth {
            cols: 2,
            stability: WidthStability::TerminalDependent,
        };
    }
    if is_ambiguous(ch) {
        return CellWidth {
            cols: policy.cols(),
            stability: WidthStability::Stable,
        };
    }
    CellWidth::NARROW
}

/// Total display columns of `text` under [`AmbiguousWidth::Narrow`].
#[inline]
#[must_use]
pub fn display_width(text: &str) -> usize {
    display_width_with(text, AmbiguousWidth::Narrow)
}

/// Total display columns of `text` under an explicit [`AmbiguousWidth`] policy.
#[must_use]
pub fn display_width_with(text: &str, policy: AmbiguousWidth) -> usize {
    let mut total = 0usize;
    for cluster in graphemes(text) {
        total = total.saturating_add(usize::from(CellWidth::of_with(cluster.text, policy).cols()));
    }
    total
}

#[inline]
pub(crate) fn is_box_or_braille(character: char) -> bool {
    matches!(character as u32, 0x2500..=0x259F | 0x2800..=0x28FF)
}

#[inline]
pub(crate) fn is_zero_width_scalar(character: char) -> bool {
    let v = character as u32;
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
    ) || is_extend_scalar(v)
}

/// East Asian Wide / Fullwidth scalars excluding Emoji (`ExtendedPictographic`).
#[inline]
pub(crate) fn is_wide_non_emoji(character: char) -> bool {
    matches!(
        character as u32,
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
#[inline]
pub(crate) fn is_emoji_presentation(character: char) -> bool {
    matches!(
        character as u32,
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

/// Wide characters for CJK/Emoji line-breaking opportunities.
#[inline]
pub(crate) fn is_wide(character: char) -> bool {
    is_wide_non_emoji(character) || is_emoji_presentation(character)
}

/// Common East Asian Ambiguous symbols (explicitly excluding Box-Drawing & Braille).
#[inline]
pub(crate) fn is_ambiguous(character: char) -> bool {
    let v = character as u32;
    if is_box_or_braille(character) {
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

pub(crate) fn is_open_punctuation(character: char) -> bool {
    matches!(
        character,
        '(' | '['
            | '{'
            | '<'
            | '（'
            | '「'
            | '『'
            | '【'
            | '〔'
            | '〈'
            | '《'
            | '⦗'
            | '⟨'
            | '‘'
            | '“'
    )
}

pub(crate) fn is_close_punctuation(character: char) -> bool {
    matches!(
        character,
        '.' | ','
            | ';'
            | ':'
            | '!'
            | '?'
            | '。'
            | '，'
            | '、'
            | '？'
            | '！'
            | '：'
            | '；'
            | ')'
            | ']'
            | '}'
            | '>'
            | '）'
            | '」'
            | '』'
            | '】'
            | '〕'
            | '〉'
            | '》'
            | '⦘'
            | '⟩'
            | '’'
            | '”'
            | '|'
            | '｜'
            | '·'
            | '/'
            | '—'
            | '～'
    )
}
