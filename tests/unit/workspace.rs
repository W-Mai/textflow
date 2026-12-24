use super::*;
use crate::shaping::{
    FlowPoint, FontAccessError, FontId, FontMetrics, GlyphId, GlyphSource, SimpleTypeface,
};

struct Source;

impl GlyphSource for Source {
    fn id(&self) -> FontId {
        FontId::new(1)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics::default())
    }

    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
        Ok(Some(GlyphId::new(character as u16)))
    }

    fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
        Ok(FlowPoint { x: 1, y: 0 })
    }
}

fn limits() -> LayoutLimits {
    LayoutLimits {
        text_bytes: 16,
        runs: 4,
        glyphs: 8,
        scratch_glyphs: 4,
        lines: 4,
        memory_bytes: usize::MAX,
    }
}

struct OutputStorage {
    glyphs: [PositionedGlyph; 8],
    runs: [VisualRun; 4],
    lines: [LayoutLine; 4],
    carets: [CaretStop; 12],
}

impl OutputStorage {
    fn new() -> Self {
        Self {
            glyphs: [PositionedGlyph::default(); 8],
            runs: [VisualRun::empty(); 4],
            lines: [LayoutLine::empty(); 4],
            carets: [CaretStop::default(); 12],
        }
    }

    fn with_layout<R>(
        &mut self,
        flow: &TextFlow<'_>,
        typefaces: &[&dyn Typeface],
        workspace: &mut TextWorkspace,
        inspect: impl FnOnce(ParagraphLayout<'_>) -> R,
    ) -> Result<R, WorkspaceError> {
        let mut output = LayoutOutput::new(
            &mut self.glyphs,
            &mut self.runs,
            &mut self.lines,
            &mut self.carets,
        );
        let layout = flow.layout_into(typefaces, workspace, &mut output)?;
        Ok(inspect(layout))
    }

    fn error(
        &mut self,
        flow: &TextFlow<'_>,
        typefaces: &[&dyn Typeface],
        workspace: &mut TextWorkspace,
    ) -> WorkspaceError {
        let mut output = LayoutOutput::new(
            &mut self.glyphs,
            &mut self.runs,
            &mut self.lines,
            &mut self.carets,
        );
        match flow.layout_into(typefaces, workspace, &mut output) {
            Ok(_) => panic!("layout unexpectedly succeeded"),
            Err(error) => error,
        }
    }
}

#[test]
fn grows_private_buffers_lazily_and_reuses_them() {
    let limits = limits();
    let maximum = limits.buffer_bytes().unwrap();
    let mut workspace = TextWorkspace::new(limits);
    assert_eq!(workspace.resident_bytes(), 0);
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let short = TextFlow::new("a", 3).with_line_height(10);
    let mut output = OutputStorage::new();
    output
        .with_layout(&short, &typefaces, &mut workspace, |_| {})
        .unwrap();
    let short_resident = workspace.resident_bytes();
    assert!(short_resident > 0 && short_resident < maximum);

    let flow = TextFlow::new("ab cd", 3)
        .with_line_height(10)
        .with_line_spacing(2);
    output
        .with_layout(&flow, &typefaces, &mut workspace, |layout| {
            assert_eq!(layout.lines().len(), 2);
            assert_eq!(layout.glyphs().len(), 5);
            assert_eq!(layout.lines()[1].origin().y, 12);
        })
        .unwrap();
    let resident = workspace.resident_bytes();
    assert!(resident > short_resident);
    output
        .with_layout(&flow, &typefaces, &mut workspace, |_| {})
        .unwrap();
    assert_eq!(workspace.resident_bytes(), resident);
}

#[test]
fn bounded_workspace_reserves_each_buffer_and_rejects_later_growth() {
    let capacity = WorkspaceCapacity {
        runs: 4,
        glyphs: 8,
        scratch_glyphs: 4,
        lines: 4,
    };
    let mut workspace = TextWorkspace::try_new_bounded(limits(), capacity).unwrap();
    let resident = workspace.resident_bytes();
    assert!(resident > 0);
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let mut output = OutputStorage::new();
    for text in ["ab cd", "ef gh", "99 ms"] {
        let flow = TextFlow::new(text, 3).with_line_height(10);
        output
            .with_layout(&flow, &typefaces, &mut workspace, |_| {})
            .unwrap();
    }
    assert_eq!(workspace.resident_bytes(), resident);

    let mut small = TextWorkspace::try_new_bounded(
        limits(),
        WorkspaceCapacity {
            glyphs: 1,
            ..capacity
        },
    )
    .unwrap();
    let before = small.resident_bytes();
    let flow = TextFlow::new("ab", 3).with_line_height(10);
    assert_eq!(
        output.error(&flow, &typefaces, &mut small),
        WorkspaceError::GlyphLimit {
            required: 2,
            limit: 1,
        }
    );
    assert_eq!(small.resident_bytes(), before);
}

#[test]
fn bounded_reservation_validates_limits_and_budget_before_allocating() {
    let capacity = WorkspaceCapacity {
        runs: 4,
        glyphs: 8,
        scratch_glyphs: 4,
        lines: 4,
    };
    let mut small_limit = limits();
    small_limit.glyphs = 7;
    assert!(matches!(
        TextWorkspace::try_new_bounded(small_limit, capacity),
        Err(WorkspaceError::GlyphLimit {
            required: 8,
            limit: 7,
        })
    ));

    let mut small_budget = limits();
    small_budget.memory_bytes = 1;
    let mut workspace = TextWorkspace::new(small_budget);
    assert!(matches!(
        workspace.reserve_bounded(capacity),
        Err(WorkspaceError::MemoryLimit { .. })
    ));
    assert_eq!(workspace.resident_bytes(), 0);
}

#[test]
fn bounded_reservation_cannot_claim_less_than_retained_storage() {
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let mut workspace = TextWorkspace::new(limits());
    let mut output = OutputStorage::new();
    let flow = TextFlow::new("ab", 3).with_line_height(10);
    output
        .with_layout(&flow, &typefaces, &mut workspace, |_| {})
        .unwrap();
    let resident = workspace.resident_bytes();
    assert_eq!(
        workspace.reserve_bounded(WorkspaceCapacity::default()),
        Err(WorkspaceError::RunLimit {
            required: 1,
            limit: 0,
        })
    );
    assert_eq!(workspace.resident_bytes(), resident);
    output
        .with_layout(&flow, &typefaces, &mut workspace, |_| {})
        .unwrap();
}

#[test]
fn empty_paragraph_needs_no_workspace_or_output_storage() {
    let mut workspace = TextWorkspace::new(LayoutLimits {
        text_bytes: 0,
        runs: 0,
        glyphs: 0,
        scratch_glyphs: 0,
        lines: 0,
        memory_bytes: 0,
    });
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let mut glyphs = [];
    let mut runs = [];
    let mut lines = [];
    let mut carets = [];
    let mut output = LayoutOutput::new(&mut glyphs, &mut runs, &mut lines, &mut carets);

    let layout = TextFlow::new("", 0)
        .layout_into(&typefaces, &mut workspace, &mut output)
        .unwrap();

    assert!(layout.glyphs().is_empty());
    assert!(layout.runs().is_empty());
    assert!(layout.lines().is_empty());
    assert!(layout.carets().is_empty());
    assert_eq!(workspace.resident_bytes(), 0);
}

#[test]
fn reports_caller_output_capacity_without_owning_a_second_copy() {
    let mut workspace = TextWorkspace::new(limits());
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let flow = TextFlow::new("ab", 3).with_line_height(10);
    let mut glyphs = [PositionedGlyph::default(); 1];
    let mut runs = [VisualRun::empty(); 2];
    let mut lines = [LayoutLine::empty(); 1];
    let mut carets = [CaretStop::default(); 3];
    let mut output = LayoutOutput::new(&mut glyphs, &mut runs, &mut lines, &mut carets);

    let error = match flow.layout_into(&typefaces, &mut workspace, &mut output) {
        Ok(_) => panic!("layout unexpectedly succeeded"),
        Err(error) => error,
    };
    assert_eq!(
        error,
        WorkspaceError::Layout(LayoutError::InsufficientPositionedCapacity { minimum: 2 })
    );
}

#[test]
fn breaking_and_alignment_widths_are_independent() {
    let mut workspace = TextWorkspace::new(limits());
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let flow = TextFlow::new("ab cd", 3)
        .with_width(10)
        .with_line_height(10)
        .with_alignment(crate::layout::Alignment::Center);
    let mut output = OutputStorage::new();

    output
        .with_layout(&flow, &typefaces, &mut workspace, |layout| {
            assert_eq!(layout.lines().len(), 2);
            assert_eq!(layout.lines()[0].origin().x, 3);
            assert_eq!(layout.lines()[1].origin().x, 4);
        })
        .unwrap();
}

#[test]
fn unbounded_layout_does_not_align_or_ellipsize() {
    let mut workspace = TextWorkspace::new(limits());
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let flow = TextFlow::new("ab", 1)
        .without_width()
        .with_line_height(10)
        .with_wrap(crate::layout::WrapMode::NoWrap)
        .with_alignment(crate::layout::Alignment::Center)
        .with_overflow(crate::layout::Overflow::Ellipsis);
    let mut output = OutputStorage::new();

    output
        .with_layout(&flow, &typefaces, &mut workspace, |layout| {
            assert_eq!(layout.lines()[0].origin().x, 0);
            assert_eq!(layout.glyphs().len(), 2);
        })
        .unwrap();
}

#[test]
fn memory_limit_rejects_growth_before_allocation() {
    let mut limits = limits();
    limits.memory_bytes = 0;
    let mut workspace = TextWorkspace::new(limits);
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let flow = TextFlow::new("a", 3).with_line_height(10);
    let mut output = OutputStorage::new();

    assert!(matches!(
        output.error(&flow, &typefaces, &mut workspace),
        WorkspaceError::MemoryLimit {
            required: _,
            limit: 0
        }
    ));
    assert_eq!(workspace.resident_bytes(), 0);
}

#[test]
fn retained_storage_sets_the_minimum_memory_limit() {
    let mut workspace = TextWorkspace::new(limits());
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let flow = TextFlow::new("ab", 3).with_line_height(10);
    let mut output = OutputStorage::new();
    output
        .with_layout(&flow, &typefaces, &mut workspace, |_| {})
        .unwrap();
    let resident = workspace.resident_bytes();

    workspace.set_memory_limit(resident).unwrap();
    assert_eq!(workspace.limits().memory_bytes, resident);
    assert_eq!(
        workspace.set_memory_limit(resident - 1),
        Err(WorkspaceError::MemoryLimit {
            required: resident,
            limit: resident - 1,
        })
    );
    assert_eq!(workspace.limits().memory_bytes, resident);
}

#[test]
fn rejects_text_before_using_workspace_capacity() {
    let mut workspace = TextWorkspace::new(LayoutLimits {
        text_bytes: 2,
        ..limits()
    });
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let flow = TextFlow::new("abc", 3).with_line_height(10);

    let mut output = OutputStorage::new();
    assert_eq!(
        output.error(&flow, &typefaces, &mut workspace),
        WorkspaceError::TextLimit {
            required: 3,
            limit: 2,
        }
    );
}

#[test]
fn rejects_dimensions_outside_layout_coordinates() {
    let mut workspace = TextWorkspace::new(limits());
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let flow = TextFlow::new("a", usize::MAX).with_line_height(10);

    let mut output = OutputStorage::new();
    assert_eq!(
        output.error(&flow, &typefaces, &mut workspace),
        WorkspaceError::DimensionOverflow
    );
}

#[test]
fn ellipsis_is_shaped_and_excluded_from_caret_navigation() {
    let mut workspace = TextWorkspace::new(limits());
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let flow = TextFlow::new("ab cd", 3)
        .with_line_height(10)
        .with_max_lines(1)
        .with_overflow(crate::layout::Overflow::Ellipsis);
    let mut output = OutputStorage::new();
    output
        .with_layout(&flow, &typefaces, &mut workspace, |layout| {
            assert_eq!(layout.lines().len(), 1);
            assert_eq!(
                layout.lines()[0].text(),
                crate::shaping::TextRange::new(0, 2)
            );
            assert_eq!(layout.glyphs().len(), 3);
            assert_eq!(
                layout.glyphs()[2].glyph_id(),
                GlyphId::new('\u{2026}' as u16)
            );
            assert!(layout.runs()[1].is_synthetic());
            assert_eq!(
                layout.runs()[1].text(),
                crate::shaping::TextRange::new(2, 2)
            );
            assert_eq!(layout.carets().len(), 3);
            assert_eq!(layout.carets().last().unwrap().text_offset, 2);
        })
        .unwrap();
}

#[test]
fn no_wrap_ellipsis_replaces_horizontal_overflow() {
    let mut workspace = TextWorkspace::new(LayoutLimits {
        scratch_glyphs: 5,
        ..limits()
    });
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let flow = TextFlow::new("abcde", 3)
        .with_line_height(10)
        .with_wrap(crate::layout::WrapMode::NoWrap)
        .with_overflow(crate::layout::Overflow::Ellipsis);
    let mut output = OutputStorage::new();
    output
        .with_layout(&flow, &typefaces, &mut workspace, |layout| {
            assert_eq!(layout.lines().len(), 1);
            assert_eq!(
                layout.lines()[0].text(),
                crate::shaping::TextRange::new(0, 2)
            );
            assert_eq!(layout.lines()[0].advance(), 3);
            assert_eq!(layout.glyphs().len(), 3);
            assert_eq!(
                layout.glyphs()[2].glyph_id(),
                GlyphId::new('\u{2026}' as u16)
            );
        })
        .unwrap();
}

#[test]
fn rtl_ellipsis_occupies_the_visual_start() {
    let mut workspace = TextWorkspace::new(limits());
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let flow = TextFlow::new("ab cd", 3)
        .with_line_height(10)
        .with_direction(crate::bidi::BaseDirection::RightToLeft)
        .with_max_lines(1)
        .with_overflow(crate::layout::Overflow::Ellipsis);
    let mut output = OutputStorage::new();
    output
        .with_layout(&flow, &typefaces, &mut workspace, |layout| {
            assert!(layout.runs()[0].is_synthetic());
            assert_eq!(
                layout.glyphs()[0].glyph_id(),
                GlyphId::new('\u{2026}' as u16)
            );
            assert_eq!(layout.glyphs()[0].origin.x, 0);
            assert_eq!(layout.glyphs()[1].origin.x, 1);
        })
        .unwrap();
}

#[test]
fn workspace_math_budget_kernels_handle_overflow_and_saturation() {
    assert_eq!(workspace_math::buffer_bytes_usize(4, 16), Some(64));
    assert_eq!(workspace_math::buffer_bytes_usize(usize::MAX, 2), None);
    assert_eq!(workspace_math::additional_bytes_usize(8, 5, 16), Some(0));
    assert_eq!(workspace_math::additional_bytes_usize(8, 8, 16), Some(0));
    assert_eq!(workspace_math::additional_bytes_usize(4, 7, 16), Some(48));
    assert_eq!(
        workspace_math::additional_bytes_usize(0, usize::MAX, 2),
        None
    );
    assert_eq!(workspace_math::projected_total_bytes(100, 25), Some(125));
    assert_eq!(workspace_math::projected_total_bytes(usize::MAX, 1), None);
    assert_eq!(
        workspace_math::total_buffer_bytes_6(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12),
        Some(2 + 12 + 30 + 56 + 90 + 132)
    );
    assert_eq!(
        workspace_math::total_buffer_bytes_6(usize::MAX, 2, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1),
        None
    );
    assert_eq!(
        workspace_math::total_buffer_bytes_6(usize::MAX, 1, 1, 1, 0, 1, 0, 1, 0, 1, 0, 1),
        None
    );
}

#[test]
fn prepare_fast_path_respects_fixed_capacity_for_multibyte_and_ascii() {
    let capacity = WorkspaceCapacity {
        runs: 4,
        glyphs: 1,
        scratch_glyphs: 4,
        lines: 4,
    };
    let mut workspace = TextWorkspace::try_new_bounded(limits(), capacity).unwrap();
    let source = Source;
    let typeface = SimpleTypeface::new(&source);
    let typefaces: [&dyn Typeface; 1] = [&typeface];
    let mut output = OutputStorage::new();

    // Single 3-byte UTF-8 character exceeds byte length 1 but needs only 1 glyph slot.
    let cjk = TextFlow::new("中", 10).with_line_height(10);
    output
        .with_layout(&cjk, &typefaces, &mut workspace, |layout| {
            assert_eq!(layout.glyphs().len(), 1);
        })
        .unwrap();

    // Single ASCII character takes the O(1) fast path without error.
    let ascii = TextFlow::new("a", 10).with_line_height(10);
    output
        .with_layout(&ascii, &typefaces, &mut workspace, |layout| {
            assert_eq!(layout.glyphs().len(), 1);
        })
        .unwrap();

    // Two ASCII characters still report GlyphLimit cleanly.
    let two = TextFlow::new("ab", 10).with_line_height(10);
    assert_eq!(
        output.error(&two, &typefaces, &mut workspace),
        WorkspaceError::GlyphLimit {
            required: 2,
            limit: 1,
        }
    );
}
