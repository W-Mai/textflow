//! Pure workspace byte-budget accounting kernels shared with Verus proofs.

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            match ret {
                Some(v) => {
                    v as int == (count as int) * (elem_size as int)
                        && (count as int) * (elem_size as int) <= usize::MAX as int
                },
                None => (count as int) * (elem_size as int) > usize::MAX as int,
            },
))]
#[inline]
pub(crate) const fn buffer_bytes_usize(count: usize, elem_size: usize) -> Option<usize> {
    count.checked_mul(elem_size)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ({
                let exact = verus_proofs::spec_total_buffer_bytes_6(
                    c0, s0, c1, s1, c2, s2, c3, s3, c4, s4, c5, s5,
                );
                match ret {
                    Some(v) => v as int == exact && exact <= usize::MAX as int,
                    None => exact > usize::MAX as int,
                }
            }),
))]
#[allow(clippy::too_many_arguments)]
pub(crate) const fn total_buffer_bytes_6(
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
) -> Option<usize> {
    let Some(b0) = buffer_bytes_usize(c0, s0) else {
        return None;
    };
    let Some(b1) = buffer_bytes_usize(c1, s1) else {
        return None;
    };
    let Some(b2) = buffer_bytes_usize(c2, s2) else {
        return None;
    };
    let Some(b3) = buffer_bytes_usize(c3, s3) else {
        return None;
    };
    let Some(b4) = buffer_bytes_usize(c4, s4) else {
        return None;
    };
    let Some(b5) = buffer_bytes_usize(c5, s5) else {
        return None;
    };
    let Some(total) = b0.checked_add(b1) else {
        return None;
    };
    let Some(total) = total.checked_add(b2) else {
        return None;
    };
    let Some(total) = total.checked_add(b3) else {
        return None;
    };
    let Some(total) = total.checked_add(b4) else {
        return None;
    };
    total.checked_add(b5)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ({
                let extra = if required >= current_cap {
                    (required as int) - (current_cap as int)
                } else {
                    0int
                };
                match ret {
                    Some(v) => {
                        v as int == extra * (elem_size as int)
                            && extra * (elem_size as int) <= usize::MAX as int
                            && (required <= current_cap ==> v == 0)
                    },
                    None => extra * (elem_size as int) > usize::MAX as int,
                }
            }),
))]
#[inline]
pub(crate) const fn additional_bytes_usize(
    current_cap: usize,
    required: usize,
    elem_size: usize,
) -> Option<usize> {
    let extra = required.saturating_sub(current_cap);
    extra.checked_mul(elem_size)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            match ret {
                Some(v) => {
                    v as int == (resident as int) + (delta as int)
                        && v >= resident
                        && v >= delta
                        && (delta == 0 ==> v == resident)
                },
                None => (resident as int) + (delta as int) > usize::MAX as int,
            },
))]
#[inline]
pub(crate) const fn projected_total_bytes(resident: usize, delta: usize) -> Option<usize> {
    resident.checked_add(delta)
}

#[cfg(verus_keep_ghost)]
#[path = "../proofs/verus/workspace_math.rs"]
mod verus_proofs;
