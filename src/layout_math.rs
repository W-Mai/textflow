//! Pure layout range, alignment, justification, and binary-search kernels shared with Verus proofs.

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ALIGN_START: u8 = 0;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ALIGN_CENTER: u8 = 1;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ALIGN_END: u8 = 2;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ALIGN_JUSTIFY: u8 = 3;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const LINE_EDGE_NONE: u8 = 0;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const LINE_EDGE_START: u8 = 1;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const LINE_EDGE_END: u8 = 2;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const LINE_EDGE_BOTH: u8 = 3;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <==> (start <= end && (end as int) <= (len as int)),
))]
#[inline]
pub(crate) const fn valid_range_bounds(start: u32, end: u32, len: usize) -> bool {
    start <= end && (end as usize) <= len
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_intersect_range(a_start, a_end, b_start, b_end),
            match ret {
                Some((s, e)) => {
                    s < e
                        && (forall|x: u32|
                            #[trigger] verus_proofs::spec_in_range(x, s, e)
                                <==> (verus_proofs::spec_in_range(x, a_start, a_end)
                                    && verus_proofs::spec_in_range(x, b_start, b_end)))
                },
                None => forall|x: u32|
                    !(#[trigger] verus_proofs::spec_in_range(x, a_start, a_end)
                        && verus_proofs::spec_in_range(x, b_start, b_end)),
            },
))]
#[inline]
pub(crate) const fn intersect_range_bounds(
    a_start: u32,
    a_end: u32,
    b_start: u32,
    b_end: u32,
) -> Option<(u32, u32)> {
    let start = if a_start >= b_start { a_start } else { b_start };
    let end = if a_end <= b_end { a_end } else { b_end };
    if start < end {
        Some((start, end))
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret == verus_proofs::spec_alignment_offset(align_code, rtl, width, advance, justifies),
            ret.is_some() <==> (
                i32::MIN as int <= (width as int) - (advance as int)
                    && (width as int) - (advance as int) <= i32::MAX as int
            ),
            (0 <= advance && advance <= width) ==> match ret {
                Some(off) => {
                    let rem = (width as int) - (advance as int);
                    0 <= off && (off as int) <= rem
                        && (align_code == ALIGN_CENTER ==> (
                            0 <= rem - 2 * (off as int) && rem - 2 * (off as int) <= 1
                        ))
                },
                None => false,
            },
))]
#[inline]
pub(crate) const fn alignment_offset_i32(
    align_code: u8,
    rtl: bool,
    width: i32,
    advance: i32,
    justifies: bool,
) -> Option<i32> {
    let Some(remaining) = width.checked_sub(advance) else {
        return None;
    };
    let offset = match (align_code, rtl) {
        (ALIGN_START, false) | (ALIGN_END, true) => 0,
        (ALIGN_START, true) | (ALIGN_END, false) => remaining,
        (ALIGN_CENTER, _) => remaining / 2,
        (ALIGN_JUSTIFY, false) => 0,
        (ALIGN_JUSTIFY, true) if justifies => {
            if remaining < 0 {
                remaining
            } else {
                0
            }
        }
        (ALIGN_JUSTIFY, true) => remaining,
        _ => 0,
    };
    Some(offset)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            gaps <= 0 ==> ret == (0i32, 0i32),
            (gaps > 0 && remaining >= 0) ==> (
                ret.0 as int == (remaining as int) / (gaps as int)
                    && ret.1 as int == (remaining as int) % (gaps as int)
                    && 0 <= ret.0
                    && 0 <= ret.1
                    && ret.1 < gaps
                    && (ret.0 as int) * (gaps as int) + (ret.1 as int) == remaining as int
            ),
            gaps > 0 ==> (ret.0 as int) * (gaps as int) + (ret.1 as int) == remaining as int,
))]
#[inline]
pub(crate) const fn justify_gap_plan(remaining: i32, gaps: i32) -> (i32, i32) {
    if gaps <= 0 {
        return (0, 0);
    }
    let each = remaining / gaps;
    let rem = remaining % gaps;
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_justify_div_rem_identity(remaining, gaps, each, rem);
    }
    (each, rem)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            match ret {
                Some(y) => {
                    line_index <= i32::MAX as usize
                        && i32::MIN as int <= (line_height as int) * (line_index as int)
                        && (line_height as int) * (line_index as int) <= i32::MAX as int
                        && i32::MIN as int <= (origin_y as int) + (line_height as int) * (line_index as int)
                        && (origin_y as int) + (line_height as int) * (line_index as int) <= i32::MAX as int
                        && y as int == (origin_y as int) + (line_height as int) * (line_index as int)
                },
                None => {
                    line_index > i32::MAX as usize
                        || (line_height as int) * (line_index as int) < i32::MIN as int
                        || (line_height as int) * (line_index as int) > i32::MAX as int
                        || (origin_y as int) + (line_height as int) * (line_index as int) < i32::MIN as int
                        || (origin_y as int) + (line_height as int) * (line_index as int) > i32::MAX as int
                },
            },
))]
#[inline]
pub(crate) const fn line_origin_y_i32(
    origin_y: i32,
    line_height: i32,
    line_index: usize,
) -> Option<i32> {
    if line_index > i32::MAX as usize {
        return None;
    }
    let line = line_index as i32;
    let Some(offset) = line_height.checked_mul(line) else {
        return None;
    };
    origin_y.checked_add(offset)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <= LINE_EDGE_BOTH,
            ((ret & LINE_EDGE_START) != 0u8) <==> (run_start == line_start),
            ((ret & LINE_EDGE_END) != 0u8) <==> (run_end == line_end),
            (ret == LINE_EDGE_NONE) <==> (run_start != line_start && run_end != line_end),
            (ret == LINE_EDGE_BOTH) <==> (run_start == line_start && run_end == line_end),
))]
#[inline]
pub(crate) const fn line_edges_bits(
    run_start: u32,
    run_end: u32,
    line_start: u32,
    line_end: u32,
) -> u8 {
    let mut bits = LINE_EDGE_NONE;
    if run_start == line_start {
        bits |= LINE_EDGE_START;
    }
    #[cfg(verus_keep_ghost_body)]
    let ghost_after_start = bits;
    if run_end == line_end {
        bits |= LINE_EDGE_END;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_line_edges_bits_props(
            run_start == line_start,
            run_end == line_end,
            ghost_after_start,
            bits,
        );
    }
    bits
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        requires
            lo < hi,
        ensures
            lo <= ret && ret < hi,
            ret as int == (lo as int) + ((hi as int) - (lo as int)) / 2,
))]
#[inline]
pub(crate) const fn bsearch_mid(lo: usize, hi: usize) -> usize {
    lo + (hi - lo) / 2
}

/// Pure Verus/test binary-search verification models mirroring `layout.rs`'s `ShapedGlyph`/`GlyphRun` loops.
#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <= values.len(),
            verus_proofs::spec_sorted_asc_u32(values@) ==> (
                (forall|i: int| 0 <= i < ret as int ==> #[trigger] values[i] < target)
                    && (forall|i: int| ret as int <= i < values.len() ==> #[trigger] values[i] >= target)
            ),
))]
pub(crate) const fn bsearch_first_ge_u32(values: &[u32], target: u32) -> usize {
    let mut lo = 0;
    let mut hi = values.len();
    while lo < hi {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            lo <= hi,
            hi <= values.len(),
            verus_proofs::spec_bsearch_inv_ge_u32(values, target, lo, hi),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(hi - lo);
        let mid = bsearch_mid(lo, hi);
        if values[mid] < target {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <= values.len(),
            verus_proofs::spec_sorted_asc_u32(values@) ==> (
                (forall|i: int| 0 <= i < ret as int ==> #[trigger] values[i] <= target)
                    && (forall|i: int| ret as int <= i < values.len() ==> #[trigger] values[i] > target)
            ),
))]
pub(crate) const fn bsearch_first_gt_u32(values: &[u32], target: u32) -> usize {
    let mut lo = 0;
    let mut hi = values.len();
    while lo < hi {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            lo <= hi,
            hi <= values.len(),
            verus_proofs::spec_bsearch_inv_gt_u32(values, target, lo, hi),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(hi - lo);
        let mid = bsearch_mid(lo, hi);
        if values[mid] <= target {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <= values.len(),
            verus_proofs::spec_sorted_desc_u32(values@) ==> (
                (forall|i: int| 0 <= i < ret as int ==> #[trigger] values[i] > target)
                    && (forall|i: int| ret as int <= i < values.len() ==> #[trigger] values[i] <= target)
            ),
))]
pub(crate) const fn bsearch_first_le_desc_u32(values: &[u32], target: u32) -> usize {
    let mut lo = 0;
    let mut hi = values.len();
    while lo < hi {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            lo <= hi,
            hi <= values.len(),
            verus_proofs::spec_bsearch_inv_le_desc_u32(values, target, lo, hi),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(hi - lo);
        let mid = bsearch_mid(lo, hi);
        if values[mid] > target {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <= values.len(),
            verus_proofs::spec_sorted_desc_u32(values@) ==> (
                (forall|i: int| 0 <= i < ret as int ==> #[trigger] values[i] >= target)
                    && (forall|i: int| ret as int <= i < values.len() ==> #[trigger] values[i] < target)
            ),
))]
pub(crate) const fn bsearch_first_lt_desc_u32(values: &[u32], target: u32) -> usize {
    let mut lo = 0;
    let mut hi = values.len();
    while lo < hi {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            lo <= hi,
            hi <= values.len(),
            verus_proofs::spec_bsearch_inv_lt_desc_u32(values, target, lo, hi),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(hi - lo);
        let mid = bsearch_mid(lo, hi);
        if values[mid] >= target {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <= spans.len(),
            verus_proofs::spec_spans_end_asc(spans@) ==> (
                (forall|i: int| 0 <= i < ret as int ==> (#[trigger] spans[i]).1 <= offset)
                    && (forall|i: int| ret as int <= i < spans.len() ==> (#[trigger] spans[i]).1 > offset)
            ),
))]
pub(crate) const fn bsearch_span_end_gt(spans: &[(u32, u32)], offset: u32) -> usize {
    let mut lo = 0;
    let mut hi = spans.len();
    while lo < hi {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            lo <= hi,
            hi <= spans.len(),
            verus_proofs::spec_bsearch_inv_span_end_gt(spans, offset, lo, hi),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(hi - lo);
        let mid = bsearch_mid(lo, hi);
        if spans[mid].1 <= offset {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <= spans.len(),
            verus_proofs::spec_spans_start_asc(spans@) ==> (
                (forall|i: int| 0 <= i < ret as int ==> (#[trigger] spans[i]).0 < offset)
                    && (forall|i: int| ret as int <= i < spans.len() ==> (#[trigger] spans[i]).0 >= offset)
            ),
))]
pub(crate) const fn bsearch_span_start_ge(spans: &[(u32, u32)], offset: u32) -> usize {
    let mut lo = 0;
    let mut hi = spans.len();
    while lo < hi {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            lo <= hi,
            hi <= spans.len(),
            verus_proofs::spec_bsearch_inv_span_start_ge(spans, offset, lo, hi),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(hi - lo);
        let mid = bsearch_mid(lo, hi);
        if spans[mid].0 < offset {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <= spans.len(),
            verus_proofs::spec_spans_end_asc(spans@) ==> (
                (forall|i: int| 0 <= i < ret as int ==> (#[trigger] spans[i]).1 < offset)
                    && (forall|i: int| ret as int <= i < spans.len() ==> (#[trigger] spans[i]).1 >= offset)
            ),
))]
pub(crate) const fn bsearch_span_end_ge(spans: &[(u32, u32)], offset: u32) -> usize {
    let mut lo = 0;
    let mut hi = spans.len();
    while lo < hi {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            lo <= hi,
            hi <= spans.len(),
            verus_proofs::spec_bsearch_inv_span_end_ge(spans, offset, lo, hi),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(hi - lo);
        let mid = bsearch_mid(lo, hi);
        if spans[mid].1 < offset {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <= spans.len(),
            verus_proofs::spec_spans_start_desc(spans@) ==> (
                (forall|i: int| 0 <= i < ret as int ==> (#[trigger] spans[i]).0 >= offset)
                    && (forall|i: int| ret as int <= i < spans.len() ==> (#[trigger] spans[i]).0 < offset)
            ),
))]
pub(crate) const fn bsearch_span_start_lt_desc(spans: &[(u32, u32)], offset: u32) -> usize {
    let mut lo = 0;
    let mut hi = spans.len();
    while lo < hi {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            lo <= hi,
            hi <= spans.len(),
            verus_proofs::spec_bsearch_inv_span_start_lt_desc(spans, offset, lo, hi),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(hi - lo);
        let mid = bsearch_mid(lo, hi);
        if spans[mid].0 >= offset {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ret <= spans.len(),
            verus_proofs::spec_spans_end_desc(spans@) ==> (
                (forall|i: int| 0 <= i < ret as int ==> (#[trigger] spans[i]).1 >= offset)
                    && (forall|i: int| ret as int <= i < spans.len() ==> (#[trigger] spans[i]).1 < offset)
            ),
))]
pub(crate) const fn bsearch_span_end_lt_desc(spans: &[(u32, u32)], offset: u32) -> usize {
    let mut lo = 0;
    let mut hi = spans.len();
    while lo < hi {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([
            lo <= hi,
            hi <= spans.len(),
            verus_proofs::spec_bsearch_inv_span_end_lt_desc(spans, offset, lo, hi),
        ]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(hi - lo);
        let mid = bsearch_mid(lo, hi);
        if spans[mid].1 >= offset {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cfg(verus_keep_ghost)]
#[path = "../proofs/verus/layout_math.rs"]
mod verus_proofs;
