//! Thread-local allocation tracking for bounded-memory integration tests.
//!
//! This module contains the single canonical `impl GlobalAlloc` in the repository.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

std::thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

/// Process-wide `GlobalAlloc` forwarding to [`System`] with thread-local counting.
pub struct TrackingAllocator;

#[inline]
fn record_allocation() {
    let _ = COUNTING.try_with(|enabled| {
        if enabled.get() {
            let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        }
    });
}

unsafe impl GlobalAlloc for TrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: `layout` is forwarded unchanged to the system allocator.
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            record_allocation();
        }
        pointer
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: `layout` is forwarded unchanged to the system allocator.
        let pointer = unsafe { System.alloc_zeroed(layout) };
        if !pointer.is_null() {
            record_allocation();
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: `pointer` and `layout` came from this allocator's system delegate.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: `pointer` and `layout` came from this allocator's system delegate.
        let resized = unsafe { System.realloc(pointer, layout, new_size) };
        if !resized.is_null() {
            record_allocation();
        }
        resized
    }
}

struct RestoreCounting(bool);

impl Drop for RestoreCounting {
    fn drop(&mut self) {
        let _ = COUNTING.try_with(|enabled| enabled.set(self.0));
    }
}

/// Runs `f` on the current thread and returns `(result, allocation_count)`.
///
/// Counting state is restored even if `f` panics.
pub fn count_allocations<R>(f: impl FnOnce() -> R) -> (R, usize) {
    ALLOCATIONS.with(|count| count.set(0));
    let previous = COUNTING.with(|enabled| enabled.replace(true));
    let guard = RestoreCounting(previous);
    let result = f();
    drop(guard);
    (result, ALLOCATIONS.with(Cell::get))
}
