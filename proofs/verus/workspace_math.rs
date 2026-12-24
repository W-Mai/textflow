use vstd::prelude::*;

use super::{
    additional_bytes_usize, buffer_bytes_usize, projected_total_bytes, total_buffer_bytes_6,
};

verus! {

pub open spec fn spec_total_buffer_bytes_6(
    c0: usize,
    s0: usize,
    c1: usize,
    s1: usize,
    c2: usize,
    s2: usize,
    c3: usize,
    s3: usize,
    c4: usize,
    s4: usize,
    c5: usize,
    s5: usize,
) -> int {
    (c0 as int) * (s0 as int)
        + (c1 as int) * (s1 as int)
        + (c2 as int) * (s2 as int)
        + (c3 as int) * (s3 as int)
        + (c4 as int) * (s4 as int)
        + (c5 as int) * (s5 as int)
}

/// Increasing any buffer's element count never decreases the total byte budget.
pub proof fn lemma_total_buffer_bytes_6_monotone(
    c0: usize,
    c0_hi: usize,
    s0: usize,
    c1: usize,
    s1: usize,
    c2: usize,
    s2: usize,
    c3: usize,
    s3: usize,
    c4: usize,
    s4: usize,
    c5: usize,
    s5: usize,
)
    requires
        c0 <= c0_hi,
    ensures
        spec_total_buffer_bytes_6(c0, s0, c1, s1, c2, s2, c3, s3, c4, s4, c5, s5)
            <= spec_total_buffer_bytes_6(c0_hi, s0, c1, s1, c2, s2, c3, s3, c4, s4, c5, s5),
{
    assert((c0 as int) * (s0 as int) <= (c0_hi as int) * (s0 as int)) by (nonlinear_arith)
        requires
            0 <= c0 <= c0_hi,
            0 <= s0,
    ;
}

/// Exact growth accounting: when `current_cap <= required`, adding `additional_bytes` to
/// `current_cap * elem_size` equals `required * elem_size`.
pub proof fn lemma_additional_bytes_exact_growth(
    current_cap: usize,
    required: usize,
    elem_size: usize,
)
    requires
        current_cap <= required,
    ensures
        (current_cap as int) * (elem_size as int)
            + ((required as int) - (current_cap as int)) * (elem_size as int)
            == (required as int) * (elem_size as int),
{
    assert(
        (current_cap as int) * (elem_size as int)
            + ((required as int) - (current_cap as int)) * (elem_size as int)
            == (required as int) * (elem_size as int)
    ) by (nonlinear_arith);
}

/// Executable composition check for workspace byte-budget monotonicity and exact growth.
pub(crate) fn verified_workspace_math_contracts(
    current_cap: usize,
    required: usize,
    elem_size: usize,
) {
    if let (Some(resident), Some(delta)) = (
        buffer_bytes_usize(current_cap, elem_size),
        additional_bytes_usize(current_cap, required, elem_size),
    ) {
        if let Some(proj) = projected_total_bytes(resident, delta) {
            assert(proj >= resident);
            if current_cap <= required {
                proof {
                    lemma_additional_bytes_exact_growth(current_cap, required, elem_size);
                }
                assert(proj as int == (required as int) * (elem_size as int));
            } else {
                assert(delta == 0 && proj == resident);
            }
        }
    }
    let zero_total = total_buffer_bytes_6(0, 8, 0, 16, 0, 24, 0, 32, 0, 4, 0, 1);
    assert(zero_total == Some(0usize));
}

} // verus!
