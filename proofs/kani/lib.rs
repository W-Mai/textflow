use core::num::NonZeroUsize;

use super::TabStops;

#[kani::proof]
fn proof_tab_stops_uniform_and_advance() {
    assert_eq!(TabStops::uniform(0), TabStops::None);
    assert_eq!(TabStops::None.step(), None);
    let pen_none: usize = kani::any();
    assert_eq!(TabStops::None.advance_from(pen_none), None);

    // Unrestricted `step` constructor / `step()` / zero-step behavior across all `usize`.
    let any_step: usize = kani::any();
    let any_stops = TabStops::uniform(any_step);
    if any_step == 0 {
        assert_eq!(any_stops, TabStops::None);
        assert_eq!(any_stops.step(), None);
        assert_eq!(any_stops.advance_from(pen_none), None);
    } else {
        assert_eq!(any_stops.step().map(NonZeroUsize::get), Some(any_step));
    }

    // Bounded domain for exact modulo alignment & strict minimality (Verus proves
    // `tab_advance_usize` unboundedly across all 64-bit `usize`; parameterizing
    // `pen = q * step + r` avoids extra 64-bit SAT dividers in CBMC).
    let step: usize = kani::any();
    let q: usize = kani::any();
    let r: usize = kani::any();
    kani::assume((1..=64).contains(&step));
    kani::assume(q <= 64);
    kani::assume(r < step);
    let pen = q * step + r;

    let stops = TabStops::uniform(step);
    assert_eq!(stops.step().map(NonZeroUsize::get), Some(step));
    let adv = stops.advance_from(pen).unwrap();
    assert!(adv >= 1 && adv <= step);
    assert_eq!(adv, step - r);
    assert_eq!(pen + adv, (q + 1) * step);

    // Every intermediate offset `pen + mid` with `1 <= mid < adv` lies strictly
    // between consecutive multiples `q * step` and `(q + 1) * step`.
    if adv > 1 {
        let mid: usize = kani::any();
        kani::assume(mid >= 1 && mid < adv);
        let candidate = pen + mid;
        assert!(candidate > q * step && candidate < (q + 1) * step);
    }
}
