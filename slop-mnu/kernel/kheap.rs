//! Minimal kernel heap for loadable Linux drivers and the module loader.
//!
//! Page-granular bump+free allocator on top of the frame allocator: every
//! allocation occupies whole 4 KiB frames, with the byte length stored in an
//! 8-byte header so `kfree` needs no size argument. Single-page allocations
//! use one frame; larger requests use contiguous frames (direct map keeps
//! them contiguous virtually). A slab allocator for sub-page objects is
//! future work — correctness first, density later.
//!
//! All entry points are safe to call from module init/probe paths (they take
//! the same frame-allocator lock as the rest of the kernel; callers must not
//! hold that lock, which they never do through this API).
use crate::memory::{alloc_frame, free_frame};
use crate::arch::x86_64::phys::phys_to_virt;

pub const PAGE: usize = 4096;
const HDR: usize = 8;
pub const MAX_KMALLOC: usize = PAGE - HDR;

/* GFP flags (accepted and ignored: our pages are always sleepable). */
pub const GFP_KERNEL: u32 = 0;
pub const GFP_ATOMIC: u32 = 0;
pub const GFP_DMA: u32 = 0;
pub const GFP_DMA32: u32 = 0;

/* Allocate `size` bytes, page-granular. Returns null on OOM or oversize. */
pub fn kmalloc(size: usize) -> *mut u8 {
    if size == 0 {
        crate::println!("kheap: zero-size alloc");
        return core::ptr::null_mut();
    }
    if size <= MAX_KMALLOC {
        match alloc_frame() {
            Some(pa) => {
                let base = phys_to_virt(pa) as *mut u8;
                unsafe {
                    core::ptr::write_bytes(base, 0, PAGE);
                    *(base as *mut usize) = size;
                    base.add(HDR)
                }
            }
            None => {
                crate::println!("kheap: OOM single size={}", size);
                core::ptr::null_mut()
            }
        }
    } else {
        // Multi-page: contiguous frames (direct map => contiguous virt).
        use crate::memory::alloc_contiguous;
        let pages = (size + HDR + PAGE - 1) / PAGE;
        match alloc_contiguous(pages) {
            Some(pa) => {
                let base = phys_to_virt(pa) as *mut u8;
                unsafe {
                    core::ptr::write_bytes(base, 0, pages * PAGE);
                    *(base as *mut usize) = size;
                    base.add(HDR)
                }
            }
            None => {
                crate::println!("kheap: OOM multi size={} pages={}", size, pages);
                core::ptr::null_mut()
            }
        }
    }
}
pub fn kzalloc(size: usize) -> *mut u8 {
    // kmalloc already zeroes the whole page.
    kmalloc(size)
}

/* Allocate an array (n * size, checked for overflow), zeroed. */
pub fn kcalloc(n: usize, size: usize) -> *mut u8 {
    match n.checked_mul(size) {
        Some(total) => kzalloc(total),
        None => core::ptr::null_mut(),
    }
}

/* Duplicate a buffer. `src` is a kernel address. */
pub fn kmemdup(src: *const u8, len: usize) -> *mut u8 {
    if src.is_null() || len == 0 { return core::ptr::null_mut(); }
    let dst = kmalloc(len);
    if dst.is_null() { return dst; }
    unsafe { core::ptr::copy_nonoverlapping(src, dst, len); }
    dst
}

/* Free a pointer from kmalloc/kzalloc/kcalloc/kmemdup. Null is a no-op. */
pub fn kfree(ptr: *mut u8) {
    if ptr.is_null() { return; }
    let base = unsafe { ptr.sub(HDR) };
    let size = unsafe { core::ptr::read_volatile(base as *const usize) };
    let pages = (size + HDR + PAGE - 1) / PAGE;
    let mut pa = base as u64 - crate::arch::x86_64::phys::PHYS_BASE;
    for _ in 0..pages {
        let _ = free_frame(pa);
        pa += PAGE as u64;
    }
}

/* Usable size of an allocation (for krealloc decisions). */
pub fn ksize(ptr: *mut u8) -> usize {
    if ptr.is_null() { return 0; }
    let base = unsafe { ptr.sub(HDR) } as *const usize;
    unsafe { core::ptr::read_volatile(base) }
}
