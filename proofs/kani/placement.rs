use crate::layout::{LayoutLine, ParagraphLayout};
use crate::placement_math;
use crate::shaping::{CaretStop, FlowPoint, PositionedGlyph};

use super::{
    validate_unit, BaselineCursor, BaselineError, CaretFrame, GlyphFrame, LineBaseline,
    PlacementError, PlacementOutput, PolylineBaseline, TextBaseline, UNIT_SCALE,
};

#[kani::proof]
fn proof_validate_unit_no_overflow_all_i32() {
    let x: i32 = kani::any();
    let y: i32 = kani::any();

    let result = validate_unit(FlowPoint { x, y });

    let ax = u128::from(x.unsigned_abs());
    let ay = u128::from(y.unsigned_abs());
    let mag = ax * ax + ay * ay;
    let min_side = u128::from((UNIT_SCALE - placement_math::UNIT_TOLERANCE) as u32);
    let max_side = u128::from((UNIT_SCALE + placement_math::UNIT_TOLERANCE) as u32);
    let expected_ok = mag >= min_side * min_side && mag <= max_side * max_side;

    assert_eq!(result.is_ok(), expected_ok);
    if !expected_ok {
        assert_eq!(result, Err(BaselineError::InvalidDirection));
    }
}

#[kani::proof]
#[kani::unwind(12)]
fn proof_line_baseline_endpoints_and_monotonic() {
    let sx = 0i32;
    let sy = 0i32;
    let ex: i32 = kani::any();
    let ey: i32 = kani::any();
    kani::assume((-5..=5).contains(&ex) && (-5..=5).contains(&ey));

    let start = FlowPoint { x: sx, y: sy };
    let end = FlowPoint { x: ex, y: ey };

    let baseline = match LineBaseline::new(start, end) {
        Ok(b) => {
            assert_ne!(start, end);
            b
        }
        Err(BaselineError::InvalidGeometry) => {
            assert_eq!(start, end);
            return;
        }
        Err(_) => unreachable!("bounded nonzero segment cannot overflow"),
    };

    let len = baseline.length();
    assert!(len > 0);

    let mut cursor = baseline.cursor();
    let s0 = cursor.sample_forward(0).unwrap();
    assert_eq!(s0.position, start);
    assert!(validate_unit(s0.unit_tangent).is_ok());

    let mid: i32 = kani::any();
    kani::assume(mid >= 0 && mid <= len);
    let sm = cursor.sample_forward(mid).unwrap();
    assert_eq!(sm.unit_tangent, s0.unit_tangent);

    let s1 = cursor.sample_forward(len).unwrap();
    assert_eq!(s1.position, end);
    assert_eq!(s1.unit_tangent, s0.unit_tangent);

    // Stepping backwards must return `NonMonotonic`.
    let back: i32 = kani::any();
    kani::assume(back >= 0 && back < len);
    assert_eq!(
        cursor.sample_forward(back),
        Err(BaselineError::NonMonotonic {
            previous: len,
            requested: back,
        })
    );

    // Negative and past-end distances must return `OutOfRange`.
    let mut fresh = baseline.cursor();
    let neg: i32 = kani::any();
    kani::assume(neg < 0);
    assert_eq!(
        fresh.sample_forward(neg),
        Err(BaselineError::OutOfRange {
            distance: neg,
            length: len,
        })
    );
    let over: i32 = kani::any();
    kani::assume(over > len);
    assert_eq!(
        fresh.sample_forward(over),
        Err(BaselineError::OutOfRange {
            distance: over,
            length: len,
        })
    );
}

#[inline(always)]
fn check_concrete_polyline_3(points: [FlowPoint; 3], mid: i32) {
    let baseline = PolylineBaseline::new(&points).unwrap();
    let len = baseline.length();
    assert!(len > 0);

    let mut cursor = baseline.cursor();
    let s0 = cursor.sample_forward(0).unwrap();
    assert_eq!(s0.position, points[0]);
    assert!(validate_unit(s0.unit_tangent).is_ok());

    let sm = cursor.sample_forward(mid).unwrap();
    assert!(validate_unit(sm.unit_tangent).is_ok());

    let se1 = cursor.sample_forward(len).unwrap();
    let se2 = cursor.sample_forward(len).unwrap();
    assert_eq!(se1, se2);
    assert_eq!(se1.position, points[2]);
    assert!(validate_unit(se1.unit_tangent).is_ok());

    let back: i32 = kani::any();
    kani::assume(back >= 0 && back < len);
    assert_eq!(
        cursor.sample_forward(back),
        Err(BaselineError::NonMonotonic {
            previous: len,
            requested: back,
        })
    );
}

#[kani::proof]
#[kani::unwind(10)]
fn proof_polyline_baseline_cached_matches_endpoints() {
    let tag: u8 = kani::any();
    kani::assume(tag < 5);
    match tag {
        0 => {
            let deg = [FlowPoint { x: 0, y: 0 }; 3];
            assert_eq!(
                PolylineBaseline::new(&deg),
                Err(BaselineError::InvalidGeometry)
            );
        }
        1 => check_concrete_polyline_3(
            [
                FlowPoint { x: 0, y: 0 },
                FlowPoint { x: 0, y: 0 },
                FlowPoint { x: 1, y: 1 },
            ],
            1,
        ),
        2 => check_concrete_polyline_3(
            [
                FlowPoint { x: 0, y: 0 },
                FlowPoint { x: 1, y: 1 },
                FlowPoint { x: 1, y: 1 },
            ],
            1,
        ),
        3 => check_concrete_polyline_3(
            [
                FlowPoint { x: 0, y: 0 },
                FlowPoint { x: 1, y: 0 },
                FlowPoint { x: 1, y: 1 },
            ],
            1, // exact vertex boundary transition
        ),
        _ => check_concrete_polyline_3(
            [
                FlowPoint { x: 0, y: 0 },
                FlowPoint { x: -1, y: 1 },
                FlowPoint { x: 0, y: 1 },
            ],
            1,
        ),
    }
}

#[kani::proof]
#[kani::unwind(10)]
fn proof_polyline_baseline_skips_middle_zero_segment() {
    let points = [
        FlowPoint { x: 0, y: 0 },
        FlowPoint { x: 1, y: 0 },
        FlowPoint { x: 1, y: 0 },
        FlowPoint { x: 1, y: 1 },
    ];
    let baseline = PolylineBaseline::new(&points).unwrap();
    let len = baseline.length();
    assert_eq!(len, 2);

    let mut cursor = baseline.cursor();
    let s0 = cursor.sample_forward(0).unwrap();
    assert_eq!(s0.position, points[0]);
    assert!(validate_unit(s0.unit_tangent).is_ok());

    let s1 = cursor.sample_forward(1).unwrap();
    assert_eq!(s1.position, points[2]);
    assert!(validate_unit(s1.unit_tangent).is_ok());

    let se1 = cursor.sample_forward(len).unwrap();
    let se2 = cursor.sample_forward(len).unwrap();
    assert_eq!(se1, se2);
    assert_eq!(se1.position, points[3]);
    assert!(validate_unit(se1.unit_tangent).is_ok());
}

#[derive(Clone, Copy)]
struct UnitBaseline {
    length: i32,
}

struct UnitCursor {
    length: i32,
    previous: Option<i32>,
}

impl TextBaseline for UnitBaseline {
    type Cursor<'a> = UnitCursor;

    fn length(&self) -> i32 {
        self.length
    }

    fn cursor(&self) -> Self::Cursor<'_> {
        UnitCursor {
            length: self.length,
            previous: None,
        }
    }
}

impl BaselineCursor for UnitCursor {
    fn length(&self) -> i32 {
        self.length
    }

    fn sample_forward(&mut self, distance: i32) -> Result<super::BaselineSample, BaselineError> {
        super::validate_distance(self.previous, distance, self.length)?;
        self.previous = Some(distance);
        Ok(super::BaselineSample {
            position: FlowPoint { x: distance, y: 0 },
            unit_tangent: FlowPoint {
                x: UNIT_SCALE,
                y: 0,
            },
        })
    }
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_place_into_capacity_and_baseline_count_atomic() {
    let g_sentinel = GlyphFrame {
        local_origin: FlowPoint { x: 77, y: 88 },
        unit_tangent: FlowPoint { x: 99, y: 111 },
    };
    let c_sentinel = CaretFrame {
        local_origin: FlowPoint { x: -11, y: -22 },
        unit_tangent: FlowPoint { x: -33, y: -44 },
    };
    let mut g_buf = [g_sentinel; 1];
    let mut c_buf = [c_sentinel; 1];

    let check_baseline_count: bool = kani::any();
    if check_baseline_count {
        let lines = [LayoutLine::empty(); 1];
        let layout = ParagraphLayout::from_slices(&lines, &[], &[], &[]).unwrap();
        let baselines: [UnitBaseline; 0] = [];
        let output = PlacementOutput::new(&mut g_buf).with_carets(&mut c_buf);
        assert_eq!(
            layout.place_on(&baselines).place_into(output).unwrap_err(),
            PlacementError::BaselineCount {
                required: 1,
                provided: 0,
            }
        );
        assert_eq!(g_buf, [g_sentinel; 1]);
        assert_eq!(c_buf, [c_sentinel; 1]);
        return;
    }

    // Zero lines with non-empty glyph/caret requirements exercises pre-write
    // capacity checks and atomic zero-mutation rollback without entering line loops.
    let glyphs = [PositionedGlyph::default(); 1];
    let carets = [CaretStop::default(); 1];
    let layout = ParagraphLayout::from_slices(&[], &[], &glyphs, &carets).unwrap();
    let baselines: [UnitBaseline; 0] = [];

    let g_cap: usize = kani::any();
    let c_cap: usize = kani::any();
    let with_carets: bool = kani::any();
    kani::assume(g_cap <= 1 && c_cap <= 1);

    let mut output = PlacementOutput::new(&mut g_buf[..g_cap]);
    if with_carets {
        output = output.with_carets(&mut c_buf[..c_cap]);
    }
    match layout.place_on(&baselines).place_into(output) {
        Ok(placed) => {
            assert_eq!(g_cap, 1);
            assert!(!with_carets || c_cap == 1);
            assert_eq!(placed.glyph_frames().len(), 1);
            if with_carets {
                assert_eq!(placed.caret_frames().unwrap().len(), 1);
            } else {
                assert!(placed.caret_frames().is_none());
            }
        }
        Err(PlacementError::InsufficientGlyphCapacity { required }) => {
            assert_eq!(required, 1);
            assert_eq!(g_cap, 0);
            assert_eq!(g_buf, [g_sentinel; 1]);
            assert_eq!(c_buf, [c_sentinel; 1]);
        }
        Err(PlacementError::InsufficientCaretCapacity { required }) => {
            assert!(with_carets && c_cap == 0 && required == 1);
            assert_eq!(g_buf, [g_sentinel; 1]);
            assert_eq!(c_buf, [c_sentinel; 1]);
        }
        Err(_) => unreachable!("0-line layout only checks capacity"),
    }
}
