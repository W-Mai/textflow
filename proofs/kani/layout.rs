use crate::bidi::{BaseDirection, BidiRun, BidiText, Direction};
use crate::placement::{
    BaselineCursor, BaselineError, BaselineSample, CaretFrame, GlyphFrame, PlacementOutput,
    TextBaseline, UNIT_SCALE,
};
use crate::placement_math::{validate_distance_bounds, validate_unit_i32, DistanceError};
use crate::shaping::{
    CaretStop, FlowPoint, FontAccessError, FontFeature, FontId, FontMetrics, GlyphId,
    PositionedGlyph, ShapeError, ShapeRequest, ShapedGlyph, TextRange, Typeface,
};
use crate::unicode::Script;
use crate::{TabStops, TextFlow};

use super::{
    features_disable_kerning_for_range, fit_prefix, previous_cluster_start, reorder_visual_runs,
    reuse_initial_glyphs, run_first_end_gt, run_first_start_ge, validate_shaped_output, Alignment,
    BreakConfig, BrokenLine, BrokenLines, GlyphRun, LayoutBuffers, LayoutError, LayoutInput,
    LayoutLine, LayoutOptions, LayoutScratch, LineEnd, LogicalRun, LogicalRuns, Overflow,
    ParagraphBuilder, ParagraphConfig, ParagraphLayout, ShapedText, SyntheticRun, TextSpacing,
    VisualRun, WrapMode, GLYPH_RUN_ALL_SAFE, GLYPH_RUN_DISJOINT_MONOTONIC, NO_LOGICAL_RUN,
};

struct KaniMonoTypeface;

impl Typeface for KaniMonoTypeface {
    fn id(&self) -> FontId {
        FontId::new(1)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics::default())
    }

    fn covers(&self, _grapheme: &str) -> Result<bool, FontAccessError> {
        Ok(true)
    }

    fn supports_complex_shaping(&self) -> bool {
        false
    }

    fn has_kerning(&self) -> bool {
        false
    }

    fn shape_into(
        &self,
        request: &ShapeRequest<'_>,
        output: &mut [ShapedGlyph],
    ) -> Result<usize, ShapeError> {
        let bytes = &request.text.as_bytes()[request.range.clone()];
        let base = request.range.start;
        let mut pos = 0usize;
        let mut count = 0usize;
        while pos < bytes.len() {
            let b = bytes[pos];
            let step = if b < 0x80 {
                1
            } else if b < 0xE0 {
                2
            } else if b < 0xF0 {
                3
            } else {
                4
            };
            if count >= output.len() {
                return Err(ShapeError::InsufficientCapacity {
                    required: count + 1,
                });
            }
            let start = (base + pos) as u32;
            let end = (base + pos + step) as u32;
            let mut g = ShapedGlyph::new(GlyphId::new(b as u16), TextRange::new(start, end));
            g.advance = FlowPoint { x: 2, y: 0 };
            output[count] = g;
            count += 1;
            pos += step;
        }
        if request.direction == Direction::RightToLeft {
            let mut left = 0usize;
            let mut right = count;
            while left + 1 < right {
                right -= 1;
                let tmp = output[left];
                output[left] = output[right];
                output[right] = tmp;
                left += 1;
            }
        }
        Ok(count)
    }
}

struct ReuseMockTypeface {
    complex: bool,
    kerning: bool,
}

impl Typeface for ReuseMockTypeface {
    fn id(&self) -> FontId {
        FontId::new(2)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics::default())
    }

    fn covers(&self, _grapheme: &str) -> Result<bool, FontAccessError> {
        Ok(true)
    }

    fn supports_complex_shaping(&self) -> bool {
        self.complex
    }

    fn has_kerning(&self) -> bool {
        self.kerning
    }

    fn shape_into(
        &self,
        _request: &ShapeRequest<'_>,
        _output: &mut [ShapedGlyph],
    ) -> Result<usize, ShapeError> {
        Ok(0)
    }
}

fn assert_layout_invariants(text: &str, layout: &ParagraphLayout<'_>, max_lines: usize) {
    assert!(layout.lines().len() <= max_lines);

    for line in layout.lines() {
        let lt = line.text();
        assert!(lt.start <= lt.end && (lt.end as usize) <= text.len());
        assert!(text.is_char_boundary(lt.start as usize));
        assert!(text.is_char_boundary(lt.end as usize));

        let lr = line.runs();
        assert!(lr.start <= lr.end && (lr.end as usize) <= layout.runs().len());

        let lg = line.glyphs();
        assert!(lg.start <= lg.end && (lg.end as usize) <= layout.glyphs().len());

        let lc = line.carets();
        assert!(lc.start <= lc.end && (lc.end as usize) <= layout.carets().len());
    }

    for run in layout.runs() {
        let rt = run.text();
        assert!(rt.start <= rt.end && (rt.end as usize) <= text.len());
        assert!(text.is_char_boundary(rt.start as usize));
        assert!(text.is_char_boundary(rt.end as usize));
        let rg = run.glyphs();
        assert!(rg.start <= rg.end && (rg.end as usize) <= layout.glyphs().len());
        if run.is_synthetic() {
            assert_eq!(rt.start, rt.end);
        }
    }

    for glyph in layout.glyphs() {
        assert_ne!(glyph.glyph_id(), GlyphId::new(b'\n' as u16));
        assert_ne!(glyph.glyph_id(), GlyphId::new(b'\r' as u16));
        let gc = glyph.cluster;
        assert!(gc.start <= gc.end && (gc.end as usize) <= text.len());
        assert!(text.is_char_boundary(gc.start as usize));
        assert!(text.is_char_boundary(gc.end as usize));
    }
}

fn linear_is_safe_break(glyphs: &[ShapedGlyph], text_len: u32, offset: u32) -> bool {
    if offset == 0 || offset == text_len {
        true
    } else if offset > text_len {
        false
    } else {
        !glyphs.iter().any(|g| {
            (g.cluster.start < offset && offset < g.cluster.end)
                || (g.cluster.start == offset && g.unsafe_to_break())
        })
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_bsearch_helpers_and_safe_break_eq_linear() {
    let text_len: usize = kani::any();
    kani::assume(text_len <= 3);
    let text = &"abc"[..text_len];

    let rtl: bool = kani::any();
    let dir = if rtl {
        Direction::RightToLeft
    } else {
        Direction::LeftToRight
    };
    let bidi_level = u8::from(rtl);

    let glyph_len: usize = kani::any();
    kani::assume(glyph_len <= 3);
    let mut glyphs = [ShapedGlyph::default(); 3];
    for i in 0..glyph_len {
        let s: u32 = kani::any();
        let e: u32 = kani::any();
        kani::assume(s <= text_len as u32 && e <= text_len as u32);
        let mut g = ShapedGlyph::new(GlyphId::new(i as u16 + 1), TextRange::new(s, e));
        g.set_unsafe_to_break(kani::any());
        glyphs[i] = g;
    }

    let request = ShapeRequest::new(text, 0..text_len, dir, Script::Latin);
    let Some(flags) = validate_shaped_output(&request, &glyphs[..glyph_len]) else {
        return;
    };

    let run = GlyphRun {
        text: TextRange::new(0, text_len as u32),
        glyphs: TextRange::new(0, glyph_len as u32),
        typeface_index: 0,
        bidi_level,
        flags,
    };
    let runs = [run];
    let shaped = ShapedText {
        text: TextRange::new(0, text_len as u32),
        glyphs: &glyphs[..glyph_len],
        runs: &runs,
    };

    // Binary search run helpers match linear scan.
    let q: u32 = kani::any();
    kani::assume(q <= 4);
    let expected_end_gt = runs
        .iter()
        .position(|r| r.text.end > q)
        .unwrap_or(runs.len());
    let expected_start_ge = runs
        .iter()
        .position(|r| r.text.start >= q)
        .unwrap_or(runs.len());
    assert_eq!(run_first_end_gt(&runs, q), expected_end_gt);
    assert_eq!(run_first_start_ge(&runs, q), expected_start_ge);

    // Fast binary-search `is_safe_break` matches linear scan for every offset.
    let offset: u32 = kani::any();
    kani::assume(offset <= 4);
    assert_eq!(
        shaped.is_safe_break(offset),
        linear_is_safe_break(&glyphs[..glyph_len], text_len as u32, offset)
    );
}

fn check_previous_cluster_start_eq_linear<const RTL: bool, const MONOTONIC: bool>(
    glyph_len: usize,
    cutoff: u32,
) {
    let text = "ab";
    let text_len = text.len();

    let dir = if RTL {
        Direction::RightToLeft
    } else {
        Direction::LeftToRight
    };
    let bidi_level = u8::from(RTL);

    let mut glyphs = [ShapedGlyph::default(); 2];
    for i in 0..glyph_len {
        let s: u32 = kani::any();
        let e: u32 = kani::any();
        kani::assume(s <= text_len as u32 && e <= text_len as u32);
        let mut g = ShapedGlyph::new(GlyphId::new(i as u16 + 1), TextRange::new(s, e));
        g.set_unsafe_to_break(kani::any());
        glyphs[i] = g;
    }

    let request = ShapeRequest::new(text, 0..text_len, dir, Script::Latin);
    let Some(flags) = validate_shaped_output(&request, &glyphs[..glyph_len]) else {
        return;
    };

    let all_safe: bool = kani::any();
    let expected_flags = if all_safe { GLYPH_RUN_ALL_SAFE } else { 0 }
        | if MONOTONIC {
            GLYPH_RUN_DISJOINT_MONOTONIC
        } else {
            0
        };
    kani::assume(flags == expected_flags);

    let run = GlyphRun {
        text: TextRange::new(0, text_len as u32),
        glyphs: TextRange::new(0, glyph_len as u32),
        typeface_index: 0,
        bidi_level,
        flags: expected_flags,
    };

    let runs = [run];
    let shaped = ShapedText {
        text: TextRange::new(0, text_len as u32),
        glyphs: &glyphs[..glyph_len],
        runs: &runs,
    };

    let line_start: u32 = kani::any();
    let line_end: u32 = kani::any();
    kani::assume(line_start <= cutoff && cutoff <= line_end && line_end <= text_len as u32);
    let mut linear_prev = line_start;
    for g in &glyphs[..glyph_len] {
        let c = g.cluster;
        if c.start >= line_start
            && c.end <= line_end
            && c.end < cutoff
            && c.end > linear_prev
            && linear_is_safe_break(&glyphs[..glyph_len], text_len as u32, c.end)
        {
            linear_prev = c.end;
        }
    }
    assert_eq!(
        previous_cluster_start(&shaped, TextRange::new(line_start, line_end), cutoff),
        Ok(linear_prev)
    );
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_previous_cluster_start_eq_linear() {
    let tag: u8 = kani::any();
    kani::assume(tag < 3);
    match tag {
        0 => check_previous_cluster_start_eq_linear::<false, true>(0, 0),
        1 => check_previous_cluster_start_eq_linear::<false, true>(1, 2),
        _ => check_previous_cluster_start_eq_linear::<false, true>(2, 2),
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_previous_cluster_start_rtl_eq_linear() {
    if kani::any() {
        check_previous_cluster_start_eq_linear::<true, true>(2, 1);
    } else {
        check_previous_cluster_start_eq_linear::<true, true>(2, 2);
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_previous_cluster_start_nonmonotonic_eq_linear() {
    check_previous_cluster_start_eq_linear::<false, false>(2, 2);
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_previous_cluster_start_nonmonotonic_rtl_eq_linear() {
    check_previous_cluster_start_eq_linear::<true, false>(2, 2);
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_reuse_initial_glyphs_exact_subslice() {
    let text_len: usize = kani::any();
    kani::assume(text_len <= 3);
    let text = &"abc"[..text_len];

    let rtl: bool = kani::any();
    let dir = if rtl {
        Direction::RightToLeft
    } else {
        Direction::LeftToRight
    };
    let bidi_level = u8::from(rtl);

    let glyph_len: usize = kani::any();
    kani::assume(glyph_len <= 3);
    let mut glyphs = [ShapedGlyph::default(); 3];
    for i in 0..glyph_len {
        let s: u32 = kani::any();
        let e: u32 = kani::any();
        kani::assume(s <= text_len as u32 && e <= text_len as u32);
        let mut g = ShapedGlyph::new(GlyphId::new(i as u16 + 1), TextRange::new(s, e));
        g.set_unsafe_to_break(kani::any());
        glyphs[i] = g;
    }

    let request = ShapeRequest::new(text, 0..text_len, dir, Script::Latin);
    let Some(flags) = validate_shaped_output(&request, &glyphs[..glyph_len]) else {
        return;
    };

    let run = GlyphRun {
        text: TextRange::new(0, text_len as u32),
        glyphs: TextRange::new(0, glyph_len as u32),
        typeface_index: 0,
        bidi_level,
        flags,
    };
    let runs = [run];
    let shaped = ShapedText {
        text: TextRange::new(0, text_len as u32),
        glyphs: &glyphs[..glyph_len],
        runs: &runs,
    };

    let v_start: u32 = kani::any();
    let v_end: u32 = kani::any();
    kani::assume(v_start <= v_end && v_end <= text_len as u32);
    let visual = VisualRun {
        text: TextRange::new(v_start, v_end),
        glyphs: TextRange::new(0, 0),
        font_id: FontId::new(2),
        typeface_index: 0,
        logical_run_index: if kani::any() { 0 } else { NO_LOGICAL_RUN },
        script: Script::Latin,
        bidi_level,
        synthetic: kani::any(),
    };

    let face = ReuseMockTypeface {
        complex: kani::any(),
        kerning: kani::any(),
    };

    let feat_len: usize = kani::any();
    kani::assume(feat_len <= 2);
    let mut features = [FontFeature::new(*b"kern", 0); 2];
    for i in 0..feat_len {
        let tag = if kani::any() { *b"kern" } else { *b"liga" };
        let value = u32::from(kani::any::<bool>());
        let fs: u32 = kani::any();
        let fe: u32 = kani::any();
        kani::assume(fs <= 3 && fe <= 3);
        features[i] = FontFeature::new(tag, value).with_range(TextRange::new(fs, fe));
    }

    if let Some(sub) = reuse_initial_glyphs(&shaped, &visual, &face, &features[..feat_len]) {
        assert!(!visual.synthetic);
        assert!(!face.supports_complex_shaping());
        if visual.text != run.text {
            assert!(run.is_disjoint_monotonic() && run.all_safe());
            assert!(
                !face.has_kerning()
                    || features_disable_kerning_for_range(&features[..feat_len], run.text)
            );
        }

        // Zero straddling across visual run boundaries and exact cluster coverage.
        for g in sub {
            assert!(g.cluster.start >= v_start && g.cluster.end <= v_end);
        }
        let mut inside_count = 0usize;
        for g in &glyphs[..glyph_len] {
            assert!(!(g.cluster.start < v_start && v_start < g.cluster.end));
            assert!(!(g.cluster.start < v_end && v_end < g.cluster.end));
            if g.cluster.start >= v_start && g.cluster.end <= v_end {
                inside_count += 1;
            }
        }
        assert_eq!(sub.len(), inside_count);
    }
}

fn check_reorder_visual_runs(levels: &[u8]) {
    let n = levels.len();
    let mut runs = [VisualRun::empty(); 4];
    let mut has_odd = false;
    for i in 0..n {
        let level = levels[i];
        if level & 1 == 1 {
            has_odd = true;
        }
        runs[i].text = TextRange::new(i as u32, (i + 1) as u32);
        runs[i].bidi_level = level;
    }
    let before = runs;

    reorder_visual_runs(&mut runs[..n]);

    let mut seen = [false; 4];
    for run in &runs[..n] {
        let idx = run.text.start as usize;
        assert!(idx < n);
        assert!(!seen[idx]);
        seen[idx] = true;
        assert_eq!(*run, before[idx]);
    }
    for i in 0..n {
        assert!(seen[i]);
    }
    if !has_odd {
        assert_eq!(&runs[..n], &before[..n]);
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_reorder_visual_runs_is_permutation() {
    let tag: u8 = kani::any();
    kani::assume(tag < 10);
    match tag {
        0 => check_reorder_visual_runs(&[]),
        1 => check_reorder_visual_runs(&[0]),
        2 => check_reorder_visual_runs(&[1]),
        3 => check_reorder_visual_runs(&[0, 2, 0]),
        4 => check_reorder_visual_runs(&[1, 1]),
        5 => check_reorder_visual_runs(&[0, 1, 0]),
        6 => check_reorder_visual_runs(&[1, 0, 1]),
        7 => check_reorder_visual_runs(&[1, 2, 1]),
        8 => check_reorder_visual_runs(&[2, 1, 2]),
        _ => check_reorder_visual_runs(&[0, 1, 2, 1]),
    }
}

fn check_justify_line(text: &str, has_gap: bool) {
    let bytes = text.as_bytes();
    let len = bytes.len();

    let mut glyphs = [PositionedGlyph::default(); 3];
    let mut carets = [CaretStop::default(); 4];
    let mut pen = 0i32;
    for i in 0..len {
        let adv: i32 = kani::any();
        kani::assume((1..=2).contains(&adv));
        glyphs[i] = PositionedGlyph::new(GlyphId::new(bytes[i] as u16), FlowPoint { x: pen, y: 0 })
            .with_cluster(TextRange::new(i as u32, (i + 1) as u32))
            .with_advance(FlowPoint { x: adv, y: 0 });
        carets[i] = CaretStop {
            text_offset: i as u32,
            position: FlowPoint { x: pen, y: 0 },
            bidi_level: 0,
        };
        pen += adv;
    }
    carets[len] = CaretStop {
        text_offset: len as u32,
        position: FlowPoint { x: pen, y: 0 },
        bidi_level: 0,
    };
    let initial_advance = pen;

    let width: i32 = kani::any();
    kani::assume(width >= initial_advance && width <= initial_advance + 3);

    let mut scratch = [ShapedGlyph::default(); 1];
    let mut runs = [VisualRun::empty(); 1];
    let mut lines = [LayoutLine::empty(); 1];
    let options = LayoutOptions::new(10)
        .with_width(width)
        .with_alignment(Alignment::Justify);
    let config = ParagraphConfig::new(options, None);
    let mut builder = ParagraphBuilder::new(
        &config,
        LayoutBuffers::new(
            &mut scratch,
            &mut glyphs[..len],
            &mut runs,
            &mut lines,
            &mut carets[..=len],
        ),
    );
    builder.glyph_count = len;
    builder.caret_count = len + 1;

    let broken = BrokenLine {
        text: TextRange::new(0, len as u32),
        advance: initial_advance,
        end: LineEnd::Wrap,
    };
    let final_adv = builder
        .justify_line(text, &broken, 0, 0, 0, initial_advance)
        .unwrap();

    if has_gap {
        assert_eq!(final_adv, width);
    } else {
        assert_eq!(final_adv, initial_advance);
    }

    let out_glyphs = &builder.buffers.glyphs[..len];
    let out_carets = &builder.buffers.carets[..=len];
    let mut acc = 0i32;
    for i in 0..len {
        assert_eq!(out_glyphs[i].origin.x, acc);
        assert_eq!(out_carets[i].position.x, acc);
        acc += out_glyphs[i].advance.x;
    }
    assert_eq!(acc, final_adv);
    assert_eq!(out_carets[len].position.x, final_adv);
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_justify_line_exact_width_and_carets() {
    check_justify_line("a a", true);
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_justify_line_leading_spaces_exact_width() {
    check_justify_line("  a", true);
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_justify_line_no_gap_preserves_advance() {
    if kani::any() {
        check_justify_line("a", false);
    } else {
        check_justify_line("a ", false);
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_paragraph_from_slices_bounds_sound() {
    let line_len: usize = kani::any();
    let run_len: usize = kani::any();
    let glyph_len: usize = kani::any();
    let caret_len: usize = kani::any();
    kani::assume(line_len <= 2 && run_len <= 2 && glyph_len <= 3 && caret_len <= 3);

    let mut lines = [LayoutLine::empty(); 2];
    let mut expected_ok = true;
    for i in 0..line_len {
        let lr = TextRange::new(kani::any(), kani::any());
        let lg = TextRange::new(kani::any(), kani::any());
        let lc = TextRange::new(kani::any(), kani::any());
        lines[i].runs = lr;
        lines[i].glyphs = lg;
        lines[i].carets = lc;
        expected_ok &= lr.start <= lr.end && (lr.end as usize) <= run_len;
        expected_ok &= lg.start <= lg.end && (lg.end as usize) <= glyph_len;
        expected_ok &= lc.start <= lc.end && (lc.end as usize) <= caret_len;
    }

    let mut runs = [VisualRun::empty(); 2];
    for i in 0..run_len {
        let rg = TextRange::new(kani::any(), kani::any());
        runs[i].glyphs = rg;
        expected_ok &= rg.start <= rg.end && (rg.end as usize) <= glyph_len;
    }

    let glyphs = [PositionedGlyph::default(); 3];
    let carets = [CaretStop::default(); 3];

    match ParagraphLayout::from_slices(
        &lines[..line_len],
        &runs[..run_len],
        &glyphs[..glyph_len],
        &carets[..caret_len],
    ) {
        Ok(layout) => {
            assert!(expected_ok);
            for line in layout.lines() {
                let _ = &layout.runs()[line.runs().start as usize..line.runs().end as usize];
                let _ = &layout.glyphs()[line.glyphs().start as usize..line.glyphs().end as usize];
                let _ = &layout.carets()[line.carets().start as usize..line.carets().end as usize];
            }
            for run in layout.runs() {
                let _ = &layout.glyphs()[run.glyphs().start as usize..run.glyphs().end as usize];
            }
        }
        Err(LayoutError::InvalidRun) => assert!(!expected_ok),
        Err(_) => unreachable!("from_slices only returns InvalidRun"),
    }
}

#[derive(Clone, Copy)]
struct KaniPlacementBaseline {
    length: i32,
    tangent: FlowPoint,
}

struct KaniPlacementCursor {
    baseline: KaniPlacementBaseline,
    previous: Option<i32>,
}

impl TextBaseline for KaniPlacementBaseline {
    type Cursor<'a> = KaniPlacementCursor;

    fn length(&self) -> i32 {
        self.length
    }

    fn cursor(&self) -> Self::Cursor<'_> {
        KaniPlacementCursor {
            baseline: *self,
            previous: None,
        }
    }
}

impl BaselineCursor for KaniPlacementCursor {
    fn length(&self) -> i32 {
        self.baseline.length
    }

    fn sample_forward(&mut self, distance: i32) -> Result<BaselineSample, BaselineError> {
        match validate_distance_bounds(self.previous, distance, self.baseline.length) {
            Ok(()) => {}
            Err(DistanceError::NonMonotonic {
                previous,
                requested,
            }) => {
                return Err(BaselineError::NonMonotonic {
                    previous,
                    requested,
                })
            }
            Err(DistanceError::OutOfRange { distance, length }) => {
                return Err(BaselineError::OutOfRange { distance, length })
            }
        }
        self.previous = Some(distance);
        Ok(BaselineSample {
            position: FlowPoint { x: distance, y: 0 },
            unit_tangent: self.baseline.tangent,
        })
    }
}

#[inline(always)]
fn check_place_into_atomic(with_carets: bool) {
    // Exercise both valid positive advance (`4`) and invalid negative advance (`-1`)
    // alongside OutOfRange, InvalidDirection, BaselineCount, and capacity errors.
    let adv0: i32 = if kani::any() { -1 } else { 4 };
    let total = adv0.max(0);

    let mut line = LayoutLine::empty();
    line.text = TextRange::new(0, 1);
    line.runs = TextRange::new(0, 1);
    line.glyphs = TextRange::new(0, 1);
    line.carets = TextRange::new(0, 2);
    line.advance = total;
    let lines = [line];

    let mut run = VisualRun::empty();
    run.text = TextRange::new(0, 1);
    run.glyphs = TextRange::new(0, 1);
    run.font_id = FontId::new(1);
    run.script = Script::Latin;
    let runs = [run];

    let glyphs = [
        PositionedGlyph::new(GlyphId::new(b'a' as u16), FlowPoint { x: 0, y: 0 })
            .with_cluster(TextRange::new(0, 1))
            .with_advance(FlowPoint { x: adv0, y: 0 }),
    ];
    let carets = [
        CaretStop {
            text_offset: 0,
            position: FlowPoint { x: 0, y: 0 },
            bidi_level: 0,
        },
        CaretStop {
            text_offset: 1,
            position: FlowPoint { x: total, y: 0 },
            bidi_level: 0,
        },
    ];

    let layout = ParagraphLayout::from_slices(&lines, &runs, &glyphs, &carets).unwrap();

    let len_tag: u8 = kani::any();
    kani::assume(len_tag < 3);
    let length = match len_tag {
        0 => 1, // OutOfRange at glyph center (`x = 2`)
        1 => 3, // Fits glyph (`0..2`) but OutOfRange at end caret (`x = 4`)
        _ => 4, // Fits both glyph and all carets
    };
    let tangent_tag: u8 = kani::any();
    kani::assume(tangent_tag < 3);
    let tangent = match tangent_tag {
        0 => FlowPoint {
            x: UNIT_SCALE,
            y: 0,
        },
        1 => FlowPoint { x: 181, y: 181 },
        // Non-unit tangent exercises `InvalidDirection` rollback.
        _ => FlowPoint { x: 10, y: 10 },
    };
    let baselines_arr = [KaniPlacementBaseline { length, tangent }];
    let baseline_count: usize = kani::any();
    kani::assume(baseline_count <= 1);
    let baselines = &baselines_arr[..baseline_count];

    let g_cap: usize = kani::any();
    let c_cap: usize = kani::any();
    kani::assume(g_cap <= 1 && c_cap <= 2);

    let g_sentinel = GlyphFrame {
        local_origin: FlowPoint { x: 77, y: 88 },
        unit_tangent: FlowPoint { x: 99, y: 111 },
    };
    let c_sentinel = CaretFrame {
        local_origin: FlowPoint { x: -11, y: -22 },
        unit_tangent: FlowPoint { x: -33, y: -44 },
    };
    let mut glyph_frames = [g_sentinel; 1];
    let mut caret_frames = [c_sentinel; 2];

    let succeeded = {
        let mut output = PlacementOutput::new(&mut glyph_frames[..g_cap]);
        if with_carets {
            output = output.with_carets(&mut caret_frames[..c_cap]);
        }
        match layout.place_on(baselines).place_into(output) {
            Ok(placed) => {
                assert!(adv0 >= 0);
                assert_eq!(placed.glyph_frames().len(), 1);
                for frame in placed.glyph_frames() {
                    assert!(validate_unit_i32(
                        frame.unit_tangent.x,
                        frame.unit_tangent.y
                    ));
                }
                if with_carets {
                    let cf = placed.caret_frames().unwrap();
                    assert_eq!(cf.len(), 2);
                    for frame in cf {
                        assert!(validate_unit_i32(
                            frame.unit_tangent.x,
                            frame.unit_tangent.y
                        ));
                    }
                } else {
                    assert!(placed.caret_frames().is_none());
                }
                true
            }
            Err(_) => false,
        }
    };

    if !succeeded {
        assert_eq!(glyph_frames, [g_sentinel; 1]);
        assert_eq!(caret_frames, [c_sentinel; 2]);
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_place_into_failure_atomic() {
    check_place_into_atomic(false);
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_place_into_with_carets_failure_atomic() {
    check_place_into_atomic(true);
}

fn check_logical_runs_resolve(text: &str, base_dir: BaseDirection) {
    let face = KaniMonoTypeface;
    let typefaces: [&dyn Typeface; 1] = [&face];
    let mut bidi_buf = [const { BidiRun::empty() }; 3];
    let bidi = BidiText::resolve(text, 0..text.len(), base_dir, &mut bidi_buf).unwrap();

    let cap: usize = kani::any();
    kani::assume(cap <= 3);
    let mut logical_buf = [LogicalRun::empty(); 3];
    match LogicalRuns::resolve(text, &bidi, &typefaces, &mut logical_buf[..cap]) {
        Ok(logical) => {
            let mut prev_end = 0u32;
            for run in logical.runs {
                assert!(run.text.start >= prev_end);
                assert!(run.text.start <= run.text.end);
                assert!((run.text.end as usize) <= text.len());
                assert!(text.is_char_boundary(run.text.start as usize));
                assert!(text.is_char_boundary(run.text.end as usize));
                assert_eq!(run.typeface_index(), 0);
                prev_end = run.text.end;
            }
            assert_eq!(prev_end as usize, text.len());
        }
        Err(LayoutError::InsufficientRunCapacity { required }) => {
            assert!(required > cap);
        }
        Err(_) => {
            unreachable!("valid single-face input only returns Ok or InsufficientRunCapacity")
        }
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_logical_runs_resolve_invariants() {
    let tag: u8 = kani::any();
    kani::assume(tag < 5);
    match tag {
        0 => check_logical_runs_resolve("", BaseDirection::Auto),
        1 => check_logical_runs_resolve("a b", BaseDirection::LeftToRight),
        2 => check_logical_runs_resolve("a\nb", BaseDirection::Auto),
        3 => check_logical_runs_resolve("中a", BaseDirection::Auto),
        _ => check_logical_runs_resolve("aא", BaseDirection::RightToLeft),
    }
}

#[inline(always)]
fn check_break_into_invariants(
    text: &str,
    glyphs: &[ShapedGlyph],
    bidi_level: u8,
    max_width: i32,
    max_lines: usize,
    mode: WrapMode,
    tab_stops: TabStops,
) {
    let run = GlyphRun {
        text: TextRange::new(0, text.len() as u32),
        glyphs: TextRange::new(0, glyphs.len() as u32),
        typeface_index: 0,
        bidi_level,
        flags: GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC,
    };
    let runs = [run];
    let shaped = ShapedText {
        text: TextRange::new(0, text.len() as u32),
        glyphs,
        runs: &runs,
    };
    let config = BreakConfig {
        max_width,
        mode,
        spacing: TextSpacing::default(),
        tab_stops,
        breaks: None,
        widths: None,
        max_lines,
    };
    let cap: usize = kani::any();
    kani::assume(cap <= 2);
    let mut out = [BrokenLine::empty(); 2];
    match shaped.break_into_with_provider(text, &config, &mut out[..cap]) {
        Ok(broken) => {
            assert!(broken.lines.len() <= max_lines);
            assert!(broken.lines.len() <= cap);
            let mut prev_end = 0u32;
            for line in broken.lines {
                assert!(line.text.start >= prev_end);
                assert!(line.text.start <= line.text.end);
                assert!((line.text.end as usize) <= text.len());
                assert!(text.is_char_boundary(line.text.start as usize));
                assert!(text.is_char_boundary(line.text.end as usize));
                prev_end = line.text.end;
            }
        }
        Err(LayoutError::InsufficientLineCapacity { required }) => {
            assert!(required > cap);
        }
        Err(_) => unreachable!("bounded break_into cannot fail otherwise"),
    }
}

fn make_shaped_glyph(id: u16, start: u32, end: u32, adv: i32) -> ShapedGlyph {
    let mut g = ShapedGlyph::new(GlyphId::new(id), TextRange::new(start, end));
    g.advance = FlowPoint { x: adv, y: 0 };
    g
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_shaped_text_break_into_invariants() {
    let g_a = [make_shaped_glyph(b'a' as u16, 0, 1, 2)];
    let mode_tag: u8 = kani::any();
    kani::assume(mode_tag < 3);
    let mode = match mode_tag {
        0 => WrapMode::Word,
        1 => WrapMode::WordOrGrapheme,
        _ => WrapMode::Grapheme,
    };
    check_break_into_invariants("a", &g_a, 0, 2, 1, mode, TabStops::None);
}

#[kani::proof]
#[kani::unwind(4)]
fn proof_shaped_text_break_into_nowrap_and_zero_lines_invariants() {
    let g_ab = [
        make_shaped_glyph(b'a' as u16, 0, 1, 2),
        make_shaped_glyph(b' ' as u16, 1, 2, 2),
        make_shaped_glyph(b'b' as u16, 2, 3, 2),
    ];
    let g_rtl = [
        make_shaped_glyph(b'b' as u16, 2, 3, 2),
        make_shaped_glyph(b' ' as u16, 1, 2, 2),
        make_shaped_glyph(b'a' as u16, 0, 1, 2),
    ];
    let g_tab = [
        make_shaped_glyph(b'a' as u16, 0, 1, 2),
        make_shaped_glyph(b'\t' as u16, 1, 2, 2),
        make_shaped_glyph(b'b' as u16, 2, 3, 2),
    ];
    let tag: u8 = kani::any();
    kani::assume(tag < 4);
    match tag {
        0 => check_break_into_invariants("a b", &g_ab, 0, 4, 1, WrapMode::NoWrap, TabStops::None),
        1 => check_break_into_invariants("a b", &g_ab, 0, 2, 0, WrapMode::NoWrap, TabStops::None),
        2 => check_break_into_invariants("a b", &g_rtl, 1, 4, 1, WrapMode::NoWrap, TabStops::None),
        _ => check_break_into_invariants(
            "a\tb",
            &g_tab,
            0,
            8,
            1,
            WrapMode::NoWrap,
            TabStops::uniform(4),
        ),
    }
}

#[inline(always)]
fn check_layout_into_1char(
    advance: i32,
    truncated: bool,
    width: i32,
    align: Alignment,
    overflow: Overflow,
) {
    let text = "a";
    let face = KaniMonoTypeface;
    let typefaces: [&dyn Typeface; 1] = [&face];

    let logical_runs = [LogicalRun::new(TextRange::new(0, 1), 0, Script::Latin, 0)];
    let logical = LogicalRuns {
        text: TextRange::new(0, 1),
        runs: &logical_runs,
    };
    let shaped_glyphs = [make_shaped_glyph(b'a' as u16, 0, 1, advance)];
    let shaped_runs = [GlyphRun {
        text: TextRange::new(0, 1),
        glyphs: TextRange::new(0, 1),
        typeface_index: 0,
        bidi_level: 0,
        flags: GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC,
    }];
    let shaped = ShapedText {
        text: TextRange::new(0, 1),
        glyphs: &shaped_glyphs,
        runs: &shaped_runs,
    };
    let broken_lines = [BrokenLine {
        text: TextRange::new(0, 1),
        advance,
        end: if truncated {
            LineEnd::Wrap
        } else {
            LineEnd::Paragraph
        },
    }];
    let broken = BrokenLines {
        shaped: &shaped,
        lines: &broken_lines,
        truncated,
    };

    let options = LayoutOptions::new(4)
        .with_width(width)
        .with_alignment(align)
        .with_max_lines(1)
        .with_overflow(overflow);
    let config = ParagraphConfig::new(options, None);

    let mut scratch = [ShapedGlyph::default(); 2];
    let mut out_glyphs = [PositionedGlyph::default(); 2];
    let mut out_runs = [VisualRun::empty(); 2];
    let mut out_lines = [LayoutLine::empty(); 1];
    let mut out_carets = [CaretStop::default(); 3];
    let layout = logical
        .layout_into(
            text,
            &typefaces,
            &[],
            &broken,
            &config,
            LayoutBuffers::new(
                &mut scratch,
                &mut out_glyphs,
                &mut out_runs,
                &mut out_lines,
                &mut out_carets,
            ),
        )
        .unwrap();
    assert_layout_invariants(text, &layout, 1);
}

#[inline(always)]
fn check_fit_prefix_ellipsis<const RTL: bool>() {
    let text = "ab";
    let adv0: i32 = kani::any();
    let adv1: i32 = kani::any();
    let max_width: i32 = kani::any();
    kani::assume(
        (1..=3).contains(&adv0) && (1..=3).contains(&adv1) && (0..=8).contains(&max_width),
    );

    let glyphs = if RTL {
        [
            make_shaped_glyph(b'b' as u16, 1, 2, adv1),
            make_shaped_glyph(b'a' as u16, 0, 1, adv0),
        ]
    } else {
        [
            make_shaped_glyph(b'a' as u16, 0, 1, adv0),
            make_shaped_glyph(b'b' as u16, 1, 2, adv1),
        ]
    };
    let runs = [GlyphRun {
        text: TextRange::new(0, 2),
        glyphs: TextRange::new(0, 2),
        typeface_index: 0,
        bidi_level: u8::from(RTL),
        flags: GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC,
    }];
    let shaped = ShapedText {
        text: TextRange::new(0, 2),
        glyphs: &glyphs,
        runs: &runs,
    };

    let cutoff = fit_prefix(
        &shaped,
        text,
        TextRange::new(0, 2),
        max_width,
        TextSpacing::default(),
        TabStops::None,
    )
    .unwrap();
    assert!(cutoff <= 2);
    assert!(text.is_char_boundary(cutoff as usize));
    assert!(shaped.is_safe_break(cutoff));
    let expected = if adv0 + adv1 <= max_width {
        2
    } else if adv0 <= max_width {
        1
    } else {
        0
    };
    assert_eq!(cutoff, expected);
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_fit_prefix_ellipsis_invariants() {
    check_fit_prefix_ellipsis::<false>();
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_fit_prefix_rtl_ellipsis_invariants() {
    check_fit_prefix_ellipsis::<true>();
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_layout_into_clip_invariants() {
    let align_tag: u8 = kani::any();
    kani::assume(align_tag < 3);
    let align = match align_tag {
        0 => Alignment::Start,
        1 => Alignment::Center,
        _ => Alignment::End,
    };
    check_layout_into_1char(2, false, 6, align, Overflow::Clip);
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_layout_into_synthetic_ellipsis_invariants() {
    let text = "a";
    let face = KaniMonoTypeface;
    let typefaces: [&dyn Typeface; 1] = [&face];

    let logical_runs = [LogicalRun::new(TextRange::new(0, 1), 0, Script::Latin, 0)];
    let shaped_glyphs = [make_shaped_glyph(b'a' as u16, 0, 1, 2)];
    let shaped_runs = [GlyphRun {
        text: TextRange::new(0, 1),
        glyphs: TextRange::new(0, 1),
        typeface_index: 0,
        bidi_level: 0,
        flags: GLYPH_RUN_ALL_SAFE | GLYPH_RUN_DISJOINT_MONOTONIC,
    }];
    let shaped = ShapedText {
        text: TextRange::new(0, 1),
        glyphs: &shaped_glyphs,
        runs: &shaped_runs,
    };
    let input = LayoutInput {
        text,
        typefaces: &typefaces,
        features: &[],
        logical: &logical_runs,
        shaped: &shaped,
    };
    let candidate = BrokenLine {
        text: TextRange::new(0, 1),
        advance: 2,
        end: LineEnd::Paragraph,
    };
    let ellipsis_cached = [make_shaped_glyph(0x2026, 0, 3, 2)];

    let options = LayoutOptions::new(4)
        .with_width(6)
        .with_direction(Direction::LeftToRight)
        .with_max_lines(1)
        .with_overflow(Overflow::Ellipsis);
    let config = ParagraphConfig::new(options, None);

    let mut scratch = [ShapedGlyph::default(); 2];
    let mut out_glyphs = [PositionedGlyph::default(); 2];
    let mut out_runs = [VisualRun::empty(); 2];
    let mut out_lines = [LayoutLine::empty(); 1];
    let mut out_carets = [CaretStop::default(); 3];
    let mut builder = ParagraphBuilder::new(
        &config,
        LayoutBuffers::new(
            &mut scratch,
            &mut out_glyphs,
            &mut out_runs,
            &mut out_lines,
            &mut out_carets,
        ),
    );
    builder
        .push_line(
            &input,
            0,
            &candidate,
            Some(SyntheticRun {
                typeface: 0,
                font_id: FontId::new(1),
                anchor: 1,
            }),
            Some(&ellipsis_cached),
        )
        .unwrap();
    let layout = builder.finish(1);
    assert_layout_invariants(text, &layout, 1);
    assert_eq!(layout.runs().len(), 2);
    assert!(layout.runs()[1].is_synthetic());
    assert_eq!(layout.runs()[1].text(), TextRange::new(1, 1));
}

#[kani::proof]
fn proof_insert_synthetic_run_rtl_exact() {
    let options = LayoutOptions::new(4)
        .with_direction(Direction::RightToLeft)
        .with_overflow(Overflow::Ellipsis);
    let config = ParagraphConfig::new(options, None);

    let mut scratch = [ShapedGlyph::default(); 1];
    let mut out_glyphs = [PositionedGlyph::default(); 1];
    let mut out_runs = [VisualRun::empty(); 2];
    let existing = VisualRun {
        text: TextRange::new(0, 2),
        glyphs: TextRange::new(0, 1),
        font_id: FontId::new(kani::any()),
        typeface_index: 0,
        logical_run_index: 0,
        script: Script::Arabic,
        bidi_level: 1,
        synthetic: false,
    };
    out_runs[0] = existing;
    let mut out_lines = [LayoutLine::empty(); 1];
    let mut out_carets = [CaretStop::default(); 1];

    let cap: usize = if kani::any() { 1 } else { 2 };
    let mut builder = ParagraphBuilder::new(
        &config,
        LayoutBuffers::new(
            &mut scratch,
            &mut out_glyphs,
            &mut out_runs[..cap],
            &mut out_lines,
            &mut out_carets,
        ),
    );
    builder.run_count = 1;

    let anchor: u32 = kani::any();
    let syn_font = FontId::new(kani::any());
    let syn = SyntheticRun {
        typeface: 0,
        font_id: syn_font,
        anchor,
    };
    match builder.insert_synthetic_run(0, syn) {
        Ok(()) => {
            assert_eq!(cap, 2);
            assert_eq!(builder.run_count, 2);
            assert!(builder.buffers.runs[0].is_synthetic());
            assert_eq!(
                builder.buffers.runs[0].text(),
                TextRange::new(anchor, anchor)
            );
            assert_eq!(builder.buffers.runs[0].font_id(), syn_font);
            assert_eq!(builder.buffers.runs[0].bidi_level(), 1);
            assert_eq!(builder.buffers.runs[1], existing);
        }
        Err(LayoutError::InsufficientRunCapacity { required }) => {
            assert_eq!(cap, 1);
            assert_eq!(required, 2);
            assert_eq!(builder.run_count, 1);
            assert_eq!(builder.buffers.runs[0], existing);
        }
        Err(_) => unreachable!("insert_synthetic_run only returns InsufficientRunCapacity"),
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_layout_scratch_rejects_empty_typefaces_and_invalid_dimensions() {
    let typefaces: [&dyn Typeface; 0] = [];
    let mut scratch = LayoutScratch::<1, 1, 1, 2>::new();
    let err = TextFlow::new("a", 4)
        .with_line_height(4)
        .layout_with_scratch(&typefaces, &mut scratch)
        .err()
        .unwrap();
    assert_eq!(err, LayoutError::NoTypeface);
}
