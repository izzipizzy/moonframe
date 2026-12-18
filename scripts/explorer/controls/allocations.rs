//! Offline release probe. Copy only into an isolated build of moonframe-core.
//! Counts successful Rust allocation requests on the calling thread.
//! No logging, heap work or locks inside the allocator.
#![allow(unsafe_code)]

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

#[derive(Clone, Copy, Default)]
pub struct Counts {
    pub alloc: usize,
    pub realloc: usize,
    pub bytes: usize,
}

impl Counts {
    fn add(self, next: Self) -> Self {
        Self {
            alloc: self.alloc.saturating_add(next.alloc),
            realloc: self.realloc.saturating_add(next.realloc),
            bytes: self.bytes.saturating_add(next.bytes),
        }
    }

    pub fn since(self, start: Self) -> Self {
        Self {
            alloc: self.alloc.saturating_sub(start.alloc),
            realloc: self.realloc.saturating_sub(start.realloc),
            bytes: self.bytes.saturating_sub(start.bytes),
        }
    }
}

const EMPTY: Counts = Counts {
    alloc: 0,
    realloc: 0,
    bytes: 0,
};
thread_local! {
    static TOTAL: Cell<Counts> = const { Cell::new(EMPTY) };
    static CHILDREN: Cell<Counts> = const { Cell::new(EMPTY) };
}

pub fn total() -> Counts {
    TOTAL.get()
}

pub fn children() -> Counts {
    CHILDREN.get()
}

pub(crate) fn converted(start: Counts) {
    CHILDREN.set(children().add(total().since(start)));
}

fn record(ptr: *mut u8, bytes: usize, resized: bool) -> *mut u8 {
    if !ptr.is_null() {
        let event = Counts {
            alloc: usize::from(!resized),
            realloc: usize::from(resized),
            bytes,
        };
        let _ = TOTAL.try_with(|cell| cell.set(cell.get().add(event)));
    }
    ptr
}

#[global_allocator]
static METER: Meter = Meter;
struct Meter;

// SAFETY: All operations forward the caller's original arguments unchanged
// to System. No pointer is dereferenced or retained by the counter.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Same layout and allocation contract as the caller.
        record(unsafe { System.alloc(layout) }, layout.size(), false)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Same layout, including the zero-fill requirement.
        record(unsafe { System.alloc_zeroed(layout) }, layout.size(), false)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: ptr came from System with this layout.
        record(unsafe { System.realloc(ptr, layout, size) }, size, true)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: The original pointer and matching layout go back to System.
        unsafe { System.dealloc(ptr, layout) }
    }
}
