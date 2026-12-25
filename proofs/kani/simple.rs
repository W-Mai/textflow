use crate::bidi::BaseDirection;
use crate::layout::{
    Alignment, LayoutLine, Overflow, ParagraphLayout, TextSpacing, VisualRun, WrapMode,
};
use crate::shaping::{
    CaretStop, FlowPoint, FontAccessError, FontFeature, FontId, FontMetrics, GlyphId, GlyphSource,
    PositionedGlyph, TextRange,
};
use crate::TabStops;

use super::{
    emit_line_range, find_ellipsis_cutoff, layout_into, resolve_ellipsis, scan_line, validate_text,
    SimpleLayoutError, SimpleLayoutOptions, SimpleWriter,
};

struct KaniSimpleFont {
    adv: i32,
    kerning: bool,
    kern_av: i32,
    kern_vb: i32,
    cover_ellipsis: bool,
}

impl GlyphSource for KaniSimpleFont {
    fn id(&self) -> FontId {
        FontId::new(1)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics::default())
    }

    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
        if character == '\u{2026}' {
            return Ok(self.cover_ellipsis.then_some(GlyphId::new(0x2026)));
        }
        Ok(Some(GlyphId::new(character as u16)))
    }

    fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
        Ok(FlowPoint { x: self.adv, y: 0 })
    }

    fn has_kerning(&self) -> bool {
        self.kerning
    }

    fn kerning(&self, left: GlyphId, right: GlyphId) -> Result<i32, FontAccessError> {
        if !self.kerning {
            return Ok(0);
        }
        if left == GlyphId::new(b'A' as u16) && right == GlyphId::new(b'V' as u16) {
            Ok(self.kern_av)
        } else if left == GlyphId::new(b'V' as u16) && right == GlyphId::new(b'B' as u16) {
            Ok(self.kern_vb)
        } else {
            Ok(0)
        }
    }
}

#[kani::proof]
fn proof_simple_option_rejection_fail_closed() {
    let font = KaniSimpleFont {
        adv: 4,
        kerning: false,
        kern_av: 0,
        kern_vb: 0,
        cover_ellipsis: true,
    };
    let sources: [&dyn GlyphSource; 1] = [&font];
    let mut glyphs = [PositionedGlyph::default(); 4];
    let mut runs = [VisualRun::empty(); 2];
    let mut lines = [LayoutLine::empty(); 2];

    let dir_tag: u8 = kani::any();
    kani::assume(dir_tag < 3);
    let direction = match dir_tag {
        0 => BaseDirection::Auto,
        1 => BaseDirection::LeftToRight,
        _ => BaseDirection::RightToLeft,
    };

    let align_tag: u8 = kani::any();
    kani::assume(align_tag < 4);
    let alignment = match align_tag {
        0 => Alignment::Start,
        1 => Alignment::Center,
        2 => Alignment::End,
        _ => Alignment::Justify,
    };

    let has_features: bool = kani::any();
    let has_line_widths: bool = kani::any();
    let empty_sources: bool = kani::any();
    let max_width: i32 = kani::any();
    kani::assume((-1..=10).contains(&max_width));
    let line_height: i32 = kani::any();
    kani::assume((-1..=10).contains(&line_height));

    let feat = [FontFeature::new(*b"kern", 0)];
    let widths = [10usize];
    let mut opts = SimpleLayoutOptions::new(max_width, line_height)
        .with_direction(direction)
        .with_alignment(alignment);
    if has_features {
        opts = opts.with_features(&feat);
    }
    if has_line_widths {
        opts = opts.with_line_widths(&widths);
    }

    let slice: &[&dyn GlyphSource] = if empty_sources { &[] } else { &sources };
    let res = layout_into("a", slice, &opts, &mut glyphs, &mut runs, &mut lines, None);

    if direction == BaseDirection::RightToLeft
        || has_features
        || alignment == Alignment::Justify
        || has_line_widths
    {
        assert_eq!(res.err(), Some(SimpleLayoutError::UnsupportedCapability));
    } else if max_width < 0 {
        assert_eq!(res.err(), Some(SimpleLayoutError::InvalidWidth));
    } else if line_height < 0 {
        assert_eq!(res.err(), Some(SimpleLayoutError::InvalidLineHeight));
    } else if empty_sources {
        assert_eq!(res.err(), Some(SimpleLayoutError::NoGlyphSource));
    } else {
        assert!(res.is_ok());
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_simple_validate_text_fail_closed() {
    let step: usize = kani::any();
    kani::assume(step <= 4);
    let stops = TabStops::uniform(step);

    let tag: u8 = kani::any();
    kani::assume(tag < 7);
    let (text, expect_err) = match tag {
        0 => ("ab", false),
        1 => ("a\nb", false),
        2 => ("a\r\nb", false),
        3 => ("a\tb", step > 0),
        4 => ("a\x0Bb", true),
        5 => ("a\u{05D0}", true),
        _ => ("a\u{200D}", true),
    };

    let res = validate_text(text, stops);
    if expect_err {
        assert_eq!(res, Err(SimpleLayoutError::UnsupportedCapability));
    } else {
        assert_eq!(res, Ok(()));
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_simple_scan_line_strict_progress() {
    let tag: u8 = kani::any();
    kani::assume(tag < 6);
    let text = match tag {
        0 => "a",
        1 => "a b",
        2 => "a\nb",
        3 => "a\r\nb",
        4 => "\r\n",
        _ => "a-b",
    };

    let wrap_tag: u8 = kani::any();
    kani::assume(wrap_tag < 4);
    let wrap = match wrap_tag {
        0 => WrapMode::NoWrap,
        1 => WrapMode::Word,
        2 => WrapMode::WordOrGrapheme,
        _ => WrapMode::Grapheme,
    };

    let max_width: i32 = kani::any();
    kani::assume((0..=8).contains(&max_width));

    let font = KaniSimpleFont {
        adv: 2,
        kerning: false,
        kern_av: 0,
        kern_vb: 0,
        cover_ellipsis: true,
    };
    let sources: [&dyn GlyphSource; 1] = [&font];
    let opts = SimpleLayoutOptions::new(max_width, 10).with_wrap(wrap);

    let scanned = scan_line(text, 0, &sources, &opts).unwrap();
    assert!(scanned.line_end > 0);
    assert!(scanned.line_end <= text.len());
    assert!(scanned.drawable_end <= scanned.line_end);
    assert!(text.is_char_boundary(scanned.drawable_end));
    assert!(text.is_char_boundary(scanned.line_end));
    if scanned.ended_by_hard_break {
        assert!(scanned.drawable_end < scanned.line_end);
    } else {
        assert_eq!(scanned.drawable_end, scanned.line_end);
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_simple_emit_line_invariants_and_capacity() {
    let align_tag: u8 = kani::any();
    kani::assume(align_tag < 3);
    let alignment = match align_tag {
        0 => Alignment::Start,
        1 => Alignment::Center,
        _ => Alignment::End,
    };
    let width: i32 = kani::any();
    kani::assume((0..=10).contains(&width));
    let with_carets: bool = kani::any();

    let g_cap: usize = kani::any();
    let r_cap: usize = kani::any();
    let l_cap: usize = kani::any();
    let c_cap: usize = kani::any();
    kani::assume(g_cap <= 2 && r_cap <= 1 && l_cap <= 1 && c_cap <= 3);

    let font = KaniSimpleFont {
        adv: 3,
        kerning: false,
        kern_av: 0,
        kern_vb: 0,
        cover_ellipsis: true,
    };
    let sources: [&dyn GlyphSource; 1] = [&font];
    let opts = SimpleLayoutOptions::new(width, 12)
        .with_width(width)
        .with_alignment(alignment);

    let mut glyphs = [PositionedGlyph::default(); 2];
    let mut runs = [VisualRun::empty(); 1];
    let mut lines = [LayoutLine::empty(); 1];
    let mut carets = [CaretStop::default(); 3];

    let mut writer = SimpleWriter::new(
        &mut glyphs[..g_cap],
        &mut runs[..r_cap],
        &mut lines[..l_cap],
        if with_carets {
            Some(&mut carets[..c_cap])
        } else {
            None
        },
    );
    let adv = emit_line_range(&mut writer, "ab", 0, 2, 2, 0, &sources, &opts, None).unwrap();
    assert_eq!(adv, 6);

    match writer.finish() {
        Ok(layout) => {
            assert_eq!(l_cap, 1);
            assert_eq!(r_cap, 1);
            assert_eq!(g_cap, 2);
            assert!(ParagraphLayout::from_slices(
                layout.lines(),
                layout.runs(),
                layout.glyphs(),
                layout.carets(),
            )
            .is_ok());
            if with_carets {
                assert_eq!(c_cap, 3);
                assert_eq!(layout.carets().len(), 3);
            } else {
                assert!(layout.carets().is_empty());
                assert_eq!(layout.lines()[0].carets(), TextRange::new(0, 0));
            }
        }
        Err(SimpleLayoutError::InsufficientLineCapacity { required }) => {
            assert_eq!(required, 1);
            assert!(l_cap < 1);
        }
        Err(SimpleLayoutError::InsufficientRunCapacity { required }) => {
            assert_eq!(required, 1);
            assert!(r_cap < 1);
        }
        Err(SimpleLayoutError::InsufficientGlyphCapacity { required }) => {
            assert_eq!(required, 2);
            assert!(g_cap < 2);
        }
        Err(SimpleLayoutError::InsufficientCaretCapacity { required }) => {
            assert!(with_carets);
            assert_eq!(required, 3);
            assert!(c_cap < 3);
        }
        Err(_) => unreachable!("bounded emit_line_range only returns capacity errors here"),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_simple_kerning_ellipsis_undo_exact() {
    let adv: i32 = kani::any();
    let kern_av: i32 = kani::any();
    let kern_vb: i32 = kani::any();
    let width: i32 = kani::any();
    kani::assume((4..=10).contains(&adv));
    kani::assume((-3..=2).contains(&kern_av));
    kani::assume((-3..=2).contains(&kern_vb));
    kani::assume((0..=28).contains(&width));
    let cover_ellipsis: bool = kani::any();

    let font = KaniSimpleFont {
        adv,
        kerning: true,
        kern_av,
        kern_vb,
        cover_ellipsis,
    };
    let sources: [&dyn GlyphSource; 1] = [&font];
    let opts = SimpleLayoutOptions::new(100, 16)
        .with_width(width)
        .with_max_lines(1)
        .with_overflow(Overflow::Ellipsis)
        .with_spacing(TextSpacing::default());

    let suffix = resolve_ellipsis(&sources, 0, 0).unwrap();
    let cutoff = find_ellipsis_cutoff(
        "AVB",
        0,
        3,
        &sources,
        &opts,
        Some(width),
        suffix.total_advance_x,
    )
    .unwrap();
    assert!(cutoff <= 3);

    let mut glyphs = [PositionedGlyph::default(); 6];
    let mut runs = [VisualRun::empty(); 2];
    let mut lines = [LayoutLine::empty(); 1];
    let mut writer = SimpleWriter::new(&mut glyphs, &mut runs, &mut lines, None);
    let line_adv = emit_line_range(
        &mut writer,
        "AVB",
        0,
        cutoff,
        cutoff,
        0,
        &sources,
        &opts,
        Some(suffix),
    )
    .unwrap();
    let layout = writer.finish().unwrap();

    assert!(ParagraphLayout::from_slices(
        layout.lines(),
        layout.runs(),
        layout.glyphs(),
        layout.carets(),
    )
    .is_ok());

    let g = layout.glyphs();
    let expected_suffix_glyphs = usize::from(suffix.count);
    assert_eq!(g.len(), cutoff + expected_suffix_glyphs);
    if cutoff > 0 {
        // Any retained content fits within `width`, and the last retained content glyph
        // carries its unkerned advance (zero leaked kerning from the dropped neighbor).
        assert!(line_adv <= width);
        assert_eq!(g[cutoff - 1].advance.x, adv);
        assert_eq!(
            g[cutoff].origin.x,
            g[cutoff - 1].origin.x + g[cutoff - 1].advance.x
        );
    }
}
