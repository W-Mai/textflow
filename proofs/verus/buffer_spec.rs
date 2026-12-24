//! Pure unbounded index-transition model for `SliceWriter<'a, T>` (`src/buffer.rs`).
//!
//! Proves capacity conservation, exact written-prefix retention, non-overwriting overflow
//! tracking, and in-bounds `last_mut` / `written_mut` / `finish` index transitions for
//! arbitrary unbounded sequences of `push` operations.

use vstd::prelude::*;

verus! {

pub struct SliceWriterState<T> {
    pub cap: nat,
    pub required: nat,
    pub written: Seq<T>,
}

pub open spec fn spec_min_nat(a: nat, b: nat) -> nat {
    if a <= b { a } else { b }
}

pub open spec fn spec_writer_new<T>(cap: nat) -> SliceWriterState<T> {
    SliceWriterState { cap, required: 0, written: Seq::empty() }
}

pub open spec fn spec_writer_push<T>(st: SliceWriterState<T>, value: T) -> SliceWriterState<T> {
    SliceWriterState {
        cap: st.cap,
        required: st.required + 1,
        written: if st.required < st.cap { st.written.push(value) } else { st.written },
    }
}

pub open spec fn spec_writer_push_all<T>(cap: nat, items: Seq<T>) -> SliceWriterState<T>
    decreases items.len(),
{
    if items.len() == 0 {
        spec_writer_new(cap)
    } else {
        spec_writer_push(spec_writer_push_all(cap, items.drop_last()), items.last())
    }
}

/// Exact index accessed by `SliceWriter::last_mut`: `Some(required - 1)` iff `1 <= required <= cap`.
pub open spec fn spec_writer_last_mut_index<T>(st: SliceWriterState<T>) -> Option<nat> {
    if st.required >= 1 && st.required <= st.cap {
        Some((st.required - 1) as nat)
    } else {
        None
    }
}

/// Exact slice length returned by `SliceWriter::written_mut`: `min(required, cap)`.
pub open spec fn spec_writer_written_len<T>(st: SliceWriterState<T>) -> nat {
    spec_min_nat(st.required, st.cap)
}

/// Exact outcome of `SliceWriter::finish`: `Ok(written)` when `required <= cap`, else `Err(required)`.
pub open spec fn spec_writer_finish<T>(st: SliceWriterState<T>) -> Result<Seq<T>, nat> {
    if st.required > st.cap {
        Err(st.required)
    } else {
        Ok(st.written)
    }
}

/// Unbounded induction over arbitrary `items: Seq<T>`:
/// - `required == items.len()`
/// - `written` is the exact prefix `items.subrange(0, min(items.len(), cap))`
/// - `written.len() == min(required, cap) <= cap`
/// - `finish` returns `Ok(items)` iff `items.len() <= cap`, and `Err(items.len())` otherwise.
pub proof fn lemma_slice_writer_unbounded_sequence<T>(cap: nat, items: Seq<T>)
    ensures
        ({
            let st = spec_writer_push_all(cap, items);
            let kept = spec_min_nat(items.len(), cap);
            &&& st.cap == cap
            &&& st.required == items.len()
            &&& st.written.len() == kept
            &&& st.written == items.subrange(0, kept as int)
            &&& (items.len() <= cap ==> spec_writer_finish(st) == Ok::<Seq<T>, nat>(items))
            &&& (items.len() > cap ==> spec_writer_finish(st) == Err::<Seq<T>, nat>(items.len()))
        }),
    decreases items.len(),
{
    if items.len() == 0 {
        let st = spec_writer_push_all(cap, items);
        assert(st.written =~= items.subrange(0, 0));
        assert(items =~= Seq::<T>::empty());
    } else {
        let prefix = items.drop_last();
        lemma_slice_writer_unbounded_sequence(cap, prefix);
        let prev = spec_writer_push_all(cap, prefix);
        let st = spec_writer_push(prev, items.last());
        let kept = spec_min_nat(items.len(), cap);
        if prev.required < cap {
            assert(st.written =~= items.subrange(0, kept as int));
            if items.len() <= cap {
                assert(st.written =~= items);
            }
        } else {
            assert(st.written =~= items.subrange(0, kept as int));
        }
    }
}

/// Overflow writes never mutate already-written slots, and `last_mut` is always strictly in bounds.
pub proof fn lemma_slice_writer_index_safety<T>(cap: nat, items: Seq<T>, extra: T)
    ensures
        ({
            let st = spec_writer_push_all(cap, items);
            let next = spec_writer_push(st, extra);
            &&& (st.required >= cap ==> next.written == st.written && next.required == st.required + 1)
            &&& (match spec_writer_last_mut_index(st) {
                Some(idx) => idx < st.written.len() && idx < cap,
                None => st.required == 0 || st.required > cap,
            })
            &&& spec_writer_written_len(st) == st.written.len()
            &&& spec_writer_written_len(st) <= cap
        }),
{
    lemma_slice_writer_unbounded_sequence(cap, items);
}

} // verus!
