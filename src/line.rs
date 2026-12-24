use crate::properties::{is_open_punctuation, CellWidth};
use crate::unicode::{graphemes, line_breaks, LineBreakKind};
use crate::TabStops;
use core::ops::Range;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Line<'a> {
    text: &'a str,
    range: Range<usize>,
    width: usize,
    height: usize,
    spacing: usize,
}

impl<'a> Line<'a> {
    pub const fn text(&self) -> &'a str {
        self.text
    }

    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    pub const fn width(&self) -> usize {
        self.width
    }

    pub const fn height(&self) -> usize {
        self.height
    }

    pub const fn spacing(&self) -> usize {
        self.spacing
    }

    pub(crate) fn set_metrics(&mut self, height: usize, spacing: usize) {
        self.height = height;
        self.spacing = spacing;
    }
}

pub(crate) struct Lines<'a> {
    text: &'a str,
    cursor: usize,
    max_width: usize,
    tab_stops: TabStops,
}

impl<'a> Lines<'a> {
    pub(crate) const fn new(text: &'a str, max_width: usize, tab_stops: TabStops) -> Self {
        Self {
            text,
            cursor: 0,
            max_width,
            tab_stops,
        }
    }

    pub(crate) const fn with_tab_stops(mut self, tab_stops: TabStops) -> Self {
        self.tab_stops = tab_stops;
        self
    }

    fn next_start(&self) -> usize {
        if self.cursor == 0 {
            return 0;
        }
        let mut start = self.cursor;
        while let Some(character) = self.text[start..].chars().next() {
            if !matches!(character, ' ' | '\t') {
                break;
            }
            start += character.len_utf8();
        }
        start
    }

    fn emit(&mut self, start: usize, candidate: Candidate) -> Line<'a> {
        self.cursor = start + candidate.offset;
        let end = start + candidate.visible_offset;
        Line {
            text: &self.text[start..end],
            range: start..end,
            width: candidate.visible_width,
            height: 0,
            spacing: 0,
        }
    }
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let start = self.next_start();
        if start == self.text.len() {
            self.cursor = start;
            return None;
        }

        let remaining = &self.text[start..];
        let mut breaks = line_breaks(remaining).peekable();
        let mut width = 0usize;
        let mut last_fit = None;
        let mut last_allowed = None;
        let mut last_open = None;
        let mut only_open = true;
        let mut previous_open = false;
        let mut visible_offset = 0;
        let mut visible_width = 0;

        for cluster in graphemes(remaining) {
            let open = cluster.text.chars().next().is_some_and(is_open_punctuation);
            if open && !previous_open && !only_open {
                last_open = Some(Candidate {
                    offset: cluster.range.start,
                    visible_offset,
                    visible_width,
                });
            }
            if !open {
                only_open = false;
            }
            previous_open = open;

            let cluster_width = if cluster.text == "\t" {
                self.tab_stops.advance_from(width).unwrap_or(1)
            } else {
                usize::from(CellWidth::of(cluster.text).cols())
            };
            let next_width = width.saturating_add(cluster_width);
            if next_width > self.max_width {
                let whitespace = cluster.text.chars().all(char::is_whitespace);
                let candidate = if whitespace {
                    last_fit.or(last_allowed)
                } else {
                    latest(last_allowed, last_open).or(last_fit)
                };
                if let Some(candidate) = candidate {
                    return Some(self.emit(start, candidate));
                }
            }

            width = next_width;
            if !cluster.text.chars().all(char::is_whitespace) {
                visible_offset = cluster.range.end;
                visible_width = width;
            }
            let candidate = Candidate {
                offset: cluster.range.end,
                visible_offset,
                visible_width,
            };
            if width <= self.max_width || last_fit.is_none() {
                last_fit = Some(candidate);
            }

            while breaks
                .peek()
                .is_some_and(|line_break| line_break.offset <= cluster.range.end)
            {
                let Some(break_point) = breaks.next() else {
                    break;
                };
                if break_point.offset != cluster.range.end {
                    continue;
                }
                match break_point.kind {
                    LineBreakKind::Mandatory => return Some(self.emit(start, candidate)),
                    LineBreakKind::Allowed if width <= self.max_width => {
                        last_allowed = Some(candidate);
                    }
                    LineBreakKind::Allowed => {}
                }
            }

            if width > self.max_width {
                return Some(self.emit(start, candidate));
            }
        }

        last_fit.map(|candidate| self.emit(start, candidate))
    }
}

#[derive(Clone, Copy)]
struct Candidate {
    offset: usize,
    visible_offset: usize,
    visible_width: usize,
}

fn latest(left: Option<Candidate>, right: Option<Candidate>) -> Option<Candidate> {
    match (left, right) {
        (Some(left), Some(right)) => Some(if left.offset >= right.offset {
            left
        } else {
            right
        }),
        (left, right) => left.or(right),
    }
}

#[cfg(test)]
#[path = "../tests/unit/line.rs"]
mod tests;

#[cfg(kani)]
#[path = "../proofs/kani/line.rs"]
mod kani_proofs;
