use crate::unicode::graphemes;
use crate::unicode_math::{
    is_ambiguous_scalar_u32, is_box_or_braille_scalar_u32, is_close_punctuation_scalar_u32,
    is_emoji_presentation_scalar_u32, is_open_punctuation_scalar_u32, is_wide_non_emoji_scalar_u32,
    is_zero_width_scalar_u32,
};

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
    is_box_or_braille_scalar_u32(character as u32)
}

#[inline]
pub(crate) fn is_zero_width_scalar(character: char) -> bool {
    is_zero_width_scalar_u32(character as u32)
}

/// East Asian Wide / Fullwidth scalars excluding Emoji (`ExtendedPictographic`).
#[inline]
pub(crate) fn is_wide_non_emoji(character: char) -> bool {
    is_wide_non_emoji_scalar_u32(character as u32)
}

/// Unicode `Emoji_Presentation=Yes` scalars (default 2-column emoji even without VS16).
#[inline]
pub(crate) fn is_emoji_presentation(character: char) -> bool {
    is_emoji_presentation_scalar_u32(character as u32)
}

/// Common East Asian Ambiguous symbols (explicitly excluding Box-Drawing & Braille).
#[inline]
pub(crate) fn is_ambiguous(character: char) -> bool {
    is_ambiguous_scalar_u32(character as u32)
}

#[inline]
pub(crate) fn is_open_punctuation(character: char) -> bool {
    is_open_punctuation_scalar_u32(character as u32)
}

#[inline]
pub(crate) fn is_close_punctuation(character: char) -> bool {
    is_close_punctuation_scalar_u32(character as u32)
}

#[cfg(test)]
#[path = "../tests/unit/properties.rs"]
mod tests;

#[cfg(kani)]
#[path = "../proofs/kani/properties.rs"]
mod kani_proofs;
