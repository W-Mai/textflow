use core::iter::{FusedIterator, Peekable};
use core::ops::Range;

#[cfg(not(any(feature = "unicode", test)))]
use crate::properties::CellWidth;
#[cfg(any(feature = "unicode", test))]
pub use crate::properties::{
    display_width, display_width_with, AmbiguousWidth, CellWidth, WidthStability,
};
use crate::properties::{is_close_punctuation, is_open_punctuation, is_wide};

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
fn next_cluster_end(text: &str, start: usize, limit: usize) -> usize {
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

fn devanagari_consonant(character: char) -> bool {
    matches!(
        character as u32,
        0x0915..=0x0939 | 0x0958..=0x095F | 0x0978..=0x097F
    )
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
    clusters: Peekable<Graphemes<'a>>,
    emitted_end: bool,
}

pub fn line_breaks(text: &str) -> LineBreaks<'_> {
    LineBreaks {
        text,
        clusters: graphemes(text).peekable(),
        emitted_end: false,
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
        while let Some(cluster) = self.clusters.next() {
            let offset = cluster.range.end;
            let next_cluster = self.clusters.peek();
            let first = cluster.text.chars().next()?;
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
                if offset == self.text.len() {
                    self.emitted_end = true;
                    return Some(LineBreak {
                        offset,
                        kind: LineBreakKind::Mandatory,
                    });
                }
                return Some(LineBreak { offset, kind });
            }
        }
        if self.emitted_end {
            None
        } else {
            self.emitted_end = true;
            Some(LineBreak {
                offset: self.text.len(),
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

#[derive(Clone, Copy, Eq, PartialEq)]
enum GraphemeClass {
    Other,
    Cr,
    Lf,
    Control,
    Extend,
    Zwj,
    Regional,
    Prepend,
    SpacingMark,
    L,
    V,
    T,
    Lv,
    Lvt,
    ExtendedPictographic,
}

fn grapheme_break(previous: GraphemeClass, next: GraphemeClass, regional_count: usize) -> bool {
    if previous == GraphemeClass::Cr && next == GraphemeClass::Lf {
        return false;
    }
    if matches!(
        previous,
        GraphemeClass::Cr | GraphemeClass::Lf | GraphemeClass::Control
    ) || matches!(
        next,
        GraphemeClass::Cr | GraphemeClass::Lf | GraphemeClass::Control
    ) {
        return true;
    }
    if matches!(
        (previous, next),
        (
            GraphemeClass::L,
            GraphemeClass::L | GraphemeClass::V | GraphemeClass::Lv | GraphemeClass::Lvt
        ) | (
            GraphemeClass::Lv | GraphemeClass::V,
            GraphemeClass::V | GraphemeClass::T
        ) | (GraphemeClass::Lvt | GraphemeClass::T, GraphemeClass::T)
    ) {
        return false;
    }
    if matches!(
        next,
        GraphemeClass::Extend | GraphemeClass::Zwj | GraphemeClass::SpacingMark
    ) || previous == GraphemeClass::Prepend
        || previous == GraphemeClass::Zwj && next == GraphemeClass::ExtendedPictographic
    {
        return false;
    }
    !(previous == GraphemeClass::Regional
        && next == GraphemeClass::Regional
        && regional_count % 2 == 1)
}

#[inline]
pub(crate) fn is_extended_pictographic(character: char) -> bool {
    let v = character as u32;
    if is_extend_scalar(v) {
        return false;
    }
    matches!(
        v,
        0x00A9
            | 0x00AE
            | 0x203C
            | 0x2049
            | 0x2122
            | 0x2139
            | 0x2194..=0x21AA
            | 0x231A..=0x231B
            | 0x2328
            | 0x23CF
            | 0x23E9..=0x23FA
            | 0x24C2
            | 0x25AA..=0x25FE
            | 0x2600..=0x27BF
            | 0x2934..=0x2935
            | 0x2B05..=0x2B55
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
            | 0x1F000..=0x1FAFF
    )
}

fn grapheme_class(character: char) -> GraphemeClass {
    let value = character as u32;
    match value {
        0x000D => GraphemeClass::Cr,
        0x000A => GraphemeClass::Lf,
        0x0000..=0x001F | 0x007F..=0x009F => GraphemeClass::Control,
        0x200D => GraphemeClass::Zwj,
        0x1F1E6..=0x1F1FF => GraphemeClass::Regional,
        0x0600..=0x0605 | 0x06DD | 0x070F | 0x08E2 => GraphemeClass::Prepend,
        0x0903 | 0x093B..=0x0940 | 0x0949..=0x094C | 0x0982..=0x0983 => GraphemeClass::SpacingMark,
        0x1100..=0x115F | 0xA960..=0xA97C => GraphemeClass::L,
        0x1160..=0x11A7 | 0xD7B0..=0xD7C6 => GraphemeClass::V,
        0x11A8..=0x11FF | 0xD7CB..=0xD7FB => GraphemeClass::T,
        0xAC00..=0xD7A3 if (value - 0xAC00) % 28 == 0 => GraphemeClass::Lv,
        0xAC00..=0xD7A3 => GraphemeClass::Lvt,
        // Check `is_extend_scalar` BEFORE `ExtendedPictographic` so Emoji Skin-Tone
        // Modifiers (`0x1F3FB..=0x1F3FF`) are never shadowed by `0x1F000..=0x1FAFF`.
        _ if is_extend_scalar(value) => GraphemeClass::Extend,
        _ if is_extended_pictographic(character) => GraphemeClass::ExtendedPictographic,
        _ => GraphemeClass::Other,
    }
}

#[inline]
pub(crate) fn is_extend_scalar(value: u32) -> bool {
    matches!(
        value,
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06ED
            | 0x0E31
            | 0x0E34..=0x0E3A
            | 0x0E47..=0x0E4E
            | 0x0900..=0x0902
            | 0x093A
            | 0x093C
            | 0x0941..=0x0948
            | 0x094D
            | 0x0951..=0x0957
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0x1F3FB..=0x1F3FF
            | 0xE0020..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

#[cfg(feature = "unicode")]
fn script(character: char) -> Script {
    let value = character as u32;
    match value {
        _ if is_extend_scalar(value) => Script::Inherited,
        0x0041..=0x005A | 0x0061..=0x007A | 0x00C0..=0x024F | 0x1E00..=0x1EFF => Script::Latin,
        0x0370..=0x03FF | 0x1F00..=0x1FFF => Script::Greek,
        0x0400..=0x052F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => Script::Cyrillic,
        0x0590..=0x05FF => Script::Hebrew,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => {
            Script::Arabic
        }
        0x0E00..=0x0E7F => Script::Thai,
        0x0900..=0x097F | 0xA8E0..=0xA8FF => Script::Devanagari,
        0x3040..=0x309F => Script::Hiragana,
        0x30A0..=0x30FF | 0x31F0..=0x31FF => Script::Katakana,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => Script::Hangul,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x323AF => Script::Han,
        0x0000..=0x0040
        | 0x005B..=0x0060
        | 0x007B..=0x00BF
        | 0x2000..=0x206F
        | 0x20A0..=0x20CF
        | 0x2100..=0x214F
        | 0x2190..=0x2BFF
        | 0x1F000..=0x1FAFF => Script::Common,
        _ => Script::Unknown,
    }
}

#[cfg(feature = "unicode")]
fn strong_script(grapheme: &str) -> Option<Script> {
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

fn cluster_is_wide(cluster: &str) -> bool {
    cluster.chars().any(is_wide) || CellWidth::of(cluster).cols() == 2
}

fn allows_wide_cluster_break(previous: &str, next: &str) -> bool {
    let Some(prev_ch) = previous.chars().next() else {
        return false;
    };
    let Some(next_ch) = next.chars().next() else {
        return false;
    };
    !is_open_punctuation(prev_ch)
        && !is_close_punctuation(next_ch)
        && (cluster_is_wide(previous) || cluster_is_wide(next))
}

#[cfg(test)]
mod tests {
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
}
