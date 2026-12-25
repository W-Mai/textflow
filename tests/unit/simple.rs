use super::*;
use crate::shaping::{FontId, FontMetrics, GlyphId};
use std::prelude::v1::*;

struct MockFont {
    id: u64,
    cover_ascii: bool,
    cover_cjk: bool,
    cover_ellipsis: bool,
    cover_dot: bool,
    notdef: Option<GlyphId>,
    ascii_adv: i32,
    wide_adv: i32,
    has_kerning: bool,
    kern_av: i32,
    kern_vb: i32,
    kern_dot_dot: i32,
    fail_with: Option<FontAccessError>,
}

impl Default for MockFont {
    fn default() -> Self {
        Self {
            id: 1,
            cover_ascii: true,
            cover_cjk: true,
            cover_ellipsis: true,
            cover_dot: true,
            notdef: Some(GlyphId::new(0)),
            ascii_adv: 8,
            wide_adv: 16,
            has_kerning: false,
            kern_av: 0,
            kern_vb: 0,
            kern_dot_dot: 0,
            fail_with: None,
        }
    }
}

impl GlyphSource for MockFont {
    fn id(&self) -> FontId {
        FontId::new(self.id)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        if let Some(err) = self.fail_with {
            return Err(err);
        }
        Ok(FontMetrics {
            units_per_em: 16,
            ascender: 12,
            descender: -4,
            line_gap: 0,
        })
    }

    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
        if let Some(err) = self.fail_with {
            return Err(err);
        }
        assert!(
            !matches!(character, '\r' | '\n'),
            "hard break separator reached glyph_for"
        );
        if character == '\u{2026}' {
            return Ok(self.cover_ellipsis.then_some(GlyphId::new(0x2026)));
        }
        if character == '.' {
            return Ok(self.cover_dot.then_some(GlyphId::new(b'.' as u16)));
        }
        if character.is_ascii() {
            return Ok(self.cover_ascii.then_some(GlyphId::new(character as u16)));
        }
        if self.cover_cjk {
            let gid = u16::try_from(character as u32).unwrap_or(0xFFFE);
            Ok(Some(GlyphId::new(gid)))
        } else {
            Ok(None)
        }
    }

    fn glyph_advance(&self, glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
        if let Some(err) = self.fail_with {
            return Err(err);
        }
        let x = if glyph == GlyphId::new(0) {
            10
        } else if glyph.value() < 0x80 || glyph.value() == 0x2026 {
            self.ascii_adv
        } else {
            self.wide_adv
        };
        Ok(FlowPoint { x, y: 0 })
    }

    fn notdef_glyph(&self) -> Result<Option<GlyphId>, FontAccessError> {
        if let Some(err) = self.fail_with {
            return Err(err);
        }
        Ok(self.notdef)
    }

    fn has_kerning(&self) -> bool {
        self.has_kerning
    }

    fn kerning(&self, left: GlyphId, right: GlyphId) -> Result<i32, FontAccessError> {
        assert!(
            self.has_kerning,
            "kerning() must not be called when has_kerning() is false"
        );
        if let Some(err) = self.fail_with {
            return Err(err);
        }
        if left == GlyphId::new(b'A' as u16) && right == GlyphId::new(b'V' as u16) {
            Ok(self.kern_av)
        } else if left == GlyphId::new(b'V' as u16) && right == GlyphId::new(b'B' as u16) {
            Ok(self.kern_vb)
        } else if left == GlyphId::new(b'.' as u16) && right == GlyphId::new(b'.' as u16) {
            Ok(self.kern_dot_dot)
        } else {
            Ok(0)
        }
    }
}

#[test]
fn ascii_word_wrap_and_carets_none_vs_some() {
    let font = MockFont::default();
    let sources: [&dyn GlyphSource; 1] = [&font];
    let opts = SimpleLayoutOptions::new(40, 16); // 5 ASCII chars per line

    let mut glyphs = [PositionedGlyph::default(); 32];
    let mut runs = [VisualRun::empty(); 8];
    let mut lines = [LayoutLine::empty(); 8];

    // `carets_out: None` emits zero carets and sets `LayoutLine::carets()` to `0..0`.
    let no_carets = layout_into(
        "hi there",
        &sources,
        &opts,
        &mut glyphs,
        &mut runs,
        &mut lines,
        None,
    )
    .unwrap();
    assert_eq!(no_carets.lines().len(), 2);
    assert_eq!(no_carets.lines()[0].text(), TextRange::new(0, 3)); // "hi "
    assert_eq!(no_carets.lines()[0].advance(), 24);
    assert_eq!(no_carets.lines()[0].carets(), TextRange::new(0, 0));
    assert_eq!(no_carets.lines()[1].text(), TextRange::new(3, 8)); // "there"
    assert_eq!(no_carets.lines()[1].advance(), 40);
    assert_eq!(no_carets.lines()[1].origin(), FlowPoint { x: 0, y: 16 });
    assert_eq!(no_carets.lines()[1].carets(), TextRange::new(0, 0));
    assert!(no_carets.carets().is_empty());

    // `carets_out: Some(...)` emits exact caret stops on each line.
    let mut carets = [CaretStop::default(); 32];
    let with_carets = layout_into(
        "hi there",
        &sources,
        &opts,
        &mut glyphs,
        &mut runs,
        &mut lines,
        Some(&mut carets),
    )
    .unwrap();
    assert_eq!(with_carets.lines().len(), 2);
    assert_eq!(with_carets.lines()[0].carets(), TextRange::new(0, 4));
    assert_eq!(with_carets.lines()[1].carets(), TextRange::new(4, 10));
    let line0_offsets: Vec<u32> = with_carets.carets()[0..4]
        .iter()
        .map(|c| c.text_offset)
        .collect();
    assert_eq!(line0_offsets, [0, 1, 2, 3]);
    let line1_offsets: Vec<u32> = with_carets.carets()[4..10]
        .iter()
        .map(|c| c.text_offset)
        .collect();
    assert_eq!(line1_offsets, [3, 4, 5, 6, 7, 8]);
    assert!(with_carets.carets()[4..10]
        .iter()
        .all(|c| c.position.y == 16));
}

#[test]
fn cjk_inter_character_wrap_and_kinsoku_punctuation() {
    let font = MockFont::default();
    let sources: [&dyn GlyphSource; 1] = [&font];
    // Each CJK char is 16px wide; max_width = 32 fits 2 chars per line.
    let opts = SimpleLayoutOptions::new(32, 20);

    let mut glyphs = [PositionedGlyph::default(); 32];
    let mut runs = [VisualRun::empty(); 8];
    let mut lines = [LayoutLine::empty(); 8];

    let layout = layout_into(
        "你好世界",
        &sources,
        &opts,
        &mut glyphs,
        &mut runs,
        &mut lines,
        None,
    )
    .unwrap();
    assert_eq!(layout.lines().len(), 2);
    assert_eq!(
        &"你好世界"[layout.lines()[0].text().start as usize..layout.lines()[0].text().end as usize],
        "你好"
    );
    assert_eq!(
        &"你好世界"[layout.lines()[1].text().start as usize..layout.lines()[1].text().end as usize],
        "世界"
    );

    // Closing punctuation `，` must not start a new line: break happens before `好，` -> `"你"` / `"好，"` / `"世界"`.
    let text = "你好，世界";
    let layout = layout_into(
        text,
        &sources,
        &opts,
        &mut glyphs,
        &mut runs,
        &mut lines,
        None,
    )
    .unwrap();
    assert_eq!(layout.lines().len(), 3);
    assert_eq!(
        &text[layout.lines()[0].text().start as usize..layout.lines()[0].text().end as usize],
        "你"
    );
    assert_eq!(
        &text[layout.lines()[1].text().start as usize..layout.lines()[1].text().end as usize],
        "好，"
    );
    assert_eq!(
        &text[layout.lines()[2].text().start as usize..layout.lines()[2].text().end as usize],
        "世界"
    );
}

#[test]
fn multi_source_fallback_and_missing_glyph() {
    let ascii = MockFont {
        id: 10,
        cover_ascii: true,
        cover_cjk: false,
        ascii_adv: 6,
        ..Default::default()
    };
    let cjk = MockFont {
        id: 20,
        cover_ascii: false,
        cover_cjk: true,
        wide_adv: 12,
        ..Default::default()
    };
    let sources: [&dyn GlyphSource; 2] = [&ascii, &cjk];
    let opts = SimpleLayoutOptions::new(100, 16);

    let mut glyphs = [PositionedGlyph::default(); 16];
    let mut runs = [VisualRun::empty(); 8];
    let mut lines = [LayoutLine::empty(); 4];
    let mut carets = [CaretStop::default(); 16];

    let layout = layout_into(
        "ab世界cd",
        &sources,
        &opts,
        &mut glyphs,
        &mut runs,
        &mut lines,
        Some(&mut carets),
    )
    .unwrap();
    assert_eq!(layout.lines().len(), 1);
    assert_eq!(layout.runs().len(), 3);
    assert_eq!(layout.runs()[0].font_id(), FontId::new(10));
    assert_eq!(layout.runs()[1].font_id(), FontId::new(20));
    assert_eq!(layout.runs()[2].font_id(), FontId::new(10));
    assert_eq!(layout.lines()[0].advance(), 6 * 4 + 12 * 2);

    // Missing glyph when primary has `notdef_glyph() == Ok(None)` and no fallback covers the char.
    let strict_ascii = MockFont {
        id: 1,
        cover_ascii: true,
        cover_cjk: false,
        notdef: None,
        ..Default::default()
    };
    let err = layout_into(
        "a中",
        &[&strict_ascii],
        &opts,
        &mut glyphs,
        &mut runs,
        &mut lines,
        None,
    )
    .err()
    .unwrap();
    assert_eq!(err, SimpleLayoutError::MissingGlyph { offset: 1 });
}

#[test]
fn kerning_applied_in_runs_and_undone_on_ellipsis_truncation() {
    let font = MockFont {
        id: 7,
        ascii_adv: 10,
        has_kerning: true,
        kern_av: -3,
        kern_vb: -4,
        ..Default::default()
    };
    let sources: [&dyn GlyphSource; 1] = [&font];

    let mut glyphs = [PositionedGlyph::default(); 16];
    let mut runs = [VisualRun::empty(); 8];
    let mut lines = [LayoutLine::empty(); 4];
    let mut carets = [CaretStop::default(); 16];

    // Normal un-truncated "AVB": A(10-3=7) + V(10-4=6) + B(10) = 23.
    let normal = layout_into(
        "AVB",
        &sources,
        &SimpleLayoutOptions::new(100, 16),
        &mut glyphs,
        &mut runs,
        &mut lines,
        Some(&mut carets),
    )
    .unwrap();
    assert_eq!(normal.lines()[0].advance(), 23);
    assert_eq!(normal.glyphs()[0].advance.x, 7);
    assert_eq!(normal.glyphs()[1].origin.x, 7);
    assert_eq!(normal.glyphs()[1].advance.x, 6);
    assert_eq!(normal.glyphs()[2].origin.x, 13);
    assert_eq!(normal.glyphs()[2].advance.x, 10);

    // Ellipsis with width = 27 on "AVB\nmore" (max_lines = 1):
    // Keeping "AV" drops 'B', so kern('V', 'B') = -4 MUST be undone!
    // A(7) + V(10, NOT 6) + '…'(10) = 27 <= 27!
    let opts_27 = SimpleLayoutOptions::new(100, 16)
        .with_width(27)
        .with_max_lines(1)
        .with_overflow(Overflow::Ellipsis);
    let ell27 = layout_into(
        "AVB\nmore",
        &sources,
        &opts_27,
        &mut glyphs,
        &mut runs,
        &mut lines,
        Some(&mut carets),
    )
    .unwrap();
    assert_eq!(ell27.lines().len(), 1);
    assert_eq!(ell27.lines()[0].text(), TextRange::new(0, 2));
    assert_eq!(ell27.lines()[0].advance(), 27);
    assert_eq!(ell27.glyphs().len(), 3);
    assert_eq!(ell27.glyphs()[0].advance.x, 7);
    assert_eq!(ell27.glyphs()[1].origin.x, 7);
    assert_eq!(ell27.glyphs()[1].advance.x, 10); // kern('V', 'B') undone
    assert_eq!(ell27.glyphs()[2].origin.x, 17);
    assert_eq!(ell27.glyphs()[2].glyph_id(), GlyphId::new(0x2026));
    assert!(ell27.runs()[1].is_synthetic());

    // Ellipsis with width = 26 on "AVB\nmore" (max_lines = 1):
    // "AV…" with kerning undone would be 27 > 26, so 'V' is dropped too and kern('A', 'V') = -3 is undone!
    // A(10, NOT 7) + '…'(10) = 20 <= 26!
    let opts_26 = opts_27.with_width(26);
    let ell26 = layout_into(
        "AVB\nmore",
        &sources,
        &opts_26,
        &mut glyphs,
        &mut runs,
        &mut lines,
        Some(&mut carets),
    )
    .unwrap();
    assert_eq!(ell26.lines()[0].text(), TextRange::new(0, 1));
    assert_eq!(ell26.lines()[0].advance(), 20);
    assert_eq!(ell26.glyphs().len(), 2);
    assert_eq!(ell26.glyphs()[0].advance.x, 10); // kern('A', 'V') undone
    assert_eq!(ell26.glyphs()[1].origin.x, 10);
    assert_eq!(ell26.glyphs()[1].glyph_id(), GlyphId::new(0x2026));
}

#[test]
fn ellipsis_prefers_u2026_and_falls_back_to_three_dots_then_notdef() {
    let mut glyphs = [PositionedGlyph::default(); 16];
    let mut runs = [VisualRun::empty(); 8];
    let mut lines = [LayoutLine::empty(); 4];

    // ASCII-only font without '…' falls back to "..." (3 dot glyphs, honoring dot-dot kerning + letter spacing).
    let ascii_only = MockFont {
        id: 3,
        cover_ellipsis: false,
        cover_dot: true,
        ascii_adv: 6,
        has_kerning: true,
        kern_dot_dot: -1,
        ..Default::default()
    };
    // "..." advance = (6 - 1 + 1) + (6 - 1 + 1) + 6 = 18 with letter_spacing = 1.
    // "ab" + spacing(1) + "..."(18):
    //   'a' (6 + 1) + 'b' (6 + 1) + "..." (18) = 32 <= 32!
    let opts = SimpleLayoutOptions::new(100, 16)
        .with_width(32)
        .with_wrap(WrapMode::NoWrap)
        .with_spacing(TextSpacing { letter: 1, word: 0 })
        .with_overflow(Overflow::Ellipsis);
    let layout = layout_into(
        "abcdef",
        &[&ascii_only],
        &opts,
        &mut glyphs,
        &mut runs,
        &mut lines,
        None,
    )
    .unwrap();
    assert_eq!(layout.lines()[0].text(), TextRange::new(0, 2));
    assert_eq!(layout.lines()[0].advance(), 32);
    assert_eq!(layout.runs().len(), 2);
    assert!(layout.runs()[1].is_synthetic());
    assert_eq!(layout.runs()[1].glyphs(), TextRange::new(2, 5));
    assert_eq!(layout.glyphs()[2].glyph_id(), GlyphId::new(b'.' as u16));
    assert_eq!(layout.glyphs()[3].glyph_id(), GlyphId::new(b'.' as u16));
    assert_eq!(layout.glyphs()[4].glyph_id(), GlyphId::new(b'.' as u16));
    assert_eq!(layout.glyphs()[2].advance.x, 6); // 6 - 1 + 1
    assert_eq!(layout.glyphs()[3].advance.x, 6);
    assert_eq!(layout.glyphs()[4].advance.x, 6);

    // Font covering neither '…' nor '.' falls back to notdef (1 glyph, adv 10).
    let no_dots = MockFont {
        id: 4,
        cover_ellipsis: false,
        cover_dot: false,
        ascii_adv: 6,
        ..Default::default()
    };
    let opts_notdef = SimpleLayoutOptions::new(100, 16)
        .with_width(16)
        .with_wrap(WrapMode::NoWrap)
        .with_overflow(Overflow::Ellipsis);
    let layout_nd = layout_into(
        "abcdef",
        &[&no_dots],
        &opts_notdef,
        &mut glyphs,
        &mut runs,
        &mut lines,
        None,
    )
    .unwrap();
    assert_eq!(layout_nd.glyphs().len(), 2);
    assert_eq!(layout_nd.glyphs()[1].glyph_id(), GlyphId::new(0));
    assert_eq!(layout_nd.lines()[0].advance(), 16);

    // Tight glyph buffer (len = 2) succeeds when width-overflow ellipsis shrinks "abcdef" down to "a…".
    let default_font = MockFont {
        ascii_adv: 8,
        ..Default::default()
    };
    let mut tight_glyphs = [PositionedGlyph::default(); 2];
    let tight = layout_into(
        "abcdef",
        &[&default_font],
        &SimpleLayoutOptions::new(100, 16)
            .with_width(16)
            .with_wrap(WrapMode::NoWrap)
            .with_overflow(Overflow::Ellipsis),
        &mut tight_glyphs,
        &mut runs,
        &mut lines,
        None,
    )
    .unwrap();
    assert_eq!(tight.glyphs().len(), 2);
    assert_eq!(tight.glyphs()[1].glyph_id(), GlyphId::new(0x2026));
}

#[test]
fn crlf_and_lone_cr_normalize_to_hard_breaks() {
    let font = MockFont {
        ascii_adv: 5,
        ..Default::default()
    };
    let sources: [&dyn GlyphSource; 1] = [&font];
    let opts = SimpleLayoutOptions::new(100, 10);

    let mut glyphs = [PositionedGlyph::default(); 16];
    let mut runs = [VisualRun::empty(); 8];
    let mut lines = [LayoutLine::empty(); 8];
    let mut carets = [CaretStop::default(); 16];

    let layout = layout_into(
        "A\r\n\nB\r",
        &sources,
        &opts,
        &mut glyphs,
        &mut runs,
        &mut lines,
        Some(&mut carets),
    )
    .unwrap();
    assert_eq!(layout.lines().len(), 4);
    assert_eq!(layout.glyphs().len(), 2);
    assert_eq!(layout.lines()[0].text(), TextRange::new(0, 3));
    assert_eq!(layout.lines()[1].text(), TextRange::new(3, 4));
    assert_eq!(layout.lines()[2].text(), TextRange::new(4, 6));
    assert_eq!(layout.lines()[3].text(), TextRange::new(6, 6));
    let offsets: Vec<u32> = layout.carets().iter().map(|c| c.text_offset).collect();
    assert_eq!(offsets, [0, 1, 3, 4, 5, 6]);
    assert!(!offsets.contains(&2));
}

#[test]
fn reports_exact_capacity_errors_for_every_buffer() {
    let font = MockFont {
        ascii_adv: 4,
        ..Default::default()
    };
    let sources: [&dyn GlyphSource; 1] = [&font];
    let opts = SimpleLayoutOptions::new(100, 10);

    let mut glyphs = [PositionedGlyph::default(); 8];
    let mut runs = [VisualRun::empty(); 4];
    let mut lines = [LayoutLine::empty(); 4];
    let mut carets = [CaretStop::default(); 8];

    // "ab\ncd" -> 2 lines, 2 runs, 4 glyphs, 6 carets.
    assert_eq!(
        layout_into(
            "ab\ncd",
            &sources,
            &opts,
            &mut glyphs,
            &mut runs,
            &mut lines[..1],
            Some(&mut carets),
        )
        .err(),
        Some(SimpleLayoutError::InsufficientLineCapacity { required: 2 })
    );
    assert_eq!(
        layout_into(
            "ab\ncd",
            &sources,
            &opts,
            &mut glyphs,
            &mut runs[..1],
            &mut lines,
            Some(&mut carets),
        )
        .err(),
        Some(SimpleLayoutError::InsufficientRunCapacity { required: 2 })
    );
    assert_eq!(
        layout_into(
            "ab\ncd",
            &sources,
            &opts,
            &mut glyphs[..3],
            &mut runs,
            &mut lines,
            Some(&mut carets),
        )
        .err(),
        Some(SimpleLayoutError::InsufficientGlyphCapacity { required: 4 })
    );
    assert_eq!(
        layout_into(
            "ab\ncd",
            &sources,
            &opts,
            &mut glyphs,
            &mut runs,
            &mut lines,
            Some(&mut carets[..5]),
        )
        .err(),
        Some(SimpleLayoutError::InsufficientCaretCapacity { required: 6 })
    );

    // Empty slices probe reports exact line count without panic.
    assert_eq!(
        layout_into("ab\ncd", &sources, &opts, &mut [], &mut [], &mut [], None).err(),
        Some(SimpleLayoutError::InsufficientLineCapacity { required: 2 })
    );
}

#[test]
fn rejects_invalid_options_sources_font_errors_and_overflow() {
    let font = MockFont::default();
    let sources: [&dyn GlyphSource; 1] = [&font];
    let mut glyphs = [PositionedGlyph::default(); 8];
    let mut runs = [VisualRun::empty(); 4];
    let mut lines = [LayoutLine::empty(); 4];

    assert_eq!(
        layout_into(
            "a",
            &[],
            &SimpleLayoutOptions::new(10, 10),
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        )
        .err(),
        Some(SimpleLayoutError::NoGlyphSource)
    );
    assert_eq!(
        layout_into(
            "a",
            &sources,
            &SimpleLayoutOptions::new(-1, 10),
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        )
        .err(),
        Some(SimpleLayoutError::InvalidWidth)
    );
    assert_eq!(
        layout_into(
            "a",
            &sources,
            &SimpleLayoutOptions::new(10, 10).with_width(-5),
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        )
        .err(),
        Some(SimpleLayoutError::InvalidWidth)
    );
    assert_eq!(
        layout_into(
            "a",
            &sources,
            &SimpleLayoutOptions::new(10, -1),
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        )
        .err(),
        Some(SimpleLayoutError::InvalidLineHeight)
    );

    let broken = MockFont {
        fail_with: Some(FontAccessError::Malformed),
        ..Default::default()
    };
    assert_eq!(
        layout_into(
            "a",
            &[&broken],
            &SimpleLayoutOptions::new(10, 10),
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        )
        .err(),
        Some(SimpleLayoutError::Font(FontAccessError::Malformed))
    );

    let huge = MockFont {
        ascii_adv: i32::MAX,
        ..Default::default()
    };
    assert_eq!(
        layout_into(
            "ab",
            &[&huge],
            &SimpleLayoutOptions::new(i32::MAX, 10).with_wrap(WrapMode::NoWrap),
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        )
        .err(),
        Some(SimpleLayoutError::CoordinateOverflow)
    );
}

#[test]
fn fail_closed_rejects_every_unsupported_paragraph_option() {
    let font = MockFont::default();
    let sources: [&dyn GlyphSource; 1] = [&font];
    let mut glyphs = [PositionedGlyph::default(); 8];
    let mut runs = [VisualRun::empty(); 4];
    let mut lines = [LayoutLine::empty(); 4];

    // BaseDirection::RightToLeft
    assert_eq!(
        layout_into(
            "abc",
            &sources,
            &SimpleLayoutOptions::new(100, 16).with_direction(BaseDirection::RightToLeft),
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        )
        .err(),
        Some(SimpleLayoutError::UnsupportedCapability)
    );

    // Non-empty FontFeatures
    let feats = [FontFeature::new(*b"liga", 1)];
    assert_eq!(
        layout_into(
            "abc",
            &sources,
            &SimpleLayoutOptions::new(100, 16).with_features(&feats),
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        )
        .err(),
        Some(SimpleLayoutError::UnsupportedCapability)
    );
    // Empty FontFeatures slice is accepted.
    assert!(layout_into(
        "abc",
        &sources,
        &SimpleLayoutOptions::new(100, 16).with_features(&[]),
        &mut glyphs,
        &mut runs,
        &mut lines,
        None,
    )
    .is_ok());

    // Alignment::Justify
    assert_eq!(
        layout_into(
            "a b",
            &sources,
            &SimpleLayoutOptions::new(100, 16).with_alignment(Alignment::Justify),
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        )
        .err(),
        Some(SimpleLayoutError::UnsupportedCapability)
    );

    // Variable line widths (LineWidthProvider)
    let widths = [50usize, 100];
    assert_eq!(
        layout_into(
            "abc",
            &sources,
            &SimpleLayoutOptions::new(100, 16).with_line_widths(&widths),
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        )
        .err(),
        Some(SimpleLayoutError::UnsupportedCapability)
    );

    // TabStops enabled + '\t' rejected; TabStops enabled without '\t' accepted; TabStops::None + '\t' accepted.
    assert_eq!(
        layout_into(
            "a\tb",
            &sources,
            &SimpleLayoutOptions::new(100, 16).with_tab_stops(TabStops::uniform(4)),
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        )
        .err(),
        Some(SimpleLayoutError::UnsupportedCapability)
    );
    assert!(layout_into(
        "ab",
        &sources,
        &SimpleLayoutOptions::new(100, 16).with_tab_stops(TabStops::uniform(4)),
        &mut glyphs,
        &mut runs,
        &mut lines,
        None,
    )
    .is_ok());
    assert!(layout_into(
        "a\tb",
        &sources,
        &SimpleLayoutOptions::new(100, 16).with_tab_stops(TabStops::None),
        &mut glyphs,
        &mut runs,
        &mut lines,
        None,
    )
    .is_ok());
}

#[test]
fn fail_closed_rejects_every_unsupported_unicode_scalar_category() {
    let font = MockFont::default();
    let sources: [&dyn GlyphSource; 1] = [&font];
    let opts = SimpleLayoutOptions::new(200, 16);
    let mut glyphs = [PositionedGlyph::default(); 8];
    let mut runs = [VisualRun::empty(); 4];
    let mut lines = [LayoutLine::empty(); 4];

    let rejected_scalars: &[(&str, char)] = &[
        // Bidi controls
        ("ALM", '\u{061C}'),
        ("LRM", '\u{200E}'),
        ("RLM", '\u{200F}'),
        ("LRE", '\u{202A}'),
        ("RLE", '\u{202B}'),
        ("PDF", '\u{202C}'),
        ("LRO", '\u{202D}'),
        ("RLO", '\u{202E}'),
        ("LRI", '\u{2066}'),
        ("RLI", '\u{2067}'),
        ("FSI", '\u{2068}'),
        ("PDI", '\u{2069}'),
        // ZWJ / ZWNJ / ZWSP
        ("ZWSP", '\u{200B}'),
        ("ZWNJ", '\u{200C}'),
        ("ZWJ", '\u{200D}'),
        // Variation selectors
        ("VS1", '\u{FE00}'),
        ("VS15", '\u{FE0E}'),
        ("VS16", '\u{FE0F}'),
        ("VS_SUPP_START", '\u{E0100}'),
        ("VS_SUPP_END", '\u{E01EF}'),
        // Regional indicators
        ("RI_A", '\u{1F1E6}'),
        ("RI_Z", '\u{1F1FF}'),
        // Skin tone modifiers
        ("SKIN_LIGHT", '\u{1F3FB}'),
        ("SKIN_DARK", '\u{1F3FF}'),
        // Keycap combining mark
        ("KEYCAP", '\u{20E3}'),
        // Emoji tags
        ("TAG_SPACE", '\u{E0020}'),
        ("TAG_CANCEL", '\u{E007F}'),
        // Soft hyphen & invisible formatters
        ("SHY", '\u{00AD}'),
        ("CGJ", '\u{034F}'),
        ("WJ", '\u{2060}'),
        ("BOM", '\u{FEFF}'),
        // Unicode hard breaks
        ("VT", '\u{000B}'),
        ("FF", '\u{000C}'),
        ("NEL", '\u{0085}'),
        ("LS", '\u{2028}'),
        ("PS", '\u{2029}'),
        // Decomposed Hangul Jamo
        ("JAMO_L", '\u{1100}'),
        ("JAMO_V", '\u{1161}'),
        ("JAMO_T", '\u{11A8}'),
        ("JAMO_EXT_A_START", '\u{A960}'),
        ("JAMO_EXT_A_END", '\u{A97F}'),
        ("JAMO_EXT_B_START", '\u{D7B0}'),
        ("JAMO_EXT_B_END", '\u{D7FF}'),
        // RTL scripts & Arabic/Hebrew presentation forms
        ("HEBREW", '\u{05D0}'),
        ("ARABIC", '\u{0627}'),
        ("SYRIAC", '\u{0710}'),
        ("ARABIC_SUPP", '\u{0750}'),
        ("ARABIC_EXT_A", '\u{08A0}'),
        ("HEBREW_PRES_START", '\u{FB1D}'),
        ("ARABIC_PRES_A", '\u{FB50}'),
        ("ARABIC_PRES_A_END", '\u{FDFF}'),
        ("ARABIC_PRES_B_START", '\u{FE70}'),
        ("ARABIC_PRES_B_END", '\u{FEFE}'),
        // Complex scripts (Devanagari, Bengali, Tamil, Thai, Lao, Tibetan, Myanmar, Khmer, Javanese)
        ("DEVANAGARI", '\u{0915}'),
        ("DEVANAGARI_VIRAMA", '\u{094D}'),
        ("DEVANAGARI_EXT", '\u{A8E0}'),
        ("BENGALI", '\u{0995}'),
        ("TAMIL", '\u{0B95}'),
        ("THAI", '\u{0E01}'),
        ("LAO", '\u{0E81}'),
        ("TIBETAN", '\u{0F40}'),
        ("MYANMAR", '\u{1000}'),
        ("KHMER", '\u{1780}'),
        ("JAVANESE", '\u{A984}'),
        // Combining marks
        ("COMB_ACUTE", '\u{0301}'),
        ("COMB_CYRILLIC", '\u{0483}'),
        ("COMB_EXT", '\u{1AB0}'),
        ("COMB_SUPP", '\u{1DC0}'),
        ("COMB_SYM", '\u{20D0}'),
        ("COMB_HALF", '\u{FE20}'),
        ("KANA_VOICED", '\u{3099}'),
        // Additional BMP combining & complex script ranges
        ("ETHIOPIC_COMB_START", '\u{135D}'),
        ("ETHIOPIC_COMB_END", '\u{135F}'),
        ("SUNDANESE_SUPP", '\u{1CC0}'),
        ("VEDIC_EXT_START", '\u{1CD0}'),
        ("VEDIC_EXT_END", '\u{1CFF}'),
        ("COPTIC_COMB_START", '\u{2CEF}'),
        ("COPTIC_COMB_END", '\u{2CF1}'),
        ("TIFINAGH_JOINER", '\u{2D7F}'),
        ("BAMUM_COMB_START", '\u{A6F0}'),
        ("BAMUM_COMB_END", '\u{A6F1}'),
        // SMP combining marks & format controls
        ("GURUNG_KHEMA_START", '\u{16100}'),
        ("GURUNG_KHEMA_END", '\u{1613F}'),
        ("BASSA_VAH_COMB", '\u{16AF0}'),
        ("PAHAWH_HMONG_COMB", '\u{16B30}'),
        ("KIRAT_RAI_START", '\u{16D40}'),
        ("KIRAT_RAI_END", '\u{16D7F}'),
        ("MIAO_MODIFIER_BAR", '\u{16F4F}'),
        ("MIAO_TONE_COMB", '\u{16F8F}'),
        ("SHORTHAND_FORMAT", '\u{1BCA0}'),
        ("MUSICAL_COMB_START", '\u{1D165}'),
        ("MUSICAL_COMB_END", '\u{1D1AD}'),
        ("SIGNWRITING_COMB_START", '\u{1DA00}'),
        ("SIGNWRITING_COMB_END", '\u{1DA8B}'),
        ("GLAGOLITIC_COMB_START", '\u{1E000}'),
        ("GLAGOLITIC_COMB_END", '\u{1E02F}'),
    ];

    let mut buf = [0u8; 8];
    for &(label, ch) in rejected_scalars {
        let mut s = String::from("a");
        s.push_str(ch.encode_utf8(&mut buf));
        let res = layout_into(
            &s,
            &sources,
            &opts,
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        );
        assert_eq!(
            res.err(),
            Some(SimpleLayoutError::UnsupportedCapability),
            "expected UnsupportedCapability for {label} (U+{:04X})",
            ch as u32
        );
    }

    // Supported scripts & symbols MUST succeed (ASCII, Latin-1, Greek, Cyrillic, CJK, Kana,
    // precomposed Hangul, ellipsis, standalone emoji, box drawing).
    let accepted = "Hello éü° Ωω Жж 你好 あア 한글 … 😀 ─";
    let mut big_glyphs = [PositionedGlyph::default(); 64];
    let mut big_runs = [VisualRun::empty(); 8];
    let mut big_lines = [LayoutLine::empty(); 8];
    let ok = layout_into(
        accepted,
        &sources,
        &SimpleLayoutOptions::new(1000, 20),
        &mut big_glyphs,
        &mut big_runs,
        &mut big_lines,
        None,
    )
    .unwrap();
    assert_eq!(ok.lines().len(), 1);
    assert_eq!(ok.glyphs().len(), accepted.chars().count());
}

#[test]
fn simple_whitespace_classifier_matches_char_is_whitespace_on_accepted_scalars() {
    // Check all BMP whitespace candidates and boundary scalars.
    let samples = [
        '\t', '\n', '\x0B', '\x0C', '\r', ' ', '!', '\u{0085}', '\u{00A0}', '\u{00AD}', '\u{1680}',
        '\u{2000}', '\u{200A}', '\u{200B}', '\u{2028}', '\u{2029}', '\u{202F}', '\u{205F}',
        '\u{3000}', '\u{3001}', 'A', '中',
    ];
    for ch in samples {
        if matches!(ch, '\n' | '\r') || is_unsupported_simple_scalar_u32(ch as u32) {
            continue;
        }
        assert_eq!(
            is_simple_whitespace_u32(ch as u32),
            ch.is_whitespace(),
            "mismatch for U+{:04X}",
            ch as u32
        );
    }
}

#[test]
fn ellipsis_huge_advances_do_not_spuriously_overflow_bounded_width() {
    let huge = MockFont {
        ascii_adv: 1_500_000_000,
        ..Default::default()
    };
    let sources: [&dyn GlyphSource; 1] = [&huge];
    let mut glyphs = [PositionedGlyph::default(); 4];
    let mut runs = [VisualRun::empty(); 4];
    let mut lines = [LayoutLine::empty(); 2];

    // With explicit `width = Some(10)`, `1_500_000_000 + 1_500_000_000 > 10` exceeds width
    // and drops `'a'` cleanly to emit only `"…"` instead of raising `CoordinateOverflow`.
    let bounded = SimpleLayoutOptions::new(i32::MAX, 16)
        .with_optional_width(Some(10))
        .with_max_lines(1)
        .with_overflow(Overflow::Ellipsis);
    let layout = layout_into(
        "a\nb",
        &sources,
        &bounded,
        &mut glyphs,
        &mut runs,
        &mut lines,
        None,
    )
    .unwrap();
    assert_eq!(layout.lines().len(), 1);
    assert_eq!(layout.lines()[0].text(), TextRange::new(0, 0));
    assert_eq!(layout.lines()[0].advance(), 1_500_000_000);
    assert_eq!(layout.glyphs().len(), 1);
    assert_eq!(layout.glyphs()[0].glyph_id(), GlyphId::new(0x2026));

    // With `width = None` (`without_width()`), keeping `'a'` + `'…'` overflows `i32::MAX`
    // and still reports `CoordinateOverflow`.
    let unbounded = SimpleLayoutOptions::new(i32::MAX, 16)
        .with_optional_width(None)
        .with_max_lines(1)
        .with_overflow(Overflow::Ellipsis);
    assert_eq!(
        layout_into(
            "a\nb",
            &sources,
            &unbounded,
            &mut glyphs,
            &mut runs,
            &mut lines,
            None,
        )
        .err(),
        Some(SimpleLayoutError::CoordinateOverflow)
    );
}

#[test]
fn unconstrained_max_width_scans_lines_in_a_single_glyph_source_pass() {
    use core::cell::Cell;

    struct CountingFont {
        glyph_lookups: Cell<usize>,
    }

    impl GlyphSource for CountingFont {
        fn id(&self) -> FontId {
            FontId::new(42)
        }
        fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
            Ok(FontMetrics::default())
        }
        fn glyph_for(&self, ch: char) -> Result<Option<GlyphId>, FontAccessError> {
            self.glyph_lookups.set(self.glyph_lookups.get() + 1);
            Ok(Some(GlyphId::new(ch as u16)))
        }
        fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
            Ok(FlowPoint { x: 8, y: 0 })
        }
        fn has_kerning(&self) -> bool {
            false
        }
    }

    let font = CountingFont {
        glyph_lookups: Cell::new(0),
    };
    let sources: [&dyn GlyphSource; 1] = [&font];
    let opts = SimpleLayoutOptions::new(i32::MAX, 16)
        .without_width()
        .with_wrap(WrapMode::Word);
    assert_eq!(opts.max_width(), i32::MAX);
    assert_eq!(opts.width(), None);
    assert_eq!(opts.line_height(), 16);
    assert_eq!(opts.wrap(), WrapMode::Word);
    assert_eq!(opts.alignment(), Alignment::Start);
    assert_eq!(opts.overflow(), Overflow::Clip);
    assert_eq!(opts.spacing(), TextSpacing::default());
    assert_eq!(opts.max_lines(), usize::MAX);
    assert_eq!(opts.direction(), BaseDirection::Auto);
    assert_eq!(opts.tab_stops(), TabStops::None);
    assert_eq!(opts.origin(), FlowPoint::default());

    let mut glyphs = [PositionedGlyph::default(); 32];
    let mut runs = [VisualRun::empty(); 8];
    let mut lines = [LayoutLine::empty(); 4];
    let layout = layout_into(
        "hello world\nsecond",
        &sources,
        &opts,
        &mut glyphs,
        &mut runs,
        &mut lines,
        None,
    )
    .unwrap();
    assert_eq!(layout.lines().len(), 2);
    assert_eq!(layout.glyphs().len(), 17);
    assert_eq!(
        font.glyph_lookups.get(),
        17,
        "max_width == i32::MAX must query GlyphSource once per character, not twice"
    );
}
