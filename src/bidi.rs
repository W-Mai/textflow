use crate::bidi_math::{bidi_level_for, is_bidi_control_u32, is_rtl_level, utf8_bytes_ltr_safe};
use crate::buffer::SliceWriter;
use crate::unicode::Script;
use core::ops::Range;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BaseDirection {
    #[default]
    Auto,
    LeftToRight,
    RightToLeft,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    LeftToRight,
    RightToLeft,
}

impl Direction {
    pub const fn from_level(level: u8) -> Self {
        if is_rtl_level(level) {
            Self::RightToLeft
        } else {
            Self::LeftToRight
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BidiRun {
    pub text: Range<usize>,
    pub level: u8,
    pub direction: Direction,
}

impl BidiRun {
    pub const fn empty() -> Self {
        Self {
            text: 0..0,
            level: 0,
            direction: Direction::LeftToRight,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BidiError {
    InsufficientCapacity { required: usize },
    UnsupportedControl { offset: usize },
    InvalidTextRange,
}

pub struct BidiText<'a> {
    text: Range<usize>,
    direction: Direction,
    runs: &'a [BidiRun],
}

impl<'a> BidiText<'a> {
    pub fn resolve(
        text: &str,
        range: Range<usize>,
        base_direction: BaseDirection,
        output: &'a mut [BidiRun],
    ) -> Result<Self, BidiError> {
        validate_range(text, &range)?;
        let slice = &text[range.clone()];
        if slice.is_empty() {
            let direction = match base_direction {
                BaseDirection::RightToLeft => Direction::RightToLeft,
                BaseDirection::Auto | BaseDirection::LeftToRight => Direction::LeftToRight,
            };
            return Ok(Self {
                text: range,
                direction,
                runs: &[],
            });
        }
        if base_direction != BaseDirection::RightToLeft && utf8_bytes_ltr_safe(slice.as_bytes()) {
            if output.is_empty() {
                return Err(BidiError::InsufficientCapacity { required: 1 });
            }
            output[0] = BidiRun {
                text: range.clone(),
                level: 0,
                direction: Direction::LeftToRight,
            };
            return Ok(Self {
                text: range,
                direction: Direction::LeftToRight,
                runs: &output[..1],
            });
        }
        let direction = match base_direction {
            BaseDirection::LeftToRight => Direction::LeftToRight,
            BaseDirection::RightToLeft => Direction::RightToLeft,
            BaseDirection::Auto => match resolve_base_direction_auto(slice, range.start)? {
                Some(direction) => direction,
                None => {
                    if output.is_empty() {
                        return Err(BidiError::InsufficientCapacity { required: 1 });
                    }
                    output[0] = BidiRun {
                        text: range.clone(),
                        level: 0,
                        direction: Direction::LeftToRight,
                    };
                    return Ok(Self {
                        text: range,
                        direction: Direction::LeftToRight,
                        runs: &output[..1],
                    });
                }
            },
        };
        let mut writer = RunWriter::new(output, direction);
        resolve_runs(text, range.clone(), direction, &mut writer)?;
        let runs = writer.finish()?;
        Ok(Self {
            text: range,
            direction,
            runs,
        })
    }

    pub const fn direction(&self) -> Direction {
        self.direction
    }

    pub fn text(&self) -> Range<usize> {
        self.text.clone()
    }

    pub const fn logical_runs(&self) -> &[BidiRun] {
        self.runs
    }

    pub fn visual_runs_into<'b>(
        &self,
        output: &'b mut [BidiRun],
    ) -> Result<&'b [BidiRun], BidiError> {
        if output.len() < self.runs.len() {
            return Err(BidiError::InsufficientCapacity {
                required: self.runs.len(),
            });
        }
        output[..self.runs.len()].clone_from_slice(self.runs);
        let max_level = output[..self.runs.len()]
            .iter()
            .map(|run| run.level)
            .max()
            .unwrap_or(0);
        let min_odd = output[..self.runs.len()]
            .iter()
            .filter(|run| is_rtl_level(run.level))
            .map(|run| run.level)
            .min();
        if let Some(min_odd) = min_odd {
            for level in (min_odd..=max_level).rev() {
                reverse_level_sequences(&mut output[..self.runs.len()], level);
            }
        }
        Ok(&output[..self.runs.len()])
    }
}

fn resolve_runs(
    text: &str,
    range: Range<usize>,
    base: Direction,
    writer: &mut RunWriter<'_>,
) -> Result<(), BidiError> {
    let mut segment_start = range.start;
    let mut active = base;
    let mut neutral_start = None;

    for (local_offset, character) in text[range.clone()].char_indices() {
        let offset = range.start + local_offset;
        if is_bidi_control(character) {
            return Err(BidiError::UnsupportedControl { offset });
        }
        match strong_direction(character) {
            Some(next) => {
                if let Some(neutral) = neutral_start.take() {
                    writer.push(segment_start..neutral, active);
                    let neutral_direction = if active == next { active } else { base };
                    writer.push(neutral..offset, neutral_direction);
                    segment_start = offset;
                } else if next != active {
                    writer.push(segment_start..offset, active);
                    segment_start = offset;
                }
                active = next;
            }
            None => {
                neutral_start.get_or_insert(offset);
            }
        }
    }

    if let Some(neutral) = neutral_start {
        writer.push(segment_start..neutral, active);
        writer.push(neutral..range.end, base);
    } else {
        writer.push(segment_start..range.end, active);
    }
    Ok(())
}

struct RunWriter<'a> {
    output: SliceWriter<'a, BidiRun>,
    base: Direction,
    last_direction: Option<Direction>,
}

impl<'a> RunWriter<'a> {
    fn new(output: &'a mut [BidiRun], base: Direction) -> Self {
        Self {
            output: SliceWriter::new(output),
            base,
            last_direction: None,
        }
    }

    fn push(&mut self, text: Range<usize>, direction: Direction) {
        if text.is_empty() {
            return;
        }
        if self.last_direction == Some(direction) {
            if let Some(last) = self.output.last_mut() {
                last.text.end = text.end;
            }
            return;
        }
        self.output.push(BidiRun {
            text,
            level: level(self.base, direction),
            direction,
        });
        self.last_direction = Some(direction);
    }

    fn finish(self) -> Result<&'a [BidiRun], BidiError> {
        self.output
            .finish()
            .map_err(|required| BidiError::InsufficientCapacity { required })
    }
}

fn resolve_base_direction_auto(
    text: &str,
    range_start: usize,
) -> Result<Option<Direction>, BidiError> {
    for (local_offset, character) in text.char_indices() {
        if is_bidi_control(character) {
            return Err(BidiError::UnsupportedControl {
                offset: range_start + local_offset,
            });
        }
        if let Some(direction) = strong_direction(character) {
            return Ok(Some(direction));
        }
    }
    Ok(None)
}

fn strong_direction(character: char) -> Option<Direction> {
    if character.is_ascii_digit() || matches!(character as u32, 0x0660..=0x0669 | 0x06F0..=0x06F9) {
        return Some(Direction::LeftToRight);
    }
    match Script::of(character) {
        Script::Hebrew | Script::Arabic => Some(Direction::RightToLeft),
        Script::Latin
        | Script::Greek
        | Script::Cyrillic
        | Script::Thai
        | Script::Devanagari
        | Script::Han
        | Script::Hiragana
        | Script::Katakana
        | Script::Hangul => Some(Direction::LeftToRight),
        Script::Common | Script::Inherited | Script::Unknown => None,
    }
}

#[inline]
fn level(base: Direction, direction: Direction) -> u8 {
    bidi_level_for(
        base == Direction::RightToLeft,
        direction == Direction::RightToLeft,
    )
}

fn reverse_level_sequences(runs: &mut [BidiRun], level: u8) {
    let mut start = 0;
    while start < runs.len() {
        if runs[start].level < level {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < runs.len() && runs[end].level >= level {
            end += 1;
        }
        runs[start..end].reverse();
        start = end;
    }
}

fn validate_range(text: &str, range: &Range<usize>) -> Result<(), BidiError> {
    if range.start <= range.end
        && range.end <= text.len()
        && text.is_char_boundary(range.start)
        && text.is_char_boundary(range.end)
    {
        Ok(())
    } else {
        Err(BidiError::InvalidTextRange)
    }
}

#[inline]
fn is_bidi_control(character: char) -> bool {
    is_bidi_control_u32(character as u32)
}

#[cfg(test)]
#[path = "../tests/unit/bidi.rs"]
mod tests;

#[cfg(kani)]
#[path = "../proofs/kani/bidi.rs"]
mod kani_proofs;
