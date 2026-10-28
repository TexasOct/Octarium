//! Process-local requested-byte accounting. Only this diagnostic executable
//! installs an allocator; the application and workspace crates are unchanged.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicI64, AtomicU64, Ordering::Relaxed},
    time::Duration,
};

use serde_json::{Value, json};

struct Counting;

static ALLOCATED: AtomicU64 = AtomicU64::new(0);
static FREED: AtomicU64 = AtomicU64::new(0);
static ALLOCS: AtomicU64 = AtomicU64::new(0);
static DEALLOCS: AtomicU64 = AtomicU64::new(0);
static LIVE_BYTES: AtomicI64 = AtomicI64::new(0);
static LIVE_BLOCKS: AtomicI64 = AtomicI64::new(0);

fn allocated(size: usize) {
    ALLOCATED.fetch_add(size as u64, Relaxed);
    ALLOCS.fetch_add(1, Relaxed);
    LIVE_BYTES.fetch_add(size as i64, Relaxed);
    LIVE_BLOCKS.fetch_add(1, Relaxed);
}
fn freed(size: usize) {
    FREED.fetch_add(size as u64, Relaxed);
    DEALLOCS.fetch_add(1, Relaxed);
    LIVE_BYTES.fetch_sub(size as i64, Relaxed);
    LIVE_BLOCKS.fetch_sub(1, Relaxed);
}

// SAFETY: each operation forwards the exact layout/pointer contract to System.
// Counters allocate nothing. A successful realloc is accounted as freeing the
// old logical allocation and allocating the new one; failure leaves it intact.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            allocated(layout.size());
        }
        pointer
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc_zeroed(layout) };
        if !pointer.is_null() {
            allocated(layout.size());
        }
        pointer
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) };
        freed(layout.size());
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let result = unsafe { System.realloc(pointer, layout, size) };
        if !result.is_null() {
            freed(layout.size());
            allocated(size);
        }
        result
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

pub struct Counters {
    allocated: u64,
    freed: u64,
    allocations: u64,
    deallocations: u64,
    pub live_bytes: i64,
    pub live_blocks: i64,
}
impl Counters {
    pub fn capture() -> Self {
        Self {
            allocated: ALLOCATED.load(Relaxed),
            freed: FREED.load(Relaxed),
            allocations: ALLOCS.load(Relaxed),
            deallocations: DEALLOCS.load(Relaxed),
            live_bytes: LIVE_BYTES.load(Relaxed),
            live_blocks: LIVE_BLOCKS.load(Relaxed),
        }
    }
    pub fn delta(&self, before: &Self, elapsed: Duration) -> Metrics {
        Metrics {
            allocated_bytes: self.allocated - before.allocated,
            freed_bytes: self.freed - before.freed,
            allocation_operations: self.allocations - before.allocations,
            deallocation_operations: self.deallocations - before.deallocations,
            live_bytes_delta: self.live_bytes - before.live_bytes,
            live_blocks_delta: self.live_blocks - before.live_blocks,
            elapsed_ns: elapsed.as_nanos() as u64,
        }
    }
}

pub struct Metrics {
    allocated_bytes: u64,
    freed_bytes: u64,
    allocation_operations: u64,
    deallocation_operations: u64,
    live_bytes_delta: i64,
    live_blocks_delta: i64,
    elapsed_ns: u64,
}
impl Metrics {
    pub fn json(&self) -> Value {
        json!({
            "allocated_bytes": self.allocated_bytes,
            "freed_bytes": self.freed_bytes,
            "allocation_operations": self.allocation_operations,
            "deallocation_operations": self.deallocation_operations,
            "live_bytes_delta": self.live_bytes_delta,
            "live_blocks_delta": self.live_blocks_delta,
            "elapsed_ns": self.elapsed_ns
        })
    }
}

pub fn self_check() {
    let before = Counters::capture();
    let original = Layout::from_size_align(1_024, 8).unwrap();
    let pointer = unsafe { std::alloc::alloc_zeroed(original) };
    assert!(!pointer.is_null());
    let allocated = Counters::capture();
    assert_eq!(allocated.live_bytes - before.live_bytes, 1_024);
    assert_eq!(allocated.live_blocks - before.live_blocks, 1);
    let pointer = unsafe { std::alloc::realloc(pointer, original, 2_048) };
    assert!(!pointer.is_null());
    let resized = Counters::capture();
    assert_eq!(resized.live_bytes - before.live_bytes, 2_048);
    assert_eq!(resized.live_blocks - before.live_blocks, 1);
    unsafe { std::alloc::dealloc(pointer, Layout::from_size_align(2_048, 8).unwrap()) };
    let after = Counters::capture();
    assert_eq!(after.live_bytes, before.live_bytes);
    assert_eq!(after.live_blocks, before.live_blocks);
    assert_eq!(after.allocated - before.allocated, 3_072);
    assert_eq!(after.freed - before.freed, 3_072);
    assert_eq!(after.allocations - before.allocations, 2);
    assert_eq!(after.deallocations - before.deallocations, 2);
}
