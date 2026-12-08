//! Global allocator adapter used only by the `measure-memory` executable.
//!
//! This module delegates every memory operation directly to `System`; the
//! accounting state records logical events and never manages allocation
//! storage itself.

use std::alloc::{GlobalAlloc, Layout, System};

use functone_model_layout_measure::AllocationAccounting;

// The adapter only supports Targets whose pointer-sized allocation sizes fit
// in the u64 accounting API. This covers the configured 32-bit and 64-bit
// measurement Targets.
const _: () = assert!(usize::BITS <= u64::BITS);

/// `System` performs all storage operations. `AllocationAccounting` contains
/// only atomics, and its event methods neither access allocation memory nor
/// allocate, panic, log, or unwind. Each operation preserves the caller's
/// pointer and layout contracts by forwarding them unchanged to `System`.
pub(super) struct CountingAllocator {
    accounting: AllocationAccounting,
}

impl CountingAllocator {
    pub(super) const fn new() -> Self {
        Self {
            accounting: AllocationAccounting::new(),
        }
    }

    pub(super) fn accounting(&self) -> &AllocationAccounting {
        &self.accounting
    }
}

// SAFETY: All allocation, reallocation, and deallocation operations are
// forwarded exactly once to `System` with the original arguments and the
// returned pointer is passed through unchanged. The accounting field is
// thread-safe atomic state, and its event paths do not unwind or access user
// allocation memory. This preserves GlobalAlloc's safety contract without
// implementing storage management here.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: The GlobalAlloc caller must provide a non-zero valid Layout.
        // We preserve it unchanged and delegate once to System, which returns
        // either a valid allocation pointer or null.
        let ptr = unsafe { System.alloc(layout) };

        if ptr.is_null() {
            self.accounting.record_alloc_failure();
        } else {
            self.accounting.record_alloc_success(layout.size() as u64);
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: The GlobalAlloc caller must provide a non-zero valid Layout.
        // We preserve it unchanged and delegate zero-initialization to System.
        let ptr = unsafe { System.alloc_zeroed(layout) };

        if ptr.is_null() {
            self.accounting.record_alloc_zeroed_failure();
        } else {
            self.accounting
                .record_alloc_zeroed_success(layout.size() as u64);
        }
        ptr
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: The GlobalAlloc caller must provide a live allocation from
        // this allocator, its original Layout, and a non-zero new size whose
        // aligned size does not exceed isize::MAX. Those exact arguments are
        // forwarded to System without touching ptr.
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };

        if new_ptr.is_null() {
            self.accounting.record_realloc_failure();
        } else {
            self.accounting
                .record_realloc_success(layout.size() as u64, new_size as u64);
        }
        new_ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        self.accounting.record_dealloc(layout.size() as u64);

        // SAFETY: The GlobalAlloc caller must provide a live pointer allocated
        // by this allocator and its original Layout. Both are forwarded to
        // System unchanged, which owns the actual deallocation.
        unsafe { System.dealloc(ptr, layout) };
    }
}

#[global_allocator]
pub(super) static GLOBAL: CountingAllocator = CountingAllocator::new();
