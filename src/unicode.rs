use core::iter::FusedIterator;
use core::ops::Range;

#[cfg(any(feature = "unicode", test))]
pub use crate::properties::{
    display_width, display_width_with, AmbiguousWidth, CellWidth, WidthStability,
};
use crate::properties::{is_close_punctuation, is_open_punctuation};
use crate::unicode_math::{
    grapheme_break, grapheme_class_u32, is_box_or_braille_scalar_u32,
    is_close_punctuation_scalar_u32, is_devanagari_consonant_scalar_u32,
    is_emoji_presentation_scalar_u32, is_open_punctuation_scalar_u32, is_wide_non_emoji_scalar_u32,
    is_wide_single_scalar_u32, GraphemeClass,
};
#[cfg(feature = "unicode")]
use crate::unicode_math::{
    script_u32, SCRIPT_ARABIC, SCRIPT_COMMON, SCRIPT_CYRILLIC, SCRIPT_DEVANAGARI, SCRIPT_GREEK,
    SCRIPT_HAN, SCRIPT_HANGUL, SCRIPT_HEBREW, SCRIPT_HIRAGANA, SCRIPT_INHERITED, SCRIPT_KATAKANA,
    SCRIPT_LATIN, SCRIPT_THAI,
};

#[cfg(feature = "unicode")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Script {
    Common,
    Inherited,
    Latin,
    Greek,
    Cyrillic,
    Hebrew,
    Arabic,
    Thai,
    Devanagari,
    Han,
    Hiragana,
    Katakana,
    Hangul,
    Unknown,
}

#[cfg(feature = "unicode")]
impl Script {
    pub fn of(character: char) -> Self {
        script(character)
    }

    pub const fn iso15924_tag(self) -> [u8; 4] {
        match self {
            Self::Common => *b"Zyyy",
            Self::Inherited => *b"Zinh",
            Self::Latin => *b"Latn",
            Self::Greek => *b"Grek",
            Self::Cyrillic => *b"Cyrl",
            Self::Hebrew => *b"Hebr",
            Self::Arabic => *b"Arab",
            Self::Thai => *b"Thai",
            Self::Devanagari => *b"Deva",
            Self::Han => *b"Hani",
            Self::Hiragana => *b"Hira",
            Self::Katakana => *b"Kana",
            Self::Hangul => *b"Hang",
            Self::Unknown => *b"Zzzz",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Grapheme<'a> {
    pub text: &'a str,
    pub range: Range<usize>,
}

impl AsRef<str> for Grapheme<'_> {
    #[inline]
    fn as_ref(&self) -> &str {
        self.text
    }
}

#[cfg(any(feature = "unicode", test))]
impl Grapheme<'_> {
    /// Monospace / terminal cell width under the default [`AmbiguousWidth::Narrow`] policy.
    #[inline]
    #[must_use]
    pub fn cell_width(&self) -> CellWidth {
        CellWidth::of(self.text)
    }

    /// Monospace / terminal cell width under an explicit [`AmbiguousWidth`] policy.
    #[inline]
    #[must_use]
    pub fn cell_width_with(&self, policy: AmbiguousWidth) -> CellWidth {
        CellWidth::of_with(self.text, policy)
    }
}

pub struct Graphemes<'a> {
    text: &'a str,
    start: usize,
    end: usize,
}

pub fn graphemes(text: &str) -> Graphemes<'_> {
    Graphemes {
        text,
        start: 0,
        end: text.len(),
    }
}

/// Compute the end byte offset of the grapheme cluster beginning at `start` within `text[..limit]`.
#[inline]
fn next_cluster_end(text: &str, start: usize, limit: usize) -> usize {
    if start >= limit {
        return start;
    }
    let bytes = text.as_bytes();
    let b0 = bytes[start];
    // Printable ASCII (`0x20..=0x7E`, 1 byte), Latin-1 (`0xC2 A0..=BF` and `0xC3`, 2 bytes),
    // CJK/Kana/punctuation (`0xE3..=0xE9`, 3 bytes), and fullwidth forms (`0xEF BC..=BF`, 3 bytes)
    // are strictly `GraphemeClass::Other` or `ExtendedPictographic` and never Devanagari
    // consonants. A break always follows unless the next scalar is `Extend | Zwj | SpacingMark`,
    // none of which lie in ASCII (`< 0x80`), `0xC2..=0xC3`, `0xE3..=0xE9`, or `0xEF BC..=BF`.
    let fast_len = if (0x20..=0x7E).contains(&b0) {
        1
    } else if b0 == 0xC3 || (b0 == 0xC2 && start + 1 < limit && bytes[start + 1] >= 0xA0) {
        2
    } else if (0xE3..=0xE9).contains(&b0)
        || (b0 == 0xEF && start + 1 < limit && bytes[start + 1] >= 0xBC)
    {
        3
    } else {
        0
    };
    if fast_len != 0 {
        let next_pos = start + fast_len;
        if next_pos >= limit {
            return limit;
        }
        let nb = bytes[next_pos];
        if nb < 0x80
            || matches!(nb, 0xC2..=0xC3 | 0xE3..=0xE9)
            || (nb == 0xEF && next_pos + 1 < limit && bytes[next_pos + 1] >= 0xBC)
        {
            return next_pos;
        }
    }

    next_cluster_end_slow(text, start, limit)
}

#[cold]
#[inline(never)]
fn next_cluster_end_slow(text: &str, start: usize, limit: usize) -> usize {
    if start >= limit {
        return start;
    }
    let mut chars = text[start..limit].char_indices();
    let Some((_, first)) = chars.next() else {
        return start;
    };
    let mut previous = grapheme_class(first);
    let mut regional_count = usize::from(previous == GraphemeClass::Regional);
    let mut indic_consonant = devanagari_consonant(first);
    let mut indic_linked = false;
    let mut end = start + first.len_utf8();

    for (offset, character) in chars {
        let next = grapheme_class(character);
        let indic_conjunct = indic_consonant && indic_linked && devanagari_consonant(character);
        if grapheme_break(previous, next, regional_count) && !indic_conjunct {
            break;
        }
        end = start + offset + character.len_utf8();
        if next == GraphemeClass::Regional {
            regional_count += 1;
        } else if !matches!(next, GraphemeClass::Extend | GraphemeClass::Zwj) {
            regional_count = 0;
        }
        if character == '\u{094D}' && indic_consonant {
            indic_linked = true;
        } else if devanagari_consonant(character) {
            indic_consonant = true;
            indic_linked = false;
        } else if !matches!(next, GraphemeClass::Extend | GraphemeClass::Zwj) {
            indic_consonant = false;
            indic_linked = false;
        }
        previous = next;
    }

    end
}

/// Find a guaranteed grapheme boundary `a` with `lower <= a < offset` so forward
/// scanning from `a` matches scanning from `lower` identically (including RI parity).
fn safe_grapheme_anchor(text: &str, lower: usize, offset: usize) -> usize {
    let slice = &text[lower..offset];
    let mut rev = slice.char_indices().rev();
    let Some((first_rel, first_ch)) = rev.next() else {
        return lower;
    };
    let mut next_pos = lower + first_rel;
    let mut next_class = grapheme_class(first_ch);

    for (rel, prev_ch) in rev {
        let prev_class = grapheme_class(prev_ch);
        let guaranteed_break = match prev_class {
            GraphemeClass::Lf | GraphemeClass::Control => true,
            GraphemeClass::Cr => next_class != GraphemeClass::Lf,
            GraphemeClass::Other if !devanagari_consonant(prev_ch) => !matches!(
                next_class,
                GraphemeClass::Extend | GraphemeClass::Zwj | GraphemeClass::SpacingMark
            ),
            _ => false,
        };
        if guaranteed_break {
            return next_pos;
        }
        next_pos = lower + rel;
        next_class = prev_class;
    }

    lower
}

impl<'a> Iterator for Graphemes<'a> {
    type Item = Grapheme<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.start >= self.end {
            return None;
        }
        let start = self.start;
        let end = next_cluster_end(self.text, start, self.end);
        self.start = end;
        Some(Grapheme {
            text: &self.text[start..end],
            range: start..end,
        })
    }
}

impl<'a> DoubleEndedIterator for Graphemes<'a> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.start >= self.end {
            return None;
        }
        let end = self.end;
        let anchor = safe_grapheme_anchor(self.text, self.start, end);
        let mut cursor = anchor;
        let mut last_start = anchor;
        while cursor < end {
            last_start = cursor;
            cursor = next_cluster_end(self.text, cursor, end);
        }
        self.end = last_start;
        Some(Grapheme {
            text: &self.text[last_start..end],
            range: last_start..end,
        })
    }
}

impl FusedIterator for Graphemes<'_> {}

#[cfg(any(feature = "unicode", test))]
#[inline]
fn floor_char(text: &str, offset: usize) -> usize {
    let mut pos = offset.min(text.len());
    while pos > 0 && !text.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

/// Returns `true` if `offset` lies on an extended grapheme cluster boundary
/// (including `0` and `text.len()`). Returns `false` if out-of-bounds or mid-UTF-8.
///
/// Mirrors [`str::is_char_boundary`].
#[cfg(any(feature = "unicode", test))]
#[must_use]
pub fn is_grapheme_boundary(text: &str, offset: usize) -> bool {
    if offset == 0 || offset == text.len() {
        return true;
    }
    if offset > text.len() || !text.is_char_boundary(offset) {
        return false;
    }
    let anchor = safe_grapheme_anchor(text, 0, offset);
    let mut cursor = anchor;
    while cursor < offset {
        cursor = next_cluster_end(text, cursor, text.len());
    }
    cursor == offset
}

/// Nearest extended grapheme boundary `<= offset` (idempotent; saturates at `0` / `text.len()`).
///
/// Mirrors [`str::floor_char_boundary`].
#[cfg(any(feature = "unicode", test))]
#[must_use]
pub fn floor_grapheme_boundary(text: &str, offset: usize) -> usize {
    if offset >= text.len() {
        return text.len();
    }
    if offset == 0 {
        return 0;
    }
    let target = floor_char(text, offset);
    if target == 0 {
        return 0;
    }
    let anchor = safe_grapheme_anchor(text, 0, target);
    let mut cursor = anchor;
    let mut last = anchor;
    while cursor <= target {
        last = cursor;
        if cursor == text.len() {
            break;
        }
        cursor = next_cluster_end(text, cursor, text.len());
    }
    last
}

/// Nearest extended grapheme boundary `>= offset` (idempotent; saturates at `text.len()`).
///
/// Mirrors [`str::ceil_char_boundary`].
#[cfg(any(feature = "unicode", test))]
#[must_use]
pub fn ceil_grapheme_boundary(text: &str, offset: usize) -> usize {
    if offset == 0 {
        return 0;
    }
    if offset >= text.len() {
        return text.len();
    }
    let target = floor_char(text, offset);
    let anchor = if target == 0 {
        0
    } else {
        safe_grapheme_anchor(text, 0, target)
    };
    let mut cursor = anchor;
    while cursor < offset {
        cursor = next_cluster_end(text, cursor, text.len());
    }
    cursor
}

/// Byte offset of the extended grapheme boundary strictly preceding `offset`,
/// or `None` when `offset == 0` (or `text` is empty).
#[cfg(any(feature = "unicode", test))]
#[must_use]
pub fn prev_grapheme_boundary(text: &str, offset: usize) -> Option<usize> {
    if offset == 0 || text.is_empty() {
        return None;
    }
    if offset > text.len() {
        return Some(text.len());
    }
    let target = floor_char(text, offset);
    let anchor = if target == 0 {
        0
    } else {
        safe_grapheme_anchor(text, 0, target)
    };
    let mut cursor = anchor;
    let mut prev = anchor;
    while cursor < offset {
        prev = cursor;
        cursor = next_cluster_end(text, cursor, text.len());
    }
    Some(prev)
}

/// Byte offset of the extended grapheme boundary strictly following `offset`,
/// or `None` when `offset >= text.len()`.
#[cfg(any(feature = "unicode", test))]
#[must_use]
pub fn next_grapheme_boundary(text: &str, offset: usize) -> Option<usize> {
    if offset >= text.len() {
        return None;
    }
    let start = floor_grapheme_boundary(text, offset);
    let mut cursor = next_cluster_end(text, start, text.len());
    while cursor <= offset && cursor < text.len() {
        cursor = next_cluster_end(text, cursor, text.len());
    }
    Some(cursor)
}

#[inline]
fn devanagari_consonant(character: char) -> bool {
    is_devanagari_consonant_scalar_u32(character as u32)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LineBreakKind {
    Allowed,
    Mandatory,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LineBreak {
    pub offset: usize,
    pub kind: LineBreakKind,
}

/// Supplies additional line breaks at validated grapheme boundaries.
#[cfg(feature = "shaping")]
pub trait LineBreakProvider {
    /// Returns an additional break for `offset`, or `None` to preserve the built-in result.
    fn break_at(&self, text: &str, offset: usize) -> Option<LineBreakKind>;
}

pub struct LineBreaks<'a> {
    text: &'a str,
    // `pos == usize::MAX` marks the terminal mandatory break as already emitted
    // (valid `&str` lengths are always `<= isize::MAX < usize::MAX`).
    pos: usize,
    next_pos: usize,
}

pub fn line_breaks(text: &str) -> LineBreaks<'_> {
    let next_pos = next_cluster_end(text, 0, text.len());
    LineBreaks {
        text,
        pos: 0,
        next_pos,
    }
}

pub(crate) fn hard_break_len(text: &str) -> usize {
    match text.as_bytes() {
        [b'\r', b'\n', ..] => 2,
        [b'\r' | b'\n', ..] => 1,
        _ => 0,
    }
}

#[cfg(feature = "shaping")]
pub(crate) fn is_hard_break(text: &str) -> bool {
    let len = hard_break_len(text);
    len != 0 && len == text.len()
}

impl Iterator for LineBreaks<'_> {
    type Item = LineBreak;

    fn next(&mut self) -> Option<Self::Item> {
        let len = self.text.len();
        let bytes = self.text.as_bytes();
        while self.pos < len {
            let start = self.pos;
            let offset = self.next_pos;
            self.pos = offset;
            let peek_end = if offset < len {
                next_cluster_end(self.text, offset, len)
            } else {
                offset
            };
            self.next_pos = peek_end;

            let cluster = &self.text[start..offset];
            let next_cluster = (offset < peek_end).then(|| &self.text[offset..peek_end]);

            let kind = if offset - start == 1 {
                let b = bytes[start];
                match b {
                    b'\r' | b'\n' => Some(LineBreakKind::Mandatory),
                    b' ' | b'\t' => {
                        let next_is_space = match next_cluster {
                            None => false,
                            Some(next) if next.len() == 1 => {
                                matches!(next.as_bytes()[0], b' ' | b'\t')
                            }
                            Some(next) => next.chars().next().is_some_and(is_space),
                        };
                        (!next_is_space).then_some(LineBreakKind::Allowed)
                    }
                    b'-' | b'/' => Some(LineBreakKind::Allowed),
                    _ => match next_cluster {
                        Some(next)
                            if next.len() > 1 && allows_wide_cluster_break(cluster, next) =>
                        {
                            Some(LineBreakKind::Allowed)
                        }
                        _ => None,
                    },
                }
            } else {
                let first = cluster.chars().next()?;
                let separator = hard_break_len(cluster);
                if separator != 0 && separator == cluster.len() {
                    Some(LineBreakKind::Mandatory)
                } else if first == '\u{200B}' {
                    Some(LineBreakKind::Allowed)
                } else if is_space(first) {
                    let next_is_space = match next_cluster {
                        None => false,
                        Some(next) if next.len() == 1 => {
                            matches!(next.as_bytes()[0], b' ' | b'\t')
                        }
                        Some(next) => next.chars().next().is_some_and(is_space),
                    };
                    (!next_is_space).then_some(LineBreakKind::Allowed)
                } else if matches!(first, '-' | '/' | '\u{2010}' | '\u{2013}')
                    || next_cluster.is_some_and(|next| allows_wide_cluster_break(cluster, next))
                {
                    Some(LineBreakKind::Allowed)
                } else {
                    None
                }
            };

            if let Some(kind) = kind {
                if offset == len {
                    self.pos = usize::MAX;
                    return Some(LineBreak {
                        offset,
                        kind: LineBreakKind::Mandatory,
                    });
                }
                return Some(LineBreak { offset, kind });
            }
        }
        if self.pos == usize::MAX {
            None
        } else {
            self.pos = usize::MAX;
            Some(LineBreak {
                offset: len,
                kind: LineBreakKind::Mandatory,
            })
        }
    }
}

impl FusedIterator for LineBreaks<'_> {}

#[cfg(feature = "unicode")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScriptRun {
    pub text: Range<usize>,
    pub script: Script,
}

#[cfg(feature = "unicode")]
pub fn script_runs(text: &str) -> ScriptRuns<'_> {
    ScriptRuns {
        text,
        graphemes: graphemes(text),
        pending: None,
    }
}

#[cfg(feature = "unicode")]
pub struct ScriptRuns<'a> {
    text: &'a str,
    graphemes: Graphemes<'a>,
    pending: Option<Grapheme<'a>>,
}

#[cfg(feature = "unicode")]
impl Iterator for ScriptRuns<'_> {
    type Item = ScriptRun;

    fn next(&mut self) -> Option<Self::Item> {
        let first = self.pending.take().or_else(|| self.graphemes.next())?;
        let start = first.range.start;
        let mut run_script = strong_script(first.text);

        for cluster in self.graphemes.by_ref() {
            let next_script = strong_script(cluster.text);
            if run_script.is_none() {
                run_script = next_script;
            } else if next_script.is_some() && next_script != run_script {
                self.pending = Some(cluster);
                break;
            }
        }

        let end = self
            .pending
            .as_ref()
            .map_or(self.text.len(), |cluster| cluster.range.start);
        Some(ScriptRun {
            text: start..end,
            script: run_script.unwrap_or(Script::Common),
        })
    }
}

#[inline]
fn grapheme_class(character: char) -> GraphemeClass {
    grapheme_class_u32(character as u32)
}

#[cfg(feature = "unicode")]
#[inline]
fn script(character: char) -> Script {
    match script_u32(character as u32) {
        SCRIPT_COMMON => Script::Common,
        SCRIPT_INHERITED => Script::Inherited,
        SCRIPT_LATIN => Script::Latin,
        SCRIPT_GREEK => Script::Greek,
        SCRIPT_CYRILLIC => Script::Cyrillic,
        SCRIPT_HEBREW => Script::Hebrew,
        SCRIPT_ARABIC => Script::Arabic,
        SCRIPT_THAI => Script::Thai,
        SCRIPT_DEVANAGARI => Script::Devanagari,
        SCRIPT_HAN => Script::Han,
        SCRIPT_HIRAGANA => Script::Hiragana,
        SCRIPT_KATAKANA => Script::Katakana,
        SCRIPT_HANGUL => Script::Hangul,
        _ => Script::Unknown,
    }
}

#[cfg(feature = "unicode")]
pub(crate) fn strong_script(grapheme: &str) -> Option<Script> {
    grapheme
        .chars()
        .map(script)
        .find(|script| !matches!(script, Script::Common | Script::Inherited | Script::Unknown))
}

fn is_space(character: char) -> bool {
    matches!(
        character,
        ' ' | '\t' | '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{3000}'
    )
}

/// Direct equivalent of `CellWidth::of(cluster).cols() == 2` decoupled from `AmbiguousWidth`.
fn cluster_is_wide(cluster: &str) -> bool {
    if cluster.len() <= 1 {
        return false;
    }
    let Some(first) = cluster.chars().next() else {
        return false;
    };
    if first.len_utf8() == cluster.len() {
        return is_wide_single_scalar_u32(first as u32);
    }
    let mut has_zwj = false;
    let mut has_vs15 = false;
    let mut has_vs16 = false;
    let mut has_keycap = false;
    let mut has_skin_tone = false;
    let mut regional_count = 0u8;
    let mut has_wide = false;
    let mut has_emoji_pres = false;
    let mut has_box_or_braille = false;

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
        if is_box_or_braille_scalar_u32(v) {
            has_box_or_braille = true;
        } else if is_emoji_presentation_scalar_u32(v) {
            has_emoji_pres = true;
        } else if is_wide_non_emoji_scalar_u32(v) {
            has_wide = true;
        }
    }

    if has_box_or_braille && !has_vs16 && !has_zwj {
        return false;
    }
    if has_zwj || has_keycap || regional_count >= 2 || has_skin_tone || has_vs16 || has_wide {
        return true;
    }
    if has_vs15 {
        return false;
    }
    has_emoji_pres || regional_count == 1
}

/// True for a single 3-byte UTF-8 Han ideograph in `U+4000..=U+4DBF | U+4E00..=U+9FFF`
/// (explicitly excluding Yijing Hexagrams `U+4DC0..=U+4DFF`, UTF-8 `0xE4 0xB7`).
#[inline]
fn is_single_han_utf8(bytes: &[u8]) -> bool {
    bytes.len() == 3 && (0xE4..=0xE9).contains(&bytes[0]) && !(bytes[0] == 0xE4 && bytes[1] == 0xB7)
}

fn allows_wide_cluster_break(previous: &str, next: &str) -> bool {
    let pb = previous.as_bytes();
    let nb = next.as_bytes();
    if pb.is_empty() || nb.is_empty() {
        return false;
    }
    if pb.len() == 1 && nb.len() == 1 {
        return false;
    }
    let prev_han = is_single_han_utf8(pb);
    let next_han = is_single_han_utf8(nb);
    if prev_han && next_han {
        return true;
    }
    if pb.len() == 1 {
        if is_open_punctuation_scalar_u32(u32::from(pb[0])) {
            return false;
        }
        if next_han {
            return true;
        }
        let Some(next_ch) = next.chars().next() else {
            return false;
        };
        return !is_close_punctuation(next_ch) && cluster_is_wide(next);
    }
    if nb.len() == 1 {
        if is_close_punctuation_scalar_u32(u32::from(nb[0])) {
            return false;
        }
        if prev_han {
            return true;
        }
        let Some(prev_ch) = previous.chars().next() else {
            return false;
        };
        return !is_open_punctuation(prev_ch) && cluster_is_wide(previous);
    }
    let Some(prev_ch) = previous.chars().next() else {
        return false;
    };
    let Some(next_ch) = next.chars().next() else {
        return false;
    };
    !is_open_punctuation(prev_ch)
        && !is_close_punctuation(next_ch)
        && (prev_han || next_han || cluster_is_wide(previous) || cluster_is_wide(next))
}

#[cfg(test)]
#[path = "../tests/unit/unicode.rs"]
mod tests;

#[cfg(kani)]
#[path = "../proofs/kani/unicode.rs"]
mod kani_proofs;
