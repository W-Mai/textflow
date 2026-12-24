use vstd::prelude::*;

use super::{
    alignment_offset_i32, bsearch_first_ge_u32, bsearch_first_gt_u32, bsearch_first_le_desc_u32,
    bsearch_first_lt_desc_u32, bsearch_span_end_ge, bsearch_span_end_gt, bsearch_span_end_lt_desc,
    bsearch_span_start_ge, bsearch_span_start_lt_desc, intersect_range_bounds, justify_gap_plan,
    line_edges_bits, line_origin_y_i32, valid_range_bounds, ALIGN_CENTER, ALIGN_END, ALIGN_JUSTIFY,
    ALIGN_START, LINE_EDGE_BOTH, LINE_EDGE_END, LINE_EDGE_NONE, LINE_EDGE_START,
};

verus! {

pub open spec fn spec_in_range(x: u32, start: u32, end: u32) -> bool {
    start <= x && x < end
}

pub open spec fn spec_intersect_range(
    a_start: u32,
    a_end: u32,
    b_start: u32,
    b_end: u32,
) -> Option<(u32, u32)> {
    let s = if a_start >= b_start { a_start } else { b_start };
    let e = if a_end <= b_end { a_end } else { b_end };
    if s < e { Some((s, e)) } else { None }
}

pub open spec fn spec_trunc_div(n: int, d: int) -> int {
    if n >= 0 {
        n / d
    } else {
        -((-n) / d)
    }
}

pub open spec fn spec_trunc_rem(n: int, d: int) -> int {
    if n >= 0 {
        n % d
    } else {
        -((-n) % d)
    }
}

pub(crate) open spec fn spec_alignment_offset(
    align_code: u8,
    rtl: bool,
    width: i32,
    advance: i32,
    justifies: bool,
) -> Option<i32> {
    let rem = (width as int) - (advance as int);
    if rem < i32::MIN as int || rem > i32::MAX as int {
        None
    } else {
        let r = rem as i32;
        let off: i32 = if (align_code == ALIGN_START && !rtl) || (align_code == ALIGN_END && rtl) {
            0i32
        } else if (align_code == ALIGN_START && rtl) || (align_code == ALIGN_END && !rtl) {
            r
        } else if align_code == ALIGN_CENTER {
            spec_trunc_div(rem, 2) as i32
        } else if align_code == ALIGN_JUSTIFY && !rtl {
            0i32
        } else if align_code == ALIGN_JUSTIFY && rtl && justifies {
            if r < 0 { r } else { 0i32 }
        } else if align_code == ALIGN_JUSTIFY && rtl {
            r
        } else {
            0i32
        };
        Some(off)
    }
}

/// Exact interval intersection algebra: commutativity, idempotence, and associativity.
pub proof fn lemma_intersect_algebra(
    a0: u32,
    a1: u32,
    b0: u32,
    b1: u32,
    c0: u32,
    c1: u32,
)
    ensures
        spec_intersect_range(a0, a1, b0, b1) == spec_intersect_range(b0, b1, a0, a1),
        a0 < a1 ==> spec_intersect_range(a0, a1, a0, a1) == Some((a0, a1)),
        a0 >= a1 ==> spec_intersect_range(a0, a1, a0, a1).is_none(),
        ({
            let ab_c = match spec_intersect_range(a0, a1, b0, b1) {
                Some((s, e)) => spec_intersect_range(s, e, c0, c1),
                None => None,
            };
            let a_bc = match spec_intersect_range(b0, b1, c0, c1) {
                Some((s, e)) => spec_intersect_range(a0, a1, s, e),
                None => None,
            };
            ab_c == a_bc
        }),
{
}

/// LTR/RTL mirror symmetry of `alignment_offset_i32` (`Start` <-> `End`).
pub(crate) proof fn lemma_alignment_ltr_rtl_symmetry(width: i32, advance: i32, justifies: bool)
    ensures
        spec_alignment_offset(ALIGN_START, false, width, advance, justifies)
            == spec_alignment_offset(ALIGN_END, true, width, advance, justifies),
        spec_alignment_offset(ALIGN_START, true, width, advance, justifies)
            == spec_alignment_offset(ALIGN_END, false, width, advance, justifies),
        spec_alignment_offset(ALIGN_CENTER, false, width, advance, justifies)
            == spec_alignment_offset(ALIGN_CENTER, true, width, advance, justifies),
{
}

pub proof fn lemma_justify_div_rem_identity(remaining: i32, gaps: i32, each: i32, rem: i32)
    requires
        gaps > 0,
        each as int == spec_trunc_div(remaining as int, gaps as int),
        rem as int == spec_trunc_rem(remaining as int, gaps as int),
    ensures
        (each as int) * (gaps as int) + (rem as int) == remaining as int,
        remaining >= 0 ==> (
            each as int == (remaining as int) / (gaps as int)
                && rem as int == (remaining as int) % (gaps as int)
                && 0 <= each
                && 0 <= rem
                && rem < gaps
        ),
{
    if remaining >= 0 {
        assert(
            each as int == (remaining as int) / (gaps as int)
                && rem as int == (remaining as int) % (gaps as int)
                && (each as int) * (gaps as int) + (rem as int) == remaining as int
                && 0 <= each
                && 0 <= rem
                && rem < gaps
        ) by (nonlinear_arith)
            requires
                remaining >= 0,
                gaps > 0,
                each as int == (remaining as int) / (gaps as int),
                rem as int == (remaining as int) % (gaps as int),
        ;
    } else {
        let pos: int = -(remaining as int);
        assert((pos / (gaps as int)) * (gaps as int) + (pos % (gaps as int)) == pos)
            by (nonlinear_arith)
            requires
                pos > 0,
                gaps > 0,
        ;
        assert((each as int) * (gaps as int) + (rem as int) == remaining as int)
            by (nonlinear_arith)
            requires
                pos == -(remaining as int),
                each as int == -(pos / (gaps as int)),
                rem as int == -(pos % (gaps as int)),
                (pos / (gaps as int)) * (gaps as int) + (pos % (gaps as int)) == pos,
        ;
    }
}

pub open spec fn spec_justify_gap_at(each: int, rem: int, k: int) -> int {
    each + if k < rem { 1int } else { 0int }
}

pub open spec fn spec_justify_gap_sum(each: int, rem: int, n: nat) -> int
    decreases n,
{
    if n == 0 {
        0
    } else {
        spec_justify_gap_sum(each, rem, (n - 1) as nat)
            + spec_justify_gap_at(each, rem, (n - 1) as int)
    }
}

proof fn lemma_justify_gap_sum_prefix(each: int, rem: int, n: nat)
    requires
        rem >= 0,
    ensures
        spec_justify_gap_sum(each, rem, n)
            == (n as int) * each + (if (n as int) <= rem { n as int } else { rem }),
    decreases n,
{
    if n == 0 {
        assert(0int * each == 0) by (nonlinear_arith);
    } else {
        lemma_justify_gap_sum_prefix(each, rem, (n - 1) as nat);
        assert((n as int) * each == ((n - 1) as int) * each + each) by (nonlinear_arith);
    }
}

/// Unbounded justification conservation theorem: summing `each + (k < rem ? 1 : 0)` over all
/// `k in 0..gaps` equals `remaining` with ZERO pixel drift, and every pair of gaps differs by `<= 1`.
pub proof fn lemma_justify_conservation(remaining: int, gaps: int)
    requires
        remaining >= 0,
        gaps >= 1,
    ensures
        ({
            let each = remaining / gaps;
            let rem = remaining % gaps;
            &&& spec_justify_gap_sum(each, rem, gaps as nat) == remaining
            &&& (forall|k: int|
                0 <= k < gaps ==> each <= #[trigger] spec_justify_gap_at(each, rem, k)
                    && spec_justify_gap_at(each, rem, k) <= each + 1)
            &&& (forall|i: int, j: int|
                0 <= i < gaps && 0 <= j < gaps ==> -1 <= #[trigger] spec_justify_gap_at(each, rem, i)
                    - #[trigger] spec_justify_gap_at(each, rem, j)
                    && spec_justify_gap_at(each, rem, i) - spec_justify_gap_at(each, rem, j) <= 1)
        }),
{
    let each = remaining / gaps;
    let rem = remaining % gaps;
    assert(0 <= rem && rem < gaps && gaps * each + rem == remaining) by (nonlinear_arith)
        requires
            remaining >= 0,
            gaps >= 1,
            each == remaining / gaps,
            rem == remaining % gaps,
    ;
    lemma_justify_gap_sum_prefix(each, rem, gaps as nat);
}

pub(crate) proof fn lemma_line_edges_bits_props(
    at_start: bool,
    at_end: bool,
    after_start: u8,
    bits: u8,
)
    requires
        after_start == (if at_start { LINE_EDGE_NONE | LINE_EDGE_START } else { LINE_EDGE_NONE }),
        bits == (if at_end { after_start | LINE_EDGE_END } else { after_start }),
    ensures
        bits <= LINE_EDGE_BOTH,
        ((bits & LINE_EDGE_START) != 0u8) <==> at_start,
        ((bits & LINE_EDGE_END) != 0u8) <==> at_end,
        (bits == LINE_EDGE_NONE) <==> (!at_start && !at_end),
        (bits == LINE_EDGE_BOTH) <==> (at_start && at_end),
{
    assert(
        ((0u8 | 1u8) == 1u8)
            && ((0u8 | 2u8) == 2u8)
            && ((1u8 | 2u8) == 3u8)
            && ((0u8 & 1u8) == 0u8) && ((0u8 & 2u8) == 0u8)
            && ((1u8 & 1u8) == 1u8) && ((1u8 & 2u8) == 0u8)
            && ((2u8 & 1u8) == 0u8) && ((2u8 & 2u8) == 2u8)
            && ((3u8 & 1u8) == 1u8) && ((3u8 & 2u8) == 2u8)
    ) by (bit_vector);
}

// -----------------------------------------------------------------------------
// Unbounded binary search invariants and monotonicity lemmas
// -----------------------------------------------------------------------------

pub open spec fn spec_sorted_asc_u32(s: Seq<u32>) -> bool {
    forall|i: int, j: int| 0 <= i <= j < s.len() ==> #[trigger] s[i] <= #[trigger] s[j]
}

pub open spec fn spec_sorted_desc_u32(s: Seq<u32>) -> bool {
    forall|i: int, j: int| 0 <= i <= j < s.len() ==> #[trigger] s[i] >= #[trigger] s[j]
}

pub open spec fn spec_spans_start_asc(s: Seq<(u32, u32)>) -> bool {
    forall|i: int, j: int| 0 <= i <= j < s.len() ==> (#[trigger] s[i]).0 <= (#[trigger] s[j]).0
}

pub open spec fn spec_spans_end_asc(s: Seq<(u32, u32)>) -> bool {
    forall|i: int, j: int| 0 <= i <= j < s.len() ==> (#[trigger] s[i]).1 <= (#[trigger] s[j]).1
}

pub open spec fn spec_spans_start_desc(s: Seq<(u32, u32)>) -> bool {
    forall|i: int, j: int| 0 <= i <= j < s.len() ==> (#[trigger] s[i]).0 >= (#[trigger] s[j]).0
}

pub open spec fn spec_spans_end_desc(s: Seq<(u32, u32)>) -> bool {
    forall|i: int, j: int| 0 <= i <= j < s.len() ==> (#[trigger] s[i]).1 >= (#[trigger] s[j]).1
}

/// Adjacent non-decreasing order implies global pairwise sortedness for arbitrary length.
pub proof fn lemma_adjacent_asc_implies_sorted_asc_u32(s: Seq<u32>)
    requires
        forall|i: int| 0 <= i < s.len() - 1 ==> #[trigger] s[i] <= s[i + 1],
    ensures
        spec_sorted_asc_u32(s),
{
    assert forall|i: int, j: int| 0 <= i <= j < s.len() implies s[i] <= s[j] by {
        lemma_adjacent_asc_step(s, i, j);
    }
}

proof fn lemma_adjacent_asc_step(s: Seq<u32>, i: int, j: int)
    requires
        0 <= i <= j < s.len(),
        forall|k: int| 0 <= k < s.len() - 1 ==> #[trigger] s[k] <= s[k + 1],
    ensures
        s[i] <= s[j],
    decreases j - i,
{
    if i < j {
        lemma_adjacent_asc_step(s, i, j - 1);
        assert(s[j - 1] <= s[j]);
    }
}

/// Adjacent non-increasing order implies global pairwise descending sortedness for arbitrary length.
pub proof fn lemma_adjacent_desc_implies_sorted_desc_u32(s: Seq<u32>)
    requires
        forall|i: int| 0 <= i < s.len() - 1 ==> #[trigger] s[i] >= s[i + 1],
    ensures
        spec_sorted_desc_u32(s),
{
    assert forall|i: int, j: int| 0 <= i <= j < s.len() implies s[i] >= s[j] by {
        lemma_adjacent_desc_step(s, i, j);
    }
}

proof fn lemma_adjacent_desc_step(s: Seq<u32>, i: int, j: int)
    requires
        0 <= i <= j < s.len(),
        forall|k: int| 0 <= k < s.len() - 1 ==> #[trigger] s[k] >= s[k + 1],
    ensures
        s[i] >= s[j],
    decreases j - i,
{
    if i < j {
        lemma_adjacent_desc_step(s, i, j - 1);
        assert(s[j - 1] >= s[j]);
    }
}

pub open spec fn spec_bsearch_inv_ge_u32(values: &[u32], target: u32, lo: usize, hi: usize) -> bool {
    spec_sorted_asc_u32(values@) ==> (
        (forall|i: int| 0 <= i < lo as int ==> #[trigger] values[i] < target)
            && (forall|i: int| hi as int <= i < values.len() ==> #[trigger] values[i] >= target)
    )
}

pub open spec fn spec_bsearch_inv_gt_u32(values: &[u32], target: u32, lo: usize, hi: usize) -> bool {
    spec_sorted_asc_u32(values@) ==> (
        (forall|i: int| 0 <= i < lo as int ==> #[trigger] values[i] <= target)
            && (forall|i: int| hi as int <= i < values.len() ==> #[trigger] values[i] > target)
    )
}

pub open spec fn spec_bsearch_inv_le_desc_u32(values: &[u32], target: u32, lo: usize, hi: usize) -> bool {
    spec_sorted_desc_u32(values@) ==> (
        (forall|i: int| 0 <= i < lo as int ==> #[trigger] values[i] > target)
            && (forall|i: int| hi as int <= i < values.len() ==> #[trigger] values[i] <= target)
    )
}

pub open spec fn spec_bsearch_inv_lt_desc_u32(values: &[u32], target: u32, lo: usize, hi: usize) -> bool {
    spec_sorted_desc_u32(values@) ==> (
        (forall|i: int| 0 <= i < lo as int ==> #[trigger] values[i] >= target)
            && (forall|i: int| hi as int <= i < values.len() ==> #[trigger] values[i] < target)
    )
}

pub open spec fn spec_bsearch_inv_span_end_gt(spans: &[(u32, u32)], offset: u32, lo: usize, hi: usize) -> bool {
    spec_spans_end_asc(spans@) ==> (
        (forall|i: int| 0 <= i < lo as int ==> (#[trigger] spans[i]).1 <= offset)
            && (forall|i: int| hi as int <= i < spans.len() ==> (#[trigger] spans[i]).1 > offset)
    )
}

pub open spec fn spec_bsearch_inv_span_start_ge(spans: &[(u32, u32)], offset: u32, lo: usize, hi: usize) -> bool {
    spec_spans_start_asc(spans@) ==> (
        (forall|i: int| 0 <= i < lo as int ==> (#[trigger] spans[i]).0 < offset)
            && (forall|i: int| hi as int <= i < spans.len() ==> (#[trigger] spans[i]).0 >= offset)
    )
}

pub open spec fn spec_bsearch_inv_span_end_ge(spans: &[(u32, u32)], offset: u32, lo: usize, hi: usize) -> bool {
    spec_spans_end_asc(spans@) ==> (
        (forall|i: int| 0 <= i < lo as int ==> (#[trigger] spans[i]).1 < offset)
            && (forall|i: int| hi as int <= i < spans.len() ==> (#[trigger] spans[i]).1 >= offset)
    )
}

pub open spec fn spec_bsearch_inv_span_start_lt_desc(spans: &[(u32, u32)], offset: u32, lo: usize, hi: usize) -> bool {
    spec_spans_start_desc(spans@) ==> (
        (forall|i: int| 0 <= i < lo as int ==> (#[trigger] spans[i]).0 >= offset)
            && (forall|i: int| hi as int <= i < spans.len() ==> (#[trigger] spans[i]).0 < offset)
    )
}

pub open spec fn spec_bsearch_inv_span_end_lt_desc(spans: &[(u32, u32)], offset: u32, lo: usize, hi: usize) -> bool {
    spec_spans_end_desc(spans@) ==> (
        (forall|i: int| 0 <= i < lo as int ==> (#[trigger] spans[i]).1 >= offset)
            && (forall|i: int| hi as int <= i < spans.len() ==> (#[trigger] spans[i]).1 < offset)
    )
}

/// Executable composition check over layout ranges, alignment, justification, and binary searches.
pub(crate) fn verified_layout_math_contracts(
    values: &[u32],
    spans: &[(u32, u32)],
    target: u32,
    width: i32,
    advance: i32,
) {
    let valid = valid_range_bounds(2, 5, 10);
    assert(valid);
    let inter = intersect_range_bounds(1, 10, 4, 8);
    assert(inter == Some((4u32, 8u32)));
    if 0 <= advance && advance <= width {
        let off = alignment_offset_i32(ALIGN_CENTER, false, width, advance, false);
        assert(off.is_some());
    }
    let (each, rem) = justify_gap_plan(10, 3);
    assert(each == 3 && rem == 1);
    let _y = line_origin_y_i32(0, 16, 4);
    assert(_y == Some(64i32));
    let edges = line_edges_bits(0, 10, 0, 10);
    assert(edges == LINE_EDGE_BOTH);

    let i0 = bsearch_first_ge_u32(values, target);
    let i1 = bsearch_first_gt_u32(values, target);
    let i2 = bsearch_first_le_desc_u32(values, target);
    let i3 = bsearch_first_lt_desc_u32(values, target);
    assert(i0 <= values.len() && i1 <= values.len() && i2 <= values.len() && i3 <= values.len());

    let s0 = bsearch_span_end_gt(spans, target);
    let s1 = bsearch_span_start_ge(spans, target);
    let s2 = bsearch_span_end_ge(spans, target);
    let s3 = bsearch_span_start_lt_desc(spans, target);
    let s4 = bsearch_span_end_lt_desc(spans, target);
    assert(s0 <= spans.len() && s1 <= spans.len() && s2 <= spans.len() && s3 <= spans.len() && s4 <= spans.len());
}

} // verus!
