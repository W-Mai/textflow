//! Verus verification crate root for pure `textflow` math micro-kernels.
//!
//! Invoked directly by:
//! `verus --crate-type=lib --edition=2021 proofs/verus/lib.rs --time`
//! Keeps `Cargo.toml` completely free of `vstd` dependencies while verifying
//! the exact production source files in place.
#![allow(unused)]

#[path = "../../src/unicode_math.rs"]
pub mod unicode_math;

#[path = "../../src/bidi_math.rs"]
pub mod bidi_math;

#[path = "../../src/shaping_math.rs"]
pub mod shaping_math;

#[path = "../../src/simple_math.rs"]
pub mod simple_math;

#[path = "../../src/placement_math.rs"]
pub mod placement_math;

#[path = "../../src/layout_math.rs"]
pub mod layout_math;

#[path = "../../src/workspace_math.rs"]
pub mod workspace_math;

pub mod buffer_spec;
