//! Pure integer baseline-placement geometry kernels shared with Verus proofs.

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Fixed-point value representing a unit-length direction (`256 = 1.0`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const UNIT_SCALE: i32 = 1 << 8;

/// Allowed fixed-point magnitude tolerance around `UNIT_SCALE`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const UNIT_TOLERANCE: i32 = 2;

/// Pure error classification returned by [`validate_distance_bounds`].
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DistanceError {
    NonMonotonic { previous: i32, requested: i32 },
    OutOfRange { distance: i32, length: i32 },
}

/// Validates that `(x, y)` has fixed-point magnitude within `UNIT_SCALE ± UNIT_TOLERANCE`.
///
/// Uses `u64` magnitudes so `(i32::MIN, i32::MIN)` evaluates to `2^63 <= u64::MAX`
/// without signed `i64` overflow.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ({
                let xi = x as int;
                let yi = y as int;
                let mag = xi * xi + yi * yi;
                ret <==> (254 * 254 <= mag && mag <= 258 * 258)
            }),
))]
pub(crate) const fn validate_unit_i32(x: i32, y: i32) -> bool {
    let dx = if x >= 0 {
        x as u64
    } else {
        (-(x as i64)) as u64
    };
    let dy = if y >= 0 {
        y as u64
    } else {
        (-(y as i64)) as u64
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_placement_const_values();
        verus_proofs::lemma_abs_sq_sum_u64(x, y, dx, dy);
    }
    let magnitude = dx * dx + dy * dy;
    let min_side = (UNIT_SCALE - UNIT_TOLERANCE) as u64;
    let max_side = (UNIT_SCALE + UNIT_TOLERANCE) as u64;
    let minimum = min_side * min_side;
    let maximum = max_side * max_side;
    magnitude >= minimum && magnitude <= maximum
}

/// Validates monotonicity against `previous` and range bounds `0..=length`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            match ret {
                Ok(()) => {
                    0 <= distance && distance <= length
                        && match previous {
                            Some(prev) => distance >= prev,
                            None => true,
                        }
                },
                Err(DistanceError::NonMonotonic { previous: p, requested }) => {
                    previous == Some(p) && requested == distance && distance < p
                },
                Err(DistanceError::OutOfRange { distance: d, length: l }) => {
                    d == distance && l == length
                        && (match previous {
                            Some(prev) => distance >= prev,
                            None => true,
                        })
                        && (distance < 0 || distance > length)
                },
            },
))]
pub(crate) const fn validate_distance_bounds(
    previous: Option<i32>,
    distance: i32,
    length: i32,
) -> Result<(), DistanceError> {
    if let Some(prev) = previous {
        if distance < prev {
            return Err(DistanceError::NonMonotonic {
                previous: prev,
                requested: distance,
            });
        }
    }
    if distance < 0 || distance > length {
        return Err(DistanceError::OutOfRange { distance, length });
    }
    Ok(())
}

/// Validates a `u32` half-open index range against a slice length `len`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            match ret {
                Some((s, e)) => {
                    s as int == start as int
                        && e as int == end as int
                        && s <= e && e <= len
                },
                None => start > end || (end as int) > (len as int),
            },
))]
pub(crate) const fn checked_range_u32(start: u32, end: u32, len: usize) -> Option<(usize, usize)> {
    if start > end || (end as u64) > (len as u64) {
        return None;
    }
    Some((start as usize, end as usize))
}

/// Division-free bit-by-bit restoring integer square root returning `(floor(sqrt(v)), v - floor^2)`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ({
                let (root, rem) = ret;
                (root as int) * (root as int) + (rem as int) == value as int
                    && (value as int) < ((root as int) + 1) * ((root as int) + 1)
                    && (root as int) <= 0xFFFF_FFFFint
            }),
))]
const fn integer_sqrt_rem_u64(value: u64) -> (u64, u64) {
    if value == 0 {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(0int * 0int == 0 && 1int * 1int == 1);
        }
        return (0, 0);
    }
    let mut rem = value;
    let mut root: u64 = 0;
    let lz = value.leading_zeros();
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_sqrt_init_u64(value, lz);
    }
    let mut bit: u64 = 1u64 << ((63 - lz) & !1);
    while bit != 0 {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([verus_proofs::spec_sqrt_loop_inv_u64(value, rem, root, bit)]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(bit);
        #[cfg(verus_keep_ghost)]
        proof! {
            verus_proofs::lemma_sqrt_step_u64(value, rem, root, bit);
        }
        let trial = root + bit;
        if rem >= trial {
            rem -= trial;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_sqrt_root_bound_u64(value, root, rem);
    }
    (root, rem)
}

/// Division-free bit-by-bit restoring integer square root returning `(floor(sqrt(v)), v - floor^2)`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ({
                let (root, rem) = ret;
                (root as int) * (root as int) + (rem as int) == value as int
                    && (value as int) < ((root as int) + 1) * ((root as int) + 1)
                    && (root as int) <= 0xFFFF_FFFF_FFFF_FFFFint
            }),
))]
const fn integer_sqrt_rem_u128(value: u128) -> (u128, u128) {
    if value == 0 {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(0int * 0int == 0 && 1int * 1int == 1);
        }
        return (0, 0);
    }
    let mut rem = value;
    let mut root: u128 = 0;
    let lz = value.leading_zeros();
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_sqrt_init_u128(value, lz);
    }
    let mut bit: u128 = 1u128 << ((127 - lz) & !1);
    while bit != 0 {
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::invariant([verus_proofs::spec_sqrt_loop_inv_u128(value, rem, root, bit)]);
        #[cfg(verus_keep_ghost_body)]
        vstd::prelude::decreases(bit);
        #[cfg(verus_keep_ghost)]
        proof! {
            verus_proofs::lemma_sqrt_step_u128(value, rem, root, bit);
        }
        let trial = root + bit;
        if rem >= trial {
            rem -= trial;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_sqrt_root_bound_u128(value, root, rem);
    }
    (root, rem)
}

/// Division-free floor integer square root for `u64` (pure Verus/test verification entry).
#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            (ret as int) * (ret as int) <= value as int,
            (value as int) < ((ret as int) + 1) * ((ret as int) + 1),
))]
pub(crate) const fn integer_sqrt_u64(value: u64) -> u64 {
    integer_sqrt_rem_u64(value).0
}

/// Division-free floor integer square root for `u128` (pure Verus/test verification entry).
#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            (ret as int) * (ret as int) <= value as int,
            (value as int) < ((ret as int) + 1) * ((ret as int) + 1),
))]
pub(crate) const fn integer_sqrt_u128(value: u128) -> u128 {
    integer_sqrt_rem_u128(value).0
}

/// Division-free rounded integer square root for `u64` (exact tie-to-floor, overflow-free for all `u64`).
///
/// Since `lower = value - floor^2` and `upper = (floor + 1)^2 - value = 2*floor + 1 - lower`,
/// `upper < lower` holds iff `2*floor + 1 < 2*lower`, i.e., `lower > floor`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            verus_proofs::spec_is_rounded_sqrt(value as int, ret as int),
            ret <= 0x1_0000_0000u64,
))]
pub(crate) const fn rounded_sqrt_u64(value: u64) -> u64 {
    let (floor, rem) = integer_sqrt_rem_u64(value);
    let rounded = if rem > floor { floor + 1 } else { floor };
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_rounded_sqrt_exact(value as int, floor as int, rem as int, rounded as int);
    }
    rounded
}

/// Division-free rounded integer square root for `u128` (exact tie-to-floor, overflow-free for all `u128`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            verus_proofs::spec_is_rounded_sqrt(value as int, ret as int),
            ret <= 0x1_0000_0000_0000_0000u128,
))]
pub(crate) const fn rounded_sqrt_u128(value: u128) -> u128 {
    let (floor, rem) = integer_sqrt_rem_u128(value);
    let rounded = if rem > floor { floor + 1 } else { floor };
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_rounded_sqrt_exact(value as int, floor as int, rem as int, rounded as int);
    }
    rounded
}

/// Computes `(length, tx, ty)` for the segment `(sx, sy) -> (ex, ey)`.
///
/// Returns `None` for zero-length segments or segments whose Euclidean length exceeds `i32::MAX`.
/// Uses pure `u64`/`i64` arithmetic and division-free square roots (zero `__udivti3`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            match ret {
                Some((length, tx, ty)) => {
                    let dx = (ex as int) - (sx as int);
                    let dy = (ey as int) - (sy as int);
                    let sq = dx * dx + dy * dy;
                    let mag = (tx as int) * (tx as int) + (ty as int) * (ty as int);
                    1 <= length && length <= i32::MAX
                        && verus_proofs::spec_is_rounded_sqrt(sq, length as int)
                        && -256 <= tx && tx <= 256
                        && -256 <= ty && ty <= 256
                        && 254 * 254 <= mag && mag <= 258 * 258
                },
                None => {
                    let dx = (ex as int) - (sx as int);
                    let dy = (ey as int) - (sy as int);
                    let max_sq = (i32::MAX as int) * (i32::MAX as int);
                    (dx == 0 && dy == 0) || dx * dx + dy * dy > max_sq
                },
            },
))]
pub(crate) const fn segment_metrics_i32(
    sx: i32,
    sy: i32,
    ex: i32,
    ey: i32,
) -> Option<(i32, i32, i32)> {
    let dx = (ex as i64) - (sx as i64);
    let dy = (ey as i64) - (sy as i64);
    if dx == 0 && dy == 0 {
        return None;
    }
    let dx_abs = if dx >= 0 { dx as u64 } else { (-dx) as u64 };
    let dy_abs = if dy >= 0 { dy as u64 } else { (-dy) as u64 };
    let max_coord = i32::MAX as u64;
    if dx_abs > max_coord || dy_abs > max_coord {
        #[cfg(verus_keep_ghost)]
        proof! {
            verus_proofs::lemma_coord_exceeds_max_sq(dx, dy, dx_abs, dy_abs);
        }
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_placement_const_values();
        verus_proofs::lemma_segment_sq_no_overflow(dx, dy, dx_abs, dy_abs);
    }
    let squared = dx_abs * dx_abs + dy_abs * dy_abs;
    let max_squared = max_coord * max_coord;
    if squared > max_squared {
        return None;
    }
    let length = rounded_sqrt_u64(squared);
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_segment_shift_bounds(squared);
    }
    let scaled_length = if squared < (1u64 << 48) {
        rounded_sqrt_u64(squared << 16)
    } else {
        let scaled_u128 = rounded_sqrt_u128((squared as u128) << 16);
        #[cfg(verus_keep_ghost)]
        proof! {
            verus_proofs::lemma_scaled_length_fits_u64(squared, scaled_u128);
        }
        scaled_u128 as u64
    };
    let scale_sq = (UNIT_SCALE as i64) * (UNIT_SCALE as i64);
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_segment_tangent_pre(dx, dy, dx_abs, dy_abs, squared, length, scaled_length);
    }
    let denom = scaled_length as i64;
    let tx = (dx * scale_sq) / denom;
    let ty = (dy * scale_sq) / denom;
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_segment_tangent_unit_bounds(
            dx,
            dy,
            dx_abs,
            dy_abs,
            squared,
            scaled_length,
            tx,
            ty,
        );
    }
    if length > i32::MAX as u64
        || tx < i32::MIN as i64
        || tx > i32::MAX as i64
        || ty < i32::MIN as i64
        || ty > i32::MAX as i64
    {
        return None;
    }
    Some((length as i32, tx as i32, ty as i32))
}

/// Linearly interpolates `(sx, sy) -> (ex, ey)` at `distance / length` using overflow-free `i64`.
///
/// For any `sx, ex: i32` and `0 <= distance < length <= i32::MAX`,
/// `|ex - sx| * distance <= (2^32 - 1) * (2^31 - 2) < 2^63 - 1 = i64::MAX`,
/// and the interpolated coordinate stays within `[min(sx, ex), max(sx, ex)]`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            match ret {
                Some((x, y)) => {
                    length > 0 && 0 <= distance && distance <= length
                        && (distance == 0 ==> x == sx && y == sy)
                        && (distance == length ==> x == ex && y == ey)
                        && (sx <= ex ==> sx <= x && x <= ex)
                        && (ex <= sx ==> ex <= x && x <= sx)
                        && (sy <= ey ==> sy <= y && y <= ey)
                        && (ey <= sy ==> ey <= y && y <= sy)
                },
                None => length <= 0 || distance < 0 || distance > length,
            },
))]
pub(crate) const fn interpolate_i32(
    sx: i32,
    sy: i32,
    ex: i32,
    ey: i32,
    distance: i32,
    length: i32,
) -> Option<(i32, i32)> {
    if length <= 0 || distance < 0 || distance > length {
        return None;
    }
    if distance == length {
        return Some((ex, ey));
    }
    let dist = distance as i64;
    let len = length as i64;
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_interpolate_axis_bounds(sx, ex, distance, length);
        verus_proofs::lemma_interpolate_axis_bounds(sy, ey, distance, length);
    }
    let x = (sx as i64) + ((ex as i64) - (sx as i64)) * dist / len;
    let y = (sy as i64) + ((ey as i64) - (sy as i64)) * dist / len;
    if x < i32::MIN as i64 || x > i32::MAX as i64 || y < i32::MIN as i64 || y > i32::MAX as i64 {
        return None;
    }
    Some((x as i32, y as i32))
}

/// Projects `(inline, normal)` along fixed-point tangent `(tx, ty)` from `(ox, oy)`.
///
/// Uses checked `i64` arithmetic without `i128`: if `inline*tx - normal*ty` or
/// `inline*ty + normal*tx` overflows `i64` (`>= 2^63`), then dividing by `UNIT_SCALE` (`256`)
/// still yields magnitude `>= 2^55`, which always overflows `i32` after adding `ox`/`oy`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ret =>
        ensures
            ({
                let ex_dx = (inline as int) * (tx as int) - (normal as int) * (ty as int);
                let ex_dy = (inline as int) * (ty as int) + (normal as int) * (tx as int);
                let ex_x = (ox as int) + verus_proofs::spec_trunc_div(ex_dx, 256);
                let ex_y = (oy as int) + verus_proofs::spec_trunc_div(ex_dy, 256);
                match ret {
                    Some((x, y)) => {
                        x as int == ex_x && y as int == ex_y
                            && i32::MIN as int <= ex_x && ex_x <= i32::MAX as int
                            && i32::MIN as int <= ex_y && ex_y <= i32::MAX as int
                    },
                    None => {
                        ex_x < i32::MIN as int || ex_x > i32::MAX as int
                            || ex_y < i32::MIN as int || ex_y > i32::MAX as int
                    },
                }
            }),
))]
pub(crate) const fn project_offset_i32(
    ox: i32,
    oy: i32,
    tx: i32,
    ty: i32,
    inline: i32,
    normal: i32,
) -> Option<(i32, i32)> {
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_placement_const_values();
        verus_proofs::lemma_i32_mul_fits_i64(inline, tx);
        verus_proofs::lemma_i32_mul_fits_i64(normal, ty);
        verus_proofs::lemma_i32_mul_fits_i64(inline, ty);
        verus_proofs::lemma_i32_mul_fits_i64(normal, tx);
    }
    let Some(dx_scaled) = (inline as i64 * tx as i64).checked_sub(normal as i64 * ty as i64) else {
        #[cfg(verus_keep_ghost)]
        proof! {
            verus_proofs::lemma_i64_overflow_implies_div256_oob(
                ox,
                (inline as int) * (tx as int) - (normal as int) * (ty as int),
            );
        }
        return None;
    };
    let Some(dy_scaled) = (inline as i64 * ty as i64).checked_add(normal as i64 * tx as i64) else {
        #[cfg(verus_keep_ghost)]
        proof! {
            verus_proofs::lemma_i64_overflow_implies_div256_oob(
                oy,
                (inline as int) * (ty as int) + (normal as int) * (tx as int),
            );
        }
        return None;
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        verus_proofs::lemma_project_div256_no_overflow(ox, dx_scaled);
        verus_proofs::lemma_project_div256_no_overflow(oy, dy_scaled);
    }
    let x = (ox as i64) + dx_scaled / (UNIT_SCALE as i64);
    let y = (oy as i64) + dy_scaled / (UNIT_SCALE as i64);
    if x < i32::MIN as i64 || x > i32::MAX as i64 || y < i32::MIN as i64 || y > i32::MAX as i64 {
        return None;
    }
    Some((x as i32, y as i32))
}

#[cfg(verus_keep_ghost)]
#[path = "../proofs/verus/placement_math.rs"]
mod verus_proofs;
