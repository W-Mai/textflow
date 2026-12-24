use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod, lemma_mod_multiples_basic};
use vstd::prelude::*;
use vstd::std_specs::bits::{
    axiom_u128_leading_zeros, axiom_u64_leading_zeros, u128_leading_zeros, u64_leading_zeros,
};

use super::{
    checked_range_u32, integer_sqrt_u128, integer_sqrt_u64, interpolate_i32, project_offset_i32,
    rounded_sqrt_u128, rounded_sqrt_u64, segment_metrics_i32, validate_distance_bounds,
    validate_unit_i32, UNIT_SCALE, UNIT_TOLERANCE,
};

verus! {

pub open spec fn pow2(k: nat) -> nat
    decreases k,
{
    if k == 0 {
        1
    } else {
        2 * pow2((k - 1) as nat)
    }
}

pub open spec fn spec_trunc_div(n: int, d: int) -> int {
    if n >= 0 {
        n / d
    } else {
        -((-n) / d)
    }
}

/// Exact specification of nearest-integer square root with tie-to-floor.
///
/// `r == rounded_sqrt(v)` iff `floor = floor(sqrt(v))` satisfies:
/// - `r == floor + 1` when `v - floor^2 > floor` (strictly closer to `(floor + 1)^2`),
/// - `r == floor` otherwise (strictly closer or tied to `floor^2`).
/// Equivalently: `r^2 - r <= v <= r^2 + r` (and `v == 0 ==> r == 0`), which uniquely
/// characterizes the nearest integer square root across all non-negative integers `v`.
pub open spec fn spec_is_rounded_sqrt(v: int, r: int) -> bool {
    &&& 0 <= r
    &&& (v == 0 ==> r == 0)
    &&& (v >= 1 ==> r >= 1 && r * r - r < v)
    &&& r * r - r <= v
    &&& v <= r * r + r
}

pub(crate) proof fn lemma_placement_const_values()
    ensures
        UNIT_SCALE == 256i32,
        UNIT_TOLERANCE == 2i32,
        256int * 256int == 65_536int,
{
    assert((1i32 << 8i32) == 256i32) by (bit_vector);
    assert(256int * 256int == 65_536int) by (nonlinear_arith);
}

// -----------------------------------------------------------------------------
// Power-of-two & shift helpers (zero bit-vector multiplication!)
// -----------------------------------------------------------------------------

proof fn lemma_pow2_pos(k: nat)
    ensures
        pow2(k) >= 1,
    decreases k,
{
    if k > 0 {
        lemma_pow2_pos((k - 1) as nat);
    }
}

proof fn lemma_pow2_add(a: nat, b: nat)
    ensures
        pow2(a + b) == pow2(a) * pow2(b),
    decreases b,
{
    if b == 0 {
        assert(pow2(0) == 1);
        assert(pow2(a) * 1 == pow2(a)) by (nonlinear_arith);
    } else {
        lemma_pow2_add(a, (b - 1) as nat);
        assert(pow2(a + b) == 2 * pow2(a + (b - 1) as nat));
        assert(2 * (pow2(a) * pow2((b - 1) as nat)) == pow2(a) * (2 * pow2((b - 1) as nat)))
            by (nonlinear_arith);
    }
}

proof fn lemma_pow2_exact_u64_shift(k: u32)
    requires
        k < 64u32,
    ensures
        (1u64 << k) as nat == pow2(k as nat),
    decreases k,
{
    if k == 0 {
        assert((1u64 << 0u32) == 1u64) by (bit_vector);
    } else {
        let prev = sub(k, 1u32);
        lemma_pow2_exact_u64_shift(prev);
        assert((1u64 << k) == add(1u64 << prev, 1u64 << prev) && (1u64 << prev) <= 0x7FFF_FFFF_FFFF_FFFFu64)
            by (bit_vector)
            requires
                k > 0u32 && k < 64u32 && prev == sub(k, 1u32),
        ;
    }
}

proof fn lemma_pow2_exact_u128_shift(k: u32)
    requires
        k < 128u32,
    ensures
        (1u128 << k) as nat == pow2(k as nat),
    decreases k,
{
    if k == 0 {
        assert((1u128 << 0u32) == 1u128) by (bit_vector);
    } else {
        let prev = sub(k, 1u32);
        lemma_pow2_exact_u128_shift(prev);
        assert(
            (1u128 << k) == add(1u128 << prev, 1u128 << prev)
                && (1u128 << prev) <= 0x7FFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFFu128
        ) by (bit_vector)
            requires
                k > 0u32 && k < 128u32 && prev == sub(k, 1u32),
        ;
    }
}

proof fn lemma_pow2_values_constants()
    ensures
        pow2(16) == 65_536nat,
        pow2(32) == 0x1_0000_0000nat,
        pow2(48) == 0x1_0000_0000_0000nat,
        pow2(64) == 0x1_0000_0000_0000_0000nat,
        pow2(128) == 0x1_0000_0000_0000_0000_0000_0000_0000_0000nat,
{
    assert(pow2(4) == 16nat) by (compute_only);
    lemma_pow2_add(4, 4);
    assert(pow2(8) == 256nat);
    lemma_pow2_add(8, 8);
    assert(pow2(16) == 65_536nat);
    lemma_pow2_add(16, 16);
    assert(pow2(32) == 0x1_0000_0000nat);
    lemma_pow2_add(32, 16);
    assert(pow2(48) == 0x1_0000_0000_0000nat);
    lemma_pow2_add(32, 32);
    assert(pow2(64) == 0x1_0000_0000_0000_0000nat);
    lemma_pow2_add(64, 64);
    assert(pow2(128) == 0x1_0000_0000_0000_0000_0000_0000_0000_0000nat);
}

proof fn lemma_u64_shr1_exact(x: u64)
    ensures
        (x >> 1u64) as int == (x as int) / 2,
{
    assert((x >> 1u64) == x / 2u64) by (bit_vector);
}

proof fn lemma_u64_shr2_exact(x: u64)
    ensures
        (x >> 2u64) as int == (x as int) / 4,
{
    assert((x >> 2u64) == x / 4u64) by (bit_vector);
}

proof fn lemma_u128_shr1_exact(x: u128)
    ensures
        (x >> 1u128) as int == (x as int) / 2,
{
    let q: u128 = x >> 1u128;
    let r: u128 = x & 1u128;
    assert(
        q <= 0x7FFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFFu128
            && r <= 1u128
            && add(add(q, q), r) == x
    ) by (bit_vector)
        requires
            q == (x >> 1u128),
            r == (x & 1u128),
    ;
    assert((q as int) == (x as int) / 2) by (nonlinear_arith)
        requires
            0 <= r <= 1,
            2 * (q as int) + (r as int) == x as int,
    ;
}

proof fn lemma_u128_shr2_exact(x: u128)
    ensures
        (x >> 2u128) as int == (x as int) / 4,
{
    let q: u128 = x >> 2u128;
    let r: u128 = x & 3u128;
    assert(
        q <= 0x3FFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFFu128
            && r <= 3u128
            && add(add(add(q, q), add(q, q)), r) == x
    ) by (bit_vector)
        requires
            q == (x >> 2u128),
            r == (x & 3u128),
    ;
    assert((q as int) == (x as int) / 4) by (nonlinear_arith)
        requires
            0 <= r <= 3,
            4 * (q as int) + (r as int) == x as int,
    ;
}

proof fn lemma_multiple_gap_bound(s: nat, d: nat, limit: nat)
    requires
        d >= 1,
        s < limit,
        s % d == 0,
        limit % d == 0,
    ensures
        s + d <= limit,
{
    let qs = (s as int) / (d as int);
    let ql = (limit as int) / (d as int);
    lemma_fundamental_div_mod(s as int, d as int);
    lemma_fundamental_div_mod(limit as int, d as int);
    assert(qs < ql) by (nonlinear_arith)
        requires
            d >= 1,
            (d as int) * qs < (d as int) * ql,
    ;
    assert((d as int) * qs + (d as int) <= (d as int) * ql) by (nonlinear_arith)
        requires
            d >= 1,
            qs + 1 <= ql,
    ;
}

// -----------------------------------------------------------------------------
// Unit tangent validation helper
// -----------------------------------------------------------------------------

pub proof fn lemma_abs_sq_sum_u64(x: i32, y: i32, ax: u64, ay: u64)
    requires
        ax as int == if x >= 0 { x as int } else { -(x as int) },
        ay as int == if y >= 0 { y as int } else { -(y as int) },
    ensures
        ax <= 2_147_483_648u64,
        ay <= 2_147_483_648u64,
        (ax as int) * (ax as int) <= 4_611_686_018_427_387_904int,
        (ay as int) * (ay as int) <= 4_611_686_018_427_387_904int,
        (ax as int) * (ax as int) + (ay as int) * (ay as int) <= u64::MAX as int,
        (ax as int) * (ax as int) + (ay as int) * (ay as int)
            == (x as int) * (x as int) + (y as int) * (y as int),
{
    assert(ax <= 2_147_483_648u64 && ay <= 2_147_483_648u64);
    assert(
        (ax as int) * (ax as int) <= 2_147_483_648int * 2_147_483_648int
            && (ay as int) * (ay as int) <= 2_147_483_648int * 2_147_483_648int
    ) by (nonlinear_arith)
        requires
            0 <= ax as int <= 2_147_483_648int,
            0 <= ay as int <= 2_147_483_648int,
    ;
    assert(
        (ax as int) * (ax as int) == (x as int) * (x as int)
            && (ay as int) * (ay as int) == (y as int) * (y as int)
    ) by (nonlinear_arith)
        requires
            ax as int == x as int || ax as int == -(x as int),
            ay as int == y as int || ay as int == -(y as int),
    ;
}

// -----------------------------------------------------------------------------
// Unbounded division-free integer square root proofs (`u64` and `u128`)
// -----------------------------------------------------------------------------

pub open spec fn spec_sqrt_witness_u64(
    value: u64,
    rem: u64,
    root: u64,
    bit: u64,
    k: nat,
    s: nat,
) -> bool {
    k <= 31
        && bit as nat == pow2(2 * k)
        && s < pow2(32)
        && s % pow2(k + 1) == 0
        && root as int == 2 * (s as int) * (pow2(k) as int)
        && (s as int) * (s as int) + (rem as int) == value as int
        && (value as int) < ((s as int) + (pow2(k + 1) as int)) * ((s as int) + (pow2(k + 1) as int))
}

pub open spec fn spec_sqrt_loop_inv_u64(value: u64, rem: u64, root: u64, bit: u64) -> bool {
    if bit == 0u64 {
        (root as int) * (root as int) + (rem as int) == value as int
            && (value as int) < ((root as int) + 1) * ((root as int) + 1)
    } else {
        exists|k: nat, s: nat| #[trigger] spec_sqrt_witness_u64(value, rem, root, bit, k, s)
    }
}

pub open spec fn spec_sqrt_witness_u128(
    value: u128,
    rem: u128,
    root: u128,
    bit: u128,
    k: nat,
    s: nat,
) -> bool {
    k <= 63
        && bit as nat == pow2(2 * k)
        && s < pow2(64)
        && s % pow2(k + 1) == 0
        && root as int == 2 * (s as int) * (pow2(k) as int)
        && (s as int) * (s as int) + (rem as int) == value as int
        && (value as int) < ((s as int) + (pow2(k + 1) as int)) * ((s as int) + (pow2(k + 1) as int))
}

pub open spec fn spec_sqrt_loop_inv_u128(value: u128, rem: u128, root: u128, bit: u128) -> bool {
    if bit == 0u128 {
        (root as int) * (root as int) + (rem as int) == value as int
            && (value as int) < ((root as int) + 1) * ((root as int) + 1)
    } else {
        exists|k: nat, s: nat| #[trigger] spec_sqrt_witness_u128(value, rem, root, bit, k, s)
    }
}

pub proof fn lemma_sqrt_init_u64(value: u64, lz: u32)
    requires
        value > 0,
        lz == u64_leading_zeros(value),
    ensures
        lz < 64u32,
        ({
            let shift: u32 = sub(63u32, lz) & !1u32;
            shift < 64u32
                && spec_sqrt_loop_inv_u64(value, value, 0u64, 1u64 << shift)
        }),
{
    axiom_u64_leading_zeros(value);
    assert(lz < 64u32);
    let msb: u32 = sub(63u32, lz);
    let shift: u32 = msb & !1u32;
    let msb64: u64 = sub(63u64, lz as u64);
    let top64: u64 = sub(64u64, lz as u64);
    assert(((value >> msb64) & 1u64) != 0u64);
    assert((value >> top64) == 0u64);
    if lz == 0u32 {
        assert(
            shift == 62u32
                && (value >> 62u32) >= 1u64
                && (value >> 62u32) <= 3u64
        ) by (bit_vector)
            requires
                lz == 0u32,
                msb == sub(63u32, lz),
                shift == (msb & !1u32),
                msb64 == 63u64,
                ((value >> msb64) & 1u64) != 0u64,
        ;
    } else {
        assert(
            shift <= 62u32
                && (shift % 2u32) == 0u32
                && (msb == shift || msb == add(shift, 1u32))
                && ((value >> shift) >= 1u64 && (value >> shift) <= 3u64)
        ) by (bit_vector)
            requires
                1u32 <= lz && lz < 64u32,
                msb == sub(63u32, lz),
                shift == (msb & !1u32),
                msb64 == sub(63u64, lz as u64),
                top64 == sub(64u64, lz as u64),
                ((value >> msb64) & 1u64) != 0u64,
                (value >> top64) == 0u64,
        ;
    }
    let k: nat = (shift / 2u32) as nat;
    assert(k <= 31 && 2 * k == shift as nat);
    let bit: u64 = 1u64 << shift;
    lemma_pow2_exact_u64_shift(shift);
    assert(bit as nat == pow2(2 * k));
    lemma_pow2_values_constants();
    lemma_pow2_add(k + 1, k + 1);
    assert(pow2(k + 1) * pow2(k + 1) == pow2(2 * k + 2));
    assert(pow2(2 * k + 1) == 2 * pow2(2 * k));
    assert(pow2(2 * k + 2) == 2 * pow2(2 * k + 1));
    assert(pow2(2 * k + 2) == 4 * pow2(2 * k));
    assert(
        (shift <= 62u32 && (value >> shift) <= 3u64 && bit == (1u64 << shift)) ==> (
            (value as u128) < add(add(bit as u128, bit as u128), add(bit as u128, bit as u128))
        )
    ) by (bit_vector);
    assert((value as int) < 4 * (bit as int));
    lemma_pow2_pos(k + 1);
    assert(0int * 0int == 0 && 2 * 0int * (pow2(k) as int) == 0) by (nonlinear_arith);
    assert(spec_sqrt_witness_u64(value, value, 0u64, bit, k, 0nat));
}

pub proof fn lemma_sqrt_step_u64(value: u64, rem: u64, root: u64, bit: u64)
    requires
        bit != 0u64,
        spec_sqrt_loop_inv_u64(value, rem, root, bit),
    ensures
        (root as int) + (bit as int) <= u64::MAX as int,
        ((root >> 1u64) as int) + (bit as int) <= u64::MAX as int,
        (bit >> 2u64) < bit,
        rem >= add(root, bit) ==> spec_sqrt_loop_inv_u64(
            value,
            sub(rem, add(root, bit)),
            add(root >> 1u64, bit),
            bit >> 2u64,
        ),
        rem < add(root, bit) ==> spec_sqrt_loop_inv_u64(
            value,
            rem,
            root >> 1u64,
            bit >> 2u64,
        ),
{
    let (k, s) = choose|k: nat, s: nat| spec_sqrt_witness_u64(value, rem, root, bit, k, s);

    lemma_pow2_values_constants();
    lemma_pow2_pos(k);
    lemma_pow2_add(k, k);
    let p: nat = pow2(k);
    assert(bit as nat == p * p);
    assert(pow2(k + 1) == 2 * p);

    lemma_pow2_add((31 - k) as nat, k + 1);
    assert(pow2(32) == pow2((31 - k) as nat) * pow2(k + 1));
    lemma_mod_multiples_basic(pow2((31 - k) as nat) as int, pow2(k + 1) as int);
    assert(pow2(32) % pow2(k + 1) == 0);
    lemma_multiple_gap_bound(s, pow2(k + 1), pow2(32));
    assert(s + 2 * p <= pow2(32));
    assert((s as int) + (p as int) < 0x1_0000_0000int);

    let trial_int: int = (root as int) + (bit as int);
    assert(
        trial_int == 2 * (s as int) * (p as int) + (p as int) * (p as int)
            && ((s as int) + (p as int)) * ((s as int) + (p as int)) == (s as int) * (s as int) + trial_int
            && ((s as int) + (p as int)) * ((s as int) + (p as int)) < 0x1_0000_0000int * 0x1_0000_0000int
            && trial_int <= u64::MAX as int
    ) by (nonlinear_arith)
        requires
            0 <= s,
            1 <= p,
            (s as int) + (p as int) < 0x1_0000_0000int,
            root as int == 2 * (s as int) * (p as int),
            bit as int == (p as int) * (p as int),
            trial_int == (root as int) + (bit as int),
    ;

    lemma_u64_shr1_exact(root);
    lemma_u64_shr2_exact(bit);
    let half_root = root >> 1u64;
    let next_bit = bit >> 2u64;
    assert(half_root as int == (s as int) * (p as int)) by (nonlinear_arith)
        requires
            root as int == 2 * (s as int) * (p as int),
            half_root as int == (root as int) / 2,
    ;
    assert((half_root as int) + (bit as int) <= trial_int);
    assert(next_bit < bit) by (nonlinear_arith)
        requires
            bit >= 1,
            next_bit as int == (bit as int) / 4,
    ;

    let trial: u64 = add(root, bit);
    if k == 0 {
        assert(p == 1nat && bit == 1u64 && next_bit == 0u64);
        assert((s as int) * 1 == s as int && 2 * (s as int) * 1 == 2 * (s as int)) by (nonlinear_arith);
        if rem >= trial {
            let new_root = add(half_root, bit);
            let new_rem = sub(rem, trial);
            assert(new_root as int == (s as int) + 1);
            assert(
                (new_root as int) * (new_root as int) + (new_rem as int) == value as int
                    && (value as int) < ((new_root as int) + 1) * ((new_root as int) + 1)
            ) by (nonlinear_arith)
                requires
                    p == 1,
                    new_root as int == (s as int) + 1,
                    (s as int) * (s as int) + (rem as int) == value as int,
                    trial as int == 2 * (s as int) + 1,
                    new_rem as int == (rem as int) - (trial as int),
                    (value as int) < ((s as int) + 2) * ((s as int) + 2),
            ;
        } else {
            assert(half_root as int == s as int);
            assert(
                (half_root as int) * (half_root as int) + (rem as int) == value as int
                    && (value as int) < ((half_root as int) + 1) * ((half_root as int) + 1)
            ) by (nonlinear_arith)
                requires
                    p == 1,
                    half_root as int == s as int,
                    (s as int) * (s as int) + (rem as int) == value as int,
                    trial as int == 2 * (s as int) + 1,
                    rem < trial,
            ;
        }
    } else {
        let k2: nat = (k - 1) as nat;
        let p2: nat = pow2(k2);
        assert(p == 2 * p2);
        assert(pow2(k2 + 1) == p);
        lemma_pow2_add(k2, k2);
        assert(pow2(2 * k2) == p2 * p2);
        lemma_pow2_pos(k2);
        assert((p2 as int) * (p2 as int) >= 1) by (nonlinear_arith)
            requires p2 >= 1;
        assert(bit as int == 4 * (p2 as int) * (p2 as int)) by (nonlinear_arith)
            requires
                bit as int == (p as int) * (p as int),
                p == 2 * p2,
        ;
        assert(next_bit as nat == pow2(2 * k2)) by (nonlinear_arith)
            requires
                next_bit as int == (bit as int) / 4,
                bit as int == 4 * (p2 as int) * (p2 as int),
                pow2(2 * k2) == p2 * p2,
        ;
        assert(next_bit != 0u64);
        lemma_fundamental_div_mod(s as int, (2 * p) as int);
        let q: int = (s as int) / ((2 * p) as int);
        assert(s as int == (2 * q) * (p as int)) by (nonlinear_arith)
            requires
                s as int == ((2 * p) as int) * q,
        ;
        lemma_mod_multiples_basic(2 * q, p as int);
        assert(s % p == 0);
        if rem >= trial {
            let s2: nat = s + p;
            let new_root = add(half_root, bit);
            let new_rem = sub(rem, trial);
            assert(s2 < pow2(32));
            assert(s2 as int == (2 * q + 1) * (p as int)) by (nonlinear_arith)
                requires
                    s as int == (2 * q) * (p as int),
                    s2 == s + p,
            ;
            lemma_mod_multiples_basic(2 * q + 1, p as int);
            assert(s2 % p == 0);
            assert(
                new_root as int == 2 * (s2 as int) * (p2 as int)
                    && (s2 as int) * (s2 as int) + (new_rem as int) == value as int
                    && (value as int) < ((s2 as int) + (p as int)) * ((s2 as int) + (p as int))
            ) by (nonlinear_arith)
                requires
                    s2 == s + p,
                    p == 2 * p2,
                    half_root as int == (s as int) * (p as int),
                    bit as int == (p as int) * (p as int),
                    new_root as int == (half_root as int) + (bit as int),
                    trial as int == 2 * (s as int) * (p as int) + (p as int) * (p as int),
                    (s as int) * (s as int) + (rem as int) == value as int,
                    new_rem as int == (rem as int) - (trial as int),
                    (value as int) < ((s as int) + 2 * (p as int)) * ((s as int) + 2 * (p as int)),
            ;
            assert(spec_sqrt_witness_u64(value, new_rem, new_root, next_bit, k2, s2));
        } else {
            assert(
                half_root as int == 2 * (s as int) * (p2 as int)
                    && (value as int) < ((s as int) + (p as int)) * ((s as int) + (p as int))
            ) by (nonlinear_arith)
                requires
                    p == 2 * p2,
                    half_root as int == (s as int) * (p as int),
                    trial as int == 2 * (s as int) * (p as int) + (p as int) * (p as int),
                    (s as int) * (s as int) + (rem as int) == value as int,
                    rem < trial,
            ;
            assert(spec_sqrt_witness_u64(value, rem, half_root, next_bit, k2, s));
        }
    }
}

pub proof fn lemma_sqrt_root_bound_u64(value: u64, root: u64, rem: u64)
    requires
        (root as int) * (root as int) + (rem as int) == value as int,
    ensures
        (root as int) <= 0xFFFF_FFFFint,
{
    assert((root as int) <= 0xFFFF_FFFFint) by (nonlinear_arith)
        requires
            0 <= root,
            0 <= rem,
            (root as int) * (root as int) + (rem as int) == value as int,
            (value as int) <= u64::MAX as int,
    ;
}

pub proof fn lemma_sqrt_init_u128(value: u128, lz: u32)
    requires
        value > 0,
        lz == u128_leading_zeros(value),
    ensures
        lz < 128u32,
        ({
            let shift: u32 = sub(127u32, lz) & !1u32;
            shift < 128u32
                && spec_sqrt_loop_inv_u128(value, value, 0u128, 1u128 << shift)
        }),
{
    axiom_u128_leading_zeros(value);
    assert(lz < 128u32);
    let msb: u32 = sub(127u32, lz);
    let shift: u32 = msb & !1u32;
    let msb128: u128 = sub(127u128, lz as u128);
    let top128: u128 = sub(128u128, lz as u128);
    assert(((value >> msb128) & 1u128) != 0u128);
    assert((value >> top128) == 0u128);
    if lz == 0u32 {
        assert(
            shift == 126u32
                && (value >> 126u32) >= 1u128
                && (value >> 126u32) <= 3u128
        ) by (bit_vector)
            requires
                lz == 0u32,
                msb == sub(127u32, lz),
                shift == (msb & !1u32),
                msb128 == 127u128,
                ((value >> msb128) & 1u128) != 0u128,
        ;
    } else {
        assert(
            shift <= 126u32
                && (shift % 2u32) == 0u32
                && (msb == shift || msb == add(shift, 1u32))
                && ((value >> shift) >= 1u128 && (value >> shift) <= 3u128)
        ) by (bit_vector)
            requires
                1u32 <= lz && lz < 128u32,
                msb == sub(127u32, lz),
                shift == (msb & !1u32),
                msb128 == sub(127u128, lz as u128),
                top128 == sub(128u128, lz as u128),
                ((value >> msb128) & 1u128) != 0u128,
                (value >> top128) == 0u128,
        ;
    }
    let k: nat = (shift / 2u32) as nat;
    assert(k <= 63 && 2 * k == shift as nat);
    let bit: u128 = 1u128 << shift;
    lemma_pow2_exact_u128_shift(shift);
    assert(bit as nat == pow2(2 * k));
    lemma_pow2_values_constants();
    lemma_pow2_add(k + 1, k + 1);
    assert(pow2(k + 1) * pow2(k + 1) == pow2(2 * k + 2));
    assert(pow2(2 * k + 1) == 2 * pow2(2 * k));
    assert(pow2(2 * k + 2) == 2 * pow2(2 * k + 1));
    assert(pow2(2 * k + 2) == 4 * pow2(2 * k));
    lemma_u128_shr2_exact(value);
    assert(
        (shift <= 126u32 && (value >> shift) <= 3u128 && bit == (1u128 << shift)) ==> (
            (value >> 2u128) < bit
        )
    ) by (bit_vector);
    assert((value as int) < 4 * (bit as int)) by (nonlinear_arith)
        requires
            ((value >> 2u128) as int) == (value as int) / 4,
            ((value >> 2u128) as int) < (bit as int),
    ;
    lemma_pow2_pos(k + 1);
    assert(0int * 0int == 0 && 2 * 0int * (pow2(k) as int) == 0) by (nonlinear_arith);
    assert(spec_sqrt_witness_u128(value, value, 0u128, bit, k, 0nat));
}

pub proof fn lemma_sqrt_step_u128(value: u128, rem: u128, root: u128, bit: u128)
    requires
        bit != 0u128,
        spec_sqrt_loop_inv_u128(value, rem, root, bit),
    ensures
        (root as int) + (bit as int) <= u128::MAX as int,
        ((root >> 1u128) as int) + (bit as int) <= u128::MAX as int,
        (bit >> 2u128) < bit,
        rem >= add(root, bit) ==> spec_sqrt_loop_inv_u128(
            value,
            sub(rem, add(root, bit)),
            add(root >> 1u128, bit),
            bit >> 2u128,
        ),
        rem < add(root, bit) ==> spec_sqrt_loop_inv_u128(
            value,
            rem,
            root >> 1u128,
            bit >> 2u128,
        ),
{
    let (k, s) = choose|k: nat, s: nat| spec_sqrt_witness_u128(value, rem, root, bit, k, s);

    lemma_pow2_values_constants();
    lemma_pow2_pos(k);
    lemma_pow2_add(k, k);
    let p: nat = pow2(k);
    assert(bit as nat == p * p);
    assert(pow2(k + 1) == 2 * p);

    lemma_pow2_add((63 - k) as nat, k + 1);
    assert(pow2(64) == pow2((63 - k) as nat) * pow2(k + 1));
    lemma_mod_multiples_basic(pow2((63 - k) as nat) as int, pow2(k + 1) as int);
    assert(pow2(64) % pow2(k + 1) == 0);
    lemma_multiple_gap_bound(s, pow2(k + 1), pow2(64));
    assert(s + 2 * p <= pow2(64));
    assert((s as int) + (p as int) < 0x1_0000_0000_0000_0000int);

    let trial_int: int = (root as int) + (bit as int);
    assert(
        trial_int == 2 * (s as int) * (p as int) + (p as int) * (p as int)
            && ((s as int) + (p as int)) * ((s as int) + (p as int)) == (s as int) * (s as int) + trial_int
            && ((s as int) + (p as int)) * ((s as int) + (p as int))
                < 0x1_0000_0000_0000_0000int * 0x1_0000_0000_0000_0000int
            && trial_int <= u128::MAX as int
    ) by (nonlinear_arith)
        requires
            0 <= s,
            1 <= p,
            (s as int) + (p as int) < 0x1_0000_0000_0000_0000int,
            root as int == 2 * (s as int) * (p as int),
            bit as int == (p as int) * (p as int),
            trial_int == (root as int) + (bit as int),
    ;

    lemma_u128_shr1_exact(root);
    lemma_u128_shr2_exact(bit);
    let half_root = root >> 1u128;
    let next_bit = bit >> 2u128;
    assert(half_root as int == (s as int) * (p as int)) by (nonlinear_arith)
        requires
            root as int == 2 * (s as int) * (p as int),
            half_root as int == (root as int) / 2,
    ;
    assert((half_root as int) + (bit as int) <= trial_int);
    assert(next_bit < bit) by (nonlinear_arith)
        requires
            bit >= 1,
            next_bit as int == (bit as int) / 4,
    ;

    let trial: u128 = add(root, bit);
    if k == 0 {
        assert(p == 1nat && bit == 1u128 && next_bit == 0u128);
        assert((s as int) * 1 == s as int && 2 * (s as int) * 1 == 2 * (s as int)) by (nonlinear_arith);
        if rem >= trial {
            let new_root = add(half_root, bit);
            let new_rem = sub(rem, trial);
            assert(new_root as int == (s as int) + 1);
            assert(
                (new_root as int) * (new_root as int) + (new_rem as int) == value as int
                    && (value as int) < ((new_root as int) + 1) * ((new_root as int) + 1)
            ) by (nonlinear_arith)
                requires
                    p == 1,
                    new_root as int == (s as int) + 1,
                    (s as int) * (s as int) + (rem as int) == value as int,
                    trial as int == 2 * (s as int) + 1,
                    new_rem as int == (rem as int) - (trial as int),
                    (value as int) < ((s as int) + 2) * ((s as int) + 2),
            ;
        } else {
            assert(half_root as int == s as int);
            assert(
                (half_root as int) * (half_root as int) + (rem as int) == value as int
                    && (value as int) < ((half_root as int) + 1) * ((half_root as int) + 1)
            ) by (nonlinear_arith)
                requires
                    p == 1,
                    half_root as int == s as int,
                    (s as int) * (s as int) + (rem as int) == value as int,
                    trial as int == 2 * (s as int) + 1,
                    rem < trial,
            ;
        }
    } else {
        let k2: nat = (k - 1) as nat;
        let p2: nat = pow2(k2);
        assert(p == 2 * p2);
        assert(pow2(k2 + 1) == p);
        lemma_pow2_add(k2, k2);
        assert(pow2(2 * k2) == p2 * p2);
        lemma_pow2_pos(k2);
        assert((p2 as int) * (p2 as int) >= 1) by (nonlinear_arith)
            requires p2 >= 1;
        assert(bit as int == 4 * (p2 as int) * (p2 as int)) by (nonlinear_arith)
            requires
                bit as int == (p as int) * (p as int),
                p == 2 * p2,
        ;
        assert(next_bit as nat == pow2(2 * k2)) by (nonlinear_arith)
            requires
                next_bit as int == (bit as int) / 4,
                bit as int == 4 * (p2 as int) * (p2 as int),
                pow2(2 * k2) == p2 * p2,
        ;
        assert(next_bit != 0u128);
        lemma_fundamental_div_mod(s as int, (2 * p) as int);
        let q: int = (s as int) / ((2 * p) as int);
        assert(s as int == (2 * q) * (p as int)) by (nonlinear_arith)
            requires
                s as int == ((2 * p) as int) * q,
        ;
        lemma_mod_multiples_basic(2 * q, p as int);
        assert(s % p == 0);
        if rem >= trial {
            let s2: nat = s + p;
            let new_root = add(half_root, bit);
            let new_rem = sub(rem, trial);
            assert(s2 < pow2(64));
            assert(s2 as int == (2 * q + 1) * (p as int)) by (nonlinear_arith)
                requires
                    s as int == (2 * q) * (p as int),
                    s2 == s + p,
            ;
            lemma_mod_multiples_basic(2 * q + 1, p as int);
            assert(s2 % p == 0);
            assert(
                new_root as int == 2 * (s2 as int) * (p2 as int)
                    && (s2 as int) * (s2 as int) + (new_rem as int) == value as int
                    && (value as int) < ((s2 as int) + (p as int)) * ((s2 as int) + (p as int))
            ) by (nonlinear_arith)
                requires
                    s2 == s + p,
                    p == 2 * p2,
                    half_root as int == (s as int) * (p as int),
                    bit as int == (p as int) * (p as int),
                    new_root as int == (half_root as int) + (bit as int),
                    trial as int == 2 * (s as int) * (p as int) + (p as int) * (p as int),
                    (s as int) * (s as int) + (rem as int) == value as int,
                    new_rem as int == (rem as int) - (trial as int),
                    (value as int) < ((s as int) + 2 * (p as int)) * ((s as int) + 2 * (p as int)),
            ;
            assert(spec_sqrt_witness_u128(value, new_rem, new_root, next_bit, k2, s2));
        } else {
            assert(
                half_root as int == 2 * (s as int) * (p2 as int)
                    && (value as int) < ((s as int) + (p as int)) * ((s as int) + (p as int))
            ) by (nonlinear_arith)
                requires
                    p == 2 * p2,
                    half_root as int == (s as int) * (p as int),
                    trial as int == 2 * (s as int) * (p as int) + (p as int) * (p as int),
                    (s as int) * (s as int) + (rem as int) == value as int,
                    rem < trial,
            ;
            assert(spec_sqrt_witness_u128(value, rem, half_root, next_bit, k2, s));
        }
    }
}

pub proof fn lemma_sqrt_root_bound_u128(value: u128, root: u128, rem: u128)
    requires
        (root as int) * (root as int) + (rem as int) == value as int,
    ensures
        (root as int) <= 0xFFFF_FFFF_FFFF_FFFFint,
{
    assert((root as int) <= 0xFFFF_FFFF_FFFF_FFFFint) by (nonlinear_arith)
        requires
            0 <= root,
            0 <= rem,
            (root as int) * (root as int) + (rem as int) == value as int,
            (value as int) <= u128::MAX as int,
    ;
}

/// Proves that `rem > floor ? floor + 1 : floor` produces the exact nearest-square integer root
/// (globally minimizing `|m^2 - value|` over all `m >= 0`).
pub proof fn lemma_rounded_sqrt_exact(value: int, floor: int, rem: int, rounded: int)
    requires
        value >= 0,
        floor >= 0,
        rem >= 0,
        floor * floor + rem == value,
        value < (floor + 1) * (floor + 1),
        rounded == (if rem > floor { floor + 1 } else { floor }),
    ensures
        spec_is_rounded_sqrt(value, rounded),
        // Exact comparison against floor and floor + 1:
        (rem > floor ==> ((floor + 1) * (floor + 1) - value < value - floor * floor)),
        (rem <= floor ==> (value - floor * floor < (floor + 1) * (floor + 1) - value)),
{
    assert(rem <= 2 * floor) by (nonlinear_arith)
        requires
            floor >= 0,
            floor * floor + rem == value,
            value < (floor + 1) * (floor + 1),
    ;
    if rem > floor {
        assert(rounded == floor + 1);
        assert(
            rounded * rounded - rounded < value
                && value <= rounded * rounded + rounded
                && (floor + 1) * (floor + 1) - value < value - floor * floor
        ) by (nonlinear_arith)
            requires
                floor >= 0,
                rem > floor,
                rem <= 2 * floor,
                floor * floor + rem == value,
                rounded == floor + 1,
        ;
    } else {
        assert(rounded == floor);
        assert(
            rounded * rounded - rounded <= value
                && (value >= 1 ==> rounded * rounded - rounded < value)
                && value <= rounded * rounded + rounded
                && value - floor * floor < (floor + 1) * (floor + 1) - value
        ) by (nonlinear_arith)
            requires
                floor >= 0,
                0 <= rem <= floor,
                floor * floor + rem == value,
                rounded == floor,
        ;
    }
    if value == 0 {
        assert(floor == 0 && rem == 0 && rounded == 0) by (nonlinear_arith)
            requires
                value == 0,
                floor >= 0,
                rem >= 0,
                floor * floor + rem == value,
                rounded == (if rem > floor { floor + 1 } else { floor }),
        ;
    } else {
        assert(rounded >= 1) by (nonlinear_arith)
            requires
                value >= 1,
                rounded >= 0,
                value <= rounded * rounded + rounded,
        ;
    }
}

/// Unbounded global optimality: `rounded_sqrt(v)` achieves minimal `|m^2 - v|` over all `m >= 0`.
pub proof fn lemma_rounded_sqrt_globally_optimal(v: int, r: int, m: int)
    requires
        v >= 0,
        spec_is_rounded_sqrt(v, r),
        m >= 0,
    ensures
        ({
            let dr = if r * r >= v { r * r - v } else { v - r * r };
            let dm = if m * m >= v { m * m - v } else { v - m * m };
            dr <= dm
        }),
{
    if m < r {
        assert(m <= r - 1 && r >= 1 && v >= 1);
        assert(m * m <= (r - 1) * (r - 1)) by (nonlinear_arith)
            requires 0 <= m <= r - 1;
        assert(v - m * m >= r * r - v && v - m * m >= v - r * r) by (nonlinear_arith)
            requires
                0 <= m <= r - 1,
                m * m <= (r - 1) * (r - 1),
                r * r - r < v && v <= r * r + r,
        ;
    } else if m > r {
        assert(m >= r + 1);
        assert(m * m >= (r + 1) * (r + 1)) by (nonlinear_arith)
            requires 0 <= r, m >= r + 1;
        assert(m * m - v >= r * r - v && m * m - v >= v - r * r) by (nonlinear_arith)
            requires
                0 <= r,
                m >= r + 1,
                m * m >= (r + 1) * (r + 1),
                r * r - r <= v && v <= r * r + r,
        ;
    }
}

pub proof fn lemma_scaled_length_fits_u64(squared: u64, scaled_u128: u128)
    requires
        1 <= squared,
        (squared as int) <= (i32::MAX as int) * (i32::MAX as int),
        spec_is_rounded_sqrt((squared as int) * 65_536, scaled_u128 as int),
    ensures
        scaled_u128 <= u64::MAX as u128,
        (scaled_u128 as int) <= 256 * (i32::MAX as int),
{
    assert((scaled_u128 as int) <= 256 * (i32::MAX as int)) by (nonlinear_arith)
        requires
            1 <= squared,
            (squared as int) <= (i32::MAX as int) * (i32::MAX as int),
            spec_is_rounded_sqrt((squared as int) * 65_536, scaled_u128 as int),
    ;
}

// -----------------------------------------------------------------------------
// Segment metrics & unit-tangent tolerance proofs (`segment_metrics_i32`)
// -----------------------------------------------------------------------------

pub proof fn lemma_coord_exceeds_max_sq(dx: i64, dy: i64, dx_abs: u64, dy_abs: u64)
    requires
        dx_abs as int == (if dx >= 0 { dx as int } else { -(dx as int) }),
        dy_abs as int == (if dy >= 0 { dy as int } else { -(dy as int) }),
        dx_abs > i32::MAX as u64 || dy_abs > i32::MAX as u64,
    ensures
        (dx as int) * (dx as int) + (dy as int) * (dy as int) > (i32::MAX as int) * (i32::MAX as int),
{
    assert(
        (dx as int) * (dx as int) == (dx_abs as int) * (dx_abs as int)
            && (dy as int) * (dy as int) == (dy_abs as int) * (dy_abs as int)
            && (dx_abs as int) * (dx_abs as int) + (dy_abs as int) * (dy_abs as int)
                > (i32::MAX as int) * (i32::MAX as int)
    ) by (nonlinear_arith)
        requires
            dx_abs as int == (dx as int) || dx_abs as int == -(dx as int),
            dy_abs as int == (dy as int) || dy_abs as int == -(dy as int),
            dx_abs >= 0 && dy_abs >= 0,
            dx_abs > i32::MAX as u64 || dy_abs > i32::MAX as u64,
    ;
}

pub proof fn lemma_segment_sq_no_overflow(dx: i64, dy: i64, dx_abs: u64, dy_abs: u64)
    requires
        dx_abs as int == (if dx >= 0 { dx as int } else { -(dx as int) }),
        dy_abs as int == (if dy >= 0 { dy as int } else { -(dy as int) }),
        dx_abs <= i32::MAX as u64,
        dy_abs <= i32::MAX as u64,
        !(dx == 0 && dy == 0),
    ensures
        (dx_abs as int) * (dx_abs as int) == (dx as int) * (dx as int),
        (dy_abs as int) * (dy_abs as int) == (dy as int) * (dy as int),
        (dx_abs as int) * (dx_abs as int) <= (i32::MAX as int) * (i32::MAX as int),
        (dy_abs as int) * (dy_abs as int) <= (i32::MAX as int) * (i32::MAX as int),
        1 <= (dx_abs as int) * (dx_abs as int) + (dy_abs as int) * (dy_abs as int),
        (dx_abs as int) * (dx_abs as int) + (dy_abs as int) * (dy_abs as int) <= u64::MAX as int,
{
    assert(
        (dx_abs as int) * (dx_abs as int) == (dx as int) * (dx as int)
            && (dy_abs as int) * (dy_abs as int) == (dy as int) * (dy as int)
            && (dx_abs as int) * (dx_abs as int) <= (i32::MAX as int) * (i32::MAX as int)
            && (dy_abs as int) * (dy_abs as int) <= (i32::MAX as int) * (i32::MAX as int)
            && 1 <= (dx_abs as int) * (dx_abs as int) + (dy_abs as int) * (dy_abs as int)
            && (dx_abs as int) * (dx_abs as int) + (dy_abs as int) * (dy_abs as int) <= u64::MAX as int
    ) by (nonlinear_arith)
        requires
            0 <= dx_abs <= i32::MAX as u64,
            0 <= dy_abs <= i32::MAX as u64,
            dx_abs as int == (dx as int) || dx_abs as int == -(dx as int),
            dy_abs as int == (dy as int) || dy_abs as int == -(dy as int),
            !(dx == 0 && dy == 0),
    ;
}

pub proof fn lemma_segment_shift_bounds(squared: u64)
    requires
        1 <= squared,
        (squared as int) <= (i32::MAX as int) * (i32::MAX as int),
    ensures
        (1u64 << 48u32) == 0x1_0000_0000_0000u64,
        squared < (1u64 << 48u32) ==> ((squared << 16u32) as int == (squared as int) * 65_536),
        (((squared as u128) << 16u32) as int == (squared as int) * 65_536),
{
    assert((1u64 << 48u32) == 0x1_0000_0000_0000u64) by (bit_vector);
    if squared < (1u64 << 48u32) {
        assert((squared << 16u32) / 65_536u64 == squared && (squared << 16u32) % 65_536u64 == 0u64)
            by (bit_vector)
            requires
                squared < 0x1_0000_0000_0000u64,
        ;
        assert(((squared << 16u32) as int) == (squared as int) * 65_536) by (nonlinear_arith)
            requires
                ((squared << 16u32) as int) / 65_536 == squared as int,
                ((squared << 16u32) as int) % 65_536 == 0,
        ;
    }
    // For u128: prove ((squared as u128) << 16) == squared * 65536 by repeated doubling (zero mul in bit_vector!).
    let x0: u128 = squared as u128;
    let x1: u128 = x0 << 1u32;
    let x2: u128 = x0 << 2u32;
    let x4: u128 = x0 << 4u32;
    let x8: u128 = x0 << 8u32;
    let x16: u128 = x0 << 16u32;
    assert(
        x0 <= 0xFFFF_FFFF_FFFF_FFFFu128 ==> (
            x1 == add(x0, x0)
                && x2 == add(x1, x1)
                && (x0 << 3u32) == add(x2, x2)
                && x4 == add(x0 << 3u32, x0 << 3u32)
                && (x0 << 5u32) == add(x4, x4)
                && (x0 << 6u32) == add(x0 << 5u32, x0 << 5u32)
                && (x0 << 7u32) == add(x0 << 6u32, x0 << 6u32)
                && x8 == add(x0 << 7u32, x0 << 7u32)
                && (x0 << 9u32) == add(x8, x8)
                && (x0 << 10u32) == add(x0 << 9u32, x0 << 9u32)
                && (x0 << 11u32) == add(x0 << 10u32, x0 << 10u32)
                && (x0 << 12u32) == add(x0 << 11u32, x0 << 11u32)
                && (x0 << 13u32) == add(x0 << 12u32, x0 << 12u32)
                && (x0 << 14u32) == add(x0 << 13u32, x0 << 13u32)
                && (x0 << 15u32) == add(x0 << 14u32, x0 << 14u32)
                && x16 == add(x0 << 15u32, x0 << 15u32)
                && x16 <= 0xFFFF_FFFF_FFFF_FFFF_FFFFu128
        )
    ) by (bit_vector)
        requires
            x1 == (x0 << 1u32),
            x2 == (x0 << 2u32),
            x4 == (x0 << 4u32),
            x8 == (x0 << 8u32),
            x16 == (x0 << 16u32),
    ;
    assert(x16 as int == (squared as int) * 65_536);
}

pub proof fn lemma_segment_tangent_pre(
    dx: i64,
    dy: i64,
    dx_abs: u64,
    dy_abs: u64,
    squared: u64,
    length: u64,
    scaled_length: u64,
)
    requires
        dx_abs as int == (if dx >= 0 { dx as int } else { -(dx as int) }),
        dy_abs as int == (if dy >= 0 { dy as int } else { -(dy as int) }),
        dx_abs <= i32::MAX as u64,
        dy_abs <= i32::MAX as u64,
        1 <= squared,
        (squared as int) <= (i32::MAX as int) * (i32::MAX as int),
        squared as int == (dx_abs as int) * (dx_abs as int) + (dy_abs as int) * (dy_abs as int),
        spec_is_rounded_sqrt(squared as int, length as int),
        spec_is_rounded_sqrt((squared as int) * 65_536, scaled_length as int),
    ensures
        1 <= length && length <= i32::MAX as u64,
        256 <= scaled_length && (scaled_length as int) <= 256 * (i32::MAX as int),
        (scaled_length as int) <= i64::MAX as int,
        i64::MIN as int <= (dx as int) * 65_536 && (dx as int) * 65_536 <= i64::MAX as int,
        i64::MIN as int <= (dy as int) * 65_536 && (dy as int) * 65_536 <= i64::MAX as int,
{
    assert(1 <= length && length <= i32::MAX as u64) by (nonlinear_arith)
        requires
            1 <= squared,
            (squared as int) <= (i32::MAX as int) * (i32::MAX as int),
            spec_is_rounded_sqrt(squared as int, length as int),
    ;
    assert(256 <= scaled_length && (scaled_length as int) <= 256 * (i32::MAX as int))
        by (nonlinear_arith)
        requires
            1 <= squared,
            (squared as int) <= (i32::MAX as int) * (i32::MAX as int),
            spec_is_rounded_sqrt((squared as int) * 65_536, scaled_length as int),
    ;
    assert(
        i64::MIN as int <= (dx as int) * 65_536 && (dx as int) * 65_536 <= i64::MAX as int
            && i64::MIN as int <= (dy as int) * 65_536 && (dy as int) * 65_536 <= i64::MAX as int
    ) by (nonlinear_arith)
        requires
            -(i32::MAX as int) <= dx as int <= i32::MAX as int,
            -(i32::MAX as int) <= dy as int <= i32::MAX as int,
    ;
}

/// Unbounded unit-tangent theorem for `segment_metrics_i32`:
/// Across EVERY non-zero valid segment in `i32^4`, the quantized tangent `(tx, ty)` satisfies
/// `|tx| <= 256`, `|ty| <= 256`, AND `254^2 <= tx^2 + ty^2 <= 258^2` (passes `validate_unit_i32`).
pub proof fn lemma_segment_tangent_unit_bounds(
    dx: i64,
    dy: i64,
    dx_abs: u64,
    dy_abs: u64,
    squared: u64,
    scaled_length: u64,
    tx: i64,
    ty: i64,
)
    requires
        dx_abs as int == (if dx >= 0 { dx as int } else { -(dx as int) }),
        dy_abs as int == (if dy >= 0 { dy as int } else { -(dy as int) }),
        dx_abs <= i32::MAX as u64,
        dy_abs <= i32::MAX as u64,
        1 <= squared,
        (squared as int) <= (i32::MAX as int) * (i32::MAX as int),
        squared as int == (dx_abs as int) * (dx_abs as int) + (dy_abs as int) * (dy_abs as int),
        256 <= scaled_length && (scaled_length as int) <= 256 * (i32::MAX as int),
        spec_is_rounded_sqrt((squared as int) * 65_536, scaled_length as int),
        tx as int == spec_trunc_div((dx as int) * 65_536, scaled_length as int),
        ty as int == spec_trunc_div((dy as int) * 65_536, scaled_length as int),
    ensures
        -256 <= tx && tx <= 256,
        -256 <= ty && ty <= 256,
        254 * 254 <= (tx as int) * (tx as int) + (ty as int) * (ty as int),
        (tx as int) * (tx as int) + (ty as int) * (ty as int) <= 258 * 258,
{
    let l: int = scaled_length as int;
    let ax: int = dx_abs as int;
    let ay: int = dy_abs as int;
    let scaled_sq: int = (squared as int) * 65_536;

    // Relate |tx|, |ty| to truncating division of ax * 65536, ay * 65536 by l.
    let atx: int = (ax * 65_536) / l;
    let aty: int = (ay * 65_536) / l;
    if dx >= 0 {
        assert(tx as int == atx);
    } else {
        assert((dx as int) * 65_536 == -(ax * 65_536)) by (nonlinear_arith)
            requires dx < 0, ax == -(dx as int);
        assert(tx as int == -atx);
    }
    if dy >= 0 {
        assert(ty as int == aty);
    } else {
        assert((dy as int) * 65_536 == -(ay * 65_536)) by (nonlinear_arith)
            requires dy < 0, ay == -(dy as int);
        assert(ty as int == -aty);
    }
    assert(
        (tx as int) * (tx as int) == atx * atx
            && (ty as int) * (ty as int) == aty * aty
    ) by (nonlinear_arith)
        requires
            tx as int == atx || tx as int == -atx,
            ty as int == aty || ty as int == -aty,
    ;

    // Step 1: ax * 256 <= l and ay * 256 <= l ==> 0 <= atx <= 256 and 0 <= aty <= 256.
    assert(
        (ax * 256) * (ax * 256) <= scaled_sq
            && (ay * 256) * (ay * 256) <= scaled_sq
            && scaled_sq < (l + 1) * (l + 1)
    ) by (nonlinear_arith)
        requires
            ax >= 0 && ay >= 0,
            squared as int == ax * ax + ay * ay,
            scaled_sq == (squared as int) * 65_536,
            l >= 256,
            scaled_sq <= l * l + l,
    ;
    assert(ax * 256 <= l && ay * 256 <= l) by (nonlinear_arith)
        requires
            ax >= 0 && ay >= 0 && l >= 256,
            (ax * 256) * (ax * 256) < (l + 1) * (l + 1),
            (ay * 256) * (ay * 256) < (l + 1) * (l + 1),
    ;
    assert(0 <= atx && atx <= 256 && 0 <= aty && aty <= 256) by (nonlinear_arith)
        requires
            ax >= 0 && ay >= 0 && l >= 256,
            ax * 256 <= l && ay * 256 <= l,
            atx == (ax * 65_536) / l,
            aty == (ay * 65_536) / l,
    ;

    // Step 2: Upper bound: atx^2 + aty^2 <= 65792 <= 258^2.
    assert(
        atx * l <= ax * 65_536
            && ax * 65_536 < (atx + 1) * l
            && aty * l <= ay * 65_536
            && ay * 65_536 < (aty + 1) * l
    ) by (nonlinear_arith)
        requires
            ax >= 0 && ay >= 0 && l >= 256,
            atx == (ax * 65_536) / l,
            aty == (ay * 65_536) / l,
    ;
    assert((atx * atx + aty * aty) * (l * l) <= 65_536 * scaled_sq) by (nonlinear_arith)
        requires
            0 <= atx && 0 <= aty && l >= 256,
            atx * l <= ax * 65_536,
            aty * l <= ay * 65_536,
            scaled_sq == (ax * ax + ay * ay) * 65_536,
    ;
    assert((atx * atx + aty * aty) * (l * l) <= 65_792 * (l * l)) by (nonlinear_arith)
        requires
            l >= 256,
            scaled_sq <= l * l + l,
            (atx * atx + aty * aty) * (l * l) <= 65_536 * scaled_sq,
    ;
    assert(atx * atx + aty * aty <= 65_792) by (nonlinear_arith)
        requires
            l >= 256,
            (atx * atx + aty * aty) * (l * l) <= 65_792 * (l * l),
    ;

    // Step 3: Cauchy-Schwarz ==> atx + aty <= 362.
    assert((atx + aty) * (atx + aty) <= 2 * (atx * atx + aty * aty)) by (nonlinear_arith);
    assert(atx + aty <= 362) by (nonlinear_arith)
        requires
            0 <= atx && 0 <= aty,
            atx * atx + aty * aty <= 65_792,
            (atx + aty) * (atx + aty) <= 2 * (atx * atx + aty * aty),
    ;

    // Step 4: Lower bound: 65280 * l^2 <= 65536 * scaled_sq < ((atx+1)^2 + (aty+1)^2) * l^2.
    assert(65_536 * scaled_sq < ((atx + 1) * (atx + 1) + (aty + 1) * (aty + 1)) * (l * l))
        by (nonlinear_arith)
        requires
            0 <= ax && 0 <= ay && 0 <= atx && 0 <= aty && l >= 256,
            ax * 65_536 < (atx + 1) * l,
            ay * 65_536 < (aty + 1) * l,
            scaled_sq == (ax * ax + ay * ay) * 65_536,
    ;
    assert(65_280 * (l * l) <= 65_536 * scaled_sq) by (nonlinear_arith)
        requires
            l >= 256,
            l * l - l <= scaled_sq,
    ;
    assert(65_280 < (atx + 1) * (atx + 1) + (aty + 1) * (aty + 1)) by (nonlinear_arith)
        requires
            l >= 256,
            65_280 * (l * l) < ((atx + 1) * (atx + 1) + (aty + 1) * (aty + 1)) * (l * l),
    ;
    assert(254 * 254 <= atx * atx + aty * aty) by (nonlinear_arith)
        requires
            atx + aty <= 362,
            65_280 < (atx + 1) * (atx + 1) + (aty + 1) * (aty + 1),
    ;
}

// -----------------------------------------------------------------------------
// Interpolation & projection proofs (`interpolate_i32`, `project_offset_i32`)
// -----------------------------------------------------------------------------

pub proof fn lemma_interpolate_axis_bounds(start: i32, end: i32, distance: i32, length: i32)
    requires
        length > 0,
        0 <= distance && distance < length,
    ensures
        ({
            let diff: int = (end as int) - (start as int);
            let prod: int = diff * (distance as int);
            let step: int = spec_trunc_div(prod, length as int);
            let res: int = (start as int) + step;
            &&& i64::MIN as int <= prod && prod <= i64::MAX as int
            &&& i64::MIN as int <= res && res <= i64::MAX as int
            &&& (distance == 0 ==> res == start as int)
            &&& (start <= end ==> (start as int) <= res && res <= (end as int))
            &&& (end <= start ==> (end as int) <= res && res <= (start as int))
            &&& i32::MIN as int <= res && res <= i32::MAX as int
        }),
{
    let diff: int = (end as int) - (start as int);
    let prod: int = diff * (distance as int);
    let step: int = spec_trunc_div(prod, length as int);
    assert(i64::MIN as int <= prod && prod <= i64::MAX as int) by (nonlinear_arith)
        requires
            -(0x1_0000_0000int) < diff && diff < 0x1_0000_0000int,
            0 <= distance && distance < length && length <= i32::MAX as int,
            prod == diff * (distance as int),
    ;
    if start <= end {
        assert(0 <= diff && 0 <= prod && prod <= diff * (length as int)) by (nonlinear_arith)
            requires
                start <= end,
                diff == (end as int) - (start as int),
                0 <= distance && distance < length,
                prod == diff * (distance as int),
        ;
        assert(0 <= step && step <= diff) by (nonlinear_arith)
            requires
                length > 0,
                0 <= prod && prod <= diff * (length as int),
                step == prod / (length as int),
        ;
    } else {
        let neg_diff: int = (start as int) - (end as int);
        let neg_prod: int = neg_diff * (distance as int);
        assert(neg_diff > 0 && neg_prod == -prod && 0 <= neg_prod && neg_prod <= neg_diff * (length as int))
            by (nonlinear_arith)
            requires
                end < start,
                diff == (end as int) - (start as int),
                neg_diff == (start as int) - (end as int),
                0 <= distance && distance < length,
                prod == diff * (distance as int),
                neg_prod == neg_diff * (distance as int),
        ;
        let q: int = neg_prod / (length as int);
        assert(0 <= q && q <= neg_diff) by (nonlinear_arith)
            requires
                length > 0,
                0 <= neg_prod && neg_prod <= neg_diff * (length as int),
                q == neg_prod / (length as int),
        ;
        assert(step == -q);
    }
}

pub proof fn lemma_i32_mul_fits_i64(a: i32, b: i32)
    ensures
        -4_611_686_018_427_387_904int <= (a as int) * (b as int),
        (a as int) * (b as int) <= 4_611_686_018_427_387_904int,
        i64::MIN as int <= (a as int) * (b as int),
        (a as int) * (b as int) <= i64::MAX as int,
{
    assert(
        -4_611_686_018_427_387_904int <= (a as int) * (b as int)
            && (a as int) * (b as int) <= 4_611_686_018_427_387_904int
    ) by (nonlinear_arith)
        requires
            i32::MIN as int <= a as int && a as int <= i32::MAX as int,
            i32::MIN as int <= b as int && b as int <= i32::MAX as int,
    ;
}

pub proof fn lemma_i64_overflow_implies_div256_oob(origin: i32, exact: int)
    requires
        exact < i64::MIN as int || exact > i64::MAX as int,
    ensures
        (origin as int) + spec_trunc_div(exact, 256) < i32::MIN as int
            || (origin as int) + spec_trunc_div(exact, 256) > i32::MAX as int,
{
    if exact > i64::MAX as int {
        assert(exact / 256 >= 36_028_797_018_963_967int) by (nonlinear_arith)
            requires exact > i64::MAX as int;
    } else {
        assert((-exact) / 256 >= 36_028_797_018_963_968int) by (nonlinear_arith)
            requires exact < i64::MIN as int;
    }
}

pub proof fn lemma_project_div256_no_overflow(origin: i32, scaled: i64)
    ensures
        -36_028_797_018_963_968int <= spec_trunc_div(scaled as int, 256),
        spec_trunc_div(scaled as int, 256) <= 36_028_797_018_963_968int,
        i64::MIN as int <= (origin as int) + spec_trunc_div(scaled as int, 256),
        (origin as int) + spec_trunc_div(scaled as int, 256) <= i64::MAX as int,
{
    let q = spec_trunc_div(scaled as int, 256);
    assert(-36_028_797_018_963_968int <= q && q <= 36_028_797_018_963_968int) by (nonlinear_arith)
        requires
            i64::MIN as int <= scaled as int && scaled as int <= i64::MAX as int,
            q == (if scaled >= 0 { (scaled as int) / 256 } else { -((-(scaled as int)) / 256) }),
    ;
}

/// Exact axis-aligned and 90°/180°/270° rotation identities for `project_offset_i32`.
pub proof fn lemma_project_offset_cardinal_identities(ox: i32, oy: i32, inline: i32, normal: i32)
    ensures
        // 0° tangent (256, 0): (ox + inline, oy + normal)
        spec_trunc_div((inline as int) * 256 - (normal as int) * 0, 256) == inline as int,
        spec_trunc_div((inline as int) * 0 + (normal as int) * 256, 256) == normal as int,
        // 90° tangent (0, 256): (ox - normal, oy + inline)
        spec_trunc_div((inline as int) * 0 - (normal as int) * 256, 256) == -(normal as int),
        spec_trunc_div((inline as int) * 256 + (normal as int) * 0, 256) == inline as int,
        // 180° tangent (-256, 0): (ox - inline, oy - normal)
        spec_trunc_div((inline as int) * -256 - (normal as int) * 0, 256) == -(inline as int),
        spec_trunc_div((inline as int) * 0 + (normal as int) * -256, 256) == -(normal as int),
        // 270° tangent (0, -256): (ox + normal, oy - inline)
        spec_trunc_div((inline as int) * 0 - (normal as int) * -256, 256) == normal as int,
        spec_trunc_div((inline as int) * -256 + (normal as int) * 0, 256) == -(inline as int),
{
    assert(
        spec_trunc_div((inline as int) * 256, 256) == inline as int
            && spec_trunc_div((normal as int) * 256, 256) == normal as int
            && spec_trunc_div(-((inline as int) * 256), 256) == -(inline as int)
            && spec_trunc_div(-((normal as int) * 256), 256) == -(normal as int)
    ) by (nonlinear_arith);
}

/// Executable end-to-end composition check across all placement geometry kernels.
pub(crate) fn verified_placement_math_contracts(sx: i32, sy: i32, ex: i32, ey: i32) {
    let u0 = validate_unit_i32(256, 0);
    let u1 = validate_unit_i32(0, -256);
    let u2 = validate_unit_i32(i32::MIN, i32::MIN);
    assert(u0 && u1 && !u2);
    let d0 = validate_distance_bounds(Some(5), 10, 20);
    assert(d0.is_ok());
    let r0 = checked_range_u32(2, 5, 10);
    assert(r0 == Some((2usize, 5usize)));
    let s0 = integer_sqrt_u64(100);
    let s1 = rounded_sqrt_u64(10);
    let s2 = integer_sqrt_u128(144);
    let s3 = rounded_sqrt_u128(15);
    proof {
        assert(s0 == 10 && s1 == 3 && s2 == 12 && s3 == 4) by (nonlinear_arith)
            requires
                (s0 as int) * (s0 as int) <= 100 && 100 < ((s0 as int) + 1) * ((s0 as int) + 1),
                spec_is_rounded_sqrt(10, s1 as int),
                (s2 as int) * (s2 as int) <= 144 && 144 < ((s2 as int) + 1) * ((s2 as int) + 1),
                spec_is_rounded_sqrt(15, s3 as int),
        ;
    }
    assert(s0 == 10 && s1 == 3 && s2 == 12 && s3 == 4);

    if let Some((len, tx, ty)) = segment_metrics_i32(sx, sy, ex, ey) {
        assert(1 <= len && len <= i32::MAX);
        let unit_ok = validate_unit_i32(tx, ty);
        assert(unit_ok);
        let p0 = interpolate_i32(sx, sy, ex, ey, 0, len);
        let p1 = interpolate_i32(sx, sy, ex, ey, len, len);
        assert(p0 == Some((sx, sy)));
        assert(p1 == Some((ex, ey)));
    }
    let proj0 = project_offset_i32(10, 20, 256, 0, 5, -3);
    assert(proj0 == Some((15i32, 17i32)));
    let proj90 = project_offset_i32(10, 20, 0, 256, 5, -3);
    assert(proj90 == Some((13i32, 25i32)));
}

} // verus!
