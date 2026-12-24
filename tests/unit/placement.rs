use super::*;
use crate::shaping::{FontAccessError, FontId, FontMetrics, GlyphId, GlyphSource, SimpleTypeface};
use crate::{LayoutScratch, TextFlow};

struct Mono;

struct BorrowedLines {
    lines: [LineBaseline; 2],
}

impl BaselineProvider for BorrowedLines {
    type Cursor<'a> = LineCursor;

    fn line_count(&self) -> usize {
        self.lines.len()
    }

    fn cursor(&self, line: usize) -> Option<Self::Cursor<'_>> {
        self.lines.get(line).map(TextBaseline::cursor)
    }
}

impl GlyphSource for Mono {
    fn id(&self) -> FontId {
        FontId::new(1)
    }

    fn metrics(&self) -> Result<FontMetrics, FontAccessError> {
        Ok(FontMetrics {
            units_per_em: 256,
            ascender: 192,
            descender: -64,
            line_gap: 0,
        })
    }

    fn glyph_for(&self, character: char) -> Result<Option<GlyphId>, FontAccessError> {
        Ok(Some(GlyphId::new(character as u16)))
    }

    fn glyph_advance(&self, _glyph: GlyphId) -> Result<FlowPoint, FontAccessError> {
        Ok(FlowPoint { x: 256, y: 0 })
    }
}

#[test]
fn line_cursor_is_forward_only_and_reaches_exact_endpoints() {
    let baseline =
        LineBaseline::new(FlowPoint { x: 10, y: 20 }, FlowPoint { x: 266, y: 276 }).unwrap();
    let mut cursor = baseline.cursor();

    assert_eq!(cursor.sample_forward(0).unwrap().position, baseline.start());
    assert_eq!(
        cursor.sample_forward(baseline.length()).unwrap().position,
        baseline.end()
    );
    assert!(matches!(
        cursor.sample_forward(0),
        Err(BaselineError::NonMonotonic { .. })
    ));
}

#[test]
fn polyline_skips_zero_segments_and_uses_outgoing_vertex_tangent() {
    let points = [
        FlowPoint { x: 0, y: 0 },
        FlowPoint { x: 0, y: 0 },
        FlowPoint { x: 256, y: 0 },
        FlowPoint { x: 256, y: 256 },
    ];
    let baseline = PolylineBaseline::new(&points).unwrap();
    let mut cursor = baseline.cursor();

    let vertex = cursor.sample_forward(256).unwrap();
    assert_eq!(vertex.position, FlowPoint { x: 256, y: 0 });
    assert_eq!(vertex.unit_tangent, FlowPoint { x: 0, y: 256 });
}

#[test]
fn polyline_reaches_the_last_nonzero_endpoint_before_trailing_duplicates() {
    let points = [
        FlowPoint { x: 0, y: 0 },
        FlowPoint { x: 256, y: 0 },
        FlowPoint { x: 256, y: 0 },
        FlowPoint { x: 256, y: 0 },
    ];
    let baseline = PolylineBaseline::new(&points).unwrap();
    let mut cursor = baseline.cursor();

    assert_eq!(
        cursor.sample_forward(baseline.length()).unwrap().position,
        FlowPoint { x: 256, y: 0 }
    );
}

#[test]
fn extreme_coordinate_differences_return_errors_without_overflowing() {
    assert_eq!(
        LineBaseline::new(
            FlowPoint {
                x: i32::MIN,
                y: i32::MIN,
            },
            FlowPoint {
                x: i32::MAX,
                y: i32::MAX,
            },
        ),
        Err(BaselineError::CoordinateOverflow)
    );
}

#[test]
fn sampled_arc_stays_borrowed_and_has_bounded_direction_error() {
    let quarter_arc = [
        FlowPoint { x: 256, y: 0 },
        FlowPoint { x: 237, y: 98 },
        FlowPoint { x: 181, y: 181 },
        FlowPoint { x: 98, y: 237 },
        FlowPoint { x: 0, y: 256 },
    ];
    let baseline = PolylineBaseline::new(&quarter_arc).unwrap();
    let mut cursor = baseline.cursor();
    let sample = cursor.sample_forward(baseline.length() / 2).unwrap();

    assert_eq!(baseline.points().as_ptr(), quarter_arc.as_ptr());
    validate_unit(sample.unit_tangent).unwrap();
    assert!(sample.position.x > 128 && sample.position.y > 128);
}

#[test]
fn placement_preserves_linear_alignment_and_maps_offsets_to_the_frame() {
    let face = SimpleTypeface::new(&Mono);
    let mut scratch = LayoutScratch::<4, 8, 2, 8>::new();
    let layout = TextFlow::new("ab", 1024)
        .with_line_height(256)
        .with_alignment(crate::Alignment::Center)
        .layout_with_scratch(&[&face], &mut scratch)
        .unwrap();
    let baseline =
        [LineBaseline::new(FlowPoint { x: 0, y: 0 }, FlowPoint { x: 1024, y: 0 }).unwrap()];
    let mut glyphs = [GlyphFrame::default(); 2];
    let mut carets = [CaretFrame::default(); 3];
    let placed = layout
        .place_on(&baseline)
        .place_into(PlacementOutput::new(&mut glyphs).with_carets(&mut carets))
        .unwrap();

    assert_eq!(placed.glyph_frames()[0].local_origin.x, 256);
    assert_eq!(placed.glyph_frames()[1].local_origin.x, 512);
    assert_eq!(placed.caret_frames().unwrap()[0].local_origin.x, 256);
    assert_eq!(placed.caret_frames().unwrap()[2].local_origin.x, 768);
}

#[test]
fn provider_places_each_line_without_a_baseline_slice() {
    let face = SimpleTypeface::new(&Mono);
    let widths = [256, 256];
    let mut scratch = LayoutScratch::<4, 8, 2, 8>::new();
    let layout = TextFlow::new("ab", 256)
        .with_line_widths(&widths)
        .with_line_height(256)
        .with_wrap(crate::WrapMode::Grapheme)
        .layout_with_scratch(&[&face], &mut scratch)
        .unwrap();
    let baselines = BorrowedLines {
        lines: [
            LineBaseline::new(FlowPoint { x: 10, y: 20 }, FlowPoint { x: 266, y: 20 }).unwrap(),
            LineBaseline::new(FlowPoint { x: 30, y: 400 }, FlowPoint { x: 286, y: 400 }).unwrap(),
        ],
    };
    let mut glyphs = [GlyphFrame::default(); 2];

    let placed = layout
        .place_with(&baselines)
        .place_into(PlacementOutput::new(&mut glyphs))
        .unwrap();

    assert_eq!(
        placed.glyph_frames()[0].local_origin,
        FlowPoint { x: 10, y: 20 }
    );
    assert_eq!(
        placed.glyph_frames()[1].local_origin,
        FlowPoint { x: 30, y: 400 }
    );
}

#[test]
fn caret_only_placement_does_not_require_a_glyph_buffer() {
    let face = SimpleTypeface::new(&Mono);
    let mut scratch = LayoutScratch::<4, 8, 2, 8>::new();
    let layout = TextFlow::new("ab", 512)
        .with_line_height(256)
        .layout_with_scratch(&[&face], &mut scratch)
        .unwrap();
    let baseline =
        [LineBaseline::new(FlowPoint { x: 10, y: 20 }, FlowPoint { x: 522, y: 20 }).unwrap()];
    let mut carets = [CaretFrame::default(); 3];

    let placed = layout
        .place_on(&baseline)
        .place_carets_into(&mut carets)
        .unwrap();

    assert_eq!(placed[0].local_origin, FlowPoint { x: 10, y: 20 });
    assert_eq!(placed[2].local_origin, FlowPoint { x: 522, y: 20 });
}

#[test]
fn insufficient_output_is_failure_atomic() {
    let face = SimpleTypeface::new(&Mono);
    let mut scratch = LayoutScratch::<4, 8, 2, 8>::new();
    let layout = TextFlow::new("ab", 512)
        .with_line_height(256)
        .layout_with_scratch(&[&face], &mut scratch)
        .unwrap();
    let baseline =
        [LineBaseline::new(FlowPoint { x: 0, y: 0 }, FlowPoint { x: 512, y: 0 }).unwrap()];
    let sentinel = GlyphFrame {
        local_origin: FlowPoint { x: 77, y: 88 },
        unit_tangent: FlowPoint { x: 99, y: 111 },
    };
    let mut glyphs = [sentinel; 1];

    assert_eq!(
        layout
            .place_on(&baseline)
            .place_into(PlacementOutput::new(&mut glyphs))
            .unwrap_err(),
        PlacementError::InsufficientGlyphCapacity { required: 2 }
    );
    assert_eq!(glyphs, [sentinel]);
}

#[test]
fn geometry_failure_is_atomic_before_any_frame_is_written() {
    let face = SimpleTypeface::new(&Mono);
    let mut scratch = LayoutScratch::<4, 8, 2, 8>::new();
    let layout = TextFlow::new("ab", 512)
        .with_line_height(256)
        .layout_with_scratch(&[&face], &mut scratch)
        .unwrap();
    let short = [LineBaseline::new(FlowPoint { x: 0, y: 0 }, FlowPoint { x: 128, y: 0 }).unwrap()];
    let sentinel = GlyphFrame {
        local_origin: FlowPoint { x: 77, y: 88 },
        unit_tangent: FlowPoint { x: 99, y: 111 },
    };
    let mut glyphs = [sentinel; 2];

    assert!(matches!(
        layout
            .place_on(&short)
            .place_into(PlacementOutput::new(&mut glyphs)),
        Err(PlacementError::Baseline {
            error: BaselineError::OutOfRange { .. },
            ..
        })
    ));
    assert_eq!(glyphs, [sentinel; 2]);
}

#[test]
fn validate_unit_handles_i32_min_without_overflow() {
    for invalid in [
        FlowPoint {
            x: i32::MIN,
            y: i32::MIN,
        },
        FlowPoint { x: i32::MIN, y: 0 },
        FlowPoint { x: 0, y: i32::MIN },
        FlowPoint {
            x: i32::MAX,
            y: i32::MAX,
        },
        FlowPoint { x: 253, y: 0 },
        FlowPoint { x: 259, y: 0 },
        FlowPoint { x: 0, y: 0 },
    ] {
        assert_eq!(validate_unit(invalid), Err(BaselineError::InvalidDirection));
    }
    for valid in [
        FlowPoint { x: 254, y: 0 },
        FlowPoint { x: -254, y: 0 },
        FlowPoint { x: 256, y: 0 },
        FlowPoint { x: 0, y: -258 },
        FlowPoint { x: 181, y: 181 },
    ] {
        assert_eq!(validate_unit(valid), Ok(()));
    }
}

#[test]
fn placement_math_sqrt_and_rounding_matches_boundaries() {
    use crate::placement_math::{
        integer_sqrt_u128, integer_sqrt_u64, rounded_sqrt_u128, rounded_sqrt_u64,
    };

    for value in 0u64..=10_000 {
        let floor = integer_sqrt_u64(value);
        assert!(floor * floor <= value);
        assert!((floor + 1) * (floor + 1) > value);
        let lower = value - floor * floor;
        let upper = (floor + 1) * (floor + 1) - value;
        let expected = if upper < lower { floor + 1 } else { floor };
        assert_eq!(rounded_sqrt_u64(value), expected);
        assert_eq!(integer_sqrt_u128(u128::from(value)), u128::from(floor));
        assert_eq!(rounded_sqrt_u128(u128::from(value)), u128::from(expected));
    }

    // Exact tie-to-floor and extreme max boundaries (zero overflow).
    assert_eq!(rounded_sqrt_u64(2), 1);
    assert_eq!(rounded_sqrt_u64(3), 2);
    assert_eq!(rounded_sqrt_u64(6), 2);
    assert_eq!(rounded_sqrt_u64(7), 3);
    assert_eq!(integer_sqrt_u64(u64::MAX), u64::from(u32::MAX));
    assert_eq!(rounded_sqrt_u64(u64::MAX), 1u64 << 32);
    assert_eq!(integer_sqrt_u128(u128::MAX), u128::from(u64::MAX));
    assert_eq!(rounded_sqrt_u128(u128::MAX), 1u128 << 64);

    let max_scaled = (u128::from(i32::MAX as u32) * 256).pow(2);
    assert_eq!(
        rounded_sqrt_u128(max_scaled),
        u128::from(i32::MAX as u32) * 256
    );
}

#[test]
fn segment_metrics_handles_u64_u128_handoff_and_extremes() {
    // Zero length -> InvalidGeometry.
    assert_eq!(
        LineBaseline::new(FlowPoint { x: 42, y: -7 }, FlowPoint { x: 42, y: -7 }),
        Err(BaselineError::InvalidGeometry)
    );

    // Negative delta matches exact i128 truncation toward zero.
    let neg = LineBaseline::new(FlowPoint { x: 10, y: 20 }, FlowPoint { x: 7, y: 16 }).unwrap();
    assert_eq!(neg.length(), 5);
    assert_eq!(
        neg.cursor().sample_forward(0).unwrap().unit_tangent,
        FlowPoint { x: -153, y: -204 }
    );

    // Seamless handoff across squared == 2^48 boundary.
    let below = LineBaseline::new(
        FlowPoint { x: 0, y: 0 },
        FlowPoint {
            x: (1 << 24) - 1,
            y: 0,
        },
    )
    .unwrap();
    let at = LineBaseline::new(FlowPoint { x: 0, y: 0 }, FlowPoint { x: 1 << 24, y: 0 }).unwrap();
    assert_eq!(below.length(), (1 << 24) - 1);
    assert_eq!(at.length(), 1 << 24);
    assert_eq!(
        below.cursor().sample_forward(0).unwrap().unit_tangent,
        FlowPoint { x: 256, y: 0 }
    );
    assert_eq!(
        at.cursor().sample_forward(0).unwrap().unit_tangent,
        FlowPoint { x: 256, y: 0 }
    );

    // Max valid horizontal and diagonal segments.
    let max_horiz =
        LineBaseline::new(FlowPoint { x: 0, y: 0 }, FlowPoint { x: i32::MAX, y: 0 }).unwrap();
    assert_eq!(max_horiz.length(), i32::MAX);
    assert_eq!(
        max_horiz.cursor().sample_forward(0).unwrap().unit_tangent,
        FlowPoint { x: 256, y: 0 }
    );

    let max_diag = LineBaseline::new(
        FlowPoint { x: 0, y: 0 },
        FlowPoint {
            x: 1_518_500_249,
            y: 1_518_500_249,
        },
    )
    .unwrap();
    assert_eq!(max_diag.length(), i32::MAX);
    assert_eq!(
        max_diag.cursor().sample_forward(0).unwrap().unit_tangent,
        FlowPoint { x: 181, y: 181 }
    );

    // Just over i32::MAX length and delta == 2^31 -> CoordinateOverflow.
    assert_eq!(
        LineBaseline::new(
            FlowPoint { x: 0, y: 0 },
            FlowPoint {
                x: 1_518_500_250,
                y: 1_518_500_250,
            },
        ),
        Err(BaselineError::CoordinateOverflow)
    );
    assert_eq!(
        LineBaseline::new(FlowPoint { x: i32::MIN, y: 0 }, FlowPoint { x: 0, y: 0 }),
        Err(BaselineError::CoordinateOverflow)
    );
    assert_eq!(
        LineBaseline::new(FlowPoint { x: 0, y: 0 }, FlowPoint { x: i32::MIN, y: 0 }),
        Err(BaselineError::CoordinateOverflow)
    );
}

#[test]
fn interpolate_and_project_offset_handle_extreme_inputs_without_overflow() {
    // Extreme i32 span in interpolate_i32 fits in i64 and matches i128 exactly.
    let (x, y) = interpolate_i32(
        i32::MIN,
        i32::MAX,
        i32::MAX,
        i32::MIN,
        i32::MAX - 1,
        i32::MAX,
    )
    .unwrap();
    let ref_x = i128::from(i32::MIN)
        + (i128::from(i32::MAX) - i128::from(i32::MIN)) * i128::from(i32::MAX - 1)
            / i128::from(i32::MAX);
    let ref_y = i128::from(i32::MAX)
        + (i128::from(i32::MIN) - i128::from(i32::MAX)) * i128::from(i32::MAX - 1)
            / i128::from(i32::MAX);
    assert_eq!(x, ref_x as i32);
    assert_eq!(y, ref_y as i32);

    // Extreme unvalidated tangent in project_offset_i32 safely returns None without overflow.
    assert_eq!(
        project_offset_i32(0, 0, i32::MIN, i32::MIN, i32::MIN, i32::MAX),
        None
    );
    // Negative division truncates toward zero (not floor).
    assert_eq!(project_offset_i32(10, 20, -1, 0, 1, 0), Some((10, 20)));
    assert_eq!(project_offset_i32(10, 20, -256, 0, 1, 0), Some((9, 20)));
}

#[test]
fn polyline_cursor_cache_preserves_multi_sample_and_vertex_semantics() {
    let points = [
        FlowPoint { x: 0, y: 0 },
        FlowPoint { x: 0, y: 0 },
        FlowPoint { x: 100, y: 0 },
        FlowPoint { x: 100, y: 0 },
        FlowPoint { x: 100, y: 200 },
        FlowPoint { x: 100, y: 200 },
    ];
    let baseline = PolylineBaseline::new(&points).unwrap();
    assert_eq!(baseline.length(), 300);
    let mut cursor = baseline.cursor();

    // Multiple samples within first cached segment.
    let s0 = cursor.sample_forward(0).unwrap();
    let s1 = cursor.sample_forward(25).unwrap();
    let s2 = cursor.sample_forward(75).unwrap();
    assert_eq!(s0.position, FlowPoint { x: 0, y: 0 });
    assert_eq!(s1.position, FlowPoint { x: 25, y: 0 });
    assert_eq!(s2.position, FlowPoint { x: 75, y: 0 });
    assert_eq!(s0.unit_tangent, FlowPoint { x: 256, y: 0 });
    assert_eq!(s2.unit_tangent, FlowPoint { x: 256, y: 0 });

    // Vertex switches to outgoing segment and refreshes cache.
    let v = cursor.sample_forward(100).unwrap();
    assert_eq!(v.position, FlowPoint { x: 100, y: 0 });
    assert_eq!(v.unit_tangent, FlowPoint { x: 0, y: 256 });

    // Multiple samples on second cached segment including repeated endpoint.
    let s3 = cursor.sample_forward(150).unwrap();
    let end1 = cursor.sample_forward(300).unwrap();
    let end2 = cursor.sample_forward(300).unwrap();
    assert_eq!(s3.position, FlowPoint { x: 100, y: 50 });
    assert_eq!(end1.position, FlowPoint { x: 100, y: 200 });
    assert_eq!(end1.unit_tangent, FlowPoint { x: 0, y: 256 });
    assert_eq!(end2, end1);
}
