#[path = "../support/alloc_track.rs"]
mod alloc_track;

#[global_allocator]
static ALLOCATOR: alloc_track::TrackingAllocator = alloc_track::TrackingAllocator;

mod bounded_alloc;
