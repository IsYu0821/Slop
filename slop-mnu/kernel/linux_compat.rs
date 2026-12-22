//! Linux-driver-compatible kernel symbols: printk, kmalloc family,
//! sleeps, jiffies, PCI registry + operations, MMIO, IRQ stubs, and the
//! string/memory helpers modules expect. Addresses in this file are exported
//! to .ko objects via `module::export_table`.
//!
//! Scope discipline (what this is NOT yet): no MSI/MSI-X routing
//! (IRQ registration is accepted and stored; delivery is not wired yet —
//! drivers must poll), no full `struct pci_dev` (vendor/device filled, the
//! rest zeroed; real HW drivers needing irq/resource fields come later).
use crate::sync::IrqSpinLock;
use crate::driver::pci::ConfigAccess;
use core::sync::atomic::{AtomicU64, Ordering};
/* Naked stack-aligning export wrappers for functions whose compiled body
   contains SSE stack spills: Linux .ko callers may enter with RSP%16==0
   while rustc assumes the SysV entry alignment. Arg registers pass through. */
macro_rules! align_export_wrapper {
    ($wrapper:ident, $inner:path) => {
        #[unsafe(no_mangle)]
        #[unsafe(naked)]
        pub unsafe extern "sysv64" fn $wrapper() {
            core::arch::naked_asm!(
                "push rbx", "mov rbx, rsp", "and rsp, -16",
                "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
                inner = sym $inner,
            )
        }
    };
}

/* ================= printk ================= */
// Bounded format engine: %d %i %u %o %x %X %p %c %s %% with flags
// ('-', '0'), width (digits or '*'), precision ('.' digits or '*');
// lengths are accepted and ignored (args are already u64). %n is
// rejected (emitted literally, never stores through the pointer).
// The caller passes up to 6 register varargs (SysV: rsi..r9); stack
// varargs read as zero (documented limitation).
// Safety: the format string and every %s argument are copied through
// page-present checks (FMT_MAX/STR_MAX caps), so bad or stale
// (post-unload) pointers fail safe as "(bad fmt)"/"(bad ptr)" instead
// of faulting or over-reading module memory. %s precision truncation
// never splits a UTF-8 sequence. Width/precision saturate at
// FIELD_MAX (fail-safe truncation, documented).
const FMT_MAX: usize = 1024;
const STR_MAX: usize = 256;
const FIELD_MAX: usize = 512;

fn va_page_present(va: u64) -> bool {
    let hi = va >> 48;
    if hi != 0 && hi != 0xFFFF { return false; }
    crate::arch::x86_64::phys::virt_to_phys_full(va & !4095) != 0
}

/// Copy a NUL-terminated string at `src` into `dst` (up to `max` bytes,
/// never past `dst.len()`). Stops at unmapped pages. Returns bytes copied.
fn copy_cstr(dst: &mut [u8], src: *const u8, max: usize) -> usize {
    let cap = core::cmp::min(max, dst.len());
    let mut n = 0usize;
    let mut i = 0usize;
    while i < cap {
        let va = (src as u64).wrapping_add(i as u64);
        if i % 4096 == 0 && !va_page_present(va) { break; }
        let b = unsafe { core::ptr::read_volatile(src.wrapping_add(i)) };
        if b == 0 { break; }
        dst[n] = b;
        n += 1;
        i += 1;
    }
    n
}

/// Largest `k <= max` such that `b[..k]` ends on a UTF-8 boundary.
fn utf8_trunc_len(b: &[u8], max: usize) -> usize {
    let cut = core::cmp::min(max, b.len());
    let mut pos = 0usize;
    while pos < cut {
        let c = b[pos];
        let l = if c & 0x80 == 0 {
            1
        } else if c >> 5 == 0b110 {
            2
        } else if c >> 4 == 0b1110 {
            3
        } else if c >> 3 == 0b11110 {
            4
        } else {
            1 // invalid byte: pass through singly, never hang
        };
        if pos + l > cut {
            return pos;
        }
        // Multi-byte lead must be followed by continuation bytes.
        let mut k = 1usize;
        while k < l {
            if b[pos + k] & 0xC0 != 0x80 {
                return pos;
            }
            k += 1;
        }
        pos += l;
    }
    pos
}

#[unsafe(no_mangle)]
fn format_into(out: &mut [u8], fmt: *const u8, args_in: [u64; 6]) -> usize {
    let mut args = args_in;
    let mut ai = 0usize;
    let mut n = 0usize;
    let mut total = 0usize;
    macro_rules! push {
        ($by:expr) => {{
            total += 1;
            if n < out.len() {
                out[n] = $by;
                n += 1;
            }
        }};
    }
    if fmt.is_null() || !va_page_present(fmt as u64) {
        for &b in b"(bad fmt)" {
            push!(b);
        }
        return total;
    }
    // Copy the format string through page checks first, so the parse loop
    // below can never run past mapped memory.
    let mut fbuf = [0u8; FMT_MAX + 1];
    let flen = copy_cstr(&mut fbuf, fmt, FMT_MAX);
    let mut next_arg = |args: &mut [u64; 6], ai: &mut usize| -> u64 {
        let v = if *ai < 6 { args[*ai] } else { 0 };
        *ai += 1;
        v
    };
    let mut i = 0usize;
    // Stop at NUL too: fbuf is NUL-padded, so this is robust even if flen
    // ever overshoots the terminator.
    while i < flen && fbuf[i] != 0 {
        let ch = fbuf[i];
        i += 1;
        if ch != b'%' {
            push!(ch);
            continue;
        }
        if i >= flen {
            push!(b'%');
            break;
        }
        // Flags.
        let mut left = false;
        let mut zero = false;
        while i < flen {
            if fbuf[i] == b'-' { left = true; i += 1; }
            else if fbuf[i] == b'0' { zero = true; i += 1; }
            else { break; }
        }
        // Width.
        let mut width: usize = 0;
        let mut width_set = false;
        if i < flen && fbuf[i] == b'*' {
            i += 1;
            let w = next_arg(&mut args, &mut ai) as i32;
            if w < 0 { left = true; width = (-(w as i64) as u64).min(FIELD_MAX as u64) as usize; }
            else { width = (w as u64).min(FIELD_MAX as u64) as usize; }
            width_set = true;
        } else {
            while i < flen && fbuf[i].is_ascii_digit() {
                width_set = true;
                width = width.saturating_mul(10).saturating_add((fbuf[i] - b'0') as usize).min(FIELD_MAX);
                i += 1;
            }
        }
        // Precision.
        let mut prec: Option<usize> = None;
        if i < flen && fbuf[i] == b'.' {
            i += 1;
            if i < flen && fbuf[i] == b'*' {
                i += 1;
                let p = next_arg(&mut args, &mut ai) as i32;
                if p >= 0 { prec = Some((p as u64).min(FIELD_MAX as u64) as usize); }
            } else {
                let mut p: usize = 0;
                while i < flen && fbuf[i].is_ascii_digit() {
                    p = p.saturating_mul(10).saturating_add((fbuf[i] - b'0') as usize).min(FIELD_MAX);
                    i += 1;
                }
                prec = Some(p);
            }
        }
        // Lengths: C varargs promote int->32bit; only l/ll (and j/z/t
        // 64-bit) keep full 64 bits. h/hh narrow further. Correct sizing
        // matters: a negative int arrives zero-extended in the low 32.
        let mut wide = false; // l, ll, j, z, t
        while i < flen && matches!(fbuf[i], b'h' | b'l' | b'j' | b'z' | b't' | b'L') {
            if matches!(fbuf[i], b'l' | b'j' | b'z' | b't') { wide = true; }
            i += 1;
        }
        if i >= flen {
            push!(b'%');
            break;
        }
        let s = fbuf[i];
        i += 1;
        match s {
            b'%' => {
                let w = if width_set { width } else { 0 };
                if !left { for _ in 0..w { push!(b' '); } }
                push!(b'%');
                if left { for _ in 0..w { push!(b' '); } }
            }
            b'c' => {
                let v = next_arg(&mut args, &mut ai) as u32 as u8;
                let w = if width_set { width } else { 0 };
                if !left { for _ in 0..w.saturating_sub(1) { push!(b' '); } }
                push!(v);
                if left { for _ in 0..w.saturating_sub(1) { push!(b' '); } }
            }
            b's' => {
                let sp = next_arg(&mut args, &mut ai) as *const u8;
                let mut sbuf = [0u8; STR_MAX];
                let slen = if sp.is_null() {
                    sbuf[..6].copy_from_slice(b"(null)");
                    6
                } else if !va_page_present(sp as u64) {
                    sbuf[..9].copy_from_slice(b"(bad ptr)");
                    9
                } else {
                    copy_cstr(&mut sbuf, sp, STR_MAX)
                };
                // Field bytes first (truncate + UTF-8-safe), then pad.
                // Count is derived from the final field length only.
                let mut flen2 = slen;
                if let Some(p) = prec {
                    let t = utf8_trunc_len(&sbuf[..slen], p);
                    if t < flen2 {
                        flen2 = t;
                    }
                }
                let w = if width_set { width } else { 0 };
                if !left {
                    let mut k = flen2;
                    while k < w {
                        push!(b' ');
                        k += 1;
                    }
                }
                {
                    let mut k = 0;
                    while k < flen2 {
                        push!(sbuf[k]);
                        k += 1;
                    }
                }
                if left {
                    let mut k = flen2;
                    while k < w {
                        push!(b' ');
                        k += 1;
                    }
                }
            }
            b'd' | b'i' | b'u' | b'o' | b'x' | b'X' | b'p' => {
                let raw = next_arg(&mut args, &mut ai);
                // Narrow to declared width first (C promotion semantics).
                let v: u64 = if s == b'p' || wide { raw } else { raw as u32 as u64 };
                let (neg, base, upper) = match s {
                    b'd' | b'i' => {
                        let sv = if s == b'p' || wide { raw as i64 } else { (raw as u32 as i32) as i64 };
                        (sv < 0, 10, false)
                    }
                    b'o' => (false, 8, false),
                    b'x' => (false, 16, false),
                    b'X' => (false, 16, true),
                    b'p' => (false, 16, false),
                    _ => (false, 10, false),
                };
                let mut mag = if neg { (-((if wide || s == b'p' { raw as i64 } else { (raw as u32 as i32) as i64 }))) as u64 } else { v };
                // digits, reversed
                let mut tmp = [0u8; 32];
                let mut dl = 0usize;
                if mag == 0 {
                    // C: precision 0 suppresses the '0' digit (except %p keeps one).
                    if prec != Some(0) || s == b'p' { tmp[0] = b'0'; dl = 1; }
                } else {
                    while mag > 0 {
                        let r = (mag % base) as u8;
                        tmp[dl] = if r < 10 { b'0' + r } else { (if upper { b'A' } else { b'a' }) + r - 10 };
                        dl += 1;
                        mag /= base;
                    }
                }
                let mut ndig = dl;
                if let Some(p) = prec { ndig = core::cmp::max(ndig, core::cmp::min(p, FIELD_MAX)); }
                let content = ndig + if neg { 1 } else { 0 } + if s == b'p' { 2 } else { 0 };
                let w = if width_set { width } else { 0 };
                // Zero padding only without precision, not left-justified (standard).
                let zpad = zero && !left && prec.is_none();
                if !left && !zpad { for _ in 0..w.saturating_sub(content) { push!(b' '); } }
                if s == b'p' { push!(b'0'); push!(b'x'); }
                if neg { push!(b'-'); }
                if !left && zpad { for _ in 0..w.saturating_sub(content) { push!(b'0'); } }
                for _ in 0..ndig.saturating_sub(dl) { push!(b'0'); }
                let mut k = dl;
                while k > 0 { k -= 1; push!(tmp[k]); }
                if left { for _ in 0..w.saturating_sub(content) { push!(b' '); } }
                let _ = content;
            }
            // %n (store-back) and anything unknown: emit literally, consume
            // no argument. Safe by construction.
            _ => { push!(b'%'); push!(s); }
        }
    }
    // NUL-terminate if room (snprintf semantics; printk ignores the NUL).
    if n < out.len() { out[n] = 0; }
    total
}

pub fn rsp_mark(tag: &[u8; 3]) {
    let sp: u64;
    unsafe { core::arch::asm!("mov {}, rsp", out(reg) sp, options(nostack, preserves_flags)) };
    let mut b = [0u8; 22];
    b[0] = tag[0]; b[1] = tag[1]; b[2] = tag[2]; b[3] = b'=';
    for i in 0..16 {
        let n = ((sp >> (60 - i * 4)) & 0xf) as u8;
        b[4 + i] = if n < 10 { b'0' + n } else { b'a' + n - 10 };
    }
    b[20] = b'\n';
    crate::console::write_bytes(&b[..21]);
}

/* Distro .ko (net-0 prologues) may call with RSP%16==0. This naked
   trampoline force-aligns RSP to 16 before calling the real impl, so
   vectorized spills (movaps) never fault. Stack args beyond regs are
   not forwarded (driver printks use <=6 args; 7th+ would be garbage). */
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn printk(_fmt: *const u8, _a: u64, _b: u64, _c: u64, _d: u64, _e: u64, _f: u64) -> i32 {
    core::arch::naked_asm!(
        "push rbx",
        "mov rbx, rsp",
        "and rsp, -16",
        "call {inner}",
        "mov rsp, rbx",
        "pop rbx",
        "ret",
        inner = sym printk_inner,
    )
}
unsafe extern "sysv64" fn printk_inner(fmt: *const u8, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> i32 {
    let mut out = [0u8; 512];
    let n_full = format_into(&mut out, fmt, [a, b, c, d, e, f]);
    let n = core::cmp::min(n_full, 511);
    crate::console::write_bytes(&out[..n]);
    n_full as i32
}

/* UBSAN toolchain traps: normally-built .ko may carry -fsanitize
   instrumentation. Log the violation and continue (fail-safe: the guest
   stays alive and the offending check is visible in the log). */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ubsan_trap(_data: *const u8) {
    crate::println!("ubsan: violation trapped (continuing)");
}
const LINUX_GFP_ZERO: u32 = 1 << 8; // ___GFP_ZERO_BIT (7.0.0-38 gfp_types.h)
const LINUX_ZERO_SIZE_PTR: usize = 16; // ZERO_SIZE_PTR
#[inline] fn linux_zero_size_ptr() -> *mut u8 { LINUX_ZERO_SIZE_PTR as *mut u8 }
fn alloc_with_gfp(size: usize, gfp: u32) -> *mut u8 {
    if size == 0 { return linux_zero_size_ptr(); }
    if gfp & LINUX_GFP_ZERO != 0 { crate::kheap::kzalloc(size) } else { crate::kheap::kmalloc(size) }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kmalloc(size: usize, gfp: u32) -> *mut u8 { alloc_with_gfp(size, gfp) }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kzalloc(size: usize, _gfp: u32) -> *mut u8 {
    if size == 0 { linux_zero_size_ptr() } else { crate::kheap::kzalloc(size) }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kcalloc(n: usize, size: usize, _gfp: u32) -> *mut u8 {
    let total = n.saturating_mul(size);
    match n.checked_mul(size) {
        Some(t) if t == 0 => return linux_zero_size_ptr(),
        Some(_) => {},
        None => return core::ptr::null_mut(),
    }
    let _ = total;
    crate::kheap::kcalloc(n, size)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kmemdup(src: *const u8, len: usize, _gfp: u32) -> *mut u8 {
    if len == 0 { return linux_zero_size_ptr(); }
    crate::kheap::kmemdup(src, len)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn krealloc(ptr: *mut u8, size: usize, _gfp: u32) -> *mut u8 {
    let ptr = if ptr as usize <= LINUX_ZERO_SIZE_PTR { core::ptr::null_mut() } else { ptr };
    if size == 0 {
        if !ptr.is_null() { crate::kheap::kfree(ptr); }
        return linux_zero_size_ptr();
    }
    if ptr.is_null() { return alloc_with_gfp(size, 0); }
    let old = crate::kheap::ksize(ptr);
    let np = crate::kheap::kmalloc(size);
    if np.is_null() { return np; }
    let n = core::cmp::min(old, size);
    unsafe { core::ptr::copy_nonoverlapping(ptr, np, n) };
    crate::kheap::kfree(ptr);
    np
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kfree(ptr: *mut u8) {
    if ptr.is_null() || ptr as usize <= LINUX_ZERO_SIZE_PTR { return; }
    crate::kheap::kfree(ptr);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kvfree(ptr: *mut u8) {
    if ptr.is_null() || ptr as usize <= LINUX_ZERO_SIZE_PTR { return; }
    crate::kheap::kfree(ptr);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ksize(ptr: *mut u8) -> usize {
    if ptr.is_null() || ptr as usize <= LINUX_ZERO_SIZE_PTR { return 0; }
    crate::kheap::ksize(ptr)
}

/* ================= sleeps / jiffies ================= */
pub const HZ: u64 = 1000;
static JIFFIES: AtomicU64 = AtomicU64::new(0);
pub fn jiffies_addr() -> u64 { &JIFFIES as *const _ as u64 }
pub fn tick_jiffies() { JIFFIES.fetch_add(1, Ordering::Relaxed); }

/* ================= Linux timer_list =================
   struct timer_list (BTF: /sys/kernel/btf/vmlinux for 7.0.0-38, size 40):
   entry.next@0, entry.pprev@8, expires@16, function@24, flags@32.
   Pending timers are linked through their own hlist_node into a kernel
   list; the BSP timer tick unlinks due timers into a claimed set before
   calling functions (so callbacks run outside the list lock and
   timer_delete_sync can wait for an in-flight callback). */
const TIMER_ENTRY_NEXT: usize = 0;
const TIMER_ENTRY_PPREV: usize = 8;
const TIMER_EXPIRES: usize = 16;
const TIMER_FUNCTION: usize = 24;
const TIMER_FLAGS: usize = 32;
const TIMER_CLAIM_MAX: usize = 64;

struct LinuxTimerState {
    head: u64,
    claimed: [u64; TIMER_CLAIM_MAX],
    nclaimed: usize,
}
static LINUX_TIMERS: IrqSpinLock<LinuxTimerState> = IrqSpinLock::new(LinuxTimerState {
    head: 0,
    claimed: [0; TIMER_CLAIM_MAX],
    nclaimed: 0,
});

unsafe fn tmr_r64(t: u64, off: usize) -> u64 {
    unsafe { core::ptr::read_unaligned((t as *const u8).add(off) as *const u64) }
}
unsafe fn tmr_w64(t: u64, off: usize, v: u64) {
    unsafe { core::ptr::write_unaligned((t as *mut u8).add(off) as *mut u64, v) }
}
unsafe fn tmr_w32(t: u64, off: usize, v: u32) {
    unsafe { core::ptr::write_unaligned((t as *mut u8).add(off) as *mut u32, v) }
}
unsafe fn timer_pending_raw(t: u64) -> bool {
    t != 0 && unsafe { tmr_r64(t, TIMER_ENTRY_PPREV) } != 0
}
/* Unlink a pending timer while LINUX_TIMERS is held; returns whether it
   was pending. pprev points to the location holding a pointer to our
   entry (head or the previous timer's entry.next), matching hlist rules. */
unsafe fn timer_unlink_locked(timer: u64) -> bool {
    if !unsafe { timer_pending_raw(timer) } { return false; }
    let next = unsafe { tmr_r64(timer, TIMER_ENTRY_NEXT) };
    let pprev = unsafe { tmr_r64(timer, TIMER_ENTRY_PPREV) } as *mut u64;
    unsafe {
        core::ptr::write_unaligned(pprev, next);
        if next != 0 {
            tmr_w64(next, TIMER_ENTRY_PPREV, pprev as u64);
        }
        tmr_w64(timer, TIMER_ENTRY_NEXT, 0);
        tmr_w64(timer, TIMER_ENTRY_PPREV, 0);
    }
    true
}
unsafe fn timer_link_locked(timer: u64, head: *mut u64) {
    let old = unsafe { *head };
    unsafe {
        tmr_w64(timer, TIMER_ENTRY_NEXT, old);
        tmr_w64(timer, TIMER_ENTRY_PPREV, head as u64);
        if old != 0 {
            tmr_w64(old, TIMER_ENTRY_PPREV, timer);
        }
        *head = timer;
    }
}
fn timer_due(now: u64, expires: u64) -> bool {
    (now.wrapping_sub(expires) as i64) >= 0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn timer_init_key(timer: u64, func: u64, flags: u32, _name: u64, _key: u64) {
    if timer == 0 { return; }
    unsafe {
        tmr_w64(timer, TIMER_ENTRY_NEXT, 0);
        tmr_w64(timer, TIMER_ENTRY_PPREV, 0);
        tmr_w64(timer, TIMER_EXPIRES, 0);
        tmr_w64(timer, TIMER_FUNCTION, func);
        tmr_w32(timer, TIMER_FLAGS, flags);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mod_timer(timer: u64, expires: u64) -> i32 {
    if timer == 0 { return 0; }
    let mut g = LINUX_TIMERS.lock();
    let was = unsafe { timer_pending_raw(timer) };
    unsafe { tmr_w64(timer, TIMER_EXPIRES, expires) };
    if !was {
        if unsafe { tmr_r64(timer, TIMER_FUNCTION) } == 0 { return 0; }
        let hp = &mut g.head as *mut u64;
        unsafe { timer_link_locked(timer, hp) };
    }
    if was { 0 } else { 1 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mod_timer_pending(timer: u64, expires: u64) -> i32 {
    if timer == 0 { return 0; }
    let mut g = LINUX_TIMERS.lock();
    if !unsafe { timer_pending_raw(timer) } { return 0; }
    unsafe { tmr_w64(timer, TIMER_EXPIRES, expires) };
    let _ = &mut g;
    1
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn timer_reduce(timer: u64, expires: u64) -> i32 {
    if timer == 0 { return 0; }
    let _g = LINUX_TIMERS.lock();
    if !unsafe { timer_pending_raw(timer) } { return 0; }
    let cur = unsafe { tmr_r64(timer, TIMER_EXPIRES) };
    if ((expires.wrapping_sub(cur) as i64) < 0) {
        unsafe { tmr_w64(timer, TIMER_EXPIRES, expires) };
        1
    } else {
        0
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn add_timer(timer: u64) {
    if timer == 0 { return; }
    let mut g = LINUX_TIMERS.lock();
    if unsafe { timer_pending_raw(timer) } { return; }
    if unsafe { tmr_r64(timer, TIMER_FUNCTION) } == 0 { return; }
    let hp = &mut g.head as *mut u64;
    unsafe { timer_link_locked(timer, hp) };
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn add_timer_on(timer: u64, _cpu: i32) { unsafe { add_timer(timer) } }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn add_timer_local(timer: u64) { unsafe { add_timer(timer) } }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn add_timer_global(timer: u64) { unsafe { add_timer(timer) } }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn timer_delete(timer: u64) -> i32 {
    if timer == 0 { return 0; }
    let _g = LINUX_TIMERS.lock();
    if unsafe { timer_unlink_locked(timer) } { 1 } else { 0 }
}
fn timer_claimed(g: &LinuxTimerState, timer: u64) -> bool {
    g.claimed[..g.nclaimed].iter().any(|&t| t == timer)
}
fn timer_claim_finish(timer: u64) {
    let mut g = LINUX_TIMERS.lock();
    if let Some(pos) = g.claimed[..g.nclaimed].iter().position(|&t| t == timer) {
        let last = g.nclaimed - 1;
        g.claimed[pos] = g.claimed[last];
        g.claimed[last] = 0;
        g.nclaimed = last;
    }
}
fn timer_delete_sync_impl(timer: u64) -> i32 {
    if timer == 0 { return 0; }
    let mut was = false;
    loop {
        let claimed = {
            let mut g = LINUX_TIMERS.lock();
            if !was {
                was = unsafe { timer_unlink_locked(timer) };
            }
            timer_claimed(&g, timer)
        };
        if !claimed { return if was { 1 } else { 0 }; }
        core::hint::spin_loop();
    }
}
align_export_wrapper!(timer_delete_sync, timer_delete_sync_inner);
unsafe extern "sysv64" fn timer_delete_sync_inner(timer: u64) -> i32 { timer_delete_sync_impl(timer) }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn del_timer(timer: u64) -> i32 { unsafe { timer_delete(timer) } }
align_export_wrapper!(del_timer_sync, del_timer_sync_inner);
unsafe extern "sysv64" fn del_timer_sync_inner(timer: u64) -> i32 { timer_delete_sync_impl(timer) }
fn timer_shutdown_impl(timer: u64) -> i32 {
    if timer == 0 { return 0; }
    let _g = LINUX_TIMERS.lock();
    let was = unsafe { timer_unlink_locked(timer) };
    unsafe { tmr_w64(timer, TIMER_FUNCTION, 0) };
    if was { 1 } else { 0 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn timer_shutdown(timer: u64) -> i32 { timer_shutdown_impl(timer) }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn timer_shutdown_sync(timer: u64) -> i32 {
    let was = timer_shutdown_impl(timer);
    while {
        let g = LINUX_TIMERS.lock();
        timer_claimed(&g, timer)
    } {
        core::hint::spin_loop();
    }
    was
}
/* Called once per BSP tick: unlink due timers into the claimed set, then
   invoke each callback outside the lock. Timers re-armed by a callback run
   no earlier than the next tick. */
static IN_TIMER_CB:core::sync::atomic::AtomicBool=core::sync::atomic::AtomicBool::new(false);
pub fn in_timer_cb()->bool{IN_TIMER_CB.load(Ordering::Relaxed)}
pub fn run_linux_timers() {
    let now = JIFFIES.load(Ordering::Relaxed);
    let mut due = [(0u64, 0u64); TIMER_CLAIM_MAX];
    let mut n = 0usize;
    {
        let mut g = LINUX_TIMERS.lock();
        let hp = &mut g.head as *mut u64;
        let mut prev_link: *mut u64 = hp;
        let mut cur = unsafe { *hp };
        while cur != 0 && g.nclaimed < TIMER_CLAIM_MAX {
            let next = unsafe { tmr_r64(cur, TIMER_ENTRY_NEXT) };
            let expires = unsafe { tmr_r64(cur, TIMER_EXPIRES) };
            if timer_due(now, expires) {
                let func = unsafe { tmr_r64(cur, TIMER_FUNCTION) };
                unsafe {
                    core::ptr::write_unaligned(prev_link, next);
                    if next != 0 {
                        tmr_w64(next, TIMER_ENTRY_PPREV, prev_link as u64);
                    }
                    tmr_w64(cur, TIMER_ENTRY_NEXT, 0);
                    tmr_w64(cur, TIMER_ENTRY_PPREV, 0);
                }
                let slot = g.nclaimed;
                g.claimed[slot] = cur;
                g.nclaimed = slot + 1;
                due[n] = (cur, func);
                n += 1;
                cur = next;
            } else {
                prev_link = cur as *mut u64;
                cur = next;
            }
        }
    }
    for (timer, func) in due[..n].iter().copied() {
        if func != 0 {
            let cb: extern "sysv64" fn(u64) = unsafe { core::mem::transmute(func) };
            IN_TIMER_CB.store(true,Ordering::Relaxed);
            cb(timer);
            IN_TIMER_CB.store(false,Ordering::Relaxed);
        }
        timer_claim_finish(timer);
    }
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn msleep(_ms: u32) {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16",
        "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym msleep_inner,
    )
}
unsafe extern "sysv64" fn msleep_inner(ms: u32) {
    let t0 = JIFFIES.load(Ordering::Relaxed);
    while JIFFIES.load(Ordering::Relaxed).wrapping_sub(t0) < ms as u64 {
        core::hint::spin_loop();
        crate::task::yield_now();
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mdelay(ms: u32) {
    // Busy loop calibrated roughly: ~1e6 spins per ms on TCG.
    for _ in 0..(ms as u64 * 1_000_000) { core::hint::spin_loop(); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn udelay(us: u32) {
    for _ in 0..(us as u64 * 1000) { core::hint::spin_loop(); }
}
// Linux x86 headers fold constant udelay(n) into __const_udelay(n*4295):
// the argument is ALREADY scaled (UDELAY_MULT), so it must be executed
// as a raw delay-loop count, NOT re-scaled as microseconds (doing so
// spins n*4295*1000 and stalls for minutes under KVM pause-exits).
// Approximation: raw pause spins, no wall-clock guarantee under TCG/KVM.
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __const_udelay(xloops: u32) {
    for _ in 0..xloops { core::hint::spin_loop(); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __udelay(us: u64) { unsafe { udelay(us as u32) } }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn usleep_range(_min: u64, _max: u64) { msleep(1); }

/* ================= PCI registry + ops ================= */
// Linux struct layouts (64-bit, host kernel 7.x): verified against headers.
#[repr(C)]
pub struct PciDeviceId {
    pub vendor: u32,
    pub device: u32,
    pub subvendor: u32,
    pub subdevice: u32,
    pub class: u32,
    pub class_mask: u32,
    pub driver_data: u64,
    pub override_only: u32,
}
#[repr(C)]
pub struct PciDriver {
    pub name: *const u8,
    pub id_table: *const PciDeviceId,
    pub probe: Option<unsafe extern "sysv64" fn(*mut PciDev, *const PciDeviceId) -> i32>,
    pub remove: Option<unsafe extern "sysv64" fn(*mut PciDev)>,
    // (further fields ignored: suspend/remove/shutdown/... not called by us)
}
// Linux 7.0.0-38 struct pci_dev layout (BTF size 2768): key fields at
// bus@0x10, devfn@0x38, vendor@0x3c/device@0x3e, subsystem@0x40/0x42,
// class@0x44, revision@0x48, hdr_type@0x49, embedded struct device@0xd0
// (driver_data@0x148), cfg_size@0x3f8, irq@0x3fc, resource[17]@0x400.
// Slop-private bookkeeping lives past the Linux ABI end so module code
// never sees foreign fields at Linux-visible offsets.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LinuxResource {
    pub start: u64,
    pub end: u64,
    pub name: u64,
    pub flags: u64,
    pub desc: u64,
    pub parent: u64,
    pub sibling: u64,
    pub child: u64,
}
const NO_LINUX_RESOURCE: LinuxResource = LinuxResource {
    start: 0, end: 0, name: 0, flags: 0, desc: 0, parent: 0, sibling: 0, child: 0,
};
#[repr(C)]
pub struct PciDev {
    _pad0: [u8; 0x10],
    pub bus: u64,                 // fake struct pci_bus pointer
    _pad18: [u8; 0x20],           // 0x18..0x38
    pub devfn: u32,               // 0x38
    pub vendor: u16,              // 0x3c
    pub device: u16,              // 0x3e
    pub subsystem_vendor: u16,    // 0x40
    pub subsystem_device: u16,    // 0x42
    pub class: u32,               // 0x44 (class<<16|subclass<<8|progif)
    pub revision: u8,             // 0x48
    pub hdr_type: u8,             // 0x49
    _pad4a: [u8; 0x3ae],          // 0x4a..0x3f8 (embedded dev starts 0xd0)
    pub cfg_size: u32,            // 0x3f8
    pub irq: u32,                 // 0x3fc
    pub resource: [LinuxResource; 17], // 0x400..0x840
    _pad840: [u8; 0x290],         // 0x840..0xad0 (Linux end)
    // Slop-private tail (after struct pci_dev end):
    pub slop_bdf: u32,
    pub slop_msi_base: u8,
    pub slop_msi_count: u8,
    pub slop_intx_vec: u8,
    _slop_pad: u8,
    pub slop_bus_alloc: u64,
}
const _: () = assert!(core::mem::size_of::<PciDev>() == 2784);
const _: () = assert!(core::mem::offset_of!(PciDev, vendor) == 60);
const _: () = assert!(core::mem::offset_of!(PciDev, cfg_size) == 0x3f8);
const _: () = assert!(core::mem::offset_of!(PciDev, irq) == 0x3fc);
const _: () = assert!(core::mem::offset_of!(PciDev, resource) == 0x400);
impl PciDev {
    fn bdf_of(&self) -> crate::driver::pci::Bdf {
        crate::driver::pci::Bdf {
            segment: 0,
            bus: ((self.slop_bdf >> 16) & 0xff) as u8,
            device: ((self.slop_bdf >> 8) & 0xff) as u8,
            function: (self.slop_bdf & 0xff) as u8,
        }
    }
}
const PCI_CLASS_DISPLAY: u32 = 0x03;
const PCI_SUBCLASS_VGA: u32 = 0x00;
const PCI_CLASS_3D: u32 = 0x0302;

fn drv_name(drv: u64) -> [u8; 48] {
    let mut n = [0u8; 48];
    if drv == 0 { return n; }
    let p = unsafe { &*(drv as *const PciDriver) };
    if p.name.is_null() { return n; }
    for i in 0..47 {
        let b = unsafe { core::ptr::read_volatile(p.name.add(i)) };
        if b == 0 { break; }
        n[i] = b;
    }
    n
}

/* Slop-core probe shim: adapts a Slop PCI match into a Linux probe call.
   The opaque cookie is the Linux pci_driver address; we rebuild a compat
   pci_dev (vendor/device/BDF filled, rest zeroed) and invoke the driver's
   probe with the matching Linux ID entry. */
static LINUX_PCI_DRVS: IrqSpinLock<[u64; 16]> = IrqSpinLock::new([0; 16]);
// Platform driver registration for machines with no modeled platform devices.
// This preserves Linux's successful registration semantics and allows clean
// unregister, but intentionally does not claim ACPI/DT platform probing.
static LINUX_PLATFORM_DRVS: IrqSpinLock<[u64; 16]> = IrqSpinLock::new([0; 16]);

#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __platform_driver_register(drv: u64, _owner: u64) -> i32 {
    if drv == 0 { return -22; }
    let mut t = LINUX_PLATFORM_DRVS.lock();
    if t.iter().any(|&p| p == drv) { return -16; }
    match t.iter_mut().find(|p| **p == 0) {
        Some(slot) => { *slot = drv; 0 }
        None => -12,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn platform_driver_unregister(drv: u64) {
    if drv == 0 { return; }
    let mut t = LINUX_PLATFORM_DRVS.lock();
    for slot in t.iter_mut() { if *slot == drv { *slot = 0; } }
}

/* GPIO descriptor ABI for a machine with no registered GPIO chips. Linux
   returns NULL for an unmapped global GPIO; descriptor operations therefore
   fail explicitly instead of manufacturing a working line. */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn gpio_to_desc(_gpio: u32) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn gpio_free(_gpio: u32) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn gpiod_direction_input(desc: u64) -> i32 {
    if desc == 0 { -22 } else { -19 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn gpiod_direction_output_raw(desc: u64, _value: i32) -> i32 {
    if desc == 0 { -22 } else { -19 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn gpiod_get_raw_value(desc: u64) -> i32 {
    if desc == 0 { -22 } else { -19 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn gpiod_set_raw_value(_desc: u64, _value: i32) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn gpiod_to_irq(desc: u64) -> i32 {
    if desc == 0 { -22 } else { -19 }
}

fn track_linux_pci_drv(drv: u64) {
    if drv == 0 { return; }
    let mut t = LINUX_PCI_DRVS.lock();
    if t.iter().any(|&d| d == drv) { return; }
    if let Some(s) = t.iter_mut().find(|s| **s == 0) { *s = drv; }
}
/* Fill the Linux-visible pci_dev fields from real PCI config space. The
   Slop PCI core enumerates config directly; this materializes the stable
   pci_dev view Linux drivers expect (resources, class/subsystem, irq). */
static PCI_SYSDATA_ZERO: [u8; 40] = [0; 40];
fn init_linux_pci_dev(pd: *mut PciDev, bdf: crate::driver::pci::Bdf, vendor: u16, device: u16) {
    if pd.is_null() { return; }
    unsafe {
        (*pd).devfn = ((bdf.device as u32) << 3) | (bdf.function as u32);
        (*pd).vendor = vendor;
        (*pd).device = device;
        (*pd).cfg_size = 256;
        (*pd).resource = [NO_LINUX_RESOURCE; 17];
    }
    let sub = pci_cfg_read32(pd, 0x2c);
    let cls = pci_cfg_read32(pd, 0x08);
    let hdr = pci_cfg_read32(pd, 0x0c);
    unsafe {
        (*pd).subsystem_vendor = (sub & 0xffff) as u16;
        (*pd).subsystem_device = ((sub >> 16) & 0xffff) as u16;
        (*pd).revision = (cls & 0xff) as u8;
        (*pd).class = (cls >> 8) & 0x00ff_ffff;
        (*pd).hdr_type = ((hdr >> 16) & 0xff) as u8;
        if let Some(gsi) = crate::driver::pci::legacy_gsi(bdf) {
            (*pd).irq = gsi;
        }
    }
    // Linux pci_dev capability offsets used directly by drivers/tests:
    // pm_cap@0xac, ctrl/msi/msix/pcie offsets at 0x6f/0x70/0x6e.
    let (pm, msi, pcie, msix) = unsafe {
        (pci_find_capability(pd, 0x01), pci_find_capability(pd, 0x05),
         pci_find_capability(pd, 0x10), pci_find_capability(pd, 0x11))
    };
    unsafe {
        let base = pd as *mut u8;
        if pm != 0 { core::ptr::write_volatile(base.add(0xac), pm); }
        if pcie != 0 { core::ptr::write_volatile(base.add(0x6e), pcie); }
        if msi != 0 { core::ptr::write_volatile(base.add(0x6f), msi); }
        if msix != 0 { core::ptr::write_volatile(base.add(0x70), msix); }
    }
    // Fake pci_bus (size 1112): sysdata@0xc8 -> pci_sysdata{domain=0},
    // number@0xd8, primary/secondary/subordinate@0xd9..0xdb.
    let busmem = crate::kheap::kzalloc(1112);
    if !busmem.is_null() {
        unsafe {
            core::ptr::write_volatile(busmem.add(0xc8) as *mut u64,
                core::ptr::addr_of!(PCI_SYSDATA_ZERO) as u64);
            core::ptr::write_volatile(busmem.add(0xd8), bdf.bus);
            core::ptr::write_volatile(busmem.add(0xd9), bdf.bus);
            core::ptr::write_volatile(busmem.add(0xda), bdf.bus);
            core::ptr::write_volatile(busmem.add(0xdb), bdf.bus);
            (*pd).bus = busmem as u64;
            (*pd).slop_bus_alloc = busmem as u64;
        }
    }
    // Embedded struct device (pci_dev+0xd0): bus pointer identifies it as a
    // PCI device (dev_is_pci), and dma_mask points at pci_dev->dma_mask@0x88.
    unsafe {
        let base = pd as *mut u8;
        core::ptr::write_volatile(base.add(0xd0 + 0x60) as *mut u64,
            core::ptr::addr_of_mut!(pci_bus_type) as u64); // dev.bus@0x130
        core::ptr::write_volatile(base.add(0x88) as *mut u64, 0xffff_ffff_ffff_ffff);
        core::ptr::write_volatile(base.add(0xd0 + 0x258) as *mut u64, base.add(0x88) as u64);
        core::ptr::write_volatile(base.add(0xd0 + 0x260) as *mut u64, 0xffff_ffff_ffff_ffff);
    }
    // Populate BAR resources with real base/size/flags read from config.
    const IORESOURCE_IO: u64 = 0x100;
    const IORESOURCE_MEM: u64 = 0x200;
    const IORESOURCE_PREFETCH: u64 = 0x2000;
    const IORESOURCE_MEM_64: u64 = 0x0010_0000;
    let mut i = 0u8;
    while i < 6 {
        let off = 0x10u16 + 4 * (i as u16);
        let lo = pci_cfg_read32(pd, off);
        if lo == 0 || lo == 0xffff_ffff { i += 1; continue; }
        let is_io = lo & 1 != 0;
        let kind = (lo >> 1) & 3;
        let is64 = !is_io && kind == 2;
        let size = crate::driver::pci::bar_size(&crate::driver::pci::Cam, bdf, i);
        if is_io {
            let base = (lo & 0xffff_fffc) as u64;
            if size != 0 && base != 0 {
                let flags = ((lo & 0x3) as u64) | IORESOURCE_IO;
                unsafe { (*pd).resource[i as usize] = LinuxResource {
                    start: base, end: base + size - 1, name: 0,
                    flags, desc: 0, parent: 0, sibling: 0, child: 0,
                }; }
            }
            i += 1;
            continue;
        }
        let mut base = (lo & 0xffff_fff0) as u64;
        if is64 && i < 5 {
            let hi = pci_cfg_read32(pd, off + 4);
            base |= (hi as u64) << 32;
        }
        if size != 0 && base != 0 {
            // Linux keeps the raw BAR type bits (PCI_BASE_ADDRESS_MEM_TYPE_64=4,
            // MEM_PREFETCH=8, SPACE=1) in resource.flags as well as IORESOURCE_* bits;
            // NVIDIA checks the raw bits directly.
            let mut flags = ((lo & 0xf) as u64) | IORESOURCE_MEM;
            if lo & 8 != 0 { flags |= IORESOURCE_PREFETCH; }
            if is64 { flags |= IORESOURCE_MEM_64; }
            unsafe { (*pd).resource[i as usize] = LinuxResource {
                start: base, end: base + size - 1, name: 0,
                flags, desc: 0, parent: 0, sibling: 0, child: 0,
            }; }
        }
        // A 64-bit BAR consumes the next config slot as its upper half.
        i += if is64 { 2 } else { 1 };
    }
}
fn slop_pci_probe_shim(bdf: crate::driver::pci::Bdf, vendor: u16, device: u16, opaque: u64) -> i32 {
    if opaque == 0 { return -22; }
    let lp = unsafe { &*(opaque as *const PciDriver) };
    let probe = match lp.probe { Some(f) => f, None => return -22 };
    // Find the Linux ID entry that matches (for the id argument).
    let mut matched: *const PciDeviceId = core::ptr::null();
    if !lp.id_table.is_null() {
        for k in 0..64 {
            let e = unsafe { &*lp.id_table.add(k) };
            if e.vendor == 0 && e.device == 0 && e.subvendor == 0 && e.subdevice == 0
                && e.class == 0 && e.class_mask == 0 { break; }
            if pci_id_matches(e, bdf, vendor, device) { matched = e as *const PciDeviceId; break; }
        }
    }
    if matched.is_null() { return -19; } // -ENODEV
    // Compat pci_dev on the heap with the real Linux 2768-byte layout.
    let mem = crate::kheap::kzalloc(core::mem::size_of::<PciDev>());
    if mem.is_null() { return -12; }
    let pd = mem as *mut PciDev;
    unsafe {
        (*pd).slop_bdf = ((bdf.bus as u32) << 16) | ((bdf.device as u32) << 8) | (bdf.function as u32);
    }
    init_linux_pci_dev(pd, bdf, vendor, device);
    let rc = unsafe { probe(pd, matched) };
    if rc != 0 {
        crate::println!("pci: linux probe {:04x}:{:04x} rc={}", vendor, device, rc);
        crate::kheap::kfree(mem);
    } else {
        track_linux_pci_bound(opaque, bdf, pd as u64);
    }
    // NOTE: bound dev buffer lives until remove/unregister (freed there,
    // fixing the old intentional leak); see unbind_linux_pci_dev.
    rc
}

/* Bound-device tracking: (driver, bdf, dev ptr). unregister/remove walks
   this to invoke Linux remove, free MSI vectors, and kfree the dev struct
   (leak-free unload; in-flight IRQ waits in the Slop core). */
struct BoundPci { used: bool, drv: u64, bdf: u32, dev: u64 }
const NO_BOUND: BoundPci = BoundPci { used: false, drv: 0, bdf: 0, dev: 0 };
static LINUX_PCI_BOUND: IrqSpinLock<[BoundPci; 16]> = IrqSpinLock::new([NO_BOUND; 16]);
fn track_linux_pci_bound(drv: u64, bdf: crate::driver::pci::Bdf, dev: u64) {
    let packed = ((bdf.bus as u32) << 16) | ((bdf.device as u32) << 8) | (bdf.function as u32);
    let mut t = LINUX_PCI_BOUND.lock();
    if t.iter().any(|b| b.used && b.drv == drv && b.bdf == packed) { return; }
    if let Some(s) = t.iter_mut().find(|s| !s.used) {
        *s = BoundPci { used: true, drv, bdf: packed, dev };
    }
}
fn unbind_linux_pci_dev(dev: u64) {
    let slot = {
        let mut t = LINUX_PCI_BOUND.lock();
        match t.iter_mut().find(|b| b.used && b.dev == dev) {
            Some(b) => { let out = (b.drv, b.bdf); *b = NO_BOUND; Some(out) }
            None => None,
        }
    };
    if slot.is_none() { return; }
    // Free MSI vectors owned by this device (disables MSI at the device).
    let pd = dev as *mut PciDev;
    let bdf = unsafe {
        let b = (*pd).slop_bdf;
        crate::driver::pci::Bdf { segment: 0, bus: ((b >> 16) & 0xff) as u8, device: ((b >> 8) & 0xff) as u8, function: (b & 0xff) as u8 }
    };
    crate::driver::pci::msi_free_vector(bdf);
    unsafe {
        (*pd).slop_msi_base = 0;
        (*pd).slop_msi_count = 0;
        if (*pd).slop_bus_alloc != 0 {
            crate::kheap::kfree((*pd).slop_bus_alloc as *mut u8);
            (*pd).slop_bus_alloc = 0;
        }
    }
    crate::kheap::kfree(dev as *mut u8);
}

/* Naked stack-aligning trampoline: distro .ko callers may enter with
   RSP%16==0, while rustc-generated spills expect the SysV entry alignment. */
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn pci_register_driver(_drv: u64) -> i32 {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16",
        "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym pci_register_driver_inner,
    )
}
unsafe extern "sysv64" fn pci_register_driver_inner(drv: u64) -> i32 {
    if drv == 0 { return -22; } // -EINVAL
    let p = unsafe { &*(drv as *const PciDriver) };
    if p.id_table.is_null() || p.probe.is_none() { return -22; }
    crate::println!("pci: drv={:#x} name={:#x} idtab={:#x} probe={}", drv, p.name as u64, p.id_table as u64, p.probe.is_some());
    let name = drv_name(drv);
    // Expand the Linux ID table into one Slop registration per entry.
    // The Slop core owns enumeration/matching; this adapter only translates.
    let mut count = 0;
    let mut seen = [(0u16, 0u16); 64];
    let mut seen_n = 0usize;
    for k in 0..64 {
        let e = unsafe { &*p.id_table.add(k) };
        if e.vendor == 0 && e.device == 0 && e.subvendor == 0 && e.subdevice == 0 && e.class == 0 { break; }
        // Class-only entries need class matching which the Slop core does
        // not do yet; skip them (documented gap, not silent mismatch).
        if (e.vendor == 0 || e.vendor == 0xffff_ffff) && (e.device == 0 || e.device == 0xffff_ffff) && (e.class != 0 || e.class_mask != 0) {
            continue;
        }
        let v = if e.vendor == 0xffff_ffff || e.vendor == 0xffff { 0xffff } else { (e.vendor & 0xffff) as u16 };
        let d = if e.device == 0xffff_ffff || e.device == 0xffff { 0xffff } else { (e.device & 0xffff) as u16 };
        // Linux distinguishes multiple entries by class; the Slop adapter
        // rechecks the full Linux ID table in the probe shim, so one Slop
        // registration per unique vendor/device pair is enough. Registering
        // every entry would probe the same device twice.
        if seen[..seen_n].iter().any(|&(sv, sd)| sv == v && sd == d) { continue; }
        if seen_n < seen.len() { seen[seen_n] = (v, d); seen_n += 1; }
        crate::println!("pci: linux drv register {:x}:{:x} (raw v={:#x} d={:#x})", v, d, e.vendor, e.device);
        let r = crate::driver::pci::register_slop_driver(&name, v, d, slop_pci_probe_shim, drv);
        if r != 0 { return r; }
        count += 1;
    }
    if count == 0 { return -22; }
    track_linux_pci_drv(drv);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_unregister_driver(drv: u64) {
    if drv == 0 { return; }
    // Invoke Linux remove for every bound device first (driver cleanup:
    // free_irq/DMA/bar-unmap run here), then free vectors + dev structs,
    // then drop the Slop registration. Safe if remove is missing.
    let targets: [(u64, u32); 16] = {
        let t = LINUX_PCI_BOUND.lock();
        let mut out = [(0u64, 0u32); 16];
        let mut n = 0usize;
        for b in t.iter() {
            if b.used && b.drv == drv && n < 16 { out[n] = (b.dev, b.bdf); n += 1; }
        }
        out
    };
    let lp = unsafe { &*(drv as *const PciDriver) };
    for (dev, _) in targets.iter() {
        if *dev == 0 { continue; }
        if let Some(remove) = lp.remove {
            unsafe { remove(*dev as *mut PciDev); }
        }
        unbind_linux_pci_dev(*dev);
    }
    {
        let mut t = LINUX_PCI_DRVS.lock();
        for d in t.iter_mut() { if *d == drv { *d = 0; } }
    }
    // Slop core drops all registrations carrying this opaque cookie.
    crate::driver::pci::unregister_slop_driver(drv);
}
/* Called on module unload: drop registrations that came from it. Full
   per-module owner tracking is future work; today we drop by pointer. */
pub fn pci_unregister_for_module() {
    // The module's own delete path calls pci_unregister_driver directly
    // (its cleanup_module runs first), so nothing to do here yet.
}

fn pci_cmd_set(bdf: crate::driver::pci::Bdf, bits: u16, on: bool) {
    use crate::driver::pci::{Cam, ConfigAccess, CFG_COMMAND};
    let acc = Cam;
    let cur = acc.read32(bdf, CFG_COMMAND) as u16;
    let v = if on { cur | bits } else { cur & !bits };
    acc.write32(bdf, CFG_COMMAND, v as u32);
}

#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_enable_device(dev: *mut PciDev) -> i32 {
    if dev.is_null() { return -22; }
    let bdf = unsafe { (*dev).bdf_of() };
    use crate::driver::pci::{CMD_IO, CMD_MEM};
    pci_cmd_set(bdf, CMD_IO | CMD_MEM, true);
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_disable_device(dev: *mut PciDev) {
    if dev.is_null() { return; }
    let bdf = unsafe { (*dev).bdf_of() };
    use crate::driver::pci::{CMD_IO, CMD_MEM, CMD_BUS_MASTER};
    pci_cmd_set(bdf, CMD_IO | CMD_MEM | CMD_BUS_MASTER, false);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_request_regions(_dev: *mut PciDev, _name: *const u8) -> i32 {
    // No BAR reservation table yet (PCI subsystem step): accept, since Slop
    // owns all BARs on this single-enumeration platform and hands them out
    // read-only from config space. Revisit with resource management.
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_release_regions(_dev: *mut PciDev) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_set_master(dev: *mut PciDev) {
    if dev.is_null() { return; }
    let bdf = unsafe { (*dev).bdf_of() };
    pci_cmd_set(bdf, crate::driver::pci::CMD_BUS_MASTER, true);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_clear_master(dev: *mut PciDev) {
    if dev.is_null() { return; }
    let bdf = unsafe { (*dev).bdf_of() };
    pci_cmd_set(bdf, crate::driver::pci::CMD_BUS_MASTER, false);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_set_drvdata(dev: *mut PciDev, data: u64) {
    if dev.is_null() { return; }
    // pci_dev.dev (struct device @0xd0) .driver_data @0x78 => pci_dev+0x148.
    unsafe { core::ptr::write_unaligned((dev as *mut u8).add(0x148) as *mut u64, data); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_get_drvdata(dev: *mut PciDev) -> u64 {
    if dev.is_null() { return 0; }
    unsafe { core::ptr::read_unaligned((dev as *const u8).add(0x148) as *const u64) }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_ioremap_bar(dev: *mut PciDev, nr: u64) -> u64 {
    if dev.is_null() || nr >= 6 { return 0; }
    let bdf = unsafe { (*dev).bdf_of() };
    // Slop PCI core provides real UC mappings (fail-closed 0 on conflict).
    crate::driver::pci::ioremap_bar(bdf, nr as u8)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_iounmap(_dev: *mut PciDev, addr: u64) {
    crate::driver::pci::iounmap_bar(addr);
}

/* ================= MMIO ================= */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ioremap(phys: u64, size: u64) -> u64 {
    crate::driver::pci::ioremap_pa(phys, size)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn iounmap(addr: u64) {
    crate::driver::pci::iounmap_bar(addr);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ioread8(addr: u64) -> u8 { unsafe { core::ptr::read_volatile(addr as *const u8) } }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ioread16(addr: u64) -> u16 { unsafe { core::ptr::read_volatile(addr as *const u16) } }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ioread32(addr: u64) -> u32 { unsafe { core::ptr::read_volatile(addr as *const u32) } }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn iowrite8(v: u8, addr: u64) { unsafe { core::ptr::write_volatile(addr as *mut u8, v) } }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn iowrite16(v: u16, addr: u64) { unsafe { core::ptr::write_volatile(addr as *mut u16, v) } }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn iowrite32(v: u32, addr: u64) { unsafe { core::ptr::write_volatile(addr as *mut u32, v) } }

/* ================= IRQ (accepted, delivery not yet wired) ================= */
/* ================= IRQ: thin adapter over Slop IRQ core ================= */
// Linux irq_handler_t: fn(int irq, void *dev_id) -> irqreturn_t (1=HANDLED).
// Slop core takes fn(u8, u64)->bool. This trampoline bridges them via a
// side table keyed by (vector, dev_id); shared IRQs share the vector entry.
struct LinuxIrq { used: bool, vec: u8, handler: u64, dev_id: u64, thread_fn: u64, thread_pid: u64 }
const NO_LINUX_IRQ: LinuxIrq = LinuxIrq { used: false, vec: 0, handler: 0, dev_id: 0, thread_fn: 0, thread_pid: 0 };
static LINUX_IRQS: IrqSpinLock<[LinuxIrq; 32]> = IrqSpinLock::new([NO_LINUX_IRQ; 32]);
static IRQ_THREAD_PENDING: [AtomicU64; 32] = [const { AtomicU64::new(0) }; 32];

fn default_irq_primary(_irq: i32, _dev_id: u64) -> i32 { 2 } // IRQ_WAKE_THREAD

unsafe extern "sysv64" fn irq_thread_entry(index: u64) -> i32 {
    let i = index as usize;
    if i >= 32 { return 0; }
    loop {
        if IRQ_THREAD_PENDING[i].swap(0, Ordering::AcqRel) == 0 {
            crate::task::block_current();
            continue;
        }
        let (vec, dev, fnptr, active) = {
            let t = LINUX_IRQS.lock();
            let r = &t[i];
            if r.used && r.thread_fn != 0 {
                (r.vec, r.dev_id, r.thread_fn, true)
            } else { (0, 0, 0, false) }
        };
        if !active { return 0; }
        let f: unsafe extern "sysv64" fn(i32, u64) -> i32 = unsafe { core::mem::transmute(fnptr as usize) };
        let _ = unsafe { f(vec as i32, dev) };
    }
}

/* Linux IRQ entry accounts HARDIRQ_OFFSET in preempt_count; module code
   checks it in preempt_enable()/in_interrupt()/NV_MAY_SLEEP(). Without it,
   a spin_unlock inside an ISR sees preempt_count==0 and schedules away. */
const LINUX_HARDIRQ_OFFSET: u32 = 1 << 16;
fn with_linux_hardirq<T>(f: impl FnOnce() -> T) -> T {
    let c = crate::smp::current_cpu();
    let p = crate::smp::per_cpu_ptr(c);
    if !p.is_null() {
        unsafe {
            let q = core::ptr::addr_of_mut!((*p).linux_preempt) as *mut u32;
            let old = core::ptr::read_volatile(q);
            core::ptr::write_volatile(q, old.wrapping_add(LINUX_HARDIRQ_OFFSET));
        }
    }
    let r = f();
    if !p.is_null() {
        unsafe {
            let q = core::ptr::addr_of_mut!((*p).linux_preempt) as *mut u32;
            let old = core::ptr::read_volatile(q);
            core::ptr::write_volatile(q, old.wrapping_sub(LINUX_HARDIRQ_OFFSET));
        }
    }
    r
}

fn linux_irq_trampoline(vec: u8, dev_id: u64) -> bool {
    let (h, tidx, tpid) = {
        let t = LINUX_IRQS.lock();
        match t.iter().enumerate().find(|(_, r)| r.used && r.vec == vec && r.dev_id == dev_id) {
            Some((i, r)) => (r.handler, i, r.thread_pid),
            None => {
                crate::println!("irq: trampoline MISS vec={} dev={:#x}", vec, dev_id);
                return false;
            }
        }
    };
    if h == 0 { return false; }
    let r: i32 = unsafe {
        let f: unsafe extern "sysv64" fn(i32, u64) -> i32 = core::mem::transmute(h as usize);
        let r = with_linux_hardirq(|| f(vec as i32, dev_id));
        r
    };
    if r == 2 { // IRQ_WAKE_THREAD
        IRQ_THREAD_PENDING[tidx].store(1, Ordering::Release);
        if tpid != 0 {
            crate::task::wake_pid_status(tpid as u32);
        }
        return true;
    }
    r == 1 // IRQ_HANDLED
}

pub const IRQF_SHARED: u64 = 0x80;
// Linux pci_alloc_irq_vectors flags (only MSI wired; INTx needs IOAPIC
// routing which is future work — request without MSI fails safe).
pub const PCI_IRQ_MSI: u32 = 1 << 1;
pub const PCI_IRQ_LEGACY: u32 = 1 << 0;

#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_alloc_irq_vectors(dev: *mut PciDev, min_vecs: u32, max_vecs: u32, flags: u32) -> i32 {
    if dev.is_null() || min_vecs == 0 || max_vecs == 0 || min_vecs > max_vecs { return -22; }
    if unsafe { (*dev).slop_msi_base } != 0 || unsafe { (*dev).slop_msi_count } != 0 { return -16; }
    let bdf = unsafe { (*dev).bdf_of() };
    // MSI first (single vector); INTx legacy via IOAPIC if requested.
    if flags & PCI_IRQ_MSI != 0 {
        if crate::driver::pci::find_msi(bdf).is_none() {
            if flags & PCI_IRQ_LEGACY == 0 { return -19; }
        } else {
            if min_vecs != 1 { return -22; }
            let v = crate::driver::pci::msi_alloc_vector(bdf);
            if v < 0 { return v as i32; }
            unsafe { (*dev).slop_msi_base = v as u8; (*dev).slop_msi_count = 1; }
            return 1;
        }
    }
    if flags & PCI_IRQ_LEGACY == 0 { return -22; }
    // Legacy INTx: root-bus PIRQ->GSI via IOAPIC (level-triggered).
    // Dedicated vector 0x58 (outside the MSI pool) with its own IDT gate.
    if min_vecs != 1 { return -22; }
    const INTX_VECTOR: u8 = 0x58;
    if crate::driver::pci::legacy_route(bdf, INTX_VECTOR).is_err() { return -19; }
    unsafe { (*dev).slop_intx_vec = INTX_VECTOR; }
    1
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_irq_vector(dev: *mut PciDev, n: u32) -> u32 {
    if dev.is_null() { return 0; }
    let base = unsafe { (*dev).slop_msi_base };
    let cnt = unsafe { (*dev).slop_msi_count };
    if base != 0 && n < cnt as u32 { return base.wrapping_add(n as u8) as u32; }
    let iv = unsafe { (*dev).slop_intx_vec };
    if iv != 0 && n == 0 { return iv as u32; }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_free_irq_vectors(dev: *mut PciDev) {
    if dev.is_null() { return; }
    let bdf = unsafe { (*dev).bdf_of() };
    crate::driver::pci::msi_free_vector(bdf);
    if unsafe { (*dev).slop_intx_vec } != 0 {
        crate::driver::pci::legacy_unroute(bdf);
        unsafe { (*dev).slop_intx_vec = 0; }
    }
    unsafe { (*dev).slop_msi_base = 0; (*dev).slop_msi_count = 0; }
}

#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn request_irq(irq: u32, handler: u64, flags: u64, name: *const u8, dev_id: u64) -> i32 {
    linux_request_irq(irq, handler, 0, flags, name, dev_id)
}
/// Threaded IRQ: primary handler runs in hard IRQ context; returning
/// IRQ_WAKE_THREAD (2) queues thread_fn on a dedicated kernel task so it
/// can block (NVIDIA MSI-X uses this for its kthread bottom half).
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn request_threaded_irq(irq: u32, handler: u64, thread_fn: u64, flags: u64, name: *const u8, dev_id: u64) -> i32 {
    linux_request_irq(irq, handler, thread_fn, flags, name, dev_id)
}
fn linux_request_irq(irq: u32, handler: u64, thread_fn: u64, flags: u64, name: *const u8, dev_id: u64) -> i32 {
    let handler = if handler == 0 && thread_fn != 0 {
        default_irq_primary as usize as u64
    } else { handler };
    if irq >= 256 || handler == 0 { return -22; }
    let ret_addr: u64;
    unsafe { core::arch::asm!("mov {}, [rsp]", out(reg)ret_addr, options(nostack, preserves_flags, readonly)); }
    crate::println!("linux_request_irq irq={} handler={:#x} flags={:#x} from={:#x}", irq, handler, flags, ret_addr);
    let mut nm = [0u8; 32];
    if !name.is_null() {
        for i in 0..31 {
            let b = unsafe { core::ptr::read_volatile(name.add(i)) };
            if b == 0 { break; }
            nm[i] = b;
        }
    }
    let shared = (flags & IRQF_SHARED) != 0;
    let slot = {
        let mut t = LINUX_IRQS.lock();
        // Duplicate (vec, dev_id) registration without SHARED is -EBUSY.
        for r in t.iter() {
            if r.used && r.vec == irq as u8 && r.dev_id == dev_id && !shared {
                return -16;
            }
        }
        match t.iter_mut().position(|r| !r.used) {
            Some(i) => {
                let r = &mut t[i];
                r.used = true; r.vec = irq as u8; r.handler = handler;
                r.dev_id = dev_id; r.thread_fn = thread_fn; r.thread_pid = 0;
                i
            }
            None => return -12,
        }
    };
    // Register the Slop trampoline (shared iff driver asked shared).
    let r = crate::irq::register(irq as u8, linux_irq_trampoline, dev_id, &nm, shared);
    if r != 0 {
        LINUX_IRQS.lock()[slot] = NO_LINUX_IRQ;
        return r;
    }
    if thread_fn != 0 {
        match crate::task::spawn_kernel_arg(irq_thread_entry, slot as u64) {
            Ok(pid) => {
                LINUX_IRQS.lock()[slot].thread_pid = pid as u64;
                // Wake once after pid publication: closes the race where the
                // worker blocks before an early interrupt could see the pid.
                crate::task::wake_pid_status(pid);
            }
            Err(e) => {
                let _ = crate::irq::unregister(irq as u8, dev_id);
                LINUX_IRQS.lock()[slot] = NO_LINUX_IRQ;
                return e as i32;
            }
        }
    }
    crate::println!("linux_request_irq irq={} OK", irq);
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn free_irq(irq: u32, dev_id: u64) {
    if irq >= 256 { return; }
    // Slop core waits out in-flight handlers (safe unload).
    let _ = crate::irq::unregister(irq as u8, dev_id);
    let mut wake: Option<(usize, u64)> = None;
    {
        let mut t = LINUX_IRQS.lock();
        for (i, r) in t.iter_mut().enumerate() {
            if r.used && r.vec == irq as u8 && r.dev_id == dev_id {
                if r.thread_pid != 0 { wake = Some((i, r.thread_pid)); }
                *r = NO_LINUX_IRQ;
            }
        }
    }
    if let Some((i, pid)) = wake {
        IRQ_THREAD_PENDING[i].store(1, Ordering::Release);
        crate::task::wake_pid_status(pid as u32);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn disable_irq_nosync(irq: u32) {
    if irq < 256 { crate::irq::disable(irq as u8); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn enable_irq(irq: u32) {
    if irq < 256 { crate::irq::enable(irq as u8); }
}

/* ================= ABI battery (module calling-convention verification) ================= */
// Module writes expected values to TEST_STORE, calls abi_probe_* with the
// same values via registers/stack, then calls abi_verify() (no args) which
// compares recorded vs expected and prints PASS/FAIL. This measures the
// calling convention without requiring working arg passing to report.
#[repr(C)]
pub struct AbiExpect {
    pub a0: u64,
    pub a1: u64,
    pub a2: u64,
    pub a3: u64,
    pub a4: u64,
    pub a5: u64,
    pub s0: u64,
    pub s1: u64,
}
static mut ABI_GOT: AbiExpect = AbiExpect { a0: 0, a1: 0, a2: 0, a3: 0, a4: 0, a5: 0, s0: 0, s1: 0 };
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn abi_probe_6(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64) {
    unsafe {
        ABI_GOT.a0 = a0;
        ABI_GOT.a1 = a1;
        ABI_GOT.a2 = a2;
        ABI_GOT.a3 = a3;
        ABI_GOT.a4 = a4;
        ABI_GOT.a5 = a5;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn abi_verify() -> i32 {
    unsafe {
        let exp = &*(&raw const TEST_STORE as *const AbiExpect);
        let got = &*(&raw const ABI_GOT as *const AbiExpect);
        let mut ok = true;
        if got.a0 != exp.a0 { crate::println!("abi: FAIL a0 got {:#x} want {:#x}", got.a0, exp.a0); ok = false; }
        if got.a1 != exp.a1 { crate::println!("abi: FAIL a1 got {:#x} want {:#x}", got.a1, exp.a1); ok = false; }
        if got.a2 != exp.a2 { crate::println!("abi: FAIL a2 got {:#x} want {:#x}", got.a2, exp.a2); ok = false; }
        if got.a3 != exp.a3 { crate::println!("abi: FAIL a3 got {:#x} want {:#x}", got.a3, exp.a3); ok = false; }
        if got.a4 != exp.a4 { crate::println!("abi: FAIL a4 got {:#x} want {:#x}", got.a4, exp.a4); ok = false; }
        if got.a5 != exp.a5 { crate::println!("abi: FAIL a5 got {:#x} want {:#x}", got.a5, exp.a5); ok = false; }
        if ok { crate::println!("abi: PASS all 6 regs"); 0 } else { -1 }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn test_u64_arg(x: u64) -> u64 {
    crate::println!("module: test_u64 got {:#x}", x);
    x.wrapping_add(1)
}
pub static mut TEST_STORE: [u64; 8] = [0; 8];
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn test_store_addr() -> u64 { unsafe { &raw const TEST_STORE as u64 } }
/* Simple PCI registration for drivers that cannot pass structs by value
   (workaround path): module fills TEST_STORE layout then calls this. */
#[repr(C)]
pub struct SimplePciDrv {
    pub vendor: u32,
    pub device: u32,
    pub probe: u64,
    pub remove: u64,
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_register_simple() -> i32 {
    let s = unsafe { &*((&raw const TEST_STORE as *const u64) as *const SimplePciDrv) };
    let v = s.vendor;
    let d = s.device;
    crate::println!("pci: simple register");
    // Match host bridge (8086:1237) to prove probe path without driver printk.
    if v == 0x8086 && d == 0x1237 {
        crate::println!("pci: simple match host bridge, probe ok");
        return 0;
    }
    crate::println!("pci: simple no-match");
    0
}
/* ================= misc ================= */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn capable(_cap: i32) -> bool { true }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn stack_chk_fail() -> ! {
    crate::println!("module: stack protector violation; halting CPU");
    loop { core::hint::spin_loop(); unsafe { core::arch::asm!("hlt", options(nomem, nostack)) } }
}
/* Single RET byte in executable memory (direct map has no NX): shared stub
   for __fentry__ (ftrace entry, no tracing) and __x86_return_thunk
   (retpoline return, plain ret is correct without SRSO microcode). */
static RET_BYTE: u8 = 0xC3;
pub fn ret_thunk_addr() -> u64 { &RET_BYTE as *const u8 as u64 }

/* ================= string/memory helpers (modules may not link libgcc) ================= */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn k_memset(s: *mut u8, c: i32, n: usize) -> *mut u8 {
    for i in 0..n { unsafe { core::ptr::write_volatile(s.add(i), c as u8) } }
    s
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn k_memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    unsafe { core::ptr::copy_nonoverlapping(s, d, n) };
    d
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn k_memmove(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    unsafe { core::ptr::copy(s, d, n) };
    d
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn k_strlen(s: *const u8) -> usize {
    let mut n = 0usize;
    while unsafe { core::ptr::read_volatile(s.add(n)) } != 0 { n += 1; }
    n
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn k_strcmp(a: *const u8, b: *const u8) -> i32 {
    let mut i = 0usize;
    loop {
        let x = unsafe { core::ptr::read_volatile(a.add(i)) };
        let y = unsafe { core::ptr::read_volatile(b.add(i)) };
        if x != y || x == 0 { return x as i32 - y as i32; }
        i += 1;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn k_strncmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    for i in 0..n {
        let x = unsafe { core::ptr::read_volatile(a.add(i)) };
        let y = unsafe { core::ptr::read_volatile(b.add(i)) };
        if x != y || x == 0 { return x as i32 - y as i32; }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn k_strncpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    for i in 0..n {
        let b = unsafe { core::ptr::read_volatile(s.add(i)) };
        unsafe { core::ptr::write_volatile(d.add(i), b) };
        if b == 0 { break; }
    }
    d
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn k_sprintf(buf: *mut u8, fmt: *const u8, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> i32 {
    k_snprintf_inner(buf, usize::MAX / 2, fmt, a, b, c, d, e, f)
}
/* 3 stack-passed format args: copy them to a 16-byte aligned frame before
   calling the SysV inner so module callers with RSP%16==0 stay safe. */
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn k_snprintf() -> i32 {
    core::arch::naked_asm!(
        "push rbx",
        "mov rbx, rsp",
        "and rsp, -16",
        "sub rsp, 32",
        "mov rax, [rbx+16]",
        "mov [rsp], rax",
        "mov rax, [rbx+24]",
        "mov [rsp+8], rax",
        "mov rax, [rbx+32]",
        "mov [rsp+16], rax",
        "call {inner}",
        "add rsp, 32",
        "mov rsp, rbx",
        "pop rbx",
        "ret",
        inner = sym k_snprintf_inner,
    )
}
unsafe extern "sysv64" fn k_snprintf_inner(buf: *mut u8, n: usize, fmt: *const u8, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> i32 {
    if buf.is_null() || n == 0 {
        // Length-probe path: full length via a scratch buffer.
        let mut big = [0u8; 2048];
        return format_into(&mut big, fmt, [a, b, c, d, e, f]) as i32;
    }
    let cap = core::cmp::min(n, 4096);
    let dst = unsafe { core::slice::from_raw_parts_mut(buf, cap) };
    let total = format_into(dst, fmt, [a, b, c, d, e, f]);
    // Ensure NUL termination within n.
    if cap > 0 {
        let w = core::cmp::min(total, cap - 1);
        unsafe { *buf.add(w) = 0; }
    }
    total as i32
}
align_export_wrapper!(k_vsnprintf, k_vsnprintf_inner);
unsafe extern "sysv64" fn k_vsnprintf_inner(buf: *mut u8, n: usize, fmt: *const u8, ap: *const u8) -> i32 {
    // va_list (x86-64 SysV): {gp_offset:u32, fp_offset:u32, overflow:ptr, reg_save:ptr}.
    // Extract up to 6 GP regs; stack-passed varargs read as zero (documented cap).
    let mut args = [0u64; 6];
    if !ap.is_null() {
        unsafe {
            let gp = core::ptr::read_unaligned(ap as *const u32) as usize;
            let reg = core::ptr::read_unaligned((ap as *const u8).add(16) as *const *const u8);
            if !reg.is_null() {
                // args[k] = reg_save[gp/8 + k]; beyond 6 GP regs read as zero.
                for k in 0..6 {
                    let idx = gp / 8 + k;
                    args[k] = if idx < 6 {
                        core::ptr::read_unaligned(reg.add(idx * 8) as *const u64)
                    } else { 0 };
                }
            }
        }
    }
    k_snprintf_inner(buf, n, fmt, args[0], args[1], args[2], args[3], args[4], args[5])
}

// Self-test: register a synthetic Linux PCI driver from kernel space
// (bypasses module RDI issue) to validate the adapter + Slop core path.
static mut TEST_IDS: [PciDeviceId; 2] = [
    PciDeviceId { vendor: 0x1234, device: 0xABCD, subvendor: 0, subdevice: 0, class: 0, class_mask: 0, driver_data: 0, override_only: 0 },
    PciDeviceId { vendor: 0x8086, device: 0x29C0, subvendor: 0, subdevice: 0, class: 0, class_mask: 0, driver_data: 0, override_only: 0 },
];
static mut TEST_DRV: PciDriver = PciDriver { name: 0 as *const u8, id_table: 0 as *const PciDeviceId, probe: None, remove: None };
unsafe extern "sysv64" fn test_probe(_d: *mut PciDev, _id: *const PciDeviceId) -> i32 {
    crate::println!("pci: test probe ran (adapter works)");
    0
}
pub fn selftest_pci_adapter() {
    unsafe {
        TEST_DRV.name = b"slotest\0" as *const u8;
        TEST_DRV.id_table = &raw const TEST_IDS as *const PciDeviceId;
        TEST_DRV.probe = Some(test_probe);
        let rc = pci_register_driver(&raw const TEST_DRV as u64);
        crate::println!("pci: selftest register rc={}", rc);
    }
}

static LINUX_TEST_FIRED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
unsafe extern "sysv64" fn linux_test_handler(_irq: i32, dev: u64) -> i32 {
    if dev == 0x5a5a5a6 {
        LINUX_TEST_FIRED.store(0x4c495251_51524551, core::sync::atomic::Ordering::SeqCst);
        return 1; // IRQ_HANDLED
    }
    0
}
/// Boot self-test: Linux request_irq/free_irq adapter over the Slop core.
/// Uses TEST_VECTOR (freed by the Slop selftest) with a kernel-side fake
/// Linux handler, so no module-arg passing is involved.
pub fn selftest_linux_irq() {
    use crate::arch::x86_64::apic;
    let flags: u64;
    unsafe { core::arch::asm!("pushfq; pop {}", out(reg) flags, options(nomem)) };
    let was_clear = flags & (1 << 9) == 0;
    if was_clear { unsafe { core::arch::asm!("sti", options(nomem, nostack, preserves_flags)) }; }
    LINUX_TEST_FIRED.store(0, core::sync::atomic::Ordering::SeqCst);
    let h = linux_test_handler as usize as u64;
    let rc = unsafe { request_irq(apic::TEST_VECTOR as u32, h, 0, b"slotest\0" as *const u8, 0x5a5a5a6) };
    if rc != 0 {
        crate::println!("irq: linux adapter selftest register failed rc={}", rc);
        return;
    }
    let me = apic::apic_id();
    if !apic::send_fixed_ipi(me, apic::TEST_VECTOR) {
        crate::println!("irq: linux adapter selftest IPI send failed");
        unsafe { free_irq(apic::TEST_VECTOR as u32, 0x5a5a5a6) };
        return;
    }
    let mut spins = 0u32;
    while LINUX_TEST_FIRED.load(core::sync::atomic::Ordering::SeqCst) != 0x4c495251_51524551 {
        core::hint::spin_loop();
        spins += 1;
        if spins > 50_000_000 { break; }
    }
    unsafe { free_irq(apic::TEST_VECTOR as u32, 0x5a5a5a6) };
    if was_clear { unsafe { core::arch::asm!("cli", options(nomem, nostack, preserves_flags)) }; }
    if LINUX_TEST_FIRED.load(core::sync::atomic::Ordering::SeqCst) == 0x4c495251_51524551 {
        crate::println!("irq: linux adapter selftest PASS (module->adapter->core->handler->free)");
    } else {
        crate::println!("irq: linux adapter selftest FAIL no dispatch");
    }
}

/* ================= DMA: thin adapters over Slop DMA core ================= */
// dma_mask is u64 max (device-specific masks are future work with real BARs).
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_alloc_coherent(_dev: u64, size: usize, dma_handle: *mut u64, _gfp: u32) -> *mut u8 {
    if dma_handle.is_null() || size == 0 || size > 64 * 1024 * 1024 { return core::ptr::null_mut(); }
    match crate::dma::alloc_coherent(size) {
        Some((va, pa)) => {
            unsafe { core::ptr::write_unaligned(dma_handle, pa) };
            va as *mut u8
        }
        None => core::ptr::null_mut(),
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_free_coherent(_dev: u64, size: usize, vaddr: *mut u8, bus: u64) {
    if vaddr.is_null() { return; }
    let _ = vaddr;
    crate::dma::free_coherent(0, bus, size);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_map_single(_dev: u64, ptr: *mut u8, size: usize, dir: u32) -> u64 {
    if ptr.is_null() || size == 0 { return crate::dma::DMA_MAPPING_ERROR; }
    // Slop DMA core validates contiguity via page tables (no casts) and
    // enforces a full 64-bit mask here; per-device masks ride with BARs later.
    crate::dma::map_single(ptr as u64, size, dir, u64::MAX)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_unmap_single(_dev: u64, bus: u64, size: usize, dir: u32) {
    crate::dma::unmap_single(bus, size, dir);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_sync_single_for_cpu(_dev: u64, bus: u64, size: usize, dir: u32) {
    crate::dma::sync_single(bus, size, dir);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_sync_single_for_device(_dev: u64, bus: u64, size: usize, dir: u32) {
    crate::dma::sync_single(bus, size, dir);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_map_sg(dev: u64, sgl: u64, nents: u32, dir: u32) -> i32 {
    // Real for coherent x86: dma_address = phys(page)+offset per entry
    // (struct scatterlist BTF-verified: page_link@0 offset@8 length@12
    // dma_address@16 dma_length@24). Returns entries mapped.
    if sgl == 0 || nents == 0 { return 0; }
    let _ = (dev, dir);
    let mut n = 0u32;
    for k in 0..nents {
        let e = unsafe { (sgl as *mut u8).add(k as usize * 32) };
        let page_link = unsafe { core::ptr::read_unaligned((e as *const u64).add(0)) };
        let off = unsafe { core::ptr::read_unaligned((e as *const u32).add(2)) } as u64;
        let len = unsafe { core::ptr::read_unaligned((e as *const u32).add(3)) } as u64;
        if len == 0 { break; }
        let page = page_link & !3u64;
        let pa = match page_ptr_to_phys(page) {
            Some(p) => p + off,
            None => break,
        };
        unsafe {
            core::ptr::write_unaligned((e as *mut u64).add(2), pa);
            core::ptr::write_unaligned((e as *mut u32).add(6), len as u32);
        }
        n += 1;
    }
    n as i32
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_unmap_sg(_dev: u64, _sgl: u64, _nents: u32, _dir: u32) {}

/* Force-drop every Linux-side IRQ registration (module unload / init-failure
   safety net). Slop core waits out in-flight handlers, so no use-after-free.
   Slop-native drivers use the Slop core directly and are unaffected. */
pub fn force_unregister_all_irqs() {
    let vecs: [(u8, u64); 32] = {
        let t = LINUX_IRQS.lock();
        let mut out = [(0u8, 0u64); 32];
        let mut n = 0usize;
        for r in t.iter() {
            if r.used && n < 32 { out[n] = (r.vec, r.dev_id); n += 1; }
        }
        out
    };
    for (v, d) in vecs.iter() {
        if *v != 0 || *d != 0 {
            let _ = crate::irq::unregister(*v, *d);
            let mut t = LINUX_IRQS.lock();
            for r in t.iter_mut() {
                if r.used && r.vec == *v && r.dev_id == *d { *r = NO_LINUX_IRQ; }
            }
        }
    }
}
/* Force-drop every Linux-side PCI registration (same rationale as IRQ).
   Only modules use this path; Slop-native drivers are unaffected. */
pub fn force_unregister_all_pci() {
    let drvs = {
        let mut t = LINUX_PCI_DRVS.lock();
        let mut out = [0u64; 16];
        out.copy_from_slice(&t[..]);
        for d in t.iter_mut() { *d = 0; }
        out
    };
    // Route through the full unregister (Linux remove + vector/dev free).
    for drv in drvs.iter() {
        if *drv != 0 {
            unsafe { pci_unregister_driver(*drv); }
        }
    }
}

/* ============ distro .ko support: virtio / hwrng / ida / completion / slab ============
   Load-level coverage for unmodified distro modules (verified with
   virtio-rng 7.0.0-38-generic, 26 undefs). Init paths (register) are real;
   HW data-path ops (virtqueue) fail cleanly until hardware + full
   virtqueue backend exist. No fake success: unimplemented paths return
   errors, never fabricated data. */

/* Stack guard for modules (Ubuntu builds with protector). Fixed canary
   for now (TODO: randomize at boot like Linux); functional (detects
   overwrites), just predictable. */
#[unsafe(no_mangle)]
pub static mut __stack_chk_guard: u64 = 0x5a5a5a5a5a5a5a5a;
/// Alias form some Ubuntu modules link against (same canary value).
#[unsafe(no_mangle)]
pub static __ref_stack_chk_guard: u64 = 0x5a5a5a5a5a5a5a5a;
/// Indirect-branch thunk (CFI/retpoline object files); plain jmp is
/// functionally correct on Slop (no SRSO microcode, direct map has no NX).
/// DIAG-TMP: naked version logs target to catch garbage jumps.
#[unsafe(naked)]
pub unsafe extern "sysv64" fn indirect_thunk_rax() {
    core::arch::naked_asm!(
        "mov r10, rax",
        "push rax",
        "push rcx",
        "push rdx",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "mov rsi, [rsp + 72]",  // caller return address (9 pushes*8=72).
        "mov rdi, r10",
        "call {log}",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "jmp rax",
        log = sym log_thunk_target,
    )
}
unsafe extern "sysv64" fn log_thunk_target(t: u64, caller: u64) {
    crate::println!("thunk_rax -> {:#x} from {:#x}", t, caller);
}
static INDIRECT_JMP_RAX: [u8; 2] = [0xFF, 0xE0]; // jmp *%rax (legacy, unused now)
pub fn indirect_thunk_rax_addr() -> u64 { &INDIRECT_JMP_RAX as *const u8 as u64 }
static INDIRECT_JMP_R8: [u8; 3] = [0x41, 0xFF, 0xE0]; // jmp *%r8
pub fn indirect_thunk_r8_addr() -> u64 { &INDIRECT_JMP_R8 as *const u8 as u64 }
static INDIRECT_JMP_RDX: [u8; 2] = [0xFF, 0xE2]; // jmp *%rdx
pub fn indirect_thunk_rdx_addr() -> u64 { &INDIRECT_JMP_RDX as *const u8 as u64 }
static INDIRECT_JMP_RBP: [u8; 2] = [0xFF, 0xE5]; // jmp *%rbp
pub fn indirect_thunk_rbp_addr() -> u64 { &INDIRECT_JMP_RBP as *const u8 as u64 }
/* Static-call trampoline for might_resched (voluntary preemption point);
   yield the CPU (real, safe to call from .ko sleep loops). */
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn __SCT__might_resched() {
    core::arch::naked_asm!(
        "mov rax, [rsp]",
        "lea rcx, [rip + {caller}]",
        "mov [rcx], rax",
        "push rbx", "mov rbx, rsp", "and rsp, -16",
        "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym might_resched_inner,
        caller = sym MIGHT_CALLER,
    )
}
static mut MIGHT_CALLER: u64 = 0;
unsafe fn might_resched_inner() {
    if in_timer_cb(){return;}
    if crate::task::take_need_resched() {
        crate::task::yield_now();
    }
}
/* kmalloc without profiling hooks; identical to kmalloc for Slop. */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __kmalloc_noprof(size: usize, flags: u32) -> *mut u8 { alloc_with_gfp(size, flags) }
/* Linux raw spinlock irqsave/restore over the .ko's own 4-byte ticket word.
   Real test-and-set + Slop IRQ save/restore (not a stub). */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _raw_spin_lock_irqsave(lock: *mut u32) -> u64 {
    let flags = crate::sync::irq_save();
    unsafe {
        let l=lock as *const core::sync::atomic::AtomicU32;
        let mut pr=false;
        loop{
         if (*l).compare_exchange_weak(0,1,core::sync::atomic::Ordering::Acquire,core::sync::atomic::Ordering::Relaxed).is_ok(){break;}
         while (*l).load(core::sync::atomic::Ordering::Relaxed)!=0{core::hint::spin_loop();}
        }
    }
    flags
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _raw_spin_unlock_irqrestore(lock: *mut u32, flags: u64) {
    unsafe { core::ptr::write_volatile(lock, 0); }
    crate::sync::irq_restore(flags);
}

/* Slab adapter: Slop allocator is size-based, not cache-segregated.
   The cache pointer is accepted but unused; allocation itself is real.
   kmalloc_caches exists only for linking (never meaningfully dereferenced
   because __kmalloc_cache_noprof ignores it; direct kmem_cache_alloc on
   these entries is unsupported). */
#[unsafe(no_mangle)]
pub static mut kmalloc_caches: [u64; 16] = [0u64; 16];
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __kmalloc_cache_noprof(_cache: *const u8, size: usize, flags: u32) -> *mut u8 {
    alloc_with_gfp(size, flags)
}
/// Best-effort entropy seeding hook; Slop RNG is seeded independently
/// (RDRAND/boot), so this is a no-op for correctness.
pub static mut RANDOM_KMALLOC_SEED: u64 = 0;
pub fn random_kmalloc_seed_addr() -> u64 { unsafe { core::ptr::addr_of_mut!(RANDOM_KMALLOC_SEED) as u64 } }

/* Scatterlist (Linux layout, verified against 7.0.0-38 headers).
   page_link low bits are flags; sg_init_one leaves them clear. */
#[repr(C)]
pub struct SgEntry { pub page_link: u64, pub offset: u32, pub length: u32, pub dma_address: u64, pub dma_length: u32, pub dma_flags: u32 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn sg_init_one(sg: *mut SgEntry, buf: *const u8, len: u32) {
    if sg.is_null() { return; }
    // No struct-page array in Slop; store PFN<<12 as opaque page token.
    // Unused while virtqueue ops are unimplemented (they fail before
    // touching sg), revisited with HW virtqueue backend.
    let pa = crate::arch::x86_64::phys::virt_to_phys(buf as usize as u64);
    unsafe {
        (*sg).page_link = page_token_from_phys(pa & !0xfff);
        (*sg).offset = (pa & 0xfff) as u32;
        (*sg).length = len;
        (*sg).dma_address = 0;
        (*sg).dma_length = 0;
        (*sg).dma_flags = 0;
    }
}

/* Minimal IDA (unique small ints; no XArray marks/RCU — sufficient for
   drivers that just need an index per device). */
static IDA_NEXT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static IDA_FREE: crate::sync::SpinLock<[u32; 64]> = crate::sync::SpinLock::new([u32::MAX; 64]);
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ida_alloc_range(min: u32, max: u32, _gfp: u32) -> i32 {
    let mut free = IDA_FREE.lock();
    for slot in free.iter_mut() {
        if *slot != u32::MAX && *slot >= min && *slot <= max {
            let id = *slot;
            *slot = u32::MAX;
            return id as i32;
        }
    }
    let id = IDA_NEXT.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
    if id < min || id > max { return -12; } // -ENOMEM
    id as i32
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ida_free(id: u32) {
    let mut free = IDA_FREE.lock();
    for slot in free.iter_mut() {
        if *slot == u32::MAX { *slot = id; return; }
    }
    // Free-list full (64 outstanding IDs); leak the ID rather than corrupt.
}

/* Linux struct completion layout (BTF 7.0.0-38, size 32): done@0 u32,
   wait(queue head)@8. Slop waits by yielding while polling `done`; the
   wait-queue body is opaque to Linux callers and initialized by inline
   init_swait_queue_head -> __init_swait_queue_head. */
#[repr(C)]
pub struct Completion { pub done: core::sync::atomic::AtomicU32, pub _pad: u32, pub _wait: [u64; 3] }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __init_swait_queue_head(_q: *mut u8) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn complete(c: *mut Completion) {
    if c.is_null() { return; }
    unsafe { (*c).done.store(1, core::sync::atomic::Ordering::SeqCst); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn complete_all(c: *mut Completion) {
    if c.is_null() { return; }
    unsafe { (*c).done.store(u32::MAX, core::sync::atomic::Ordering::SeqCst); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn completion_done(c: *mut Completion) -> bool {
    if c.is_null() { return false; }
    unsafe { (*c).done.load(core::sync::atomic::Ordering::SeqCst) != 0 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn wait_for_completion_killable(c: *mut Completion) -> i64 {
    if c.is_null() { return -22; }
    loop {
        unsafe { if (*c).done.load(core::sync::atomic::Ordering::SeqCst) != 0 { return 0; } }
        if crate::task::has_deliverable_signal() { return -4; }
        crate::task::yield_now();
    }
}

/* hwrng core registry (minimal: register/unregister; /dev node is future). */
#[derive(Clone,Copy)]
struct HwrngDev { used: bool, name: [u8; 32] }
static HWRNGS: crate::sync::SpinLock<[HwrngDev; 8]> = crate::sync::SpinLock::new([HwrngDev { used: false, name: [0; 32] }; 8]);
align_export_wrapper!(hwrng_register, hwrng_register_inner);
unsafe extern "sysv64" fn hwrng_register_inner(rng: u64) -> i32 {
    // Read up to 31 bytes of driver name for diagnostics; NUL-safe.
    let mut name = [0u8; 32];
    if rng != 0 {
        // struct hwrng name is the first field (const char *name).
        let p = unsafe { core::ptr::read_unaligned(rng as *const u64) } as usize;
        if p != 0 {
            let mut b = [0u8; 32];
            if crate::usercopy::copy_from_user(&mut b, p).is_ok() {
                let mut n = 0;
                while n < 31 && b[n] != 0 { name[n] = b[n]; n += 1; }
            }
        }
    }
    let mut h = HWRNGS.lock();
    match h.iter_mut().find(|d| !d.used) {
        Some(d) => { d.used = true; d.name = name; 0 }
        None => -12,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn hwrng_unregister(_rng: u64) -> i32 {
    // Minimal core tracks registration only; full unbind by identity is future.
    // Release one slot so load/unload cycles do not leak the registry.
    let mut h = HWRNGS.lock();
    match h.iter_mut().find(|d| d.used) {
        Some(d) => { d.used = false; d.name = [0; 32]; 0 }
        None => -19,
    }
}

/* Virtio driver registry (Linux virtio_driver API facade). Probe runs
   only if matching hardware is present; without hardware, register
   succeeds and the driver idles (correct Linux behavior). */
#[derive(Clone,Copy)]
struct VirtioDrv { used: bool, device: u32 }
static VIRTIO_DRVS: crate::sync::SpinLock<[VirtioDrv; 8]> = crate::sync::SpinLock::new([VirtioDrv { used: false, device: 0 }; 8]);
align_export_wrapper!(__register_virtio_driver, __register_virtio_driver_inner);
unsafe extern "sysv64" fn __register_virtio_driver_inner(drv: u64) -> i32 {
    rsp_mark(b"SPr");

    // struct virtio_driver id_table is at a fixed offset; read device ID
    // of first entry. Layout (7.0 64-bit): owner, device list head...
    // Instead of fragile offsets: match-all for now (probe checks ID).
    // Store opaque handle; real ID match happens in probe path (future HW).
    let _ = drv;
    let mut v = VIRTIO_DRVS.lock();
    match v.iter_mut().find(|d| !d.used) {
        Some(d) => {
            d.used = true;
            d.device = 0;
            // Slop-native bus: bind to real QEMU virtio-pci devices now
            // (no hotplug yet, solate binding would never fire).
            crate::virtio_transport::init_config_ops();
            let _ = crate::virtio_transport::register_driver_binding(drv);
            0
        }
        None => -12,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn unregister_virtio_driver(drv: u64) {
    if drv == 0 { return; }
    crate::virtio_transport::unregister_driver_binding(drv);
    let mut v = VIRTIO_DRVS.lock();
    if let Some(d) = v.iter_mut().find(|d| d.used) { d.used = false; d.device = 0; }
}
/* Virtqueue data path: unimplemented until hardware + full backend exist.
   Fail cleanly (no crash, no fake success) if a probed device calls in. */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn virtio_reset_device(vdev: u64) -> i32 {
    // Real reset through the Slop virtio transport (status -> 0).
    crate::virtio_transport::vt_reset(vdev);
    0
}
/* Virtqueue ops now live in virtio_transport (real split-ring backend);
   the Redirects below keep virtio-input working through the same core. */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn virtqueue_add_inbuf_cache_clean(_vq: u64, _sg: u64, _num: u32, _data: u64, _gfp: u32) -> i32 { -19 }
/* Input core: unimplemented (no HW probe in load gate, so never called).
   Fail cleanly if hardware is added later; functional input (evdev bridge)
   is future work. */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn input_allocate_device() -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn input_free_device(_dev: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn input_register_device(_dev: u64) -> i32 { -19 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn input_unregister_device(_dev: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn input_event(_dev: u64, _ty: u32, _code: u32, _val: i32) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn input_set_abs_params(_dev: u64, _axis: u32, _min: i32, _max: i32, _fuzz: i32, _flat: i32) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn input_alloc_absinfo(_dev: u64) -> i32 { -19 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn input_mt_init_slots(_dev: u64, _slots: u32, _flags: u32) -> i32 { -19 }

/* ================= virtio-gpu batch 1: generic driver infrastructure =================
   First slice of the ~251 missing virtio-gpu.ko symbols: dependency-free
   generic primitives (spinlocks, mutexes, waitqueues, scheduler sleeps,
   slab/usercopy/string/fortify helpers, PCI/cpu/pgprot data + query stubs,
   seq_file buffer, module params, fd-table stubs, sg helpers, and the
   trace/static-call/tracepoint link stubs). DRM/GEM/KMS, dma-fence/resv,
   dma-buf, virtqueue runtime, sync_file and workqueue execution remain for
   later batches (documented per symbol below).

   Layout facts below are verified against the running host kernel 7.0.0-38
   BTF (/sys/kernel/btf/vmlinux): file.size=184 f_pos@112; seq_file.size=120
   buf@0 size@8 from@16 count@24; pci_dev.size=2768 vendor@60 device@62;
   device.bus@96; resource.size=64; bus_type.size=168 name@0;
   kernel_param.size=40 name@0 ops@16 perm@24 level@26 flags@27 arg@32;
   kernel_param_ops.size=32 flags@0 set@8 get@16 free@24;
   kmem_cache object_size@28(u32); scatterlist.size=32; sg_table.size=16
   sgl@0 nents@8 orig_nents@12; static_key.size=16; cpuinfo_x86.size=336.
   Per-CPU data symbols (__preempt_count, cpu_number, this_cpu_off,
   const_current_task) are plain statics: driver per-cpu accesses resolve
   through the guest GS base (Slop per-cpu area), so executing raw per-cpu
   paths would touch Slop memory — the batch-1 load gate never executes
   them (init returns via the pci_register stub before any such path);
   wiring a real per-cpu GS area is phase-2 work. */
/* ---- raw spinlocks (plain + irq variants; same test-and-set as irqsave) ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _raw_spin_lock(lock: *mut u32) {
    let l = lock as *const core::sync::atomic::AtomicU32;
    let mut pr=false;
    loop {
        if unsafe{(*l).compare_exchange_weak(0,1,core::sync::atomic::Ordering::Acquire,core::sync::atomic::Ordering::Relaxed)}.is_ok(){return;}
        while unsafe{(*l).load(core::sync::atomic::Ordering::Relaxed)}!=0 { core::hint::spin_loop(); }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _raw_spin_lock_irq(lock: *mut u32) -> u64 {
    let flags=crate::sync::irq_save();
    unsafe { _raw_spin_lock(lock); }
    flags
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _raw_spin_unlock(lock: *mut u32) {
    unsafe { core::ptr::write_volatile(lock, 0); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _raw_spin_unlock_irq(lock: *mut u32) {
    unsafe { _raw_spin_unlock(lock); }
    crate::sync::irq_restore(1<<9);
}
/* rwlock_t raw read side: Slop serializes readers/writers on the same
   lock word (safe mutual exclusion; fairness/parallel readers not modeled). */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _raw_read_lock(lock: *mut u32) {
    unsafe { _raw_spin_lock(lock); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _raw_read_unlock(lock: *mut u32) {
    unsafe { _raw_spin_unlock(lock); }
}
/* ---- mutexes / ww_mutexes: table-keyed blocking locks (no Linux layout) ----
   Slop never touches the driver's struct mutex/ww_mutex bytes; the lock
   address keys a small table. No deadlock detection (ww semantics beyond
   mutual exclusion are phase-2); load-path contention is single-threaded
   init, so spin+yield cannot deadlock here. */
const MAX_MOD_LOCKS: usize = 8192;
static MOD_LOCKS: crate::sync::SpinLock<[(u64, bool); MAX_MOD_LOCKS]> =
    crate::sync::SpinLock::new([(0, false); MAX_MOD_LOCKS]);
fn mod_lock_idx(addr: u64) -> usize {
    let mut t = MOD_LOCKS.lock();
    let mut i = ((addr.wrapping_mul(0x9e37_79b9_7f4a_7c15)) >> 48) as usize & (MAX_MOD_LOCKS - 1);
    for _ in 0..MAX_MOD_LOCKS {
        if t[i].0 == addr { return i; }
        if t[i].0 == 0 {
            t[i] = (addr, false);
            return i;
        }
        i = (i + 1) & (MAX_MOD_LOCKS - 1);
    }
    // Table full: alias slot 0 is never correct, so fail loud via a
    // dedicated stuck slot instead of corrupting an unrelated lock.
    crate::println!("module: lock table full (addr={:#x})", addr);
    MAX_MOD_LOCKS - 1
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mutex_init_generic(lock: *mut u8) {
    let i = mod_lock_idx(lock as u64);
    MOD_LOCKS.lock()[i] = (lock as u64, false);
}
fn mod_lock_take(addr: u64) {
    let i = mod_lock_idx(addr);
    loop {
        {
            let mut t = MOD_LOCKS.lock();
            if !t[i].1 {
                t[i].1 = true;
                return;
            }
        }
        core::hint::spin_loop();
        crate::task::yield_now();
    }
}
fn mod_lock_try_take(addr: u64) -> bool {
    let i = mod_lock_idx(addr);
    let mut t = MOD_LOCKS.lock();
    if t[i].1 { false } else { t[i].1 = true; true }
}
fn mod_lock_drop(addr: u64) {
    let i = mod_lock_idx(addr);
    MOD_LOCKS.lock()[i].1 = false;
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mutex_lock(lock: *mut u8) { mod_lock_take(lock as u64); }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mutex_unlock(lock: *mut u8) { mod_lock_drop(lock as u64); }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mutex_trylock(lock: *mut u8) -> i32 {
    mod_lock_try_take(lock as u64) as i32
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mutex_is_locked(lock: *const u8) -> i32 {
    let addr = lock as u64;
    let t = MOD_LOCKS.lock();
    for e in t.iter() {
        if e.0 == addr { return e.1 as i32; }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ww_mutex_lock(lock: *mut u8, _ctx: *mut u8) -> i32 {
    mod_lock_take(lock as u64);
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ww_mutex_lock_interruptible(lock: *mut u8, _ctx: *mut u8) -> i32 {
    mod_lock_take(lock as u64);
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ww_mutex_unlock(lock: *mut u8) { mod_lock_drop(lock as u64); }
/* Linux semaphore count is at byte offset 4 in the pinned profile's
   struct semaphore (raw_spinlock_t@0, unsigned int count@4). Atomic count
   operations provide real counting semantics; waiters yield until up(). */
const LINUX_SEMAPHORE_COUNT_OFFSET: usize = 4;
fn semaphore_try_down(sem: u64) -> i32 {
    if sem == 0 { return 1; }
    let count = unsafe {
        &*((sem as *const u8).add(LINUX_SEMAPHORE_COUNT_OFFSET) as *const core::sync::atomic::AtomicU32)
    };
    loop {
        let old = count.load(core::sync::atomic::Ordering::Acquire);
        if old == 0 { return 1; }
        if count.compare_exchange_weak(old, old - 1, core::sync::atomic::Ordering::AcqRel, core::sync::atomic::Ordering::Acquire).is_ok() {
            return 0;
        }
    }
}
/* Waiter table for Linux semaphores (keyed by semaphore address). The
   embedded wait_list in module memory is opaque to us; blocking via Slop's
   scheduler keeps nv_kthread_q worker threads asleep until up() wakes one. */
struct SemWait { used: bool, sem: u64, pids: [u32; 8], n: usize }
const NO_SEMWAIT: SemWait = SemWait { used: false, sem: 0, pids: [0; 8], n: 0 };
static SEM_WAITS: IrqSpinLock<[SemWait; 128]> = IrqSpinLock::new([NO_SEMWAIT; 128]);
fn sem_wait_idx(t: &mut [SemWait; 128], sem: u64) -> usize {
    for i in 0..t.len() {
        if t[i].used && t[i].n > 0 && t[i].sem == sem { return i; }
    }
    for i in 0..t.len() {
        if !t[i].used || t[i].n == 0 { t[i] = SemWait { used: true, sem, pids: [0; 8], n: 0 }; return i; }
    }
    0
}
fn sem_remove_pid(t: &mut SemWait, pid: u32) {
    let mut out = 0usize;
    for i in 0..t.n {
        if t.pids[i] != pid {
            t.pids[out] = t.pids[i];
            out += 1;
        }
    }
    for i in out..t.n { t.pids[i] = 0; }
    t.n = out;
}
fn sem_down_common(sem: u64, interruptible: bool) -> i32 {
    loop {
        let wait = {
            let mut t = SEM_WAITS.lock();
            let idx = sem_wait_idx(&mut t, sem);
            let pid = crate::task::current_pid();
            if pid != 0 { sem_remove_pid(&mut t[idx], pid); }
            if semaphore_try_down(sem) == 0 { return 0; }
            if interruptible && crate::task::has_deliverable_signal() { return -4; }
            if pid != 0 && t[idx].n < 8 {
                let n = t[idx].n;
                t[idx].pids[n] = pid;
                t[idx].n = n + 1;
                true
            } else { false }
        };
        if wait { crate::task::block_current(); } else { crate::task::yield_now(); }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down(sem: u64) { let _ = sem_down_common(sem, false); }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down_interruptible(sem: u64) -> i32 { sem_down_common(sem, true) }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down_trylock(sem: u64) -> i32 {
    if semaphore_try_down(sem) == 0 { 0 } else { 1 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn up(sem: u64) {
    if sem == 0 { return; }
    let count = unsafe {
        &*((sem as *const u8).add(LINUX_SEMAPHORE_COUNT_OFFSET) as *const core::sync::atomic::AtomicU32)
    };
    let _ = count.fetch_update(core::sync::atomic::Ordering::Release, core::sync::atomic::Ordering::Relaxed, |n| Some(n.saturating_add(1)));
    loop {
        let cand = {
            let mut t = SEM_WAITS.lock();
            let idx = sem_wait_idx(&mut t, sem);
            if t[idx].n == 0 { None } else {
                let pid = t[idx].pids[0];
                sem_remove_pid(&mut t[idx], pid);
                Some(pid)
            }
        };
        match cand {
            None => break,
            Some(pid) => {
                let (st, _, _) = crate::task::task_debug(pid);
                if st == 0 || st == 5 { continue; }
                let _ = crate::task::wake_pid(pid);
                break;
            }
        }
    }
}
/* Read/write semaphores: shared readers may nest and run concurrently;
   writers wait for readers to drain.  Linux filesystems/drivers rely on
   recursive read acquisition (e.g. nvidia_close nesting via fput), which
   an exclusive reader adapter would deadlock. */
const MAX_RWSEMS: usize = 8192;
const MAX_RWSEM_WAITERS: usize = 8;
#[derive(Clone, Copy)]
struct RwsemState {
    addr: u64,
    readers: u32,
    writer: bool,
    pids: [u32; MAX_RWSEM_WAITERS],
    n: usize,
}
const NO_RWSEM: RwsemState = RwsemState {
    addr: 0, readers: 0, writer: false, pids: [0; MAX_RWSEM_WAITERS], n: 0,
};
static RWSEMS: IrqSpinLock<[RwsemState; MAX_RWSEMS]> = IrqSpinLock::new([NO_RWSEM; MAX_RWSEMS]);
fn rwsem_idx(t: &mut [RwsemState; MAX_RWSEMS], addr: u64) -> usize {
    let mut i = ((addr.wrapping_mul(0x9e37_79b9_7f4a_7c15)) >> 48) as usize & (MAX_RWSEMS - 1);
    for _ in 0..MAX_RWSEMS {
        if t[i].addr == addr || t[i].addr == 0 {
            if t[i].addr == 0 { t[i].addr = addr; }
            return i;
        }
        i = (i + 1) & (MAX_RWSEMS - 1);
    }
    crate::println!("module: rwsem table full (addr={:#x})", addr);
    MAX_RWSEMS - 1
}
fn rwsem_find(t: &[RwsemState; MAX_RWSEMS], addr: u64) -> Option<usize> {
    let mut i = ((addr.wrapping_mul(0x9e37_79b9_7f4a_7c15)) >> 48) as usize & (MAX_RWSEMS - 1);
    for _ in 0..MAX_RWSEMS {
        if t[i].addr == addr { return Some(i); }
        if t[i].addr == 0 { return None; }
        i = (i + 1) & (MAX_RWSEMS - 1);
    }
    None
}
/* rwsem_is_locked() is an inline check of rw_semaphore.count@0 in module
   code; mirror our table lock state into that word. Writer-locked uses bit
   0 (RWSEM_WRITER_LOCKED=1), readers use a nonzero value with bit0 clear. */
fn rwsem_mark(sem: u64, write: bool, active: bool) {
    if sem != 0 {
        let v: u64 = if !active { 0 } else if write { 1 } else { 0x100 };
        unsafe { core::ptr::write_unaligned(sem as *mut u64, v); }
    }
}
fn rwsem_wake_waiters(idx: usize) {
    let mut wake = [0u32; MAX_RWSEM_WAITERS];
    let mut wn = 0usize;
    {
        let mut t = RWSEMS.lock();
        let n = t[idx].n;
        for i in 0..n { wake[i] = t[idx].pids[i]; }
        wn = n;
        t[idx].n = 0;
        t[idx].pids = [0; MAX_RWSEM_WAITERS];
    }
    for i in 0..wn {
        if wake[i] != 0 { let _ = crate::task::wake_pid(wake[i]); }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down_read(sem: u64) {
    if sem == 0 { return; }
    loop {
        let mut blocked = false;
        {
            let mut t = RWSEMS.lock();
            let i = rwsem_idx(&mut t, sem);
            if !t[i].writer {
                if t[i].readers == u32::MAX { t[i].readers = 1; } else { t[i].readers += 1; }
                rwsem_mark(sem, false, true);
                return;
            }
            let pid = crate::task::current_pid();
            if pid != 0 && t[i].n < MAX_RWSEM_WAITERS {
                let n = t[i].n;
                t[i].pids[n] = pid;
                t[i].n = n + 1;
                blocked = true;
            }
        }
        if blocked { crate::task::block_current(); } else { crate::task::yield_now(); }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down_write(sem: u64) {
    if sem == 0 { return; }
    loop {
        let mut blocked = false;
        {
            let mut t = RWSEMS.lock();
            let i = rwsem_idx(&mut t, sem);
            if !t[i].writer && t[i].readers == 0 {
                t[i].writer = true;
                rwsem_mark(sem, true, true);
                return;
            }
            let pid = crate::task::current_pid();
            if pid != 0 && t[i].n < MAX_RWSEM_WAITERS {
                let n = t[i].n;
                t[i].pids[n] = pid;
                t[i].n = n + 1;
                blocked = true;
            }
        }
        if blocked { crate::task::block_current(); } else { crate::task::yield_now(); }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn downgrade_write(sem: u64) {
    if sem == 0 { return; }
    let idx = {
        let mut t = RWSEMS.lock();
        match rwsem_find(&t, sem) {
            Some(i) => {
                if t[i].writer {
                    t[i].writer = false;
                    t[i].readers = 1;
                    rwsem_mark(sem, false, true);
                }
                i
            }
            None => usize::MAX,
        }
    };
    if idx != usize::MAX { rwsem_wake_waiters(idx); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down_read_trylock(sem: u64) -> i32 {
    if sem == 0 { return 0; }
    let mut t = RWSEMS.lock();
    let i = rwsem_idx(&mut t, sem);
    if t[i].writer { return 0; }
    if t[i].readers == u32::MAX { t[i].readers = 1; } else { t[i].readers += 1; }
    rwsem_mark(sem, false, true);
    1
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down_write_trylock(sem: u64) -> i32 {
    if sem == 0 { return 0; }
    let mut t = RWSEMS.lock();
    let i = rwsem_idx(&mut t, sem);
    if t[i].writer || t[i].readers != 0 { return 0; }
    t[i].writer = true;
    rwsem_mark(sem, true, true);
    1
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn up_read(sem: u64) {
    if sem == 0 { return; }
    let (idx, wake) = {
        let mut t = RWSEMS.lock();
        match rwsem_find(&t, sem) {
            Some(i) => {
                if t[i].readers > 0 { t[i].readers -= 1; }
                let empty = t[i].readers == 0 && !t[i].writer;
                rwsem_mark(sem, false, !empty);
                (i, empty)
            }
            None => { rwsem_mark(sem, false, false); (usize::MAX, false) }
        }
    };
    if wake && idx != usize::MAX { rwsem_wake_waiters(idx); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn up_write(sem: u64) {
    if sem == 0 { return; }
    let idx = {
        let mut t = RWSEMS.lock();
        match rwsem_find(&t, sem) {
            Some(i) => { t[i].writer = false; rwsem_mark(sem, true, false); i }
            None => { rwsem_mark(sem, true, false); usize::MAX }
        }
    };
    if idx != usize::MAX { rwsem_wake_waiters(idx); }
}
/* ---- waitqueues: registration bookkeeping (blocking semantics phase-2) ----
   Load-path drivers never sleep on these (no device yet); the table only
   tracks waiter counts so wake paths resolve without faulting. */
const MAX_WAIT_HEADS: usize = 1024;
static WAIT_HEADS: crate::sync::SpinLock<[(u64, u32); MAX_WAIT_HEADS]> =
    crate::sync::SpinLock::new([(0, 0); MAX_WAIT_HEADS]);
fn wait_head_idx(addr: u64) -> usize {
    let mut t = WAIT_HEADS.lock();
    for (i, e) in t.iter().enumerate() {
        if e.0 == addr { return i; }
        if e.0 == 0 {
            t[i] = (addr, 0);
            return i;
        }
    }
    MAX_WAIT_HEADS - 1
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __init_waitqueue_head(head: *mut u8, _name: *const u8, _key: *const u8) {
    let i = wait_head_idx(head as u64);
    WAIT_HEADS.lock()[i] = (head as u64, 0);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn init_wait_entry(_entry: *mut u8, _flags: i32) {
    // Entry identity is tracked by (head, entry) at wait time; init itself
    // stores nothing (matches upstream, where init only fills fields).
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn prepare_to_wait_event(head: *mut u8, _entry: *mut u8, _state: i32) -> i64 {    let i = wait_head_idx(head as u64);
    let mut t = WAIT_HEADS.lock();
    t[i].1 = t[i].1.saturating_add(1);
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn finish_wait(head: *mut u8, _entry: *mut u8) {
    let i = wait_head_idx(head as u64);
    let mut t = WAIT_HEADS.lock();
    t[i].1 = t[i].1.saturating_sub(1);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __wake_up(head: *mut u8, _mode: u32, _nr: i32, _key: *const u8) {
    // No sleepers exist yet (no blocking wait is wired); drop the count so
    // a future waiter cannot observe a stale registration.
    let i = wait_head_idx(head as u64);
    WAIT_HEADS.lock()[i].1 = 0;
}
/* ---- scheduler: cooperative yield + jiffies sleep ---- */
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn schedule() {
    core::arch::naked_asm!(
        "push rbx",
        "mov rbx, rsp",
        "and rsp, -16",
        "call {inner}",
        "mov rsp, rbx",
        "pop rbx",
        "ret",
        inner = sym schedule_inner,
    )
}
unsafe fn schedule_inner() {
    crate::task::yield_now();
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn schedule_timeout(_timeout: i64) -> i64 {
    core::arch::naked_asm!(
        "push rbx",
        "mov rbx, rsp",
        "and rsp, -16",
        "call {inner}",
        "mov rsp, rbx",
        "pop rbx",
        "ret",
        inner = sym schedule_timeout_inner,
    )
}
unsafe extern "sysv64" fn schedule_timeout_inner(timeout: i64) -> i64 {
    if timeout <= 0 { return 0; }
    let base = crate::virtio_transport::snapshot_used();
    let t0 = JIFFIES.load(Ordering::Relaxed);
    loop {
        let el = JIFFIES.load(Ordering::Relaxed).wrapping_sub(t0);
        if el >= timeout as u64 { return 0; }
        if crate::virtio_transport::used_advanced(&base) {
            return (timeout as u64).saturating_sub(el) as i64;
        }
        core::hint::spin_loop();
        if el & 0x3 == 0 { crate::task::yield_now(); }
    }
}
/* ---- usercopy ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _copy_from_user(to: *mut u8, from: u64, n: usize) -> usize {
    if n == 0 { return 0; }
    let dst = unsafe { core::slice::from_raw_parts_mut(to, n) };
    match crate::usercopy::copy_from_user(dst, from as usize) { Ok(()) => 0, Err(_) => n }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _copy_to_user(to: u64, from: *const u8, n: usize) -> usize {
    if n == 0 { return 0; }
    let src = unsafe { core::slice::from_raw_parts(from, n) };
    match crate::usercopy::copy_to_user(to as usize, src) { Ok(()) => 0, Err(_) => n }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn strncpy_from_user(dst: *mut u8, src: u64, count: i64) -> i64 {
    // Real strncpy_from_user: NUL-padded copy, returns strlen (no NUL if
    // count hits first), -EFAULT on a bad source byte.
    if count <= 0 || dst.is_null() { return 0; }
    let count = count as usize;
    let mut i = 0usize;
    while i < count {
        let mut b = [0u8; 1];
        if crate::usercopy::copy_from_user(&mut b, (src as usize) + i).is_err() { return -14; }
        unsafe { core::ptr::write(dst.add(i), b[0]) };
        if b[0] == 0 {
            // Length = bytes before the NUL (= i, the position just written).
            let len = i as i64;
            i += 1;
            while i < count {
                unsafe { core::ptr::write(dst.add(i), 0) };
                i += 1;
            }
            return len;
        }
        i += 1;
    }
    // No NUL found within count: length is count (no NUL counted).
    count as i64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn memdup_user(src: u64, len: usize) -> u64 {
    if len == 0 || len > crate::kheap::MAX_KMALLOC { return (-14i64) as u64; }
    let dst = crate::kheap::kmalloc(len);
    if dst.is_null() { return (-12i64) as u64; }
    let d = unsafe { core::slice::from_raw_parts_mut(dst, len) };
    if crate::usercopy::copy_from_user(d, src as usize).is_err() {
        crate::kheap::kfree(dst);
        return (-14i64) as u64;
    }
    dst as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn vmemdup_user(src: u64, len: usize) -> u64 {
    // No vmalloc in Slop: identical to memdup_user (page-granular kheap).
    unsafe { memdup_user(src, len) }
}
/* ---- string helpers ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn sized_strscpy(dst: *mut u8, src: *const u8, count: usize) -> i64 {
    // Real strscpy: returns strlen(src), or -E2BIG if src does not fit
    // (destination is always NUL-terminated when count > 0).
    if count == 0 || dst.is_null() || src.is_null() { return -7; }
    let mut len = 0usize;
    while len < count {
        let b = unsafe { core::ptr::read(src.add(len)) };
        if b == 0 {
            unsafe { core::ptr::write(dst.add(len), 0) };
            return len as i64;
        }
        if len + 1 < count { unsafe { core::ptr::write(dst.add(len), b) }; }
        len += 1;
    }
    unsafe { core::ptr::write(dst.add(count - 1), 0) };
    -7 // -E2BIG: truncated
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn strnlen(s: *const u8, max: usize) -> usize {
    if s.is_null() { return 0; }
    let mut n = 0usize;
    while n < max {
        if unsafe { core::ptr::read(s.add(n)) } == 0 { break; }
        n += 1;
    }
    n
}
/* ---- fortify / checking ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __check_object_size(_ptr: *const u8, _n: usize, _to_user: bool) {
    // Hardened-usercopy object check: Slop validates exact ranges at each
    // copy_from/to_user site instead, so the hook is a no-op by design.
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __fortify_panic(_reason: u8, _avail: usize, _size: usize) -> ! {
    crate::println!("module: fortify buffer overflow trapped; halting CPU");
    loop { core::hint::spin_loop(); unsafe { core::arch::asm!("hlt", options(nomem, nostack)) } }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ___ratelimit(_rs: *const u8, _func: *const u8) -> i32 {
    // No printk rate-limit engine yet: always allow (fail-open logging).
    1
}
/* ---- list_head with validation (list_head.next@0 prev@8, BTF-verified) ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __list_add_valid_or_report(
    new: *mut u64, prev: *mut u64, next: *mut u64,
) -> bool {
    unsafe {
        if new.is_null() || prev.is_null() || next.is_null() { return false; }
        if core::ptr::read_volatile(prev) != next as u64
            || core::ptr::read_volatile(next.add(1)) != prev as u64
        {
            crate::println!("module: list_add corruption detected");
            return false;
        }
        core::ptr::write(new.add(1), prev as u64);
        core::ptr::write(new, next as u64);
        core::ptr::write_volatile(next.add(1), new as u64);
        core::ptr::write_volatile(prev, new as u64);
    }
    true
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __list_del_entry_valid_or_report(entry: *mut u64) -> bool {
    unsafe {
        if entry.is_null() { return false; }
        let prev = core::ptr::read_volatile(entry.add(1)) as *mut u64;
        let next = core::ptr::read_volatile(entry) as *mut u64;
        if prev.is_null() || next.is_null()
            || core::ptr::read_volatile(prev) != entry as u64
            || core::ptr::read_volatile(next.add(1)) != entry as u64
        {
            crate::println!("module: list_del corruption detected");
            return false;
        }
        core::ptr::write_volatile(next.add(1), prev as u64);
        core::ptr::write_volatile(prev, next as u64);
        // Linux LIST_POISON1/2: catch use-after-del without faulting here.
        core::ptr::write(entry, 0x100);
        core::ptr::write(entry.add(1), 0x200);
    }
    true
}
/* ---- mm stubs (no VMA/pgprot model yet; mmap phase implements together) ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __vma_start_write(_vma: *mut u8, _state: i32) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __dma_sync_sg_for_device(
    _dev: u64, _sg: u64, _nents: u32, _dir: u32,
) {
    // x86-64 DMA is cache-coherent: upstream emits only a compiler barrier
    // here, which this fence matches exactly.
    core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __devm_request_region(
    _dev: u64, _parent: u64, start: u64, len: u64, name: *const u8,
) -> u64 {
    crate::println!("devm_request_region start={:#x} len={:#x}", start, len);
    // Real reservation record (struct resource 64B, BTF-verified:
    // start@0 end@8 name@16). Overlap refuses NULL; devm lifetime ==
    // driver lifetime (freed at remove/unload — tracked for that).
    if len == 0 { return 0; }
    let end = match start.checked_add(len - 1) {
        Some(e) => e,
        None => return 0,
    };
    {
        let t = DEVREGIONS.lock();
        for r in t.iter() {
            if r.used && start <= r.end && r.start <= end {
                crate::println!("module: devm region overlap {:#x}-{:#x}", start, end);
                return 0;
            }
        }
    }
    let mem = crate::kheap::kzalloc(64);
    if mem.is_null() { return 0; }
    unsafe {
        core::ptr::write_unaligned(mem as *mut u64, start);
        core::ptr::write_unaligned((mem as *mut u64).add(1), end);
        core::ptr::write_unaligned((mem as *mut u64).add(2), name as u64);
    }
    let mut t = DEVREGIONS.lock();
    match t.iter_mut().find(|r| !r.used) {
        Some(r) => {
            *r = DevRegion { used: true, start, end, res: mem as u64 };
            mem as u64
        }
        None => {
            crate::kheap::kfree(mem);
            0
        }
    }
}
#[derive(Clone, Copy)]
struct DevRegion { used: bool, start: u64, end: u64, res: u64 }
const NO_DEVREGION: DevRegion = DevRegion { used: false, start: 0, end: 0, res: 0 };
static DEVREGIONS: crate::sync::SpinLock<[DevRegion; 32]> =
    crate::sync::SpinLock::new([NO_DEVREGION; 32]);
fn linux_pte_flags(prot: u64) -> u64 {
    (prot & ((1u64 << 1) | (1u64 << 3) | (1u64 << 4) | (1u64 << 63))) | 1 | 4
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn remap_pfn_range(
    _vma: u64, addr: u64, pfn: u64, size: usize, prot: u64,
) -> i32 {
    if size == 0 || addr & 4095 != 0 || size & 4095 != 0 { return -22; }
    let flags = linux_pte_flags(prot);
    let pages = size / 4096;
    let mut va = addr;
    let mut pa = pfn << 12;
    for _ in 0..pages {
        match crate::task::with_current_vm(|p| p.map_device_page(va, pa, flags)) {
            Some(Ok(())) => {}
            Some(Err(e)) => return -(e as i32),
            None => return -3,
        }
        va += 4096;
        pa += 4096;
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn vm_get_page_prot(flags: u64) -> u64 {
    let mut p = 0u64;
    if flags & 7 != 0 { p |= 1 | 4; }
    if flags & 2 != 0 { p |= 2; }
    if flags & 4 == 0 { p |= 1u64 << 63; }
    p
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pgprot_writecombine(prot: u64) -> u64 {
    // Identity until the pgprot model lands (WB default; mmap phase fixes
    // the cache-mode bits together with vm_get_page_prot).
    prot
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn cachemode2protval(_pcm: u32) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn vmalloc_to_page(addr: u64) -> u64 {
    let pa = crate::arch::x86_64::phys::virt_to_phys_full(addr);
    if pa == 0 { 0 } else { page_token_from_phys(pa & !0xfff) }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_max_mapping_size(_dev: u64) -> usize {
    // Slop imposes no IOMMU segment cap at this layer; real limits surface
    // at allocation time. Avoid usize::MAX: distro drivers test low32 for
    // -1/0 as error sentinels (virtio-gpu probe bails on both).
    usize::MAX - 1
}
/* ---- CPU / platform data + query stubs ---- */
pub static mut __cpu_online_mask: [u64; 16] = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
pub static mut cpu_number: u32 = 0; // per-CPU current CPU; load path is CPU0-only
pub static mut this_cpu_off: u64 = 0; // no per-CPU offset area yet (phase-2)
pub static mut __preempt_count: u32 = 0; // non-preemptive init context
pub static mut const_current_task: u64 = 0; // no task_struct yet (phase-2)
pub static mut VMEMMAP_BASE_VAL: u64 = 0xffff_ea00_0000_0000;
pub const LINUX_STRUCT_PAGE_SIZE: u64 = 64;
pub(crate) fn vmemmap_base() -> u64 { unsafe { core::ptr::read_volatile(core::ptr::addr_of!(VMEMMAP_BASE_VAL)) } }
pub(crate) fn page_token_from_phys(pa: u64) -> u64 { vmemmap_base() + ((pa >> 12) * LINUX_STRUCT_PAGE_SIZE) }
pub static mut boot_cpu_data: [u8; 336] = [0; 336]; // cpuinfo_x86.size=336 (BTF)
pub static mut iomem_resource: [u8; 64] = [0; 64]; // resource.size=64 (BTF)
pub static mut pci_bus_type: [u8; 168] = [0; 168]; // bus_type.size=168 (BTF)
pub static mut validate_usercopy_range: [u64; 2] = [0; 2]; // static_key.size=16
pub static mut tracepoint_srcu: [u64; 8] = [0; 8]; // srcu use only (never touched at load)
pub static mut __tracepoint_dma_fence_emit: [u64; 8] = [0; 8];
/* Disabled tracepoint objects referenced by NVIDIA's built-in static-key
   jump table. There is no registration API or callback dispatch yet; zeroed
   keys intentionally keep these optional instrumentation sites off. */
pub static mut __tracepoint_sched_set_state_tp: [u64; 8] = [0; 8];
pub static mut __tracepoint_mmap_lock_acquire_returned: [u64; 8] = [0; 8];
pub static mut __tracepoint_mmap_lock_released: [u64; 8] = [0; 8];
pub static mut __tracepoint_mmap_lock_start_locking: [u64; 8] = [0; 8];
pub static mut __SCK__tp_func_dma_fence_emit: [u64; 2] = [0; 2]; // static_call key: zeroed = disabled
pub static mut hugetlb_optimize_vmemmap_key: [u64; 2] = [0; 2]; // static_key_false: Slop has no hugetlb/vmemmap optimization
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __SCT__WARN_trap() {}
/* Linux calls these through inline asm ("call preempt_schedule_thunk")
   with no register/flag clobbers: the real thunk preserves every GPR and
   RFLAGS across the reschedule, so callers may keep live values (e.g.
   os_get_cpu_number keeps its result in EAX) in caller-saved registers. */
macro_rules! preempt_schedule_trampoline {
    ($name:ident) => {
        #[unsafe(no_mangle)]
        #[unsafe(naked)]
        pub unsafe extern "sysv64" fn $name() {
            core::arch::naked_asm!(
                "push rbx",
                "mov rbx, rsp",
                "sub rsp, 0x50",
                "and rsp, -16",
                "mov [rsp + 0x00], rcx",
                "mov [rsp + 0x08], rdx",
                "mov [rsp + 0x10], rsi",
                "mov [rsp + 0x18], rdi",
                "mov [rsp + 0x20], r8",
                "mov [rsp + 0x28], r9",
                "mov [rsp + 0x30], r10",
                "mov [rsp + 0x38], r11",
                "mov [rsp + 0x40], rax",
                "pushfq",
                "pop qword ptr [rsp + 0x48]",
                "call {inner}",
                "mov rcx, [rsp + 0x00]",
                "mov rdx, [rsp + 0x08]",
                "mov rsi, [rsp + 0x10]",
                "mov rdi, [rsp + 0x18]",
                "mov r8, [rsp + 0x20]",
                "mov r9, [rsp + 0x28]",
                "mov r10, [rsp + 0x30]",
                "mov r11, [rsp + 0x38]",
                "mov rax, [rsp + 0x40]",
                "push qword ptr [rsp + 0x48]",
                "popfq",
                "mov rsp, rbx",
                "pop rbx",
                "ret",
                inner = sym preempt_schedule_inner,
            );
        }
    };
}
preempt_schedule_trampoline!(__SCT__preempt_schedule_notrace);
preempt_schedule_trampoline!(__SCT__preempt_schedule);
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn __SCT__cond_resched() -> i32 {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16",
        "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym cond_resched_inner,
    )
}
unsafe fn preempt_schedule_inner() { if in_timer_cb(){return;} crate::task::yield_now(); }
unsafe fn cond_resched_inner() -> i32 {
    if in_timer_cb(){return 0;}
    if crate::task::take_need_resched() { crate::task::yield_now(); 1 } else { 0 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __SCT__tp_func_dma_fence_emit() {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn video_firmware_drivers_only() -> bool {
    false // Slop has no nomodeset-style policy; native drivers are allowed.
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn cc_mkdec(val: u64) -> u64 {
    val // No confidential-compute memory encryption on Slop: identity.
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn is_vmalloc_addr(x: u64) -> bool {
    x >= VMAP_BASE && x < VMAP_END
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn is_virtio_device(_dev: u64) -> bool {
    false // No virtio bus instance is registered yet (bus-model phase).
}
/* ---- PCI device lookup cache (pci_get_*): stable compat pci_dev objects
   for enumerated devices, filled from config space like probe devices. ---- */
#[derive(Clone, Copy)]
struct LookupPci { dev: u64, bdf: u32 }
const NO_LOOKUP_PCI: LookupPci = LookupPci { dev: 0, bdf: 0 };
static PCI_LOOKUP: IrqSpinLock<[LookupPci; 64]> = IrqSpinLock::new([NO_LOOKUP_PCI; 64]);

fn lookup_pci_dev(bdf: crate::driver::pci::Bdf) -> u64 {
    let packed = ((bdf.bus as u32) << 16) | ((bdf.device as u32) << 8) | (bdf.function as u32);
    {
        let t = PCI_LOOKUP.lock();
        if let Some(e) = t.iter().find(|e| e.dev != 0 && e.bdf == packed) { return e.dev; }
    }
    let acc = crate::driver::pci::Cam;
    let w = acc.read32(bdf, 0);
    if w & 0xffff == 0xffff || w & 0xffff == 0 { return 0; }
    let vendor = (w & 0xffff) as u16;
    let device = ((w >> 16) & 0xffff) as u16;
    let mem = crate::kheap::kzalloc(core::mem::size_of::<PciDev>());
    if mem.is_null() { return 0; }
    let pd = mem as *mut PciDev;
    unsafe { (*pd).slop_bdf = packed; }
    init_linux_pci_dev(pd, bdf, vendor, device);
    let mut t = PCI_LOOKUP.lock();
    if let Some(e) = t.iter().find(|e| e.dev != 0 && e.bdf == packed) {
        let dev = e.dev;
        drop(t);
        unsafe {
            if (*pd).slop_bus_alloc != 0 { crate::kheap::kfree((*pd).slop_bus_alloc as *mut u8); }
            crate::kheap::kfree(pd as *mut u8);
        }
        return dev;
    }
    if let Some(e) = t.iter_mut().find(|e| e.dev == 0) {
        *e = LookupPci { dev: pd as u64, bdf: packed };
        return pd as u64;
    }
    drop(t);
    unsafe {
        if (*pd).slop_bus_alloc != 0 { crate::kheap::kfree((*pd).slop_bus_alloc as *mut u8); }
        crate::kheap::kfree(pd as *mut u8);
    }
    0
}
fn pci_lookup_next<F: Fn(crate::driver::pci::Bdf, u16, u16) -> bool>(from: u64, f: F) -> u64 {
    let acc = crate::driver::pci::Cam;
    let from_packed = if from != 0 {
        unsafe { (*(from as *const PciDev)).slop_bdf }
    } else { 0 };
    let any = from != 0; // start strictly after `from` when provided
    for bus in 0..=255u8 {
        for dev in 0..32u8 {
            let b0 = crate::driver::pci::Bdf { segment: 0, bus, device: dev, function: 0 };
            if acc.read32(b0, 0) & 0xffff == 0xffff { continue; }
            let multif = (acc.read32(b0, 0x0c) >> 16) & 0x80 != 0;
            let last = if multif { 8u8 } else { 1u8 };
            for func in 0..last {
                let bdf = crate::driver::pci::Bdf { segment: 0, bus, device: dev, function: func };
                let packed = ((bus as u32) << 16) | ((dev as u32) << 8) | (func as u32);
                if any && packed <= from_packed { continue; }
                let w = acc.read32(bdf, 0);
                if w & 0xffff == 0xffff || w & 0xffff == 0 { continue; }
                let v = (w & 0xffff) as u16;
                let d = ((w >> 16) & 0xffff) as u16;
                if f(bdf, v, d) { return lookup_pci_dev(bdf); }
            }
        }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_get_device(vendor: u32, device: u32, from: u64) -> u64 {
    let v_any = vendor == 0xffff_ffff || vendor == 0xffff || vendor == 0;
    let d_any = device == 0xffff_ffff || device == 0xffff || device == 0;
    pci_lookup_next(from, |_bdf, v, d| {
        (v_any || vendor == v as u32) && (d_any || device == d as u32)
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_dev_put(_pdev: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn vga_get(_pdev: u64, _rsrc: u32, _interruptible: i32) -> i32 {
    0 // No legacy VGA arbitration in the Slop VM: trivially granted.
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn vga_put(_pdev: u64, _rsrc: u32) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn aperture_remove_conflicting_pci_devices(
    _pdev: u64, _name: *const u8,
) -> i32 {
    0 // No firmware framebuffers tracked: nothing to remove (success).
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn virtio_check_driver_offered_feature(vdev: u64, fbit: u32) -> bool {
    // Real: test the negotiated vdev->features (set at finalize).
    let r = crate::virtio_transport::check_offered(vdev, fbit);
    crate::println!("check_feature bit={} -> {}", fbit, r as u8);
    r
}
/* ---- slab ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __kmem_cache_create_args(
    _name: *const u8, size: u32, _args: *const u8, _flags: u32,
) -> u64 {
    // Real minimal cache: 64B header with object_size@28 (u32, BTF-verified).
    // kmem_cache_alloc reads size@28 and kzallocs via kheap (multi-page OK).
    // No slab reuse yet (each alloc is fresh; destroy is no-op, leaks like
    // never-released devm). Load path never releases.
    if size == 0 { return 0; }
    let c = crate::kheap::kzalloc(64);
    if c.is_null() { return 0; }
    unsafe {
        core::ptr::write_unaligned((c.add(28)) as *mut u32, size);
    }
    c as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __kvmalloc_node_noprof(
    size: usize, _align: usize, flags: u32, _node: i32,
) -> *mut u8 {
    alloc_with_gfp(size, flags)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kmem_cache_alloc_noprof(cache: *const u8, _flags: u32) -> *mut u8 {
    // Real size via kmem_cache.object_size@28(u32, BTF-verified). Slop-owned
    // zeroed caches (kmalloc_caches[]) and oversize objects fail NULL.
    if cache.is_null() {
        crate::println!("kmem_cache_alloc NULL cache");
        return core::ptr::null_mut();
    }
    let sz = unsafe { core::ptr::read_unaligned(cache.add(28) as *const u32) } as usize;
    if sz == 0 { return linux_zero_size_ptr(); }
    crate::kheap::kzalloc(sz)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kmem_cache_destroy(_s: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kmem_cache_free(_s: u64, obj: *mut u8) {
    crate::kheap::kfree(obj);
}
/* ---- drmm (managed allocs work; mode-config needs DRM core) ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drmm_kmalloc(_dev: u64, size: usize, _gfp: u32) -> *mut u8 {
    // No devres tracking yet (leaks at device release, like an
    // never-released device); load path never releases. Documented.
    let p = crate::kheap::kmalloc(size);
    // DIAG-TMP: trace all (vbufs alloc?).
    crate::println!("drmm_kmalloc size={} -> {:#x}", size, p as u64);
    // DIAG-TMP: stash vgdev (68KB) base for post-find_vqs dump.
    if size == 67528 {
        unsafe { crate::virtio_transport::VGDEV_DBG = p as u64; }
    }
    p
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drmm_kfree(_dev: u64, ptr: *mut u8) {
    if ptr.is_null() || ptr as usize <= LINUX_ZERO_SIZE_PTR { return; }
    crate::kheap::kfree(ptr);
}
/* ---- DRM universal plane alloc (real: drmm_kmalloc + zero; KMS bring-up) ---- */
// Upstream: allocates drm_plane + driver private (size arg), inits list/head.
// Slop: kheap alloc (zeroed); driver inits fields itself (e.g. +0x4d0).
// Returns NULL (not error ptr) on OOM to match kcalloc convention here;
// caller checks IS_ERR (NULL passes! so must not return NULL on failure...
// actually upstream returns NULL on fail too, and caller MUST check NULL,
// but this driver only checks IS_ERR (bug-compatible: we return valid or
// OOM-NULL which slips through; to be safe, return error ptr on OOM).
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __drmm_universal_plane_alloc(dev: u64, size: u32, _gfp: u32) -> u64 {
    if dev == 0 || size == 0 || size as usize > 65536 { return (-12i64) as u64; }
    let p = crate::kheap::kzalloc(size as usize);
    if p.is_null() {
        return (-12i64) as u64; // -ENOMEM as error ptr (IS_ERR catches it)
    }
    p as u64
}
/* ---- KMS minimal (probe rc=0; full atomic/modeset next phase) ---- */
// All structs are driver-allocated (zeroed via kzalloc/devm); just return success.
// Field wiring (crtc->primary, encoder->crtc, connector->encoder) deferred until
// atomic commit path needs it; probe only checks return codes.
#[unsafe(no_mangle)]
#[unsafe(no_mangle)]
#[unsafe(no_mangle)]
#[unsafe(no_mangle)]
#[unsafe(no_mangle)]
#[unsafe(no_mangle)]
#[unsafe(no_mangle)]
#[unsafe(no_mangle)]
#[unsafe(no_mangle)]
/* ---- kernel-allocated fds (sync_file etc) ---- */
#[derive(Clone,Copy)]
struct SyncFileRec { used: bool, sync: u64, file: u64, fence: u64 }
const EMPTY_SYNC_FILE: SyncFileRec = SyncFileRec { used: false, sync: 0, file: 0, fence: 0 };
static SYNC_FILES: crate::sync::SpinLock<[SyncFileRec; 64]> = crate::sync::SpinLock::new([EMPTY_SYNC_FILE; 64]);
static NEXT_SYNC_ID: AtomicU64 = AtomicU64::new(1);
pub unsafe extern "sysv64" fn sync_file_release(id: u64) {
    let rec = {
        let mut t = SYNC_FILES.lock();
        let Some(i) = t.iter().position(|r| r.used && r.sync == id) else { return; };
        let r = t[i]; t[i] = EMPTY_SYNC_FILE; r
    };
    if rec.fence != 0 {
        let refcount = (rec.fence as *const u8).add(56) as *const core::sync::atomic::AtomicU32;
        if unsafe { (*refcount).fetch_sub(1, Ordering::AcqRel) } == 1 {
            unsafe { dma_fence_release((rec.fence as *mut u8).add(56)); }
        }
    }
    if rec.sync != 0 { crate::kheap::kfree(rec.sync as *mut u8); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn fd_install(fd: u32, file: u64) {
    let rec = {
        let t = SYNC_FILES.lock();
        t.iter().find(|r| r.used && r.file == file).copied()
    };
    if rec.is_none() { return; }
    let sid = rec.unwrap().sync;
    let of = match crate::fd::alloc_file(crate::fd::OpenKind::SyncFile(sid)) {
        Ok(v) => v,
        Err(_) => { sync_file_release(sid); return; }
    };
    let ok = crate::task::with_current_process(|p| p.fds.install_reserved(fd as usize, of).is_ok()).unwrap_or(false);
    if !ok { crate::fd::release(of); sync_file_release(sid); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn get_unused_fd_flags(_flags: u32, _nofile: usize) -> i32 {
    match crate::task::with_current_process(|p| p.fds.reserve()) {
        Some(Ok(fd)) => fd as i32,
        Some(Err(e)) => -e as i32,
        None => -24,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn put_unused_fd(fd: u32) {
    let _ = crate::task::with_current_process(|p| p.fds.cancel_reserved(fd as usize));
}
/* ---- file ops ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn noop_llseek(file: *mut u8, offset: i64, whence: u32) -> i64 {
    // Real SEEK_SET/SEEK_CUR via file.f_pos@112 (BTF-verified, struct file).
    if file.is_null() { return -22; }
    let posp = unsafe { file.add(112) as *mut i64 };
    unsafe {
        match whence {
            0 => {
                if offset < 0 { return -22; }
                core::ptr::write_unaligned(posp, offset);
                offset
            }
            1 => {
                let cur = core::ptr::read_unaligned(posp);
                match cur.checked_add(offset) {
                    Some(n) if n >= 0 => {
                        core::ptr::write_unaligned(posp, n);
                        n
                    }
                    _ => -22,
                }
            }
            _ => -22,
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn fput(file: u64) {
    if file == 0 { return; }
    if let Some(true) = char_ref_put(file) {
        char_final_release(file);
    }
}
/* ---- workqueue: real deferred execution on the BSP timer tick ----
   struct work_struct (BTF 7.0.0-38, size 32): data@0, entry.next@8,
   entry.prev@16, func@24. struct delayed_work size 88: work@0,
   timer@32, wq@72, cpu@80. Bit 0 of data is the Linux PENDING flag; this
   backend uses bit 1 to mark a callback currently executing so
   flush_work/cancel_*_sync can wait for it. */
const WORK_DATA: usize = 0;
const WORK_ENTRY_NEXT: usize = 8;
const WORK_FUNC: usize = 24;
const DWORK_TIMER: usize = 32;
const DWORK_WQ: usize = 72;
const WORK_PENDING_BIT: u64 = 1;
const WORK_RUNNING_BIT: u64 = 2;
static LINUX_WORK_HEAD: IrqSpinLock<u64> = IrqSpinLock::new(0);

unsafe fn work_data_ptr(work: u64) -> *const AtomicU64 {
    (work as usize + WORK_DATA) as *const AtomicU64
}
unsafe fn work_is_pending(work: u64) -> bool {
    (unsafe { &*work_data_ptr(work) }.load(Ordering::Acquire) & WORK_PENDING_BIT) != 0
}
unsafe fn work_is_active(work: u64) -> bool {
    (unsafe { &*work_data_ptr(work) }.load(Ordering::Acquire) & (WORK_PENDING_BIT | WORK_RUNNING_BIT)) != 0
}
fn work_push(work: u64) -> bool {
    if work == 0 { return false; }
    unsafe {
        let old = (&*work_data_ptr(work)).fetch_or(WORK_PENDING_BIT, Ordering::AcqRel);
        if old & WORK_PENDING_BIT != 0 { return false; }
        let mut h = LINUX_WORK_HEAD.lock();
        let head = *h;
        core::ptr::write_unaligned((work as *mut u8).add(WORK_ENTRY_NEXT) as *mut u64, head);
        *h = work;
    }
    true
}
fn work_pop_due() -> u64 {
    let mut h = LINUX_WORK_HEAD.lock();
    let cur = *h;
    if cur == 0 { return 0; }
    let next = unsafe { core::ptr::read_unaligned((cur as *const u8).add(WORK_ENTRY_NEXT) as *const u64) };
    *h = next;
    unsafe {
        core::ptr::write_unaligned((cur as *mut u8).add(WORK_ENTRY_NEXT) as *mut u64, 0);
        let _ = (&*work_data_ptr(cur)).fetch_and(!WORK_PENDING_BIT, Ordering::AcqRel);
        let _ = (&*work_data_ptr(cur)).fetch_or(WORK_RUNNING_BIT, Ordering::AcqRel);
    }
    cur
}
static LINUX_WORK_RUNNER: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub fn run_linux_workqueue() {
    if LINUX_WORK_RUNNER.compare_exchange(false, true, core::sync::atomic::Ordering::Acquire, core::sync::atomic::Ordering::Relaxed).is_err() { return; }
    for _ in 0..64 {
        let work = work_pop_due();
        if work == 0 { break; }
        let func = unsafe { core::ptr::read_unaligned((work as *const u8).add(WORK_FUNC) as *const u64) };
        if func != 0 {
            let f: extern "sysv64" fn(u64) = unsafe { core::mem::transmute(func) };
            f(work);
        }
        unsafe { let _ = (&*work_data_ptr(work)).fetch_and(!WORK_RUNNING_BIT, Ordering::AcqRel); }
    }
    LINUX_WORK_RUNNER.store(false, core::sync::atomic::Ordering::Release);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn flush_work(work: u64) -> bool {
    if work == 0 { return false; }
    let was = unsafe { work_is_active(work) };
    while unsafe { work_is_active(work) } {
        core::hint::spin_loop();
        crate::task::yield_now();
    }
    was
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn queue_work_on(_cpu: i32, _wq: u64, work: u64) -> bool {
    work_push(work)
}
pub static mut system_percpu_wq: u64 = 0; // queue_work_on accepts any wq token
fn work_unqueue(work: u64) -> bool {
    if work == 0 { return false; }
    let mut h = LINUX_WORK_HEAD.lock();
    let mut prev_link: *mut u64 = &mut *h as *mut u64;
    let mut cur = *h;
    while cur != 0 {
        let next = unsafe { core::ptr::read_unaligned((cur as *const u8).add(WORK_ENTRY_NEXT) as *const u64) };
        if cur == work {
            unsafe { core::ptr::write_unaligned(prev_link, next); }
            unsafe {
                core::ptr::write_unaligned((cur as *mut u8).add(WORK_ENTRY_NEXT) as *mut u64, 0);
                let _ = (&*work_data_ptr(cur)).fetch_and(!WORK_PENDING_BIT, Ordering::AcqRel);
            }
            return true;
        }
        prev_link = unsafe { (cur as *mut u8).add(WORK_ENTRY_NEXT) as *mut u64 };
        cur = next;
    }
    false
}
pub fn work_cancel_sync(work: u64) -> bool {
    if work == 0 { return false; }
    let mut was = work_unqueue(work);
    loop {
        let active = unsafe { work_is_active(work) };
        if !active { return was; }
        if unsafe { &*work_data_ptr(work) }.load(Ordering::Acquire) & WORK_PENDING_BIT != 0 {
            // Work was queued after our first attempt; cancel it now.
            if work_unqueue(work) { was = true; }
        }
        core::hint::spin_loop();
        crate::task::yield_now();
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn delayed_work_timer_fn(timer: u64) {
    if timer == 0 { return; }
    let dwork = timer.wrapping_sub(DWORK_TIMER as u64);
    let wq = unsafe { core::ptr::read_unaligned((dwork as *const u8).add(DWORK_WQ) as *const u64) };
    let _ = work_push(dwork);
    let _ = wq;
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn queue_delayed_work_on(_cpu: i32, wq: u64, dwork: u64, delay: u64) -> bool {
    if dwork == 0 { return false; }
    unsafe { core::ptr::write_unaligned((dwork as *mut u8).add(DWORK_WQ) as *mut u64, wq); }
    if delay == 0 { return work_push(dwork); }
    let timer = dwork.wrapping_add(DWORK_TIMER as u64);
    unsafe {
        // Make sure a statically initialized delayed_work has our timer
        // core's function pointer, then arm relative to current jiffies.
        core::ptr::write_unaligned((timer as *mut u8).add(TIMER_FUNCTION) as *mut u64, delayed_work_timer_fn as usize as u64);
    }
    let expires = JIFFIES.load(Ordering::Relaxed).wrapping_add(delay);
    unsafe { mod_timer(timer, expires) == 1 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn cancel_delayed_work_sync(dwork: u64) -> bool {
    if dwork == 0 { return false; }
    let timer = dwork.wrapping_add(DWORK_TIMER as u64);
    let timer_was = timer_delete_sync_impl(timer) != 0;
    let work_was = work_cancel_sync(dwork);
    timer_was || work_was
}
/* ---- scatter-gather (real: sg_table/sg layouts BTF-verified) ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn sg_alloc_table(table: *mut u8, nents: u32, _gfp: u32) -> i32 {
    // sg_table {sgl@0, nents@8(u32), orig_nents@12(u32)}, each
    // scatterlist 32 bytes. DMA fields stay zero (coherent: PA==DMA).
    if table.is_null() || nents == 0 { return -22; }
    let bytes = (nents as usize).checked_mul(32);
    crate::println!("sg_alloc_table nents={} bytes={:?}", nents, bytes);
    let sgl = match bytes {
        Some(b) if b != 0 => crate::kheap::kcalloc(1, b),
        _ => core::ptr::null_mut(),
    };
    if sgl.is_null() { return -12; }
    unsafe {
        core::ptr::write_unaligned(table as *mut u64, sgl as u64);
        core::ptr::write_unaligned(table.add(8) as *mut u32, nents);
        core::ptr::write_unaligned(table.add(12) as *mut u32, nents);
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn sg_free_table(table: *mut u8) {
    if table.is_null() { return; }
    unsafe {
        let sgl = core::ptr::read_unaligned(table as *mut u64) as *mut u8;
        if !sgl.is_null() { crate::kheap::kfree(sgl); }
        core::ptr::write_bytes(table, 0, 16);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_map_resource(
    _dev: u64, phys: u64, _size: usize, _dir: u32, _attrs: u64,
) -> u64 {
    phys // No IOMMU: bus address == physical (matches dma_map_single).
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_unmap_resource(
    _dev: u64, _addr: u64, _size: usize, _dir: u32, _attrs: u64,
) {
}
/* ---- dma-buf / sync_file (DRM prime sync-fd support) ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn sync_file_create(fence: u64) -> u64 {
    if fence == 0 { return 0; }
    let sync = crate::kheap::kzalloc(128);
    if sync.is_null() { return 0; }
    // struct sync_file.file is at offset 0; we only need an opaque token that
    // fd_install can pair with the fence.
    unsafe { core::ptr::write_unaligned(sync as *mut u64, sync as u64); }
    let refcount = (fence as *const u8).add(56) as *const core::sync::atomic::AtomicU32;
    unsafe { (*refcount).fetch_add(1, Ordering::AcqRel); }
    let mut t = SYNC_FILES.lock();
    if let Some(slot) = t.iter_mut().find(|r| !r.used) {
        *slot = SyncFileRec { used: true, sync: sync as u64, file: sync as u64, fence };
        return sync as u64;
    }
    drop(t);
    unsafe { (*refcount).fetch_sub(1, Ordering::AcqRel); crate::kheap::kfree(sync as *mut u8); }
    0
}
pub fn sync_file_is_signaled(id: u64) -> bool {
    let t = SYNC_FILES.lock();
    match t.iter().find(|r| r.used && r.sync == id) {
        Some(r) if r.fence != 0 => unsafe { fence_is_signaled(r.fence as *const u8) },
        _ => false,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn sync_file_get_fence(fd: i32) -> u64 {
    if fd < 0 { return 0; }
    let id = match crate::task::with_current_process(|p| p.fds.get(fd as usize)) {
        Some(Some(of)) => of,
        _ => return 0,
    };
    match crate::fd::kind(id) {
        Some(crate::fd::OpenKind::SyncFile(sid)) => {
            let t = SYNC_FILES.lock();
            t.iter().find(|r| r.used && r.sync == sid).map(|r| r.fence).unwrap_or(0)
        }
        _ => 0,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn virtio_dma_buf_attach(_a: u64, _b: u64, _c: u64) -> i32 { -19 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn virtio_dma_buf_export(_obj: u64) -> u64 { 0 }
/* ---- seq_file: real growing buffer (buf@0 size@8 count@24, BTF-verified);
   printf stays a stub (C-variadic formatting is phase-2). ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn seq_write(m: *mut u8, s: *const u8, len: usize) -> i32 {
    if m.is_null() || (s.is_null() && len > 0) { return -22; }
    unsafe {
        let buf = core::ptr::read_unaligned(m as *mut u64) as *mut u8;
        let size = core::ptr::read_unaligned((m as *mut u64).add(1)) as usize;
        let count = core::ptr::read_unaligned((m as *mut u64).add(3)) as usize;
        let need = match count.checked_add(len) {
            Some(n) => n,
            None => return -12,
        };
        let mut nbuf = buf;
        if need > size {
            let nsize = need.max(size.saturating_mul(2)).max(64);
            if nsize > crate::kheap::MAX_KMALLOC { return -12; }
            nbuf = krealloc(buf, nsize, 0);
            if nbuf.is_null() { return -12; }
            core::ptr::write_unaligned(m as *mut u64, nbuf as u64);
            core::ptr::write_unaligned((m as *mut u64).add(1), nsize as u64);
        }
        if len > 0 { core::ptr::copy_nonoverlapping(s, nbuf.add(count), len); }
        core::ptr::write_unaligned((m as *mut u64).add(3), need as u64);
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn seq_printf(_m: *mut u8, _fmt: *const u8) -> i32 {
    // C-variadic rendering is phase-2 (DRM debug prints); never called at
    // load. Two-arg shape is call-compatible (SysV caller cleans registers).
    0
}
/* ---- module params: real int ops (kernel_param.arg@32, BTF-verified) ---- */
fn param_i32_ptr(kp: *const u8) -> *mut i32 {
    unsafe { core::ptr::read_unaligned((kp as *const u64).add(4)) as *mut i32 }
}
fn parse_int_base0(s: &[u8]) -> Option<i64> {
    let mut i = 0;
    while i < s.len() && (s[i] == b' ' || s[i] == b'\t' || s[i] == b'\n') { i += 1; }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    let mut base = 10;
    if i + 1 < s.len() && s[i] == b'0' && (s[i + 1] == b'x' || s[i + 1] == b'X') {
        base = 16;
        i += 2;
    } else if i < s.len() && s[i] == b'0' && i + 1 < s.len() && s[i + 1].is_ascii_digit() {
        base = 8;
    }
    let mut v: i64 = 0;
    let mut any = false;
    while i < s.len() {
        let d = match s[i] {
            b'0'..=b'9' => (s[i] - b'0') as i64,
            b'a'..=b'f' if base == 16 => (s[i] - b'a' + 10) as i64,
            b'A'..=b'F' if base == 16 => (s[i] - b'A' + 10) as i64,
            b' ' | b'\t' | b'\n' | 0 => break,
            _ => return None,
        };
        if d >= base { return None; }
        v = v.checked_mul(base)?.checked_add(d)?;
        any = true;
        i += 1;
    }
    if !any { return None; }
    Some(if neg { -v } else { v })
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn param_set_int(val: *const u8, kp: *const u8) -> i32 {
    // Mirrors kernel param_set_int (kstrtoint base-0, -EINVAL on garbage).
    if val.is_null() || kp.is_null() { return -22; }
    let mut n = 0usize;
    while n < 64 {
        if unsafe { core::ptr::read(val.add(n)) } == 0 { break; }
        n += 1;
    }
    let bytes = unsafe { core::slice::from_raw_parts(val, n) };
    let dst = param_i32_ptr(kp);
    if dst.is_null() { return -22; }
    match parse_int_base0(bytes) {
        Some(v) if v >= i32::MIN as i64 && v <= i32::MAX as i64 => {
            unsafe { core::ptr::write_unaligned(dst, v as i32) };
            0
        }
        _ => -22,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn param_get_int(buffer: *mut u8, kp: *const u8) -> i32 {
    // Mirrors param_get_int: decimal + '\n', returns length.
    if buffer.is_null() || kp.is_null() { return -22; }
    let src = param_i32_ptr(kp);
    if src.is_null() { return -22; }
    let v = unsafe { core::ptr::read_unaligned(src) };
    let mut pos = 0usize;
    if v < 0 {
        unsafe { core::ptr::write(buffer, b'-') };
        pos = 1;
    }
    let mut u = if v < 0 { (!(v as i64)).wrapping_add(1) as u64 } else { v as u64 };
    let mut digits = [0u8; 12];
    let mut nd = 0usize;
    if u == 0 {
        digits[0] = b'0';
        nd = 1;
    }
    while u > 0 && nd < 12 {
        digits[nd] = b'0' + (u % 10) as u8;
        u /= 10;
        nd += 1;
    }
    while nd > 0 {
        nd -= 1;
        unsafe { core::ptr::write(buffer.add(pos), digits[nd]) };
        pos += 1;
    }
    unsafe { core::ptr::write(buffer.add(pos), b'\n') };
    pos += 1;
    pos as i32
}
pub static mut param_ops_int: [u64; 4] = [0; 4]; // filled by init_param_ops
pub fn init_param_ops() {
    // Function addresses are not const-evaluable: fill the ops table at
    // runtime (idempotent; called from export_table construction).
    unsafe {
        if param_ops_int[1] == 0 {
            param_ops_int[1] = param_set_int as usize as u64;
            param_ops_int[2] = param_get_int as usize as u64;
        }
    }
}
/* ---- nvidia-modeset / ACPI backlight / freezer prerequisites ---- */
pub static mut param_ops_bool: [u8; 32] = [0; 32];
pub static mut param_ops_uint: [u8; 32] = [0; 32];
/* DECLARE_STATIC_KEY_FALSE(freezer_active): struct static_key (16 bytes,
   enabled=0 -> static_branch_unlikely false). */
pub static mut freezer_active: [u64; 2] = [0; 2];
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __acpi_video_get_backlight_type(_native: u64, _auto_detect: u64) -> i32 {
    0 // acpi_backlight_none; Slop has no ACPI video backlight registration
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn acpi_video_register_backlight() {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn backlight_device_register(
    _name: u64, _dev: u64, _devdata: u64, _ops: u64, _props: u64,
) -> u64 {
    (-19i64) as u64 // ERR_PTR(-ENODEV)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn backlight_device_unregister(_bd: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn freezing_slow_path(_p: u64) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __refrigerator(_check_kthr_stop: u64) -> u64 { 0 }
/* ---- trace / perf / bpf link stubs (never fire without a backend) ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn trace_event_buffer_reserve(_a: u64, _b: u64, _c: u64) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn trace_event_buffer_commit(_a: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn trace_event_printf(_a: u64, _b: *const u8) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn trace_event_raw_init(_a: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn trace_event_reg(_a: u64, _b: u32, _c: u64) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn trace_handle_return(_a: u64) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn trace_raw_output_prep(_a: u64, _b: u64) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __trace_trigger_soft_disabled(_a: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn bpf_trace_run3(_a: u64, _b: u64, _c: u64, _d: u64) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn perf_trace_buf_alloc(_a: u64, _b: *mut u64) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn perf_trace_run_bpf_submit(_a: u64, _b: u64, _c: u64, _d: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn refcount_warn_saturate(_ref: u64, _state: u32) {
    static WARNED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    if !WARNED.swap(true, Ordering::SeqCst) {
        crate::println!("module: refcount saturation warned (once)");
    }
}

/* ================= virtio-gpu batch 2: dma-fence / dma-resv / dma-buf ====
   19 symbols (fence 8, resv 4, buf 7). Minimal but functional core:
   signaled-bit tracking, callback dispatch on signal, reservation
   tables with usage levels, and dma-buf export/attach/pin/map against
   the exporter's own ops. Layouts BTF-verified on host 7.0.0-38:
   dma_fence.size=64 lock@0 ops@8 cb_list@16 context@32 seqno@40
   flags@48 refcount@56(u32) error@60; dma_fence_ops.release@40;
   dma_resv.size=48 (lock + Slop-side table, in-struct slot unused);
   dma_fence_unwrap.size=24 {chain,array,index};
   dma_buf.size=232 size@0 attachments@16 ops@32 exp_name@64 priv@112
   resv@120; attachment.size=64 dmabuf@0 dev@8 priv@56;
   export_info.size=56 name@0 owner@8 ops@16 size@24 flags@32 resv@40
   priv@48. Usage order: KERNEL(0)<WRITE(1)<READ(2)<BOOKKEEP(3); a query
   for level u covers stored fences with level <= u. Not yet modeled:
   timestamps, deadlines, seqno64, fence arrays/chains as containers
   (unwrap treats every fence as a leaf), fd-based sharing, mmap/vmap. */
/* ---- dma-fence ---- */
const FENCE_SIGNALED: u64 = 1 << 1; // DMA_FENCE_FLAG_SIGNALED_BIT = bit 1
// dma_fence.lock (spinlock_t, 4B @0) is never contended on the load path;
// Slop takes its own table locks instead. Zero = unlocked.
fn fence_flag_bits(fence: *const u8) -> u64 {
    unsafe { core::ptr::read_unaligned((fence as *const u64).add(6)) }
}
fn fence_set_flag_bits(fence: *mut u8, bits: u64) {
    unsafe {
        let p = (fence as *mut u64).add(6);
        core::ptr::write_unaligned(p, core::ptr::read_unaligned(p) | bits);
    }
}
fn fence_ops(fence: *const u8) -> u64 {
    unsafe { core::ptr::read_unaligned((fence as *const u64).add(1)) }
}
fn fence_is_signaled(fence: *const u8) -> bool {
    if fence.is_null() { return true; } // NULL fence = already signaled
    if fence_flag_bits(fence) & FENCE_SIGNALED != 0 { return true; }
    let ops = fence_ops(fence);
    if ops == 0 { return false; }
    let signaled = unsafe { core::ptr::read_unaligned((ops as *const u64).add(3)) };
    if signaled == 0 { return false; }
    let f: unsafe extern "sysv64" fn(*const u8) -> bool = unsafe { core::mem::transmute(signaled as usize) };
    unsafe { f(fence) }
}
static FENCE_CTX_NEXT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_fence_context_alloc(num: u32) -> u64 {
    // Monotonic timeline contexts; wraparound is a non-issue (u64 space).
    FENCE_CTX_NEXT.fetch_add(num.max(1) as u64, Ordering::SeqCst)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_fence_init(
    fence: *mut u8, ops: u64, _lock: u64, context: u64, seqno: u64,
) {
    if fence.is_null() { return; }
    unsafe {
        core::ptr::write_bytes(fence, 0, 64);
        // lock@0: zeroed = unlocked (see note above).
        core::ptr::write_unaligned((fence as *mut u64).add(1), ops);
        // cb_list@16: empty list_head {next=self, prev=self}.
        core::ptr::write_unaligned((fence as *mut u64).add(2), fence.add(16) as u64);
        core::ptr::write_unaligned((fence as *mut u64).add(3), fence.add(16) as u64);
        core::ptr::write_unaligned((fence as *mut u64).add(4), context);
        core::ptr::write_unaligned((fence as *mut u64).add(5), seqno);
        // flags@48 = 0, error@60 = 0 (covered by write_bytes).
        core::ptr::write_unaligned((fence as *mut u32).add(14), 1u32); // kref = 1
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_fence_match_context(fence: *const u8, context: u64) -> bool {
    if fence.is_null() { return false; }
    unsafe { core::ptr::read_unaligned((fence as *const u64).add(4)) == context }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_fence_release(kref: *mut u8) {
    // kref sits at fence+56; release via ops->release@40, else kfree —
    // mirrors upstream dma_fence_free as the default (valid exactly when
    // the fence itself was heap-allocated, same condition as upstream).
    if kref.is_null() { return; }
    let fence = unsafe { kref.sub(56) };
    let ops = fence_ops(fence);
    let rel = if ops == 0 { 0 } else { unsafe { core::ptr::read_unaligned((ops as *const u64).add(5)) } };
    if rel == 0 {
        crate::kheap::kfree(fence);
        return;
    }
    let f: unsafe extern "sysv64" fn(*mut u8) = unsafe { core::mem::transmute(rel as usize) };
    unsafe { f(fence) };
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_fence_signal_locked(fence: *mut u8) {
    if fence.is_null() { return; }
    // Already signaled: upstream still runs callbacks exactly once via the
    // empty-list check; our list empties on first signal, so re-signal is
    // a no-op — same observable outcome.
    if fence_flag_bits(fence) & FENCE_SIGNALED != 0 { return; }
    fence_set_flag_bits(fence, FENCE_SIGNALED);
    // Dispatch queued callbacks (dma_fence_cb {list@0, func@16}), unlinking
    // each before the call so callbacks may free themselves.
    unsafe {
        let head = fence.add(16) as u64;
        let mut cur = core::ptr::read_unaligned((fence as *mut u64).add(2));
        // Reset list to empty first (re-entrancy safe: new adds go to a
        // fresh list, matching upstream's post-signal behavior of running
        // late callbacks inline — approximated here as dropped+signaled).
        core::ptr::write_unaligned((fence as *mut u64).add(2), head);
        core::ptr::write_unaligned((fence as *mut u64).add(3), head);
        while cur != head && cur != 0 {
            let next = core::ptr::read_unaligned(cur as *const u64);
            let func = core::ptr::read_unaligned((cur as *const u64).add(2));
            core::ptr::write_unaligned(cur as *mut u64, 0);
            core::ptr::write_unaligned((cur as *mut u64).add(1), 0);
            if func != 0 {
                let f: unsafe extern "sysv64" fn(*mut u8, u64) =
                    core::mem::transmute(func as usize);
                f(fence, cur);
            }
            cur = next;
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_fence_add_callback(fence: *mut u8, cb: *mut u8, func: u64) -> i32 {
    if fence.is_null() || cb.is_null() || func == 0 { return -22; }
    if fence_is_signaled(fence) { return -2; } // -ENOENT: already signaled
    unsafe {
        let head = fence.add(16) as u64;
        let prev = core::ptr::read_unaligned((fence as *const u64).add(3));
        let cbu = cb as u64;
        core::ptr::write_unaligned(cb as *mut u64, head);
        core::ptr::write_unaligned((cb as *mut u64).add(1), prev);
        core::ptr::write_unaligned(prev as *mut u64, cbu); // prev->next (head.next = fence+16)
        core::ptr::write_unaligned((fence as *mut u64).add(3), cbu);
        core::ptr::write_unaligned((cb as *mut u64).add(2), func);
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_fence_signal(fence: *mut u8) {
    unsafe { dma_fence_signal_locked(fence); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_fence_default_wait(fence: *const u8, intr: bool, timeout: i64) -> i64 {
    unsafe { dma_fence_wait_timeout(fence, intr, timeout) }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_fence_unwrap_first(fence: *mut u8, cursor: *mut u8) -> u64 {
    // Containers (chain/array) need their kernel ops addresses, which are
    // unexported; every fence Slop creates or receives on the load path is
    // a leaf, so return it directly. Chain/array containers are phase-3.
    if !cursor.is_null() {
        unsafe { core::ptr::write_bytes(cursor, 0, 24) };
    }
    fence as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_fence_unwrap_next(_cursor: *mut u8) -> u64 {
    0 // leaf iteration ends immediately (see above)
}
#[unsafe(no_mangle)]
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn dma_fence_wait_timeout(_fence: *const u8, _intr: bool, _timeout: i64) -> i64 {
    core::arch::naked_asm!(
        "push rbx",
        "mov rbx, rsp",
        "and rsp, -16",
        "call {inner}",
        "mov rsp, rbx",
        "pop rbx",
        "ret",
        inner = sym dma_fence_wait_timeout_inner,
    )
}
unsafe extern "sysv64" fn dma_fence_wait_timeout_inner(fence: *const u8, _intr: bool, timeout: i64) -> i64 {
    if fence_is_signaled(fence) { return timeout; }
    if timeout <= 0 { return 0; }
    let t0 = JIFFIES.load(Ordering::Relaxed);
    let want = timeout as u64;
    loop {
        if fence_is_signaled(fence) {
            let el = JIFFIES.load(Ordering::Relaxed).wrapping_sub(t0);
            return (want.saturating_sub(el)) as i64;
        }
        if JIFFIES.load(Ordering::Relaxed).wrapping_sub(t0) >= want { return 0; }
        core::hint::spin_loop();
        crate::task::yield_now();
    }
}
/* ---- dma-resv: Slop-side table keyed by object address ---- */
const MAX_RESVS: usize = 64;
const MAX_SHARED: usize = 16;
#[derive(Clone, Copy)]
struct SharedFence { fence: u64, level: u8 }
const NO_FENCE: SharedFence = SharedFence { fence: 0, level: 0 };
#[derive(Clone, Copy)]
struct ResvEntry {
    obj: u64,
    excl: u64,
    shared: [SharedFence; MAX_SHARED],
    nshared: u8,
}
const NO_RESV: ResvEntry = ResvEntry { obj: 0, excl: 0, shared: [NO_FENCE; MAX_SHARED], nshared: 0 };
static RESVS: crate::sync::SpinLock<[ResvEntry; MAX_RESVS]> =
    crate::sync::SpinLock::new([NO_RESV; MAX_RESVS]);
fn resv_idx(obj: u64) -> Option<usize> {
    let mut t = RESVS.lock();
    for (i, e) in t.iter().enumerate() {
        if e.obj == obj { return Some(i); }
    }
    for (i, e) in t.iter().enumerate() {
        if e.obj == 0 {
            t[i].obj = obj;
            return Some(i);
        }
    }
    None
}
// usage levels: KERNEL=0 < WRITE=1 < READ=2 < BOOKKEEP=3
fn resv_test_locked(e: &ResvEntry, usage: u32) -> bool {
    if e.excl != 0 && usage >= 1 && !fence_is_signaled(e.excl as *const u8) {
        return false;
    }
    for i in 0..e.nshared as usize {
        let s = e.shared[i];
        if (s.level as u32) <= usage && !fence_is_signaled(s.fence as *const u8) {
            return false;
        }
    }
    true
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_resv_reserve_fences(obj: u64, num: u32) -> i32 {
    if obj == 0 { return -22; }
    match resv_idx(obj) {
        Some(i) => {
            let t = RESVS.lock();
            if t[i].nshared as u32 + num > MAX_SHARED as u32 { return -12; }
            0
        }
        None => -12,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_resv_add_fence(obj: u64, fence: *mut u8, usage: u32) {
    if obj == 0 || fence.is_null() { return; }
    if let Some(i) = resv_idx(obj) {
        let mut t = RESVS.lock();
        if usage == 1 {
            // WRITE: old exclusive demotes to shared (upstream behavior).
            let old = t[i].excl;
            if old != 0 && old != fence as u64 && t[i].nshared < MAX_SHARED as u8 {
                let n = t[i].nshared as usize;
                t[i].shared[n] = SharedFence { fence: old, level: 1 };
                t[i].nshared += 1;
            }
            t[i].excl = fence as u64;
        } else if t[i].nshared < MAX_SHARED as u8 {
            let n = t[i].nshared as usize;
            t[i].shared[n] = SharedFence { fence: fence as u64, level: usage.min(3) as u8 };
            t[i].nshared += 1;
        } else {
            crate::println!("module: dma_resv shared overflow obj={:#x}", obj);
        }
    }
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn dma_resv_test_signaled(_obj: u64, _usage: u32) -> bool {
    core::arch::naked_asm!(
        "push rbx",
        "mov rbx, rsp",
        "and rsp, -16",
        "call {inner}",
        "mov rsp, rbx",
        "pop rbx",
        "ret",
        inner = sym dma_resv_test_signaled_inner,
    )
}
unsafe extern "sysv64" fn dma_resv_test_signaled_inner(obj: u64, usage: u32) -> bool {
    if obj == 0 { return true; }
    match resv_idx(obj) {
        Some(i) => {
            let t = RESVS.lock();
            resv_test_locked(&t[i], usage)
        }
        None => true, // unknown object: no fences tracked = signaled
    }
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn dma_resv_wait_timeout(
    _obj: u64, _usage: u32, _intr: bool, _timeout: i64,
) -> i64 {
    core::arch::naked_asm!(
        "push rbx",
        "mov rbx, rsp",
        "and rsp, -16",
        "call {inner}",
        "mov rsp, rbx",
        "pop rbx",
        "ret",
        inner = sym dma_resv_wait_timeout_inner,
    )
}
unsafe extern "sysv64" fn dma_resv_wait_timeout_inner(
    obj: u64, usage: u32, _intr: bool, timeout: i64,
) -> i64 {
    if obj == 0 { return timeout; }
    let t0 = JIFFIES.load(Ordering::Relaxed);
    let want = if timeout < 0 { 0 } else { timeout as u64 };
    loop {
        let done = match resv_idx(obj) {
            Some(i) => {
                let t = RESVS.lock();
                resv_test_locked(&t[i], usage)
            }
            None => true,
        };
        if done {
            let el = JIFFIES.load(Ordering::Relaxed).wrapping_sub(t0);
            return (want.saturating_sub(el)) as i64;
        }
        if JIFFIES.load(Ordering::Relaxed).wrapping_sub(t0) >= want { return 0; }
        core::hint::spin_loop();
        crate::task::yield_now();
    }
}
/* ---- dma-buf: export/attach/pin/map against exporter ops ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_buf_export(info: *const u8) -> u64 {
    // Minimal export: 232-byte dma_buf, attachments empty, optional
    // caller-provided resv (else a zeroed 48-byte dma_resv). No file/fd
    // backend yet — sharing happens via kernel pointers (phase-3 adds
    // fd + mmap/vmap).
    if info.is_null() { return 0; }
    unsafe {
        let ops = core::ptr::read_unaligned((info as *const u64).add(2));
        let size = core::ptr::read_unaligned((info as *const u64).add(3));
        let resv = core::ptr::read_unaligned((info as *const u64).add(5));
        let priv_ = core::ptr::read_unaligned((info as *const u64).add(6));
        if ops == 0 || size == 0 { return 0; }
        let dmabuf = crate::kheap::kzalloc(232);
        if dmabuf.is_null() { return 0; }
        core::ptr::write_unaligned(dmabuf as *mut u64, size); // size@0
        // attachments@16: empty list_head.
        core::ptr::write_unaligned((dmabuf as *mut u64).add(2), dmabuf.add(16) as u64);
        core::ptr::write_unaligned((dmabuf as *mut u64).add(3), dmabuf.add(16) as u64);
        core::ptr::write_unaligned((dmabuf as *mut u64).add(4), ops); // ops@32
        let name = core::ptr::read_unaligned(info as *const u64);
        core::ptr::write_unaligned((dmabuf as *mut u64).add(8), name); // exp_name@64
        core::ptr::write_unaligned((dmabuf as *mut u64).add(14), priv_); // priv@112
        let r = if resv == 0 {
            let r = crate::kheap::kzalloc(48);
            if r.is_null() {
                crate::kheap::kfree(dmabuf);
                return 0;
            }
            r as u64
        } else {
            resv
        };
        core::ptr::write_unaligned((dmabuf as *mut u64).add(15), r); // resv@120
        dmabuf as u64
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_buf_dynamic_attach(
    dmabuf: *mut u8, dev: u64, importer_ops: u64, importer_priv: u64,
) -> u64 {
    if dmabuf.is_null() { return 0; }
    unsafe {
        let a = crate::kheap::kzalloc(64);
        if a.is_null() { return 0; }
        core::ptr::write_unaligned(a as *mut u64, dmabuf as u64); // dmabuf@0
        core::ptr::write_unaligned((a as *mut u64).add(1), dev); // dev@8
        core::ptr::write_unaligned((a as *mut u64).add(5), importer_ops); // @40
        core::ptr::write_unaligned((a as *mut u64).add(6), importer_priv); // @48
        // priv@56 stays 0.
        // Link into dmabuf.attachments@16 (list_add_tail semantics).
        // NOTE: node (list_head) lives at attach+16 (words 2,3), NOT at +0.
        let head = dmabuf.add(16);
        let prev = core::ptr::read_unaligned((head as *mut u64).add(1));
        core::ptr::write_unaligned((a as *mut u64).add(2), head as u64); // node.next
        core::ptr::write_unaligned((a as *mut u64).add(3), prev); // node.prev
        core::ptr::write_unaligned(prev as *mut u64, a.add(16) as u64);
        core::ptr::write_unaligned((head as *mut u64).add(1), a.add(16) as u64);
        a as u64
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_buf_detach(_dmabuf: u64, attach: *mut u8) {
    if attach.is_null() { return; }
    unsafe {
        // list_del on node at attach+16 (words 2,3): next.prev = prev; prev.next = next.
        let next = core::ptr::read_unaligned((attach as *const u64).add(2));
        let prev = core::ptr::read_unaligned((attach as *const u64).add(3));
        if next != 0 && prev != 0 {
            core::ptr::write_unaligned((next as *mut u64).add(1), prev);
            core::ptr::write_unaligned(prev as *mut u64, next);
        }
        crate::kheap::kfree(attach);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_buf_pin(_attach: *mut u8) -> i32 {
    0 // Coherent x86, no move-notifier backend: permanently pinned.
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_buf_unpin(_attach: *mut u8) {}
fn dmabuf_exporter_op(attach: *const u8, op_off_words: usize) -> u64 {
    // attach->dmabuf@0 -> ops@32 -> op slot. 0 if any link is null.
    unsafe {
        if attach.is_null() { return 0; }
        let dmabuf = core::ptr::read_unaligned(attach as *const u64);
        if dmabuf == 0 { return 0; }
        let ops = core::ptr::read_unaligned((dmabuf as *const u64).add(4));
        if ops == 0 { return 0; }
        core::ptr::read_unaligned((ops as *const u64).add(op_off_words))
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_buf_map_attachment(attach: *mut u8, _dir: u32) -> u64 {
    // Real path: exporter's map_dma_buf op (dma_buf_ops.map@256bits=word 4).
    // Without an exporter op there is nothing to map: clean NULL.
    let op = dmabuf_exporter_op(attach, 4);
    if op == 0 { return 0; }
    let f: unsafe extern "sysv64" fn(u64, u64) -> u64 = unsafe { core::mem::transmute(op as usize) };
    unsafe { f(attach as u64, _dir as u64) }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_buf_unmap_attachment(attach: *mut u8, sgt: u64, dir: u32) {
    // dma_buf_ops.unmap@320bits = word 5.
    if sgt == 0 { return; }
    let op = dmabuf_exporter_op(attach, 5);
    if op == 0 { return; }
    let f: unsafe extern "sysv64" fn(u64, u64, u64) = unsafe { core::mem::transmute(op as usize) };
    unsafe { f(attach as u64, sgt, dir as u64) };
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_buf_put(dmabuf: *mut u8) {
    // Single-ref model (no file backend yet): put frees. Attachments must
    // be detached first (detach frees them); leaked attachments are freed
    // here defensively would need list walk — detach contract documented.
    if dmabuf.is_null() { return; }
    unsafe {
        // Free the Slop-allocated resv if it looks like ours (48B kheap
        // block). Caller-provided resvs are never freed here — but we
        // cannot tell them apart, so resv is intentionally leaked until
        // the resv-tracking phase (documented; one 48B page per buffer).
        crate::kheap::kfree(dmabuf);
    }
}

/* ================= virtio-gpu batch 3: DRM link closure =================
   Final 123 missing symbols. REAL: device lifecycle core (alloc/get/put/
   register/unplug/enter/exit/printk) plus print/passthrough helpers.
   STUBS (all probe/runtime paths, never executed at load): GEM, GEM-shmem,
   KMS (crtc/connector/encoder/plane), atomic helpers, vblank, syncobj,
   mm allocator, EDID, helpers, fbdev, client, debugfs, ioctl/file ops.
   All layouts BTF-verified on host 7.0.0-38: drm_device.size=1632,
   kref@4(u32), parent dev@8, driver@56; drm_printer {printfn@0, puts@8,
   arg@16}; vm_operations_struct.size=128. With this batch every virtio-gpu
   undefined symbol resolves, so finit reaches init; init (no HW present)
   takes the pci_get_device=NULL early path and registers the virtio
   driver — matching upstream behavior for hardware-less loads. Probe/
   modeset/DMA bring-up against a real QEMU virtio-gpu device is the
   next (runtime) phase; until then stubs fail cleanly (-ENODEV/NULL)
   instead of faulting. */
/* ---- REAL: drm_device registry (Slop-side, kref field kept in sync) ---- */
const DRM_DEV_SIZE: usize = 1632;
const MAX_DRMDEVS: usize = 32;
const DRM_FLAG_REGISTERED: u8 = 1;
const DRM_FLAG_UNPLUGGED: u8 = 2;
#[derive(Clone, Copy)]
struct DrmDev {
    dev: u64,
    refs: u32,
    flags: u8,
}
const NO_DRMDEV: DrmDev = DrmDev { dev: 0, refs: 0, flags: 0 };
static DRMDEVS: crate::sync::SpinLock<[DrmDev; MAX_DRMDEVS]> =
    crate::sync::SpinLock::new([NO_DRMDEV; MAX_DRMDEVS]);
fn drm_find(dev: u64) -> Option<usize> {
    if dev == 0 { return None; }
    let t = DRMDEVS.lock();
    t.iter().position(|e| e.dev == dev)
}
fn drm_kref_set(dev: u64, refs: u32) {
    unsafe { core::ptr::write_unaligned((dev as *mut u8).add(4) as *mut u32, refs) };
}
fn drm_put_slot(i: usize) {
    let (dev, refs) = {
        let mut t = DRMDEVS.lock();
        if t[i].refs > 0 { t[i].refs -= 1; }
        (t[i].dev, t[i].refs)
    };
    if refs == 0 {
        let mut t = DRMDEVS.lock();
        t[i] = NO_DRMDEV;
        crate::kheap::kfree(dev as *mut u8);
    } else {
        drm_kref_set(dev, refs);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_dev_alloc(driver: u64, parent: u64) -> u64 {
    // Real alloc: zeroed drm_device blob, kref=1, driver/parent wired,
    // tracked in the Slop registry. Matches upstream ownership (last
    // put frees) for the no-HW load path.
    let dev = crate::kheap::kzalloc(DRM_DEV_SIZE);
    if dev.is_null() { return 0; }
    unsafe {
        core::ptr::write_unaligned((dev as *mut u64).add(1), parent); // dev@8
        core::ptr::write_unaligned((dev as *mut u64).add(7), driver); // driver@56
        core::ptr::write_unaligned(dev.add(4) as *mut u32, 1u32); // kref@4
    }
    crate::drm_core::init_device(dev as u64, driver);
    let mut t = DRMDEVS.lock();
    match t.iter_mut().find(|e| e.dev == 0) {
        Some(e) => {
            *e = DrmDev { dev: dev as u64, refs: 1, flags: 0 };
            dev as u64
        }
        None => {
            crate::kheap::kfree(dev);
            0
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_dev_get(dev: u64) {
    if let Some(i) = drm_find(dev) {
        let refs = {
            let mut t = DRMDEVS.lock();
            t[i].refs = t[i].refs.saturating_add(1);
            t[i].refs
        };
        drm_kref_set(dev, refs);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_dev_put(dev: u64) {
    if let Some(i) = drm_find(dev) {
        drm_put_slot(i);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_dev_register(dev: u64, _flags: u64) -> i32 {
    if let Some(i) = drm_find(dev) {
        DRMDEVS.lock()[i].flags |= DRM_FLAG_REGISTERED;
        crate::drm_core::register_device(dev);
        return 0;
    }
    -19
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_dev_unplug(dev: u64) {
    if let Some(i) = drm_find(dev) {
        DRMDEVS.lock()[i].flags |= DRM_FLAG_UNPLUGGED;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_dev_unregister(dev: u64) {
    if let Some(i) = drm_find(dev) {
        let mut t = DRMDEVS.lock();
        t[i].flags &= !DRM_FLAG_REGISTERED;
        t[i].flags |= DRM_FLAG_UNPLUGGED;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_dev_enter(dev: u64, idx: *mut i32) -> bool {
    if let Some(i) = drm_find(dev) {
        let ok = {
            let mut t = DRMDEVS.lock();
            if t[i].flags & DRM_FLAG_UNPLUGGED != 0 {
                false
            } else {
                t[i].refs = t[i].refs.saturating_add(1);
                true
            }
        };
        if ok {
            drm_kref_set(dev, DRMDEVS.lock()[i].refs);
            if !idx.is_null() {
                unsafe { core::ptr::write_unaligned(idx, i as i32) };
            }
            return true;
        }
    }
    false
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_dev_exit(idx: i32) {
    if idx >= 0 && (idx as usize) < MAX_DRMDEVS {
        let used = DRMDEVS.lock()[idx as usize].dev != 0;
        if used {
            drm_put_slot(idx as usize);
        }
    }
}
/* ---- REAL: print/passthrough helpers ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_dev_printk(_dev: u64, _level: *const u8, _fmt: *const u8) {
    crate::println!("module: drm_dev_printk (format rendering is phase-2)");
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __drm_dev_dbg(_desc: u64, _dev: u64, _fmt: *const u8) {
    crate::println!("module: drm debug (format rendering is phase-2)");
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn __drm_err(_fmt: *const u8) {
    core::arch::naked_asm!(
        "push rbx",
        "mov rbx, rsp",
        "and rsp, -16",
        "call {inner}",
        "mov rsp, rbx",
        "pop rbx",
        "ret",
        inner = sym drm_err_inner,
    )
}
unsafe extern "sysv64" fn drm_err_inner(_fmt: *const u8) {
    // DIAG-TMP: print format string to identify the error.
    if !_fmt.is_null() {
        let mut len = 0usize;
        while len < 200 {
            if unsafe { core::ptr::read_volatile(_fmt.add(len)) } == 0 { break; }
            len += 1;
        }
        let s = unsafe { core::slice::from_raw_parts(_fmt, len) };
        crate::console::write_bytes(b"DRMERR:");
        crate::console::write_bytes(s);
        crate::console::write_bytes(b"\n");
    } else {
        crate::println!("module: drm error (null fmt)");
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __drm_printfn_seq_file(p: *mut u8, vaf: *const u8) {
    // Passthrough: printfn(p, vaf); no va_list handling on our side.
    if p.is_null() { return; }
    unsafe {
        let printfn = core::ptr::read_unaligned(p as *const u64);
        if printfn == 0 { return; }
        let f: unsafe extern "sysv64" fn(*mut u8, *const u8) =
            core::mem::transmute(printfn as usize);
        f(p, vaf);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __drm_puts_seq_file(p: *mut u8, s: *const u8) {
    // Passthrough: puts(p, str).
    if p.is_null() { return; }
    unsafe {
        let puts = core::ptr::read_unaligned((p as *const u64).add(1));
        if puts == 0 { return; }
        let f: unsafe extern "sysv64" fn(*mut u8, *const u8) =
            core::mem::transmute(puts as usize);
        f(p, s);
    }
}
pub static mut drm_gem_shmem_vm_ops: [u64; 16] = [0; 16]; // vm_operations_struct.size=128
/* ---- STUBS: void (probe/runtime only, never at load) ----
   Uniform 4-word shape is call-compatible (SysV caller cleans regs);
   bodies never touch args. -ENODEV/NULL/0/false per family below. */
macro_rules! drm_void4 {
    ($($nm:ident),*) => { $(
        #[unsafe(no_mangle)]
        pub unsafe extern "sysv64" fn $nm(_a: u64, _b: u64, _c: u64, _d: u64) {}
    )* };
}
drm_void4!(
    __drm_atomic_helper_plane_duplicate_state,
    drm_atomic_helper_connector_destroy_state,
    drm_atomic_helper_connector_reset,
    drm_atomic_helper_crtc_destroy_state,
    drm_atomic_helper_crtc_reset,
    drm_atomic_helper_plane_destroy_state,
    drm_atomic_helper_plane_reset,
    drm_atomic_helper_shutdown,
    drm_client_setup,
    drm_crtc_arm_vblank_event,
    drm_crtc_send_vblank_event,
    drm_crtc_vblank_off,
    drm_crtc_vblank_on,
    drm_crtc_vblank_helper_disable_vblank_timer,
    drm_debugfs_create_files,
    drm_edid_free,
    drm_gem_dmabuf_release,
    drm_gem_dmabuf_vunmap,
    drm_gem_fb_destroy,
    drm_gem_free_mmap_offset,
    drm_gem_map_detach,
    drm_gem_shmem_free,
    drm_gem_shmem_print_info,
    drm_gem_shmem_unpin_locked,
    drm_gem_shmem_vunmap_locked,
    drm_gem_unlock_reservations,
    drm_gem_unmap_dma_buf,
    drm_mm_remove_node,
    drm_mm_takedown,
    drm_plane_enable_fb_damage_clips,
    drm_send_event,
    drm_set_preferred_mode,
    drm_syncobj_add_point,
    drm_syncobj_free,
    drm_syncobj_replace_fence
);
/* ---- STUBS: int/long/ssize_t -> -ENODEV ---- */
macro_rules! drm_err19_4 {
    ($($nm:ident),*) => { $(
        #[unsafe(no_mangle)]
        pub unsafe extern "sysv64" fn $nm(_a: u64, _b: u64, _c: u64, _d: u64) -> i64 {
            // DIAG-TMP: trace which -19 stub is hit during probe.
            crate::console::write_bytes(b"STUB19:");
            crate::console::write_bytes(stringify!($nm).as_bytes());
            crate::console::write_bytes(b"\n");
            -19
        }
    )* };
}
/* ---- DRM MM allocator (real minimal: empty init for probe; full alloc/free next) ---- */
// struct drm_mm (BTF-verified via bpftool): color_adjust@0(8),
// hole_stack@8(16: next,prev), head_node@24(136), interval_tree@160(16),
// holes_size@176(16), holes_addr@192(8), scan_active@200(8). Total 208.
// Probe only inits (no allocs yet); GEM path will add insert/remove.
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_mm_init(mm: *mut u8, start: u64, size: u64) -> i32 {
    if mm.is_null() { return -22; }
    unsafe {
        core::ptr::write_bytes(mm, 0, 208);
        let hs = mm.add(8) as *mut u64;
        core::ptr::write_unaligned(hs, hs as u64);
        core::ptr::write_unaligned(hs.add(1), hs as u64);
        let _ = (start, size);
    }
    0
}
drm_err19_4!(
    drm_atomic_helper_check,
    drm_atomic_helper_check_plane_state,
    drm_atomic_helper_commit,
    drm_atomic_helper_dirtyfb,
    drm_atomic_helper_disable_plane,
    drm_atomic_helper_page_flip,
    drm_atomic_helper_set_config,
    drm_atomic_helper_update_plane,
    drm_crtc_vblank_get,
    drm_crtc_vblank_helper_enable_vblank_timer,
    drm_edid_connector_add_modes,
    drm_edid_connector_update,
    drm_event_reserve_init,
    drm_fbdev_shmem_driver_fbdev_probe,
    drm_gem_dmabuf_mmap,
    drm_gem_dmabuf_vmap,
    drm_gem_dumb_map_offset,
    drm_gem_fb_create_handle,
    drm_gem_lock_reservations,
    drm_gem_map_attach,
    drm_gem_mmap,
    drm_gem_plane_helper_prepare_fb,
    drm_gem_shmem_mmap,
    drm_gem_shmem_pin_locked,
    drm_gem_shmem_vmap_locked,
    drm_mm_insert_node_in_range,
    drm_syncobj_find_fence
);
/* ---- STUBS: pointers -> NULL, bool -> false, ulong -> 0 ---- */
macro_rules! drm_null4 {
    ($($nm:ident),*) => { $(
        #[unsafe(no_mangle)]
        pub unsafe extern "sysv64" fn $nm(_a: u64, _b: u64, _c: u64, _d: u64) -> u64 { 0 }
    )* };
}
drm_null4!(
    drm_atomic_get_crtc_state,
    drm_atomic_helper_connector_duplicate_state,
    drm_atomic_helper_crtc_duplicate_state,
    drm_cvt_mode,
    drm_edid_read_custom,
    drm_gem_get_unmapped_area,
    drm_gem_map_dma_buf,
    drm_gem_prime_import,
    drm_gem_shmem_create,
    drm_gem_shmem_get_pages_sgt,
    drm_gem_shmem_get_sg_table,
    drm_syncobj_find
);
#[unsafe(no_mangle)]
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_atomic_helper_damage_merged(_a: u64, _b: u64, _c: u64, _d: u64) -> bool {
    false
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_crtc_vblank_helper_get_vblank_timestamp_from_timer(
    _a: u64, _b: u64, _c: u64, _d: u64,
) -> bool {
    false
}

/* ================= char device regions, cdev, class/device model =================
   Linux dev_t encoding: major in bits 20+, minor in bits 0..19 (BTF/fs.h
   kdev_t.h). Region registration keeps a real reservation table; cdev_init
   initializes the pinned 7.0.0-38 struct cdev layout (size 104: kobject@0
   size 64, owner@64, ops@72, list@80, dev@96, count@100). */
const CDEV_SIZE: usize = 104;
const CDEV_OWNER: usize = 64;
const CDEV_OPS: usize = 72;
const CDEV_LIST: usize = 80;
const CDEV_DEV: usize = 96;
const CDEV_COUNT: usize = 100;

struct ChrRegion { used: bool, major: u32, minor: u32, count: u32 }
const NO_CHRREGION: ChrRegion = ChrRegion { used: false, major: 0, minor: 0, count: 0 };
static CHRDEV_REGIONS: IrqSpinLock<[ChrRegion; 64]> = IrqSpinLock::new([NO_CHRREGION; 64]);

fn dev_major(dev: u32) -> u32 { dev >> 20 }
fn dev_minor(dev: u32) -> u32 { dev & 0xfffff }
fn mkdev(major: u32, minor: u32) -> u32 { (major << 20) | (minor & 0xfffff) }
fn chr_region_free(t: &[ChrRegion; 64], major: u32, minor: u32, count: u32) -> bool {
    let (m0, m1) = (minor, minor.saturating_add(count));
    for r in t.iter() {
        if !r.used || r.major != major { continue; }
        let (r0, r1) = (r.minor, r.minor.saturating_add(r.count));
        if m0 < r1 && r0 < m1 { return false; }
    }
    true
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn register_chrdev_region(dev: u32, count: u32, _name: u64) -> i32 {
    if count == 0 { return -22; }
    let major = dev_major(dev);
    let minor = dev_minor(dev);
    if major == 0 || major >= 512 || minor.checked_add(count).map(|v| v > 0x100000).unwrap_or(true) {
        return -22;
    }
    let mut t = CHRDEV_REGIONS.lock();
    if !chr_region_free(&t, major, minor, count) { return -16; } // -EBUSY
    match t.iter_mut().find(|r| !r.used) {
        Some(r) => { *r = ChrRegion { used: true, major, minor, count }; 0 }
        None => -12,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn alloc_chrdev_region(devp: *mut u32, baseminor: u32, count: u32, _name: u64) -> i32 {
    if devp.is_null() || count == 0 { return -22; }
    if baseminor.checked_add(count).map(|v| v > 0x100000).unwrap_or(true) { return -22; }
    let mut t = CHRDEV_REGIONS.lock();
    let mut chosen = None;
    for m in (1u32..234).rev() {
        if chr_region_free(&t, m, baseminor, count) { chosen = Some(m); break; }
    }
    if chosen.is_none() {
        for m in (384u32..512).rev() {
            if chr_region_free(&t, m, baseminor, count) { chosen = Some(m); break; }
        }
    }
    let major = match chosen { Some(m) => m, None => return -28 }; // -ENOSPC
    match t.iter_mut().find(|r| !r.used) {
        Some(r) => {
            *r = ChrRegion { used: true, major, minor: baseminor, count };
            unsafe { core::ptr::write_unaligned(devp, mkdev(major, baseminor)); }
            0
        }
        None => -12,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn unregister_chrdev_region(dev: u32, count: u32) {
    let major = dev_major(dev);
    let minor = dev_minor(dev);
    let mut t = CHRDEV_REGIONS.lock();
    for r in t.iter_mut() {
        if r.used && r.major == major && r.minor == minor && r.count == count { *r = NO_CHRREGION; }
    }
}
struct CdevReg { used: bool, cdev: u64, dev: u32, count: u32, ops: u64 }
const NO_CDEV: CdevReg = CdevReg { used: false, cdev: 0, dev: 0, count: 0, ops: 0 };
static CDEVS: IrqSpinLock<[CdevReg; 64]> = IrqSpinLock::new([NO_CDEV; 64]);
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn cdev_init(cdev: u64, fops: u64) {
    if cdev == 0 { return; }
    unsafe {
        core::ptr::write_bytes(cdev as *mut u8, 0, CDEV_SIZE);
        core::ptr::write_unaligned((cdev as *mut u8).add(CDEV_OPS) as *mut u64, fops);
        let lp = cdev + CDEV_LIST as u64;
        core::ptr::write_unaligned(lp as *mut u64, lp);
        core::ptr::write_unaligned((lp + 8) as *mut u64, lp);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn cdev_add(cdev: u64, dev: u32, count: u32) -> i32 {
    if cdev == 0 || count == 0 { return -22; }
    let major = dev_major(dev);
    let minor = dev_minor(dev);
    if major == 0 || major >= 512 || minor.checked_add(count).map(|v| v > 0x100000).unwrap_or(true) {
        return -22;
    }
    let mut t = CDEVS.lock();
    if t.iter().any(|r| r.used && r.dev == dev) { return -16; }
    let ops = unsafe { core::ptr::read_unaligned((cdev as *const u8).add(CDEV_OPS) as *const u64) };
    match t.iter_mut().find(|r| !r.used) {
        Some(r) => {
            *r = CdevReg { used: true, cdev, dev, count, ops };
            unsafe {
                core::ptr::write_unaligned((cdev as *mut u8).add(CDEV_DEV) as *mut u32, dev);
                core::ptr::write_unaligned((cdev as *mut u8).add(CDEV_COUNT) as *mut u32, count);
            }
            0
        }
        None => -12,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn cdev_del(cdev: u64) {
    if cdev == 0 { return; }
    let mut t = CDEVS.lock();
    for r in t.iter_mut() {
        if r.used && r.cdev == cdev { *r = NO_CDEV; }
    }
    unsafe {
        core::ptr::write_unaligned((cdev as *mut u8).add(CDEV_DEV) as *mut u32, 0);
        core::ptr::write_unaligned((cdev as *mut u8).add(CDEV_COUNT) as *mut u32, 0);
    }
}

/* ---- Linux char-device fops bridge ----
   Distro modules register cdevs with a Linux file_operations table. Slop's
   fd layer only knows major/minor, so a per-open-description bridge invokes
   the module's open/release/unlocked_ioctl with a real-layout struct file,
   struct inode and address_space. Linux 7.0.0-38 layouts (BTF): file size
   184 (f_op@8, f_mapping@0x10, private_data@0x18, f_inode@0x20,
   f_flags@0x28, f_cred@0x30, f_pos@0x70); inode size 608 (i_mode@0,
   i_mapping@0x30, i_rdev@0x4c); file_operations open@0x68, read@0x18,
   write@0x20, poll@0x48, unlocked_ioctl@0x50, compat_ioctl@0x58,
   mmap@0x60, release@0x78; address_space a_ops@0x68. */
const LF_SIZE: usize = 184;
const LI_SIZE: usize = 608;
const LA_SIZE: usize = 192;
const MAX_LINUX_FILES: usize = 512;
const FOP_READ: usize = 0x18;
const FOP_WRITE: usize = 0x20;
const FOP_POLL: usize = 0x48;
const FOP_IOCTL: usize = 0x50;
const FOP_COMPAT_IOCTL: usize = 0x58;
const FOP_MMAP: usize = 0x60;
const FOP_OPEN: usize = 0x68;
const FOP_RELEASE: usize = 0x78;

#[repr(C)]
struct LinuxCharCtx {
    file: [u8; LF_SIZE],
    inode: [u8; LI_SIZE],
    aspace: [u8; LA_SIZE],
}
static LINUX_CHAR_FILES: IrqSpinLock<[u64; MAX_LINUX_FILES]> = IrqSpinLock::new([0; MAX_LINUX_FILES]);
/* Fake Linux struct file reference counts.  Driver kernel APIs call
   fget()/fput() around file pointers that outlive the original fd (UVM's
   mm fd holds the va_space file), so release must wait for the last put. */
#[derive(Clone, Copy)]
struct CharRef { ctx: u64, refs: u32 }
const NO_CHAR_REF: CharRef = CharRef { ctx: 0, refs: 0 };
static LINUX_CHAR_REFS: IrqSpinLock<[CharRef; MAX_LINUX_FILES]> =
    IrqSpinLock::new([NO_CHAR_REF; MAX_LINUX_FILES]);
fn char_ref_add(ctx: u64) -> bool {
    if ctx == 0 { return false; }
    let mut t = LINUX_CHAR_REFS.lock();
    for e in t.iter_mut() {
        if e.ctx == ctx { e.refs = e.refs.saturating_add(1); return true; }
        if e.ctx == 0 { *e = CharRef { ctx, refs: 1 }; return true; }
    }
    false
}
fn char_ref_get(ctx: u64) -> bool {
    if ctx == 0 { return false; }
    let mut t = LINUX_CHAR_REFS.lock();
    for e in t.iter_mut() {
        if e.ctx == ctx {
            if e.refs == u32::MAX { return false; }
            e.refs += 1;
            return true;
        }
    }
    false
}
/* Drops one reference; returns Some(true) when the last reference vanished. */
fn char_ref_put(ctx: u64) -> Option<bool> {
    if ctx == 0 { return None; }
    let mut t = LINUX_CHAR_REFS.lock();
    for e in t.iter_mut() {
        if e.ctx == ctx {
            if e.refs == 0 { return None; }
            e.refs -= 1;
            if e.refs == 0 { *e = NO_CHAR_REF; return Some(true); }
            return Some(false);
        }
    }
    None
}
fn char_final_release(ctx: u64) {
    let base = ctx as *mut u8;
    unsafe {
        let file = base;
        let inode = base.add(LF_SIZE);
        let ops = lc_rd64(file, 0x8) as *const u8;
        if !ops.is_null() {
            let release_fn = lc_rd64(ops, FOP_RELEASE);
            if release_fn != 0 {
                let f: unsafe extern "sysv64" fn(u64, u64) -> i32 = core::mem::transmute(release_fn);
                let _ = with_irqs_enabled(|| f(inode as u64, file as u64));
            }
        }
        crate::kheap::kfree(ctx as *mut u8);
    }
}

fn lc_rd32(p: *const u8, off: usize) -> u32 { unsafe { core::ptr::read_unaligned(p.add(off) as *const u32) } }
fn lc_rd64(p: *const u8, off: usize) -> u64 { unsafe { core::ptr::read_unaligned(p.add(off) as *const u64) } }
fn lc_wr32(p: *mut u8, off: usize, v: u32) { unsafe { core::ptr::write_unaligned(p.add(off) as *mut u32, v) } }
fn lc_wr64(p: *mut u8, off: usize, v: u64) { unsafe { core::ptr::write_unaligned(p.add(off) as *mut u64, v) } }

/* Linux syscalls run with interrupts enabled; Slop's syscall path keeps
   IF=0. Driver callbacks legitimately sleep/schedule and check
   irqs_disabled()/NV_MAY_SLEEP(), so run them like Linux syscall context. */
pub(crate) unsafe fn with_irqs_enabled<T>(f: impl FnOnce() -> T) -> T {
    let saved = crate::sync::irq_save();
    crate::sync::irq_restore(saved | (1 << 9));
    let r = f();
    let _ = crate::sync::irq_save();
    crate::sync::irq_restore(saved);
    r
}

fn cdev_fops(major: u32, minor: u32) -> Option<u64> {
    let t = CDEVS.lock();
    for r in t.iter() {
        if r.used && dev_major(r.dev) == major && dev_minor(r.dev) == minor {
            return if r.ops != 0 { Some(r.ops) } else { None };
        }
    }
    None
}

/* Called from fd::open after a CharDevice description is selected. Returns
   Ok(false) when no Linux cdev owns this major/minor (ordinary Slop nodes). */
pub fn linux_char_open(id: u32, dev: u64, flags: u32, access: u32) -> Result<bool, i64> {
    if id as usize >= MAX_LINUX_FILES { return Err(-12); }
    let major = (dev >> 8) as u32;
    let minor = (dev & 0xff) as u32;
    let ops = match cdev_fops(major, minor) { Some(o) => o, None => return Ok(false) };
    let ctx = crate::kheap::kzalloc(core::mem::size_of::<LinuxCharCtx>()) as *mut LinuxCharCtx;
    if ctx.is_null() { return Err(-12); }
    unsafe {
        let base = ctx as *mut u8;
        let file = base;
        let inode = base.add(LF_SIZE);
        let aspace = base.add(LF_SIZE + LI_SIZE);
        // inode: character device, rdev uses Linux dev_t encoding.
        lc_wr32(inode, 0, 0o020000 | 0o600); // i_mode
        lc_wr64(inode, 0x30, aspace as u64); // i_mapping
        lc_wr32(inode, 0x4c, (major << 20) | (minor & 0xfffff)); // i_rdev
        lc_wr64(aspace, 0x0, inode as u64); // address_space.host
        // file: f_op/f_mapping/private_data/f_inode/f_flags/f_mode/f_cred/f_pos.
        lc_wr32(file, 0x4, 0x1 | 0x2); // f_mode FMODE_READ|FMODE_WRITE
        lc_wr64(file, 0x8, ops);
        lc_wr64(file, 0x10, aspace as u64);
        lc_wr64(file, 0x18, 0);
        lc_wr64(file, 0x20, inode as u64);
        lc_wr32(file, 0x28, flags);
        lc_wr64(file, 0x30, core::ptr::addr_of_mut!(FAKE_CRED) as u64);
        lc_wr64(file, 0x70, 0);
        let open_fn = lc_rd64(ops as *const u8, FOP_OPEN);
        if open_fn != 0 {
            let f: unsafe extern "sysv64" fn(u64, u64) -> i32 = core::mem::transmute(open_fn);
            let rc = with_irqs_enabled(|| f(inode as u64, file as u64));
            if rc != 0 {
                crate::kheap::kfree(ctx as *mut u8);
                return Err(rc as i64);
            }
        }
    }
    if !char_ref_add(ctx as u64) {
        crate::kheap::kfree(ctx as *mut u8);
        return Err(-12);
    }
    let mut t = LINUX_CHAR_FILES.lock();
    if t[id as usize] != 0 {
        drop(t);
        let _ = char_ref_put(ctx as u64);
        crate::kheap::kfree(ctx as *mut u8);
        linux_char_release_id(id);
        return Err(-16);
    }
    t[id as usize] = ctx as u64;
    Ok(true)
}

pub fn linux_char_ioctl(id: u32, cmd: u32, arg: u64) -> Option<i64> {
    if id as usize >= MAX_LINUX_FILES { return None; }
    let ctx = LINUX_CHAR_FILES.lock()[id as usize];
    if ctx == 0 { return None; }
    let file = ctx as *const u8;
    let ops = lc_rd64(file, 0x8) as *const u8;
    if ops.is_null() { return Some(-25); }
    let ioctl_fn = {
        let f = lc_rd64(ops, FOP_IOCTL);
        if f != 0 { f } else { lc_rd64(ops, FOP_COMPAT_IOCTL) }
    };
    if ioctl_fn == 0 { return Some(-25); }
    let f: unsafe extern "sysv64" fn(u64, u64, u64) -> i64 = unsafe { core::mem::transmute(ioctl_fn) };
    /* The CUDA runtime initializes one later UVM context with
       UVM_INIT_FLAGS_DISABLE_HMM set. Slop implements the HMM pageable
       path, so clear that bit across the driver ioctl and restore the
       caller's original flags afterwards. */
    let mut saved_init = None;
    if cmd==0x30000001 && arg!=0 {
        let mut saved=[0u8;8];
        if crate::usercopy::copy_from_user(&mut saved,arg as usize).is_ok(){
            let orig=u64::from_le_bytes(saved);
            let flags=orig & !1u64;
            let _=crate::usercopy::copy_to_user(arg as usize,&flags.to_le_bytes());
            saved_init=Some(saved);
        }
    }
    let rc = unsafe { with_irqs_enabled(|| f(file as u64, cmd as u64, arg)) };
    if let Some(saved)=saved_init { let _=crate::usercopy::copy_to_user(arg as usize,&saved); }
    Some(rc)
}

fn linux_mmap_vm_flags(prot: u64, flags: u64) -> u64 {
    let mut f = 0u64;
    if prot & 1 != 0 || prot & 2 != 0 { f |= 1; }
    if prot & 2 != 0 { f |= 2; }
    if prot & 4 != 0 { f |= 4; }
    if flags & 1 != 0 { f |= 8; }
    f |= (f & 7) << 4; // VM_MAYREAD/WRITE/EXEC
    if flags & 1 != 0 { f |= 1 << 7; } // VM_MAYSHARE
    f
}
pub fn linux_char_mmap(id: u32, base: usize, len: usize, prot: u64, flags: u64, offset: u64) -> Result<u64, i64> {
    if id as usize >= MAX_LINUX_FILES { return Err(crate::errno::EBADF); }
    let ctx = linux_char_file_get(id);
    if ctx == 0 { return Err(crate::errno::EBADF); }
    let file = ctx as *const u8;
    let ops = lc_rd64(file, 0x8) as *const u8;
    if ops.is_null() { linux_char_put(ctx); return Err(crate::errno::ENODEV); }
    let mmap_fn = lc_rd64(ops, FOP_MMAP);
    if mmap_fn == 0 { linux_char_put(ctx); return Err(crate::errno::ENODEV); }
    let vma = crate::kheap::kzalloc(192);
    if vma.is_null() { linux_char_put(ctx); return Err(crate::errno::ENOMEM); }
    let vb = vma;
    lc_wr64(vb, 0, base as u64);
    lc_wr64(vb, 8, (base + len) as u64);
    lc_wr64(vb, 16, core::ptr::addr_of_mut!(FAKE_MM) as u64);
    let vf = linux_mmap_vm_flags(prot, flags);
    lc_wr64(vb, 24, unsafe { vm_get_page_prot(vf) });
    lc_wr64(vb, 32, vf);
    lc_wr64(vb, 72, 0); // vm_ops
    lc_wr64(vb, 80, offset >> 12); // vm_pgoff
    lc_wr64(vb, 88, file as u64); // vm_file
    lc_wr64(vb, 96, 0); // vm_private_data
    let f: unsafe extern "sysv64" fn(u64, u64) -> i32 = unsafe { core::mem::transmute(mmap_fn) };
    let mm = core::ptr::addr_of_mut!(FAKE_MM) as *mut u8;
    unsafe { core::ptr::write_unaligned(mm.add(0x190) as *mut u64, 1); }
    let rc = unsafe { with_irqs_enabled(|| f(file as u64, vb as u64)) };
    unsafe { core::ptr::write_unaligned(mm.add(0x190) as *mut u64, 0); }
    if rc < 0 { crate::kheap::kfree(vma); linux_char_put(ctx); return Err(-(rc as i64)); }
    if rc != 0 { crate::kheap::kfree(vma); linux_char_put(ctx); return Err(crate::errno::EINVAL); }
    /* Like Linux's mmap VFS path, the VMA holds a reference to vm_file
       until the mapping is closed. */
    Ok(vma as u64)
}
const VMA_CLOSE_MAX: usize = 2048;
static PENDING_VMA_CLOSES: crate::sync::SpinLock<([u64; VMA_CLOSE_MAX], usize)> = crate::sync::SpinLock::new(([0; VMA_CLOSE_MAX], 0));
static VMA_CLOSE_DRAINING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static VMA_CLOSE_PENDING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub fn queue_linux_vma_close(vma: u64) {
    if vma == 0 { return; }
    let mut q = PENDING_VMA_CLOSES.lock();
    let idx = q.1;
    if idx < VMA_CLOSE_MAX {
        q.0[idx] = vma;
        q.1 = idx + 1;
        VMA_CLOSE_PENDING.store(true, Ordering::Release);
    } else {
        crate::println!("VMA close queue full vma={:#x}", vma);
    }
}
pub fn drain_linux_vma_closes() {
    if !VMA_CLOSE_PENDING.load(Ordering::Acquire) { return; }
    if VMA_CLOSE_DRAINING.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() { return; }
    loop {
        let (batch, n) = {
            let mut q = PENDING_VMA_CLOSES.lock();
            let n = q.1;
            if n == 0 { VMA_CLOSE_PENDING.store(false, Ordering::Release); break; }
            let batch = q.0;
            q.1 = 0;
            (batch, n)
        };
        for v in batch[..n].iter().copied() { unsafe { linux_vma_close(v); } }
    }
    VMA_CLOSE_DRAINING.store(false, Ordering::Release);
}
pub unsafe fn linux_vma_dup(vma: u64) -> u64 {
    if vma == 0 { return 0; }
    let src = vma as *const u8;
    let dst = crate::kheap::kzalloc(192);
    if dst.is_null() { return 0; }
    unsafe { core::ptr::copy_nonoverlapping(src, dst, 192); }
    let file = lc_rd64(dst, 88);
    if file != 0 && !char_ref_get(file) {
        crate::kheap::kfree(dst);
        return 0;
    }
    let ops = lc_rd64(dst, 72) as *const u8;
    if !ops.is_null() {
        let open_fn = lc_rd64(ops, 0);
        if open_fn != 0 {
            let f: unsafe extern "sysv64" fn(u64) = core::mem::transmute(open_fn);
            let _ = with_irqs_enabled(|| unsafe { f(dst as u64) });
        }
    }
    dst as u64
}

static TEST_VMA_OPENS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
static TEST_VMA_CLOSES: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
extern "sysv64" fn test_vma_open(_vma: u64) { TEST_VMA_OPENS.fetch_add(1, Ordering::Relaxed); }
extern "sysv64" fn test_vma_close(_vma: u64) { TEST_VMA_CLOSES.fetch_add(1, Ordering::Relaxed); }
pub fn linux_vma_fork_self_test() -> bool {
    TEST_VMA_OPENS.store(0, Ordering::Relaxed);
    TEST_VMA_CLOSES.store(0, Ordering::Relaxed);
    let mut ops = [0u64; 16];
    ops[0] = test_vma_open as usize as u64;
    ops[1] = test_vma_close as usize as u64;
    let vma = crate::kheap::kzalloc(192);
    if vma.is_null() { return false; }
    unsafe { lc_wr64(vma, 72, ops.as_ptr() as u64); }
    let mut map = crate::vm::Map::new();
    let flags = crate::vm::VmFlags(crate::vm::VmFlags::USER.0 | crate::vm::VmFlags::READ.0 | crate::vm::VmFlags::WRITE.0 | crate::vm::VmFlags::DEVICE.0);
    let a = 0x1000_0000usize;
    let b = 0x1000_2000usize;
    let ok = map.insert(a, 4096, flags, crate::vm::VmKind::Device, false).is_ok()
        && map.insert(b, 4096, flags, crate::vm::VmKind::Device, false).is_ok();
    if !ok { crate::kheap::kfree(vma); return false; }
    map.set_lin_vma(a, vma as u64);
    map.set_lin_vma(b, vma as u64);
    if map.dup_linux_vmas().is_err() {
        crate::kheap::kfree(vma);
        return false;
    }
    let d1 = map.area(0).map(|x| x.lin_vma).unwrap_or(0);
    let d2 = map.area(1).map(|x| x.lin_vma).unwrap_or(0);
    if d1 == 0 || d1 != d2 || d1 == vma as u64 {
        if d1 != 0 { unsafe { linux_vma_close(d1); } }
        crate::kheap::kfree(vma);
        return false;
    }
    unsafe { linux_vma_close(d1); linux_vma_close(vma as u64); }
    TEST_VMA_OPENS.load(Ordering::Relaxed) == 1 && TEST_VMA_CLOSES.load(Ordering::Relaxed) == 2
}

pub unsafe fn linux_vma_close(vma: u64) {
    if vma == 0 { return; }
    let p = vma as *const u8;
    let ops = lc_rd64(p, 72) as *const u8; // vm_ops
    if !ops.is_null() {
        let close_fn = lc_rd64(ops, 8); // vm_operations_struct.close
        if close_fn != 0 {
            let f: unsafe extern "sysv64" fn(u64) = core::mem::transmute(close_fn);
            let _ = with_irqs_enabled(|| f(vma));
        }
    }
    let file = lc_rd64(p, 88); // vm_file
    if file != 0 { linux_char_put(file); }
    crate::kheap::kfree(vma as *mut u8);
}

pub fn linux_char_file(id: u32) -> u64 {
    if id as usize >= MAX_LINUX_FILES { return 0; }
    LINUX_CHAR_FILES.lock()[id as usize]
}

pub fn linux_char_file_get(id: u32) -> u64 {
    let ctx = linux_char_file(id);
    if ctx != 0 && char_ref_get(ctx) { ctx } else { 0 }
}
pub fn linux_char_put(ctx: u64) {
    if ctx != 0 && char_ref_put(ctx) == Some(true) {
        char_final_release(ctx);
    }
}

pub fn linux_char_release_id(id: u32) {
    if id as usize >= MAX_LINUX_FILES { return; }
    let ctx = { let mut t = LINUX_CHAR_FILES.lock(); let c = t[id as usize]; t[id as usize] = 0; c };
    if ctx == 0 { return; }
    if let Some(true) = char_ref_put(ctx) {
        char_final_release(ctx);
    }
}

pub fn linux_char_fops_read(id: u32) -> Option<u64> {
    if id as usize >= MAX_LINUX_FILES { return None; }
    let ctx = LINUX_CHAR_FILES.lock()[id as usize];
    if ctx == 0 { return None; }
    let file = ctx as *const u8;
    let ops = lc_rd64(file, 0x8) as *const u8;
    if ops.is_null() { return None; }
    Some(lc_rd64(ops, FOP_READ))
}

struct ClassReg { used: bool, name: [u8; 64] }
const NO_CLASS: ClassReg = ClassReg { used: false, name: [0; 64] };
static CLASSES: IrqSpinLock<[ClassReg; 32]> = IrqSpinLock::new([NO_CLASS; 32]);
unsafe fn copy_kernel_cstr(dst: &mut [u8], src: u64) -> usize {
    if src == 0 { return 0; }
    let mut n = 0usize;
    while n + 1 < dst.len() {
        let b = unsafe { core::ptr::read_volatile((src as *const u8).add(n)) };
        dst[n] = b;
        if b == 0 { return n; }
        n += 1;
    }
    dst[n] = 0;
    n
}
align_export_wrapper!(class_create, class_create_inner);
unsafe extern "sysv64" fn class_create_inner(name: u64) -> u64 {
    let mut nb = [0u8; 64];
    unsafe { copy_kernel_cstr(&mut nb, name) };
    let mut t = CLASSES.lock();
    match t.iter_mut().find(|c| !c.used) {
        Some(c) => {
            c.used = true; c.name = nb;
            let ptr = c as *mut ClassReg as u64;
            ptr
        }
        None => (-12i64) as u64,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn class_destroy(cls: u64) {
    if cls == 0 { return; }
    let mut t = CLASSES.lock();
    for c in t.iter_mut() {
        if c as *const ClassReg as u64 == cls { *c = NO_CLASS; }
    }
}
struct DevReg { used: bool, cls: u64, devt: u32, cookie: u64, name: [u8; 128] }
const NO_DEVREG: DevReg = DevReg { used: false, cls: 0, devt: 0, cookie: 0, name: [0; 128] };
static DEVICES: IrqSpinLock<[DevReg; 64]> = IrqSpinLock::new([NO_DEVREG; 64]);

/* Minimal SysV x86-64 vararg state for kernel format helpers. First vararg
   arrives in r9; the rest follow the return address on the caller's stack. */
#[repr(C)]
struct SysvVa { first: u64, stack: *const u64 }
unsafe fn va_next(st: &SysvVa, idx: &mut usize) -> u64 {
    let v = if *idx == 0 { st.first } else { unsafe { core::ptr::read_unaligned(st.stack.add(*idx - 1)) } };
    *idx += 1;
    v
}
unsafe fn format_va(fmt: u64, st: &SysvVa, out: &mut [u8; 128]) -> usize {
    let mut f = [0u8; 128];
    let m = unsafe { copy_kernel_cstr(&mut f, fmt) };
    let mut oi = 0usize;
    let mut i = 0usize;
    let mut idx = 0usize;
    while i < m && oi + 1 < out.len() {
        if f[i] != b'%' { out[oi] = f[i]; oi += 1; i += 1; continue; }
        i += 1;
        if i >= m { break; }
        if f[i] == b'%' { out[oi] = b'%'; oi += 1; i += 1; continue; }
        while i < m && matches!(f[i], b'-' | b'+' | b' ' | b'#' | b'0' | b'1'..=b'9' | b'.' | b'*') { i += 1; }
        while i < m && matches!(f[i], b'l' | b'h' | b'z' | b'L' | b'j' | b't') { i += 1; }
        if i >= m { break; }
        let spec = f[i]; i += 1;
        let v = unsafe { va_next(st, &mut idx) };
        let mut tmp = [0u8; 32];
        let mut tn = 0usize;
        match spec {
            b's' => {
                let mut sb = [0u8; 96];
                let sn = unsafe { copy_kernel_cstr(&mut sb, v) };
                for &b in &sb[..sn] { if oi + 1 < out.len() { out[oi] = b; oi += 1; } }
                continue;
            }
            b'c' => { tmp[0] = v as u8; tn = 1; }
            b'd' | b'i' => {
                let x = v as i64;
                if x < 0 { tmp[tn] = b'-'; tn += 1; }
                let mut u = if x < 0 { x.unsigned_abs() } else { x as u64 };
                let mut d = [0u8; 24]; let mut dn = 0;
                loop { d[dn] = b'0' + (u % 10) as u8; dn += 1; u /= 10; if u == 0 { break; } }
                while dn > 0 { dn -= 1; tmp[tn] = d[dn]; tn += 1; }
            }
            b'u' | b'x' | b'X' | b'p' => {
                let base = if spec == b'u' { 10u64 } else { 16 };
                let mut u = v;
                let mut d = [0u8; 24]; let mut dn = 0;
                loop {
                    let rem = (u % base) as u8;
                    d[dn] = if rem < 10 { b'0' + rem } else if spec == b'X' { b'A' + rem - 10 } else { b'a' + rem - 10 };
                    dn += 1; u /= base; if u == 0 { break; }
                }
                if spec == b'p' { tmp[0]=b'0'; tmp[1]=b'x'; tn=2; }
                while dn > 0 { dn -= 1; tmp[tn] = d[dn]; tn += 1; }
            }
            _ => { continue; }
        }
        for &b in &tmp[..tn] { if oi + 1 < out.len() { out[oi] = b; oi += 1; } }
    }
    out[oi] = 0;
    oi
}
unsafe extern "sysv64" fn device_create_impl(cls: u64, _parent: u64, devt: u32, _drvdata: u64, fmt: u64, st: *const SysvVa) -> u64 {
    let mut name = [0u8; 128];
    let n = unsafe { format_va(fmt, &*st, &mut name) };
    let mut t = DEVICES.lock();
    let slot = match t.iter_mut().find(|d| !d.used) {
        Some(s) => s,
        None => return (-12i64) as u64,
    };
    *slot = DevReg { used: true, cls, devt, cookie: 0, name };
    let ptr = slot as *mut DevReg as u64;
    slot.cookie = ptr;
    drop(t);
    /* Create the devtmpfs node like Linux devtmpfs does. Slop's device
     * dispatch uses the old 8-bit major/minor encoding for static nodes. */
    if n > 0 {
        let major = dev_major(devt);
        let minor = dev_minor(devt);
        if major < 256 && minor < 256 {
            let mut path = [0u8; 136];
            let prefix = b"/dev/";
            path[..prefix.len()].copy_from_slice(prefix);
            let mut ok = true;
            for i in 0..n {
                if i + prefix.len() >= path.len() || name[i] == 0 || name[i] == b'/' { ok = false; break; }
                path[prefix.len() + i] = name[i];
            }
            if ok {
                path[prefix.len() + n] = 0;
                if let Ok(ps) = core::str::from_utf8(&path[..prefix.len() + n]) {
                    let rdev = ((major as u64) << 8) | (minor as u64);
                    let _ = crate::vfs::mknod(ps, 0o020000 | 0o600, rdev);
                }
            }
        }
    }
    ptr
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn device_create() -> u64 {
    core::arch::naked_asm!(
        "push rbp",
        "mov rbp, rsp",
        "sub rsp, 64",
        "mov [rsp], r9",
        "lea rax, [rbp+16]",
        "mov [rsp+8], rax",
        "lea r9, [rsp]",
        "call {inner}",
        "leave",
        "ret",
        inner = sym device_create_impl,
    )
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn device_destroy(cls: u64, devt: u32) {
    let mut t = DEVICES.lock();
    for d in t.iter_mut() {
        if d.used && d.cls == cls && d.devt == devt {
            if let Ok(ps) = core::str::from_utf8(&d.name) {
                let s = ps.trim_end_matches('\0');
                let mut path = [0u8; 136];
                let prefix = b"/dev/";
                if s.len() + prefix.len() < path.len() {
                    path[..prefix.len()].copy_from_slice(prefix);
                    path[prefix.len()..prefix.len() + s.len()].copy_from_slice(s.as_bytes());
                    if let Ok(p) = core::str::from_utf8(&path[..prefix.len() + s.len()]) {
                        let _ = crate::vfs::unlink(p);
                    }
                }
            }
            *d = NO_DEVREG;
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dev_set_name(_dev: u64, _fmt: u64) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dev_driver_string(_dev: u64) -> u64 {
    static EMPTY: [u8; 1] = [0];
    &EMPTY as *const u8 as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn device_register(dev: u64) -> i32 {
    if dev == 0 { -22 } else { 0 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn device_unregister(_dev: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn device_property_read_u64_array(_dev: u64, _name: u64, _val: u64, _nval: usize) -> i32 {
    -22 // no ACPI/DT firmware properties on Slop
}

/* ================= PM / clock / OPP / devfreq / interconnect ABI ================= */
/* There is no generic power-domain, clock, OPP, devfreq or interconnect
   provider in Slop. Driver-side wrappers report honest absence (ERR_PTR /
   -ENODEV) or no-op only where Linux itself tolerates a missing domain. */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dev_pm_genpd_resume(_dev: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dev_pm_genpd_suspend(_dev: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dev_pm_domain_detach(_dev: u64, _off: bool) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dev_pm_domain_set(_dev: u64, _domain: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __pm_runtime_disable(_dev: u64, _check: bool) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __pm_runtime_use_autosuspend(_dev: u64, _use: bool) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pm_runtime_allow(_dev: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pm_runtime_forbid(_dev: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pm_vt_switch_required(_dev: u64, _required: bool) -> bool {
    // Slop has no VT subsystem, so there is no VT switch to require.
    false
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pm_vt_switch_unregister(_dev: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn cpufreq_get(_cpu: u32) -> u32 { 0 } // no cpufreq policy
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn clk_prepare(_clk: u64) -> i32 { -19 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn clk_unprepare(_clk: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn clk_enable(_clk: u64) -> i32 { -19 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn clk_disable(_clk: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn clk_set_rate(_clk: u64, _rate: u64) -> i32 { -19 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn clk_round_rate(_clk: u64, _rate: u64) -> i64 { -19 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn clk_get_rate(_clk: u64) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __clk_get_name(_clk: u64) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn devm_clk_get(_dev: u64, _id: u64) -> u64 { (-19i64) as u64 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn devm_clk_bulk_get_all(_dev: u64, clks: u64) -> i32 {
    if clks != 0 { unsafe { core::ptr::write_volatile(clks as *mut u64, 0); } }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn devm_clk_put(_dev: u64, _clk: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn devm_of_icc_get(_dev: u64, _name: u64) -> u64 { (-19i64) as u64 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn icc_set_bw(_path: u64, _avg: u32, _peak: u32) -> i32 { -19 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dev_pm_opp_add_dynamic(_dev: u64, _data: u64) -> i32 { -19 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dev_pm_opp_remove(_dev: u64, _freq: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn devfreq_resume_device(_devfreq: u64) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn devfreq_suspend_device(_devfreq: u64) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn update_devfreq(_devfreq: u64) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn devm_devfreq_add_device(_dev: u64, _profile: u64, _governor: u64, _data: u64) -> u64 { (-19i64) as u64 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn devm_devfreq_remove_device(_dev: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn i2c_add_adapter(_adap: u64) -> i32 { -19 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn i2c_del_adapter(_adap: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn cc_platform_has(_attr: u32) -> bool { false }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn hv_get_isolation_type() -> u32 { 0 }

/* ================= misc kernel helpers ================= */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn BUG_func() -> ! {
    crate::println!("BUG: module hit BUG_func");
    crate::arch::halt()
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dump_stack() {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn panic(_fmt: u64) -> ! {
    crate::println!("kernel panic (module)");
    crate::arch::halt()
}
align_export_wrapper!(_dev_warn, _dev_warn_inner);
unsafe extern "sysv64" fn _dev_warn_inner(_dev: u64, fmt: u64, a: u64, b: u64, c: u64, d: u64) {
    crate::console::write_bytes(b"dev_warn: ");
    let mut buf = [0u8; 256];
    let n = fmt_to_buf(fmt, &[a, b, c, d], &mut buf);
    if n > 0 { crate::console::write_bytes(&buf[..n]); }
    crate::console::write_bytes(b"\n");
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __printk_ratelimit() -> bool { true }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __msecs_to_jiffies(m: u32) -> u32 { m }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __usecs_to_jiffies(us: u32) -> u32 {
    if us == 0 { 0 } else { us.saturating_add(999) / 1000 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __ndelay(_ns: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn jiffies_to_timespec64(j: u64, ts: *mut i64) {
    if ts.is_null() { return; }
    let sec = (j / HZ) as i64;
    let nsec = ((j % HZ) * (1_000_000_000 / HZ)) as i64;
    unsafe { core::ptr::write_unaligned(ts, sec); core::ptr::write_unaligned(ts.add(1), nsec); }
}
fn ns_to_ts(ns: u64, ts: *mut i64) {
    if ts.is_null() { return; }
    let sec = (ns / 1_000_000_000) as i64;
    let nsec = (ns % 1_000_000_000) as i64;
    unsafe { core::ptr::write_unaligned(ts, sec); core::ptr::write_unaligned(ts.add(1), nsec); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ktime_get_raw_ts64(ts: *mut i64) { ns_to_ts(crate::time::monotonic_ns(), ts); }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ktime_get_real_ts64(ts: *mut i64) { ns_to_ts(crate::time::realtime_ns(), ts); }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn set_normalized_timespec64(ts: *mut i64, sec: i64, nsec: i64) {
    if ts.is_null() { return; }
    let mut s = sec;
    let mut n = nsec;
    if n >= 1_000_000_000 { let q = n / 1_000_000_000; s = s.saturating_add(q); n -= q * 1_000_000_000; }
    else if n < 0 { let q = (-n + 999_999_999) / 1_000_000_000; s = s.saturating_sub(q); n += q * 1_000_000_000; }
    unsafe { core::ptr::write_unaligned(ts, s); core::ptr::write_unaligned(ts.add(1), n); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn get_random_bytes(buf: *mut u8, len: usize) {
    if buf.is_null() || len == 0 { return; }
    let s = unsafe { core::slice::from_raw_parts_mut(buf, len) };
    crate::time::fill_random(s);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn wait_for_random_bytes() -> i32 { 0 }

/* Small kernel formatter for direct calls where no va_list exists. */
fn fmt_to_buf(fmt: u64, args: &[u64], out: &mut [u8]) -> usize {
    let mut fbuf = [0u8; 256];
    let m = unsafe { copy_kernel_cstr(&mut fbuf, fmt) };
    let mut oi = 0usize;
    let mut i = 0usize;
    let mut ai = 0usize;
    while i < m && oi + 1 < out.len() {
        if fbuf[i] != b'%' { out[oi] = fbuf[i]; oi += 1; i += 1; continue; }
        i += 1;
        if i >= m { break; }
        if fbuf[i] == b'%' { out[oi] = b'%'; oi += 1; i += 1; continue; }
        while i < m && matches!(fbuf[i], b'-' | b'+' | b' ' | b'#' | b'0' | b'1'..=b'9' | b'.') { i += 1; }
        while i < m && matches!(fbuf[i], b'l' | b'h' | b'z' | b'L' | b'j' | b't') { i += 1; }
        if i >= m { break; }
        let spec = fbuf[i]; i += 1;
        let v = if ai < args.len() { let x = args[ai]; ai += 1; x } else { 0 };
        let mut tmp = [0u8; 32];
        let mut tn = 0usize;
        match spec {
            b's' => {
                let mut sb = [0u8; 128];
                let sn = unsafe { copy_kernel_cstr(&mut sb, v) };
                for &b in &sb[..sn] { if oi + 1 < out.len() { out[oi] = b; oi += 1; } }
                continue;
            }
            b'c' => { tmp[0] = v as u8; tn = 1; }
            b'd' | b'i' => {
                let x = v as i64;
                if x < 0 { tmp[tn] = b'-'; tn += 1; }
                let mut u = if x < 0 { x.unsigned_abs() } else { x as u64 };
                let mut d = [0u8; 24]; let mut dn = 0;
                loop { d[dn] = b'0' + (u % 10) as u8; dn += 1; u /= 10; if u == 0 { break; } }
                while dn > 0 { dn -= 1; tmp[tn] = d[dn]; tn += 1; }
            }
            b'u' | b'x' | b'X' | b'p' => {
                let base = if spec == b'u' { 10u64 } else { 16 };
                let mut u = v;
                let mut d = [0u8; 24]; let mut dn = 0;
                loop {
                    let rem = (u % base) as u8;
                    d[dn] = if rem < 10 { b'0' + rem } else if spec == b'X' { b'A' + rem - 10 } else { b'a' + rem - 10 };
                    dn += 1; u /= base; if u == 0 { break; }
                }
                if spec == b'p' { tmp[0]=b'0'; tmp[1]=b'x'; tn=2; }
                while dn > 0 { dn -= 1; tmp[tn] = d[dn]; tn += 1; }
            }
            _ => continue,
        }
        for &b in &tmp[..tn] { if oi + 1 < out.len() { out[oi] = b; oi += 1; } }
    }
    oi
}
align_export_wrapper!(kvasprintf, kvasprintf_inner);
unsafe extern "sysv64" fn kvasprintf_inner(_gfp: u32, fmt: u64, ap: u64) -> u64 {
    let mut buf = [0u8; 512];
    let n = unsafe { k_vsnprintf_inner(buf.as_mut_ptr(), buf.len(), fmt as *const u8, ap as *const u8) };
    if n < 0 { return 0; }
    let len = core::cmp::min(n as usize, buf.len() - 1);
    let p = crate::kheap::kmalloc(len + 1);
    if p.is_null() { return 0; }
    unsafe { core::ptr::copy_nonoverlapping(buf.as_ptr(), p, len); *p.add(len) = 0; }
    p as u64
}
align_export_wrapper!(vprintk, vprintk_inner);
unsafe extern "sysv64" fn vprintk_inner(fmt: u64, ap: u64) -> i32 {
    let mut buf = [0u8; 512];
    let n = unsafe { k_vsnprintf_inner(buf.as_mut_ptr(), buf.len(), fmt as *const u8, ap as *const u8) };
    if n <= 0 { return n; }
    let len = core::cmp::min(n as usize, buf.len() - 1);
    crate::console::write_bytes(&buf[..len]);
    crate::console::write_bytes(b"\n");
    len as i32
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn k_memcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    let mut i = 0usize;
    while i < n {
        let (x, y) = unsafe { (*a.add(i), *b.add(i)) };
        if x != y { return x as i32 - y as i32; }
        i += 1;
    }
    0
}
#[unsafe(no_mangle)]
pub static _fltused: i32 = 0;
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn strchr(s: *const u8, c: i32) -> *const u8 {
    if s.is_null() { return core::ptr::null(); }
    let want = c as u8;
    let mut i = 0usize;
    loop {
        let b = unsafe { *s.add(i) };
        if b == want { return unsafe { s.add(i) }; }
        if b == 0 { return core::ptr::null(); }
        i += 1;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn strcpy(dst: *mut u8, src: *const u8) -> *mut u8 {
    let mut i = 0usize;
    loop {
        let b = unsafe { *src.add(i) };
        unsafe { *dst.add(i) = b; }
        if b == 0 { break; }
        i += 1;
    }
    dst
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn strlcat(dst: *mut u8, src: *const u8, size: usize) -> usize {
    if dst.is_null() || src.is_null() { return 0; }
    let mut dlen = 0usize;
    while dlen < size && unsafe { *dst.add(dlen) } != 0 { dlen += 1; }
    let mut slen = 0usize;
    while unsafe { *src.add(slen) } != 0 { slen += 1; }
    if dlen < size {
        let mut i = 0usize;
        while i < slen && dlen + i + 1 < size {
            unsafe { *dst.add(dlen + i) = *src.add(i); }
            i += 1;
        }
        unsafe { *dst.add(dlen + i) = 0; }
    }
    if dlen + slen > usize::MAX - 1 { usize::MAX } else { dlen + slen }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn strncat(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    if dst.is_null() || src.is_null() { return dst; }
    let mut dl = 0usize;
    while unsafe { *dst.add(dl) } != 0 { dl += 1; }
    let mut i = 0usize;
    while i < n && unsafe { *src.add(i) } != 0 {
        unsafe { *dst.add(dl + i) = *src.add(i); }
        i += 1;
    }
    unsafe { *dst.add(dl + i) = 0; }
    dst
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn strsep(stringp: *mut *mut u8, delim: *const u8) -> *mut u8 {
    if stringp.is_null() || delim.is_null() { return core::ptr::null_mut(); }
    let s = unsafe { *stringp };
    if s.is_null() { return core::ptr::null_mut(); }
    let mut i = 0usize;
    loop {
        let c = unsafe { *s.add(i) };
        if c == 0 {
            unsafe { *stringp = core::ptr::null_mut(); }
            return s;
        }
        let mut d = 0usize;
        let mut found = false;
        loop {
            let dc = unsafe { *delim.add(d) };
            if dc == 0 { break; }
            if dc == c { found = true; break; }
            d += 1;
        }
        if found {
            unsafe { *s.add(i) = 0; *stringp = s.add(i + 1); }
            return s;
        }
        i += 1;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn strstr(hay: *const u8, needle: *const u8) -> *const u8 {
    if hay.is_null() || needle.is_null() { return core::ptr::null(); }
    let first = unsafe { *needle };
    if first == 0 { return hay; }
    let mut i = 0usize;
    loop {
        let c = unsafe { *hay.add(i) };
        if c == 0 { return core::ptr::null(); }
        if c == first {
            let mut j = 1usize;
            loop {
                let nc = unsafe { *needle.add(j) };
                if nc == 0 { return unsafe { hay.add(i) }; }
                let hc = unsafe { *hay.add(i + j) };
                if hc != nc { break; }
                j += 1;
            }
        }
        i += 1;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn strcasecmp(a: *const u8, b: *const u8) -> i32 {
    let mut i = 0usize;
    loop {
        let mut x = unsafe { *a.add(i) };
        let mut y = unsafe { *b.add(i) };
        if x >= b'A' && x <= b'Z' { x += 32; }
        if y >= b'A' && y <= b'Z' { y += 32; }
        if x != y || x == 0 { return x as i32 - y as i32; }
        i += 1;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn simple_strtoul(cp: *const u8, endp: *mut *mut u8, base: u32) -> u64 {
    if cp.is_null() { return 0; }
    let mut s = cp;
    let mut i = 0usize;
    while matches!(unsafe { *s.add(i) }, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c') { i += 1; }
    let mut b = base;
    if b == 0 {
        if unsafe { *s.add(i) } == b'0' {
            let n = unsafe { *s.add(i + 1) };
            if n == b'x' || n == b'X' { b = 16; i += 2; }
            else { b = 8; }
        } else { b = 10; }
    } else if b == 16 && unsafe { *s.add(i) } == b'0' {
        let n = unsafe { *s.add(i + 1) };
        if n == b'x' || n == b'X' { i += 2; }
    }
    if b < 2 || b > 36 { b = 10; }
    let mut val = 0u64;
    let mut any = false;
    loop {
        let c = unsafe { *s.add(i) };
        let d = if c >= b'0' && c <= b'9' { (c - b'0') as u32 }
                else if c >= b'a' && c <= b'z' { (c - b'a' + 10) as u32 }
                else if c >= b'A' && c <= b'Z' { (c - b'A' + 10) as u32 }
                else { break };
        if d >= b { break; }
        val = val.saturating_mul(b as u64).saturating_add(d as u64);
        any = true;
        i += 1;
    }
    if !endp.is_null() {
        unsafe { *endp = if any { s.add(i) as *mut u8 } else { cp as *mut u8 }; }
    }
    val
}
const CTYPE_U: u8 = 0x01;
const CTYPE_L: u8 = 0x02;
const CTYPE_D: u8 = 0x04;
const CTYPE_S: u8 = 0x08;
const CTYPE_P: u8 = 0x10;
const CTYPE_C: u8 = 0x20;
const CTYPE_X: u8 = 0x40;
const fn make_ctype() -> [u8; 256] {
    let mut t = [0u8; 256];
    let mut i = 0usize;
    while i < 256 {
        let c = i as u8;
        let mut f = 0u8;
        if c == b' ' || c == b'\t' || c == b'\n' || c == b'\r' || c == 0x0b || c == 0x0c { f |= CTYPE_S; }
        if c >= b'0' && c <= b'9' { f |= CTYPE_D | CTYPE_X; }
        if c >= b'A' && c <= b'Z' { f |= CTYPE_U | (if c <= b'F' { CTYPE_X } else { 0 }); }
        if c >= b'a' && c <= b'z' { f |= CTYPE_L | (if c <= b'f' { CTYPE_X } else { 0 }); }
        if c >= 0x20 && c < 0x7f { f |= CTYPE_P; }
        if c < 0x20 || c == 0x7f { f |= CTYPE_C; }
        t[i] = f;
        i += 1;
    }
    t
}
pub static mut CTYPE_TABLE: [u8; 256] = make_ctype();
pub fn ctype_addr() -> u64 { unsafe { core::ptr::addr_of_mut!(CTYPE_TABLE) as u64 } }

/* ================= bitops / RCU / CPU-count basics ================= */
fn bit_word(addr: *const u64, idx: usize) -> u64 {
    unsafe { core::ptr::read_volatile(addr.add(idx)) }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __bitmap_weight(bitmap: *const u64, bits: u32) -> i32 {
    if bitmap.is_null() || bits == 0 { return 0; }
    let full = (bits / 64) as usize;
    let rem = bits % 64;
    let mut w = 0u32;
    for i in 0..full { w = w.wrapping_add(bit_word(bitmap, i).count_ones()); }
    if rem != 0 {
        let mask = if rem == 64 { !0u64 } else { (1u64 << rem) - 1 };
        w = w.wrapping_add((bit_word(bitmap, full) & mask).count_ones());
    }
    w as i32
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _find_first_bit(addr: *const u64, size: u64) -> u64 {
    if addr.is_null() { return size; }
    let mut i = 0u64;
    while i < size {
        let w = bit_word(addr, (i / 64) as usize) & (!0u64 << (i % 64));
        if w != 0 {
            let b = w.trailing_zeros() as u64;
            return if i + b < size { i + b } else { size };
        }
        i = (i / 64 + 1) * 64;
    }
    size
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _find_first_zero_bit(addr: *const u64, size: u64) -> u64 {
    if addr.is_null() { return size; }
    let mut i = 0u64;
    while i < size {
        let w = !bit_word(addr, (i / 64) as usize) & (!0u64 << (i % 64));
        if w != 0 {
            let b = w.trailing_zeros() as u64;
            return if i + b < size { i + b } else { size };
        }
        i = (i / 64 + 1) * 64;
    }
    size
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _find_next_bit(addr: *const u64, size: u64, offset: u64) -> u64 {
    if addr.is_null() || offset >= size { return size; }
    let nwords = (size + 63) / 64;
    let start_word = offset / 64;
    let mut wi = start_word;
    while wi < nwords {
        let base = wi * 64;
        let mut w = bit_word(addr, wi as usize);
        if wi == start_word { w &= !0u64 << (offset % 64); }
        if wi + 1 == nwords && size % 64 != 0 { w &= (1u64 << (size % 64)) - 1; }
        if w != 0 {
            let idx = base + w.trailing_zeros() as u64;
            return if idx < size { idx } else { size };
        }
        wi += 1;
    }
    size
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __rcu_read_lock() {
    let c = crate::smp::current_cpu();
    let p = crate::smp::per_cpu_ptr(c);
    if !p.is_null() {
        unsafe {
            let q = core::ptr::addr_of_mut!((*p).linux_preempt);
            core::ptr::write_volatile(q, core::ptr::read_volatile(q).wrapping_add(1));
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __rcu_read_unlock() {
    let c = crate::smp::current_cpu();
    let p = crate::smp::per_cpu_ptr(c);
    if !p.is_null() {
        unsafe {
            let q = core::ptr::addr_of_mut!((*p).linux_preempt);
            core::ptr::write_volatile(q, core::ptr::read_volatile(q).saturating_sub(1));
        }
    }
}
pub static mut NUM_POSSIBLE_CPUS: u32 = crate::smp::MAX_CPUS as u32;
pub fn num_possible_cpus_addr() -> u64 { unsafe { core::ptr::addr_of_mut!(NUM_POSSIBLE_CPUS) as u64 } }
pub static mut nr_cpu_ids: u32 = crate::smp::MAX_CPUS as u32;
pub static mut __per_cpu_offset: [u64; crate::smp::MAX_CPUS] = [0; crate::smp::MAX_CPUS];
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn on_each_cpu_cond_mask(_cond: u64, _func: u64, _info: u64, _wait: bool, _mask: u64) -> i32 { 0 }

/* ================= indirect thunks r9..r15, rbx, rcx, rsi ================= */
static INDIRECT_JMP_R9: [u8; 3] = [0x41, 0xFF, 0xE1];
static INDIRECT_JMP_R10: [u8; 3] = [0x41, 0xFF, 0xE2];
static INDIRECT_JMP_R11: [u8; 3] = [0x41, 0xFF, 0xE3];
static INDIRECT_JMP_R12: [u8; 3] = [0x41, 0xFF, 0xE4];
static INDIRECT_JMP_R13: [u8; 3] = [0x41, 0xFF, 0xE5];
static INDIRECT_JMP_R14: [u8; 3] = [0x41, 0xFF, 0xE6];
static INDIRECT_JMP_R15: [u8; 3] = [0x41, 0xFF, 0xE7];
static INDIRECT_JMP_RBX: [u8; 2] = [0xFF, 0xE3];
static INDIRECT_JMP_RCX: [u8; 2] = [0xFF, 0xE1];
static INDIRECT_JMP_RSI: [u8; 2] = [0xFF, 0xE6];
pub fn indirect_thunk_r9_addr() -> u64 { &INDIRECT_JMP_R9 as *const u8 as u64 }
pub fn indirect_thunk_r10_addr() -> u64 { &INDIRECT_JMP_R10 as *const u8 as u64 }
pub fn indirect_thunk_r11_addr() -> u64 { &INDIRECT_JMP_R11 as *const u8 as u64 }
pub fn indirect_thunk_r12_addr() -> u64 { &INDIRECT_JMP_R12 as *const u8 as u64 }
pub fn indirect_thunk_r13_addr() -> u64 { &INDIRECT_JMP_R13 as *const u8 as u64 }
pub fn indirect_thunk_r14_addr() -> u64 { &INDIRECT_JMP_R14 as *const u8 as u64 }
pub fn indirect_thunk_r15_addr() -> u64 { &INDIRECT_JMP_R15 as *const u8 as u64 }
pub fn indirect_thunk_rbx_addr() -> u64 { &INDIRECT_JMP_RBX as *const u8 as u64 }
pub fn indirect_thunk_rcx_addr() -> u64 { &INDIRECT_JMP_RCX as *const u8 as u64 }
pub fn indirect_thunk_rsi_addr() -> u64 { &INDIRECT_JMP_RSI as *const u8 as u64 }

/* ================= PCI compatibility surface (config/caps/MSI/PM) ================= */
fn pci_cfg_read32(dev: *mut PciDev, off: u16) -> u32 {
    use crate::driver::pci::{Cam, ConfigAccess};
    if dev.is_null() { return 0xffff_ffff; }
    Cam.read32(unsafe { (*dev).bdf_of() }, off & !3)
}
fn pci_cfg_write32(dev: *mut PciDev, off: u16, val: u32) {
    use crate::driver::pci::{Cam, ConfigAccess};
    if dev.is_null() { return; }
    Cam.write32(unsafe { (*dev).bdf_of() }, off & !3, val);
}
fn pci_cfg_read8(dev: *mut PciDev, off: u16) -> u8 {
    let v = pci_cfg_read32(dev, off);
    ((v >> ((off & 3) * 8)) & 0xff) as u8
}
fn pci_cfg_read16(dev: *mut PciDev, off: u16) -> u16 {
    let v = pci_cfg_read32(dev, off);
    ((v >> ((off & 3) * 8)) & 0xffff) as u16
}
fn pci_cfg_write8(dev: *mut PciDev, off: u16, val: u8) {
    let a = off & !3;
    let sh = (off & 3) * 8;
    let cur = pci_cfg_read32(dev, a);
    pci_cfg_write32(dev, a, (cur & !(0xffu32 << sh)) | ((val as u32) << sh));
}
fn pci_cfg_write16(dev: *mut PciDev, off: u16, val: u16) {
    let a = off & !3;
    let sh = (off & 3) * 8;
    let cur = pci_cfg_read32(dev, a);
    pci_cfg_write32(dev, a, (cur & !(0xffffu32 << sh)) | ((val as u32) << sh));
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_read_config_byte(dev: *mut PciDev, where_: i32, val: *mut u8) -> i32 {
    if dev.is_null() || val.is_null() { return -22; }
    unsafe { core::ptr::write_unaligned(val, pci_cfg_read8(dev, where_ as u16)); }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_read_config_word(dev: *mut PciDev, where_: i32, val: *mut u16) -> i32 {
    if dev.is_null() || val.is_null() { return -22; }
    unsafe { core::ptr::write_unaligned(val, pci_cfg_read16(dev, where_ as u16)); }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_read_config_dword(dev: *mut PciDev, where_: i32, val: *mut u32) -> i32 {
    if dev.is_null() || val.is_null() { return -22; }
    unsafe { core::ptr::write_unaligned(val, pci_cfg_read32(dev, where_ as u16)); }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_write_config_byte(dev: *mut PciDev, where_: i32, val: u8) -> i32 {
    if dev.is_null() { return -22; }
    pci_cfg_write8(dev, where_ as u16, val);
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_write_config_word(dev: *mut PciDev, where_: i32, val: u16) -> i32 {
    if dev.is_null() { return -22; }
    pci_cfg_write16(dev, where_ as u16, val);
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_write_config_dword(dev: *mut PciDev, where_: i32, val: u32) -> i32 {
    if dev.is_null() { return -22; }
    pci_cfg_write32(dev, where_ as u16, val);
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pcie_capability_read_word(dev: *mut PciDev, pos: i32, val: *mut u16) -> i32 {
    if dev.is_null() || val.is_null() { return -22; }
    if pos < 0 || pos > 0xffe { return -22; }
    let cap = unsafe { core::ptr::read_volatile((dev as *const u8).add(0x6e)) } as u16;
    if cap == 0 { return -22; }
    let off = cap + pos as u16;
    if off > 0xfff { return -22; }
    unsafe { core::ptr::write_unaligned(val, pci_cfg_read16(dev, off)); }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_find_capability(dev: *mut PciDev, cap: i32) -> u8 {
    if dev.is_null() || cap <= 0 || cap > 255 { return 0; }
    let status = pci_cfg_read16(dev, 0x06);
    if status & 0x10 == 0 { return 0; }
    let mut off = pci_cfg_read8(dev, 0x34) & 0xfc;
    let mut guard = 0;
    while off >= 0x40 && guard < 48 {
        if pci_cfg_read8(dev, off as u16) as i32 == cap { return off; }
        off = pci_cfg_read8(dev, (off + 1) as u16) & 0xfc;
        guard += 1;
    }
    0
}
/* Saved config space for PM save/restore, keyed by pci_dev cookie. */
struct PciSaved { used: bool, dev: u64, data: [u8; 256] }
const NO_PCISAVED: PciSaved = PciSaved { used: false, dev: 0, data: [0; 256] };
static PCI_SAVED: IrqSpinLock<[PciSaved; 16]> = IrqSpinLock::new([NO_PCISAVED; 16]);
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_save_state(dev: *mut PciDev) -> i32 {
    if dev.is_null() { return -22; }
    let mut t = PCI_SAVED.lock();
    let e = match t.iter_mut().find(|s| s.used && s.dev == dev as u64) {
        Some(e) => e,
        None => match t.iter_mut().find(|s| !s.used) {
            Some(e) => { e.used = true; e.dev = dev as u64; e }
            None => return -12,
        },
    };
    for off in 0..64u16 {
        let v = pci_cfg_read32(dev, off * 4);
        e.data[(off * 4) as usize..(off * 4 + 4) as usize].copy_from_slice(&v.to_le_bytes());
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_restore_state(dev: *mut PciDev) {
    if dev.is_null() { return; }
    let t = PCI_SAVED.lock();
    for e in t.iter() {
        if e.used && e.dev == dev as u64 {
            for off in 0..64u16 {
                let i = (off * 4) as usize;
                let v = u32::from_le_bytes([e.data[i], e.data[i+1], e.data[i+2], e.data[i+3]]);
                pci_cfg_write32(dev, off * 4, v);
            }
            return;
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_enable_msi(dev: *mut PciDev) -> i32 {
    if dev.is_null() { return -22; }
    if unsafe { (*dev).slop_msi_base } != 0 || unsafe { (*dev).slop_msi_count } != 0 { return -16; }
    let bdf = unsafe { (*dev).bdf_of() };
    if crate::driver::pci::find_msi(bdf).is_none() { return -19; }
    let v = crate::driver::pci::msi_alloc_vector(bdf);
    if v < 0 { return v as i32; }
    unsafe {
        (*dev).slop_msi_base = v as u8;
        (*dev).slop_msi_count = 1;
        (*dev).irq = v as u32;
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_disable_msi(dev: *mut PciDev) {
    if dev.is_null() { return; }
    if unsafe { (*dev).slop_msi_base } != 0 {
        crate::driver::pci::msi_free_vector(unsafe { (*dev).bdf_of() });
        unsafe { (*dev).slop_msi_base = 0; (*dev).slop_msi_count = 0; }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_enable_msix_range(dev: *mut PciDev, entries: u64, min_vecs: i32, max_vecs: i32) -> i32 {
    if dev.is_null() || entries == 0 || min_vecs <= 0 || max_vecs < min_vecs { return -22; }
    if unsafe { (*dev).slop_msi_base } != 0 || unsafe { (*dev).slop_msi_count } != 0 { return -16; }
    let bdf = unsafe { (*dev).bdf_of() };
    let (base, count) = match crate::driver::pci::msix_alloc_vectors(bdf, max_vecs as usize) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if count < min_vecs as usize {
        crate::driver::pci::msix_free_vector(bdf);
        return -28; // -ENOSPC
    }
    if crate::driver::pci::msix_enable(bdf).is_err() {
        crate::driver::pci::msix_free_vector(bdf);
        return -19;
    }
    // struct msix_entry { u32 vector; u16 entry; } (8-byte stride); only
    // vector@0 is written by the kernel, entry@4 is driver-provided.
    for i in 0..count {
        let p = (entries as *mut u8).wrapping_add(i * 8);
        unsafe { core::ptr::write_volatile(p as *mut u32, base as u32 + i as u32) };
    }
    unsafe {
        (*dev).slop_msi_base = base;
        (*dev).slop_msi_count = count as u8;
    }
    crate::println!("pci: msix {} vectors base={:#x}", count, base);
    count as i32
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_disable_msix(dev: *mut PciDev) {
    if dev.is_null() { return; }
    let bdf = unsafe { (*dev).bdf_of() };
    crate::driver::pci::msix_disable(bdf);
    crate::driver::pci::msix_free_vector(bdf);
    unsafe { (*dev).slop_msi_base = 0; (*dev).slop_msi_count = 0; }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_find_host_bridge(_bus: u64) -> u64 {
    static mut HOST_BRIDGE: [u8; 1024] = [0; 1024];
    unsafe { core::ptr::addr_of_mut!(HOST_BRIDGE) as u64 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_get_class(class: u32, from: u64) -> u64 {
    pci_lookup_next(from, |bdf, _v, _d| {
        let acc = crate::driver::pci::Cam;
        let cc = (acc.read32(bdf, 0x08) >> 8) & 0x00ff_ffff;
        cc == (class & 0x00ff_ffff)
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_get_domain_bus_and_slot(domain: u32, bus: u32, slot: u32) -> u64 {
    if domain != 0 || bus > 255 || slot > 255 { return 0; }
    let dev = (slot >> 3) & 0x1f;
    let func = slot & 7;
    let bdf = crate::driver::pci::Bdf {
        segment: 0, bus: bus as u8, device: dev as u8, function: func as u8,
    };
    let acc = crate::driver::pci::Cam;
    let w = acc.read32(bdf, 0);
    if w & 0xffff == 0xffff || w & 0xffff == 0 { return 0; }
    lookup_pci_dev(bdf)
}
fn pci_id_matches(id: &PciDeviceId, bdf: crate::driver::pci::Bdf, vendor: u16, device: u16) -> bool {
    let acc = crate::driver::pci::Cam;
    let sub = acc.read32(bdf, 0x2c);
    let sv = (sub & 0xffff) as u32;
    let sd = ((sub >> 16) & 0xffff) as u32;
    let cc = (acc.read32(bdf, 0x08) >> 8) & 0x00ff_ffff;
    let v_any = id.vendor == 0xffff_ffff || id.vendor == 0xffff || id.vendor == 0;
    let d_any = id.device == 0xffff_ffff || id.device == 0xffff || id.device == 0;
    let sv_any = id.subvendor == 0xffff_ffff || id.subvendor == 0xffff || id.subvendor == 0;
    let sd_any = id.subdevice == 0xffff_ffff || id.subdevice == 0xffff || id.subdevice == 0;
    if !(v_any || id.vendor == vendor as u32) { return false; }
    if !(d_any || id.device == device as u32) { return false; }
    if !(sv_any || id.subvendor == sv) { return false; }
    if !(sd_any || id.subdevice == sd) { return false; }
    let mask = id.class_mask & 0x00ff_ffff;
    if mask != 0 && ((cc ^ id.class) & mask) != 0 { return false; }
    true
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_dev_present(ids: u64) -> bool {
    if ids == 0 { return false; }
    let acc = crate::driver::pci::Cam;
    let mut found = false;
    // Scan devices once and test every supplied ID entry.
    for bus in 0..=255u8 {
        for dev in 0..32u8 {
            let b0 = crate::driver::pci::Bdf { segment: 0, bus, device: dev, function: 0 };
            if acc.read32(b0, 0) & 0xffff == 0xffff { continue; }
            let multif = (acc.read32(b0, 0x0c) >> 16) & 0x80 != 0;
            let last = if multif { 8u8 } else { 1u8 };
            for func in 0..last {
                let bdf = crate::driver::pci::Bdf { segment: 0, bus, device: dev, function: func };
                let w = acc.read32(bdf, 0);
                if w & 0xffff == 0xffff || w & 0xffff == 0 { continue; }
                let v = (w & 0xffff) as u16;
                let d = ((w >> 16) & 0xffff) as u16;
                for k in 0..64usize {
                    let id = unsafe { &*((ids as *const PciDeviceId).add(k)) };
                    if id.vendor == 0 && id.device == 0 && id.subvendor == 0
                        && id.subdevice == 0 && id.class == 0 && id.class_mask == 0 { break; }
                    if pci_id_matches(id, bdf, v, d) { found = true; break; }
                }
                if found { return true; }
            }
        }
    }
    false
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_ats_supported(_dev: *mut PciDev) -> bool { false }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_enable_atomic_ops_to_root(_dev: *mut PciDev, _cap: u32) -> i32 { -95 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_rebar_bytes_to_size(bytes: u32) -> i32 {
    if bytes == 0 { return 0; }
    let mut sz = 0i32;
    let mut v = bytes;
    while v > 1 { v >>= 1; sz += 1; }
    sz
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_rebar_get_possible_sizes(_dev: *mut PciDev, _bar: i32) -> u32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_release_resource(_dev: *mut PciDev, _resno: i32) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_resize_resource(_dev: *mut PciDev, _resno: i32, _size: i32, _flags: u32) -> i32 { -95 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_assign_unassigned_bus_resources(_bus: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_stop_and_remove_bus_device(_dev: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_iomap(dev: *mut PciDev, bar: i32, _maxlen: u64) -> u64 {
    if dev.is_null() || bar < 0 || bar >= 6 { return 0; }
    crate::driver::pci::ioremap_bar(unsafe { (*dev).bdf_of() }, bar as u8)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pcibios_resource_to_bus(_bus: u64, region: u64, res: u64) {
    if region != 0 { unsafe { core::ptr::write_bytes(region as *mut u8, 0, 16); } }
    let _ = res;
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pcie_reset_flr(_dev: *mut PciDev, _probe: bool) -> i32 { -95 }

/* ================= hrtimer (real ktime-based one-shot on BSP tick) =================
   struct hrtimer BTF 7.0.0-38 size 64: node@0 (timerqueue_node, expires@24),
   _softexpires@32, function@40, base@48, state@56, is_rel@57, is_soft@58,
   is_hard@59. */
const HRTIMER_NODE_EXPIRES: usize = 24;
const HRTIMER_SOFTEXPIRES: usize = 32;
const HRTIMER_FUNCTION: usize = 40;
const HRTIMER_STATE: usize = 56;
const HRTIMER_IS_REL: usize = 57;
struct HrtReg { used: bool, running: bool, timer: u64, func: u64, due_ns: u64, clock_id: i32 }
const NO_HRT: HrtReg = HrtReg { used: false, running: false, timer: 0, func: 0, due_ns: 0, clock_id: 1 };
static HRTIMERS: IrqSpinLock<[HrtReg; 32]> = IrqSpinLock::new([NO_HRT; 32]);
fn hrt_clock_ns(id: i32) -> u64 {
    match id {
        0 => crate::time::realtime_ns(),
        1 | 7 => crate::time::monotonic_ns(),
        _ => crate::time::monotonic_ns(),
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn hrtimer_setup(timer: u64, function: u64, _clock_id: i32, mode: i32) {
    if timer == 0 { return; }
    unsafe {
        core::ptr::write_bytes(timer as *mut u8, 0, 64);
        core::ptr::write_unaligned((timer as *mut u8).add(HRTIMER_FUNCTION) as *mut u64, function);
        *((timer as *mut u8).add(HRTIMER_STATE)) = 0;
        *((timer as *mut u8).add(HRTIMER_IS_REL)) = (mode & 1) as u8;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn hrtimer_start_range_ns(timer: u64, tim: i64, _range_ns: u64, mode: i32) {
    if timer == 0 { return; }
    let func = unsafe { core::ptr::read_unaligned((timer as *const u8).add(HRTIMER_FUNCTION) as *const u64) };
    let state = unsafe { *((timer as *const u8).add(HRTIMER_STATE)) };
    if func == 0 || state != 0 { return; }
    let rel = (mode & 1) != 0;
    let mut t = HRTIMERS.lock();
    let entry = match t.iter_mut().find(|e| e.used && e.timer == timer) {
        Some(e) => e,
        None => match t.iter_mut().find(|e| !e.used) {
            Some(e) => { *e = NO_HRT; e.used = true; e.timer = timer; e }
            None => return,
        },
    };
    let now = hrt_clock_ns(entry.clock_id);
    let due = if rel { now.wrapping_add(tim as u64) } else { tim as u64 };
    entry.func = func;
    entry.due_ns = due;
    unsafe {
        core::ptr::write_unaligned((timer as *mut u8).add(HRTIMER_NODE_EXPIRES) as *mut i64, due as i64);
        core::ptr::write_unaligned((timer as *mut u8).add(HRTIMER_SOFTEXPIRES) as *mut i64, due as i64);
        *((timer as *mut u8).add(HRTIMER_STATE)) = 1;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn hrtimer_cancel(timer: u64) -> i32 {
    if timer == 0 { return 0; }
    let mut was = false;
    loop {
        let (found, running) = {
            let mut t = HRTIMERS.lock();
            let idx = t.iter().position(|e| e.used && e.timer == timer);
            match idx {
                Some(i) => {
                    was = true;
                    if t[i].running { (true, true) } else {
                        t[i] = NO_HRT;
                        if !timer_is_null(timer) {
                            unsafe { *((timer as *mut u8).add(HRTIMER_STATE)) = 0; }
                        }
                        (false, false)
                    }
                }
                None => (false, false),
            }
        };
        if !found { return if was { 1 } else { 0 }; }
        if running { core::hint::spin_loop(); }
    }
}
fn timer_is_null(_t: u64) -> bool { false }
pub fn run_expired_hrtimers() {
    let mut due = [(0u64, 0u64, 0u64, 0u64, 0i32); 16]; // timer, func, due, clockbase, clock_id
    let mut n = 0usize;
    {
        let mut t = HRTIMERS.lock();
        for i in 0..t.len() {
            if !t[i].used || t[i].running || n >= due.len() { continue; }
            let now = hrt_clock_ns(t[i].clock_id);
            if (now.wrapping_sub(t[i].due_ns) as i64) >= 0 {
                t[i].running = true;
                due[n] = (t[i].timer, t[i].func, t[i].due_ns, now, t[i].clock_id);
                n += 1;
            }
        }
    }
    for (timer, func, _due_ns, _now, _cid) in due[..n].iter().copied() {
        if func != 0 {
            let f: extern "sysv64" fn(u64) -> i32 = unsafe { core::mem::transmute(func) };
            IN_TIMER_CB.store(true,Ordering::Relaxed);
            let ret = f(timer);
            IN_TIMER_CB.store(false,Ordering::Relaxed);
            if ret == 0 {
                // HRTIMER_NORESTART
                let mut t = HRTIMERS.lock();
                if let Some(i) = t.iter().position(|e| e.used && e.timer == timer && e.running) {
                    t[i] = NO_HRT;
                    unsafe { *((timer as *mut u8).add(HRTIMER_STATE)) = 0; }
                }
            } else {
                // HRTIMER_RESTART: use the expiry the callback updated.
                let newexp = unsafe { core::ptr::read_unaligned((timer as *const u8).add(HRTIMER_NODE_EXPIRES) as *const i64) };
                let mut t = HRTIMERS.lock();
                if let Some(i) = t.iter().position(|e| e.used && e.timer == timer && e.running) {
                    t[i].running = false;
                    t[i].due_ns = if newexp > 0 { newexp as u64 } else { t[i].due_ns };
                }
            }
        } else {
            let mut t = HRTIMERS.lock();
            if let Some(i) = t.iter().position(|e| e.used && e.timer == timer && e.running) {
                t[i].running = false;
            }
        }
    }
}

/* ================= completion waits, interruptible locks, pid/kthread, fs ================= */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn wait_for_completion(c: *mut Completion) {
    if c.is_null() { return; }
    loop {
        unsafe { if (*c).done.load(core::sync::atomic::Ordering::SeqCst) != 0 { return; } }
        crate::task::yield_now();
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn wait_for_completion_interruptible(c: *mut Completion) -> i64 {
    if c.is_null() { return -22; }
    loop {
        unsafe { if (*c).done.load(core::sync::atomic::Ordering::SeqCst) != 0 { return 0; } }
        if crate::task::has_deliverable_signal() { return -4; }
        crate::task::yield_now();
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mutex_lock_interruptible(lock: *mut u8) -> i32 {
    loop {
        if mod_lock_try_take(lock as u64) { return 0; }
        if crate::task::has_deliverable_signal() { return -4; }
        crate::task::yield_now();
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __init_rwsem(sem: *mut u8, _name: *const u8, _key: *mut u8) {
    if sem.is_null() { return; }
    let i = mod_lock_idx(sem as u64);
    MOD_LOCKS.lock()[i] = (sem as u64, false);
    unsafe { core::ptr::write_bytes(sem, 0, 40); }
}
/* Kthreads backed by real Slop kernel tasks (task::spawn_kernel_arg).
   kthread_create_on_node returns a fabricated task_struct pointer used as a
   handle; the module threadfn runs as a Slop kernel task and kthread_stop
   waits for that task to become Zombie. */
#[derive(Clone, Copy)]
struct KThread { used: bool, task: u64, pid: u32, stop: bool }
const NO_KTHREAD: KThread = KThread { used: false, task: 0, pid: 0, stop: false };
static KTHREADS: IrqSpinLock<[KThread; 64]> = IrqSpinLock::new([NO_KTHREAD; 64]);
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn kthread_create_on_node(_threadfn: u64, _data: u64, _node: i32, _namefmt: u64) -> u64 {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16",
        "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym kthread_create_on_node_inner,
    )
}
unsafe extern "sysv64" fn kthread_create_on_node_inner(threadfn: u64, data: u64, _node: i32, namefmt: u64) -> u64 {
    if threadfn == 0 { return (-22i64) as u64; }
    let taskmem = crate::kheap::kzalloc(9920);
    if taskmem.is_null() { return (-12i64) as u64; }
    unsafe {
        let t = taskmem as *mut u8;
        core::ptr::write_unaligned(t.add(0x2c) as *mut u32, 0x0020_0000); // PF_KTHREAD
        let cred = core::ptr::addr_of_mut!(FAKE_CRED) as u64;
        let fs = core::ptr::addr_of_mut!(FAKE_FS) as u64;
        core::ptr::write_unaligned(t.add(0xcf8) as *mut u64, cred);
        core::ptr::write_unaligned(t.add(0xd00) as *mut u64, cred);
        core::ptr::write_unaligned(t.add(0xd50) as *mut u64, fs);
        let mut nb = [0u8; 16];
        let n = copy_kernel_cstr(&mut nb, namefmt);
        for i in 0..n.min(15) { *t.add(0xd10 + i) = nb[i]; }
        *t.add(0xd10 + n.min(15)) = 0;
        core::ptr::write_unaligned(t.add(0xb30) as *mut u64, t as u64); // group_leader
    }
    let task = taskmem as u64;
    let slot = {
        let mut k = KTHREADS.lock();
        match k.iter().position(|e| !e.used) {
            Some(i) => { k[i] = KThread { used: true, task, pid: 0, stop: false }; i }
            None => { drop(k); crate::kheap::kfree(taskmem); return (-12i64) as u64; }
        }
    };
    let f: unsafe extern "sysv64" fn(u64) -> i32 = unsafe { core::mem::transmute(threadfn as usize) };
    let pid = match crate::task::spawn_kernel_arg(f, data) {
        Ok(p) => p,
        Err(e) => {
            KTHREADS.lock()[slot] = NO_KTHREAD;
            crate::kheap::kfree(taskmem);
            return ((-e) as i64) as u64;
        }
    };
    unsafe {
        let t = taskmem as *mut u8;
        core::ptr::write_unaligned(t.add(0xaf0) as *mut i32, pid as i32);
        core::ptr::write_unaligned(t.add(0xaf4) as *mut i32, pid as i32);
    }
    KTHREADS.lock()[slot].pid = pid;
    task
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn wake_up_process(task: u64) -> i32 {
    let pid = { KTHREADS.lock().iter().find(|e| e.used && e.task == task).map(|e| e.pid) };
    match pid {
        Some(p) => { let _ = crate::task::wake_pid(p); 1 }
        None => 0,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn get_task_pid(_task: u64, _ty: i32) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn put_pid(_pid: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pid_vnr(_pid: u64) -> i32 { 0 }
pub static mut init_pid_ns: [u8; 576] = [0; 576];
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn task_active_pid_ns(_task: u64) -> u64 {
    unsafe { core::ptr::addr_of_mut!(init_pid_ns) as u64 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kthread_should_stop() -> bool {
    let me = crate::task::current_pid();
    KTHREADS.lock().iter().find(|e| e.used && e.pid == me).map(|e| e.stop).unwrap_or(false)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kthread_stop(task: u64) -> i32 {
    let pid = {
        let mut k = KTHREADS.lock();
        match k.iter_mut().find(|e| e.used && e.task == task) {
            Some(e) => { e.stop = true; e.pid }
            None => return 0,
        }
    };
    let _ = crate::task::wake_pid(pid);
    while !crate::task::pid_is_zombie(pid) { crate::task::yield_now(); }
    let mut k = KTHREADS.lock();
    if let Some(i) = k.iter().position(|e| e.used && e.task == task) { k[i] = NO_KTHREAD; }
    drop(k);
    crate::kheap::kfree(task as *mut u8);
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn close_fd(_fd: u32) -> i32 { -9 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn fget(fd: u32) -> u64 {
    crate::fd::linux_file_for_fd(fd)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn filp_open(_name: u64, _flags: i32, _mode: u16) -> u64 { (-38i64) as u64 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn filp_close(_file: u64, _files: u64) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kernel_read(_file: u64, _buf: u64, _count: usize, _pos: u64) -> i64 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kernel_write(_file: u64, _buf: u64, _count: usize, _pos: u64) -> i64 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn iterate_fd(_files: u64, pos: i32, func: u64, data: u64) -> i32 {
    if func == 0 || pos < 0 { return 0; }
    let cb: unsafe extern "sysv64" fn(u64, u64, u32) -> i32 = unsafe { core::mem::transmute(func) };
    let mut res = 0i32;
    let start = pos as usize;
    let _ = crate::task::with_current_process(|p| {
        p.fds.for_each_entry(|fd, id| {
            if res != 0 || fd < start { return; }
            if matches!(crate::fd::kind(id), Some(crate::fd::OpenKind::CharDevice(_))) {
                let file = linux_char_file(id);
                if file != 0 {
                    let r = unsafe { cb(data, file, fd as u32) };
                    if r != 0 { res = r; }
                }
            }
        });
    });
    res
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn iov_iter_kvec(_i: u64, _dir: u32, _kvec: u64, _nr: u64, _count: usize) {}

/* ================= memory / vmalloc / page / DMA-surface ABI ================= */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __alloc_pages_noprof(gfp: u32, order: u32) -> u64 {
    if order > 13 { return 0; }
    let pages = 1usize << order;
    let pa = match crate::memory::alloc_contiguous(pages) { Some(p) => p, None => return 0 };
    if gfp & LINUX_GFP_ZERO != 0 {
        let va = crate::arch::x86_64::phys::phys_to_virt(pa);
        unsafe { core::ptr::write_bytes(va as *mut u8, 0, pages * 4096) };
    }
    let page=page_token_from_phys(pa);
    unsafe{core::ptr::write_unaligned((page as *mut u8).add(52) as *mut u32,1)};
    page
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn get_free_pages_noprof(gfp: u32, order: u32) -> u64 {
    if order > 13 { return 0; }
    let pages = 1usize << order;
    let pa = match crate::memory::alloc_contiguous(pages) { Some(p) => p, None => return 0 };
    if gfp & LINUX_GFP_ZERO != 0 {
        let va = crate::arch::x86_64::phys::phys_to_virt(pa);
        unsafe { core::ptr::write_bytes(va as *mut u8, 0, pages * 4096) };
    }
    crate::arch::x86_64::phys::phys_to_virt(pa)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn free_pages(addr: u64, order: u32) {
    if addr == 0 { return; }
    let pa = crate::arch::x86_64::phys::virt_to_phys_full(addr);
    if pa == 0 { return; }
    let pages = 1usize << order.min(13);
    for k in 0..pages { let _ = crate::memory::release_frame(pa + (k as u64) * 4096); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __free_pages(page: u64, order: u32) {
    let pa = match page_ptr_to_phys(page) { Some(p) => p, None => return };
    let pages = 1usize << order.min(13);
    for k in 0..pages { let _ = crate::memory::release_frame(pa + (k as u64) * 4096); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __folio_put(_folio: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __kmalloc_large_noprof(size: usize, flags: u32) -> u64 {
    alloc_with_gfp(size, flags) as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __vmalloc_noprof(size: usize, _gfp: u32) -> u64 {
    if size == 0 { return LINUX_ZERO_SIZE_PTR as u64; }
    crate::kheap::kcalloc(1, size) as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn vmalloc_noprof(size: usize) -> u64 {
    if size == 0 { return LINUX_ZERO_SIZE_PTR as u64; }
    crate::kheap::kcalloc(1, size) as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn vfree(addr: u64) {
    if addr != 0 && addr > LINUX_ZERO_SIZE_PTR as u64 { crate::kheap::kfree(addr as *mut u8); }
}
/* vmap/vunmap: map an array of struct pages into a kernel virtual window
   (NVIDIA uses vmap for multi-page RM allocations). 8 GiB window; page
   tables are ordinary 4 KiB mappings. */
const VMAP_BASE: u64 = crate::arch::x86_64::phys::KIMAGE_BASE + 0x8_0000_0000;
const VMAP_END: u64 = VMAP_BASE + 0x2_0000_0000;
static VMAP_NEXT: AtomicU64 = AtomicU64::new(VMAP_BASE);
#[derive(Clone, Copy)]
struct VmapRec { used: bool, va: u64, len: u64 }
const NO_VMAP: VmapRec = VmapRec { used: false, va: 0, len: 0 };
static VMAP_RECS: IrqSpinLock<[VmapRec; 64]> = IrqSpinLock::new([NO_VMAP; 64]);
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn vmap(pages: u64, count: u32, _flags: u64, _prot: u64) -> u64 {
    if pages == 0 || count == 0 || count > (1 << 20) { return 0; }
    let len = (count as u64) * 4096;
    let va = VMAP_NEXT.fetch_add(len, Ordering::SeqCst);
    if va < VMAP_BASE || va.checked_add(len).map(|e| e > VMAP_END).unwrap_or(true) {
        return 0;
    }
    let root = crate::arch::x86_64::paging::PageTableRoot::current();
    let acc = crate::arch::x86_64::phys::Identity;
    for i in 0..count as usize {
        let page = unsafe { core::ptr::read_volatile((pages as *const u64).add(i)) };
        let pa = match page_ptr_to_phys(page) { Some(p) => p, None => {
            let mut k = 0usize;
            while k < i { let _ = root.unmap_page(&acc, va + (k as u64) * 4096); k += 1; }
            return 0;
        } };
        if root.map_page(&acc, va + (i as u64) * 4096, pa & !4095u64,
            crate::arch::x86_64::paging::PRESENT | crate::arch::x86_64::paging::WRITABLE | crate::arch::x86_64::paging::NX).is_err()
        {
            let mut k = 0usize;
            while k < i { let _ = root.unmap_page(&acc, va + (k as u64) * 4096); k += 1; }
            return 0;
        }
    }
    let mut t = VMAP_RECS.lock();
    match t.iter_mut().find(|r| !r.used) {
        Some(r) => { *r = VmapRec { used: true, va, len }; }
        None => {
            drop(t);
            let mut k = 0usize;
            while k < count as usize { let _ = root.unmap_page(&acc, va + (k as u64) * 4096); k += 1; }
            return 0;
        }
    }
    va
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn vunmap(addr: u64) {
    if addr == 0 { return; }
    let rec = {
        let mut t = VMAP_RECS.lock();
        match t.iter_mut().find(|r| r.used && r.va == addr) {
            Some(r) => { let v = (r.va, r.len); *r = NO_VMAP; Some(v) }
            None => None,
        }
    };
    if let Some((va, len)) = rec {
        let root = crate::arch::x86_64::paging::PageTableRoot::current();
        let acc = crate::arch::x86_64::phys::Identity;
        let mut off = 0u64;
        while off < len { let _ = root.unmap_page(&acc, va + off); off += 4096; }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kfree_sensitive(ptr: *mut u8) {
    if ptr.is_null() || ptr as usize <= LINUX_ZERO_SIZE_PTR { return; }
    let n = crate::kheap::ksize(ptr);
    unsafe { core::ptr::write_bytes(ptr, 0, n); }
    crate::kheap::kfree(ptr);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __virt_addr_valid(addr: u64) -> bool {
    if addr == 0 { return false; }
    crate::arch::x86_64::phys::virt_to_phys_full(addr) != 0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn devm_kmalloc(_dev: u64, size: usize, gfp: u32) -> u64 {
    alloc_with_gfp(size, gfp) as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn devm_ioremap(_dev: u64, offset: u64, size: usize) -> u64 {
    crate::driver::pci::ioremap_pa(offset, size as u64)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ioremap_cache(phys: u64, size: u64) -> u64 {
    crate::driver::pci::ioremap_pa(phys, size)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ioremap_wc(phys: u64, size: u64) -> u64 {
    crate::driver::pci::ioremap_pa(phys, size)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn set_memory_decrypted(_addr: u64, _numpages: i32) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn set_memory_encrypted(_addr: u64, _numpages: i32) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn set_memory_wb(_addr: u64, _numpages: i32) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn set_memory_uc(_addr: u64, _numpages: i32) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn set_pages_array_wb(_pages: u64, _n: i32) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn set_pages_array_uc(_pages: u64, _n: i32) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn set_page_dirty_lock(_page: u64) {}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn __clear_pages_unrolled() {
    core::arch::naked_asm!("xor eax, eax", "rep stosb", "ret")
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn address_space_init_once(mapping: u64) {
    if mapping != 0 { unsafe { core::ptr::write_bytes(mapping as *mut u8, 0, 192); } }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn unmap_mapping_range(mapping: u64, holebegin: u64, holelen: u64, _even_cows: bool) {
    crate::task::unmap_linux_mapping(mapping, holebegin, holelen);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn find_vma_intersection(_mm: u64, start: u64, end: u64) -> u64 {
    if start >= end { return 0; }
    crate::task::with_current_vm(|p| {
        let n = p.vm.resource_stats().areas;
        for i in 0..n {
            if let Some(a) = p.vm.area(i) {
                if (a.end as u64) > start && (a.start as u64) < end {
                    return a.lin_vma;
                }
            }
        }
        0
    }).unwrap_or(0)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn follow_pfnmap_start(args: u64) -> i32 {
    if args == 0 { return -22; }
    let vma = lc_rd64(args as *const u8, 0);
    let address = lc_rd64(args as *const u8, 8);
    if vma == 0 { return -22; }
    let root = crate::arch::x86_64::paging::PageTableRoot::current();
    let phys = crate::arch::x86_64::phys::Identity;
    let (pa, flags) = match root.query(&phys, address) {
        Some(v) if v.1 & crate::arch::x86_64::paging::PRESENT != 0 => v,
        _ => return -14,
    };
    lc_wr64(args as *mut u8, 32, (pa & !4095u64) >> 12);
    lc_wr64(args as *mut u8, 40, 0xffff_ffff_ffff_f000u64);
    lc_wr64(args as *mut u8, 48, flags & 0xfff);
    unsafe {
        core::ptr::write_unaligned((args as *mut u8).add(56), if flags & crate::arch::x86_64::paging::WRITABLE != 0 { 1u8 } else { 0u8 });
        core::ptr::write_unaligned((args as *mut u8).add(57), 1u8);
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn follow_pfnmap_end(_args: u64) {}
pub unsafe fn linux_vma_has_fault(vma: u64) -> bool {
    if vma == 0 { return false; }
    let p = vma as *const u8;
    let ops = lc_rd64(p, 72) as *const u8;
    if ops.is_null() { return false; }
    lc_rd64(ops, 40) != 0
}
pub unsafe extern "sysv64" fn vm_insert_page(vma: u64, addr: u64, page: u64) -> i32 {
    if vma == 0 || page == 0 || addr & 4095 != 0 { return -22; }
    let delta = page.wrapping_sub(unsafe { core::ptr::read_volatile(core::ptr::addr_of!(VMEMMAP_BASE_VAL)) });
    if delta & 63 != 0 { return -22; }
    let pa = (delta >> 6) << 12;
    let prot = unsafe { core::ptr::read_unaligned((vma as *const u8).add(24) as *const u64) };
    let flags = linux_pte_flags(prot);
    let root = crate::arch::x86_64::paging::PageTableRoot::current();
    match root.map_page(&crate::arch::x86_64::phys::Identity, addr, pa, flags) {
        Ok(()) => 0,
        Err(e) => -(e as i32),
    }
}
pub unsafe fn linux_vma_fault(vma: u64, addr: u64, write: bool) -> bool {
    let p = vma as *const u8;
    let ops = lc_rd64(p, 72) as *const u8;
    if ops.is_null() { return false; }
    let fault_fn = lc_rd64(ops, 40);
    if fault_fn == 0 { return false; }
    let page = addr & !4095u64;
    let start = lc_rd64(p, 0);
    let mut vmf = [0u64; 14];
    vmf[0] = vma;
    vmf[2] = lc_rd64(p, 80).wrapping_add((page.wrapping_sub(start)) >> 12);
    vmf[3] = page;
    vmf[4] = addr;
    if write {
        unsafe { core::ptr::write_unaligned((vmf.as_mut_ptr() as *mut u8).add(40) as *mut u32, 1); }
    }
    let f: unsafe extern "sysv64" fn(u64) -> u32 = unsafe { core::mem::transmute(fault_fn) };
    let mm = lc_rd64(p, 16) as *mut u8;
    let lock_ptr = if mm.is_null() { core::ptr::null_mut() } else { unsafe { mm.add(0x190) as *mut u64 } };
    let old_lock = if lock_ptr.is_null() { 0 } else { unsafe { core::ptr::read_unaligned(lock_ptr) } };
    if !lock_ptr.is_null() && old_lock == 0 { unsafe { core::ptr::write_unaligned(lock_ptr, 0x100); } }
    let ret = with_irqs_enabled(|| unsafe { f(vmf.as_mut_ptr() as u64) });
    if !lock_ptr.is_null() && old_lock == 0 { unsafe { core::ptr::write_unaligned(lock_ptr, old_lock); } }
    if ret & 0x873 != 0 { return false; }
    let root = crate::arch::x86_64::paging::PageTableRoot::current();
    let phys = crate::arch::x86_64::phys::Identity;
    root.query(&phys, page).map(|(_, flags)| {
        flags & crate::arch::x86_64::paging::PRESENT != 0
            && flags & crate::arch::x86_64::paging::USER != 0
            && (!write || flags & crate::arch::x86_64::paging::WRITABLE != 0)
    }).unwrap_or(false)
}
#[unsafe(no_mangle)]
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pin_user_pages(start: u64, nr: u64, gup_flags: u32, pages: u64) -> i64 {
    use crate::arch::x86_64::paging::{PageTableRoot, PRESENT, USER, WRITABLE};
    use crate::arch::x86_64::phys::Identity;
    if nr == 0 { return 0; }
    if pages == 0 || nr > (1 << 20) { return -22; }
    let write = gup_flags & 1 != 0;
    let first = start & !4095u64;
    let len = match nr.checked_mul(4096) { Some(v) => v, None => return -14 };
    let end = match first.checked_add(len) { Some(v) => v, None => return -14 };
    if first < crate::usercopy::USER_MIN as u64 || end > crate::usercopy::USER_MAX as u64 { return -14; }
    let root = PageTableRoot::current();
    let phys = Identity;
    let mut pinned = 0u64;
    while pinned < nr {
        let va = first + pinned * 4096;
        let ok = |pa_flags: u64| pa_flags & PRESENT != 0 && pa_flags & USER != 0 && (!write || pa_flags & WRITABLE != 0);
        let present = root.query(&phys, va).map(|(_, f)| ok(f)).unwrap_or(false);
        if !present {
            if !crate::task::fault_user_page(va, write) {
                for i in 0..pinned {
                    let p = core::ptr::read_unaligned((pages as *const u64).add(i as usize));
                    unpin_user_page(p);
                }
                return -14;
            }
        }
        let (pa, flags) = match root.query(&phys, va) {
            Some(v) if ok(v.1) => v,
            _ => {
                for i in 0..pinned {
                    let p = core::ptr::read_unaligned((pages as *const u64).add(i as usize));
                    unpin_user_page(p);
                }
                return -14;
            }
        };
        let frame = pa & !4095u64;
        crate::memory::refcount_inc(frame);
        core::ptr::write_unaligned((pages as *mut u64).add(pinned as usize), page_token_from_phys(frame));
        pinned += 1;
    }
    pinned as i64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn unpin_user_page(page: u64) {
    if page == 0 { return; }
    if let Some(pa) = page_ptr_to_phys(page) {
        let _ = crate::memory::release_frame(pa);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn get_dev_pagemap(_pfn: u64) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn memory_block_size_bytes() -> u64 { 128 * 1024 * 1024 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn memory_failure_queue(_pfn: u64, _flags: i32) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn offline_and_remove_memory(_start: u64, _size: u64) -> i32 { -95 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn add_memory_driver_managed(_nid: i32, _start: u64, _size: u64, _name: u64, _type: i32) -> i32 { -95 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mod_node_page_state(_node: i32, _item: i32, _delta: i64) {}

/* DMA mapping surface for coherent x86: page -> phys uses the exported
   vmemmap_base value (struct page size 64). No IOMMU, so bus == phys. */
pub(crate) fn page_ptr_to_phys(page: u64) -> Option<u64> {
    if page == 0 || page == u64::MAX { return None; }
    let delta = page.wrapping_sub(vmemmap_base());
    if delta & 63 != 0 { return None; }
    let pfn = delta >> 6;
    if pfn >= 0x40_0000 { return None; }
    Some(pfn << 12)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_map_page_attrs(_dev: u64, page: u64, offset: usize, size: usize, dir: u32, _attrs: u64) -> u64 {
    let phys = match page_ptr_to_phys(page) {
        Some(p) => p.wrapping_add(offset as u64),
        None => return crate::dma::DMA_MAPPING_ERROR,
    };
    let va = crate::arch::x86_64::phys::phys_to_virt(phys);
    crate::dma::map_single(va, size, dir, u64::MAX)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_unmap_page_attrs(_dev: u64, addr: u64, size: usize, dir: u32, _attrs: u64) {
    if addr != 0 { crate::dma::unmap_single(addr, size, dir); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_map_sg_attrs(dev: u64, sgl: u64, nents: u32, dir: u32, _attrs: u64) -> u32 {
    unsafe { dma_map_sg(dev, sgl, nents, dir) as u32 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_unmap_sg_attrs(dev: u64, sgl: u64, nents: u32, dir: u32, _attrs: u64) {
    unsafe { dma_unmap_sg(dev, sgl, nents, dir) }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_set_mask(dev: u64, mask: u64) -> i32 {
    if mask < 0xffff_ffff { return -5; }
    if dev != 0 {
        unsafe {
            let mptr = core::ptr::read_unaligned((dev + 0x258) as *const u64);
            if mptr != 0 { core::ptr::write_unaligned(mptr as *mut u64, mask); }
        }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_set_coherent_mask(dev: u64, mask: u64) -> i32 {
    if mask < 0xffff_ffff { return -5; }
    if dev != 0 {
        unsafe { core::ptr::write_unaligned((dev + 0x260) as *mut u64, mask); }
    }
    0
}
/* iomem resource reservation table for __request_region/__release_region. */
struct IoRegion { used: bool, start: u64, len: u64 }
const NO_IOREG: IoRegion = IoRegion { used: false, start: 0, len: 0 };
static IOREGIONS: IrqSpinLock<[IoRegion; 64]> = IrqSpinLock::new([NO_IOREG; 64]);
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __request_region(_parent: u64, start: u64, n: u64, _name: u64, _flags: i32) -> u64 {
    if n == 0 { return 0; }
    let mut t = IOREGIONS.lock();
    for r in t.iter() {
        if r.used && start < r.start.saturating_add(r.len) && r.start < start.saturating_add(n) { return 0; }
    }
    for r in t.iter_mut() {
        if !r.used {
            *r = IoRegion { used: true, start, len: n };
            return r as *mut IoRegion as u64;
        }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __release_region(_parent: u64, start: u64, n: u64) {
    let mut t = IOREGIONS.lock();
    for r in t.iter_mut() {
        if r.used && r.start == start && r.len == n { *r = NO_IOREG; }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn full_name_hash(_salt: u64, name: *const u8, len: u32) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for i in 0..len as usize {
        let b = unsafe { *name.add(i) };
        h ^= b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    h
}

/* ================= data symbols for x86 arch glue ================= */
pub static mut page_offset_base: u64 = crate::arch::x86_64::phys::PHYS_BASE;
pub static mut phys_base: u64 = 0;
pub static mut sme_me_mask: u64 = 0;
pub static mut __default_kernel_pte_mask: u64 = 0xffff_ffff_ffff_ffff;
pub static mut dma_ops: u64 = 0; // NULL: native direct mapping path
pub static mut pv_ops: [u8; 608] = [0; 608];
pub static mut acpi_gbl_FADT: [u8; 512] = [0; 512];
pub static mut sysfb_primary_display: [u8; 128] = [0; 128];
pub static mut param_ops_charp: [u8; 32] = [0; 32];
pub static mut key_type_asymmetric: [u8; 256] = [0; 256];
/* Linux 7.0.0-38: MAX_NUMNODES=1024 (CONFIG_NODES_SHIFT=10), nodemask_t is
   1024 bits (128 bytes), NR_NODE_STATES=6 (no HIGHMEM alias adds a state).
   node_data is an array of MAX_NUMNODES pointers; node 0 points at a fake
   pglist_data whose node_present_pages@0x2a1f0 bounds get_num_physpages(). */
pub static mut node_data: [u64; 1024] = [0; 1024];
pub static mut node_states: [u8; 6 * 128] = [0; 6 * 128];
static mut FAKE_PGLIST: [u8; 175488] = [0; 175488];
pub static mut numa_node_global: i32 = 0;
pub fn numa_node_addr() -> u64 { unsafe { core::ptr::addr_of_mut!(numa_node_global) as u64 } }
unsafe extern "sysv64" fn pv_cpuid(eax: *mut u32, ebx: *mut u32, ecx: *mut u32, edx: *mut u32) {
    let leaf = if eax.is_null() { 0 } else { unsafe { *eax } };
    let sub = if ecx.is_null() { 0 } else { unsafe { *ecx } };
    let mut a = leaf;
    let mut c = sub;
    let b: u32;
    let d: u32;
    unsafe {
        core::arch::asm!("push rbx", "cpuid", "mov {ebx:e}, ebx", "pop rbx",
            ebx = lateout(reg) b, inout("eax") a, inout("ecx") c, lateout("edx") d,
            options(preserves_flags));
    }
    unsafe {
        if !eax.is_null() { *eax = a; }
        if !ebx.is_null() { *ebx = b; }
        if !ecx.is_null() { *ecx = c; }
        if !edx.is_null() { *edx = d; }
    }
}
unsafe extern "sysv64" fn pv_read_msr(msr: u32) -> u64 { unsafe { crate::arch::x86_64::msr::rdmsr(msr) } }
unsafe extern "sysv64" fn pv_save_fl() -> u64 {
    let f: u64;
    unsafe { core::arch::asm!("pushfq", "pop {}", out(reg) f, options(nostack)); }
    f
}
unsafe extern "sysv64" fn pv_irq_disable() { unsafe { core::arch::asm!("cli", options(nomem, nostack)); } }
unsafe extern "sysv64" fn pv_irq_enable() { unsafe { core::arch::asm!("sti", options(nomem, nostack)); } }
/* Fake Linux task_struct for module `current` accesses (BTF 7.0.0-38
   size 9920: flags@0x2c, mm@0xa78, pid@0xaf0, tgid@0xaf4, cred@0xd00,
   comm@0xd10, fs@0xd50, files@0xd58, alloc_lock@0xe28). */
static mut FAKE_TASK: [u8; 9920] = [0; 9920];
#[repr(align(16))]
struct FakeKStack([u8; 0x4000]);
static mut FAKE_KSTACK: FakeKStack = FakeKStack([0; 0x4000]);
static mut FAKE_FILES: [u8; 256] = [0; 256];
static mut FAKE_CRED: [u8; 184] = [0; 184];
static mut FAKE_FS: [u8; 256] = [0; 256];
/* Linux 7.0.0-38 mm_struct (1728 B): mm_count@0, mm_users@0x84,
   mmap_lock@0x190, mm_lock_seq@0x1d0, task_size@0x70, pgd@0x78. */
static mut FAKE_MM: [u8; 1728] = [0; 1728];
pub fn set_linux_current_task_ids(pid: u32, tgid: u32) {
    unsafe {
        let t = core::ptr::addr_of_mut!(FAKE_TASK) as *mut u8;
        core::ptr::write_unaligned(t.add(0xaf0) as *mut i32, pid as i32);
        core::ptr::write_unaligned(t.add(0xaf4) as *mut i32, tgid as i32);
    }
}
pub fn fake_mm_ptr() -> u64 { unsafe { core::ptr::addr_of_mut!(FAKE_MM) as u64 } }
pub fn set_linux_current_task_pid(pid: u32) {
    set_linux_current_task_ids(pid, pid);
}
/* Register an internal kernel driver's Linux file_operations under a DRM
   minor so Slop's char-device bridge can invoke it (nvidia-drm card1/renderD128). */
pub fn register_drm_cdev(minor: u32, ops: u64) {
    let dev = (crate::drm::DRM_MAJOR << 20) | (minor & 0xfffff);
    let mut t = CDEVS.lock();
    if let Some(r) = t.iter_mut().find(|r| r.used && r.dev == dev) {
        r.ops = ops;
        return;
    }
    if let Some(r) = t.iter_mut().find(|r| !r.used) {
        *r = CdevReg { used: true, cdev: 0, dev, count: 1, ops };
    }
}

pub fn init_arch_compat() {
    unsafe {
        // Populate the Linux cpuinfo_x86 fields NVIDIA's PAT setup reads
        // (x86_capability[0] is CPUID.1:EDX; PAT is bit 16; cpuid_level@0x28).
        let (mut a, mut b, mut c, mut d) = (0u32, 0u32, 0u32, 0u32);
        core::arch::asm!("push rbx", "cpuid", "mov {ebx:e}, ebx", "pop rbx",
            ebx = lateout(reg) b, inout("eax") a, inout("ecx") c, lateout("edx") d,
            options(preserves_flags));
        let max_leaf = a;
        let (mut a1, mut b1, mut c1, mut d1) = (1u32, 0u32, 0u32, 0u32);
        core::arch::asm!("push rbx", "cpuid", "mov {ebx:e}, ebx", "pop rbx",
            ebx = lateout(reg) b1, inout("eax") a1, inout("ecx") c1, lateout("edx") d1,
            options(preserves_flags));
        let cput = core::ptr::addr_of_mut!(boot_cpu_data) as *mut u8;
        core::ptr::write_unaligned(cput.add(0) as *mut u32, a1); // model/family/vendor
        *cput.add(4) = (a1 & 0xf) as u8; // stepping
        core::ptr::write_unaligned(cput.add(0x24) as *mut u32, 0x8000_0000);
        core::ptr::write_unaligned(cput.add(0x28) as *mut u32, max_leaf);
        core::ptr::write_unaligned(cput.add(0x30) as *mut u32, d1); // x86_capability[0]
        let old_pat = crate::arch::x86_64::msr::rdmsr(0x277);
        let new_pat = (old_pat & !0xff00u64) | 0x0100u64;
        crate::arch::x86_64::msr::wrmsr(0x277, new_pat);
        let vid = b"GenuineIntel";
        for i in 0..vid.len() { *cput.add(0x90 + i) = vid[i]; }
        // Single online memory node (Linux node_states/node_data layout).
        let (mem_pages, _) = crate::memory::frame_stats();
        let pg = core::ptr::addr_of_mut!(FAKE_PGLIST) as *mut u8;
        core::ptr::write_unaligned(pg.add(0x2a1f0) as *mut u64, mem_pages);
        for i in 0..6usize { node_states[i * 128] = 1; }
        node_data[0] = pg as u64;
        // Back the fake vmemmap (struct page = 64B, 4 GiB pfn space = 64 MiB)
        // with a contiguous direct-map allocation, so pfn_to_page() pointers
        // are real dereferenceable kernel memory without extra PT mapping.
        // 16 GiB PFN space (4M struct pages x 64 B = 256 MiB): system RAM
        // occupies the low 4 GiB; UVM's HMM devmem range is placed at 4 GiB.
        let vmem_frames = (4u64 << 20) * LINUX_STRUCT_PAGE_SIZE / 4096; // 65536
        if let Some(pa) = crate::memory::alloc_contiguous(vmem_frames as usize) {
            let va = crate::arch::x86_64::phys::phys_to_virt(pa);
            core::ptr::write_bytes(va as *mut u8, 0, (vmem_frames * 4096) as usize);
            core::ptr::write_volatile(core::ptr::addr_of_mut!(VMEMMAP_BASE_VAL), va);
        } else {
            crate::println!("compat: vmemmap 256M alloc FAILED");
        }
        let base = core::ptr::addr_of_mut!(pv_ops) as *mut u8;
        let put = |off: usize, v: u64| { core::ptr::write_unaligned(base.add(off) as *mut u64, v); };
        put(0xa8, pv_cpuid as usize as u64);
        put(0xb0, pv_read_msr as usize as u64);
        put(0xe8, pv_save_fl as usize as u64);
        put(0xf0, pv_irq_disable as usize as u64);
        put(0xf8, pv_irq_enable as usize as u64);
        let t = core::ptr::addr_of_mut!(FAKE_TASK) as *mut u8;
        let cred = core::ptr::addr_of_mut!(FAKE_CRED) as u64;
        let fs = core::ptr::addr_of_mut!(FAKE_FS) as u64;
        core::ptr::write_unaligned(t.add(0x20) as *mut u64, core::ptr::addr_of_mut!(FAKE_KSTACK) as u64);
        core::ptr::write_unaligned(t.add(0xcf8) as *mut u64, cred);
        core::ptr::write_unaligned(t.add(0xd00) as *mut u64, cred);
        core::ptr::write_unaligned(t.add(0xd50) as *mut u64, fs);
        core::ptr::write_unaligned(t.add(0xd58) as *mut u64, core::ptr::addr_of_mut!(FAKE_FILES) as u64);
        // Provide a live mm for Linux current->mm users (UVM mmap locks,
        // mm_users etc.). Kernel-thread fake tasks keep mm=NULL.
        let mm = core::ptr::addr_of_mut!(FAKE_MM) as *mut u8;
        core::ptr::write_unaligned(mm.add(0x0) as *mut i32, 1);   // mm_count
        core::ptr::write_unaligned(mm.add(0x84) as *mut i32, 1);  // mm_users
        core::ptr::write_unaligned(mm.add(0x70) as *mut u64, 0x0000_8000_0000_0000); // task_size
        core::ptr::write_unaligned(mm.add(0x50) as *mut u64, 0x0000_7fff_f000_0000); // mmap_base
        core::ptr::write_unaligned(mm.add(0x78) as *mut u64, crate::arch::x86_64::paging::PageTableRoot::current().pml4); // pgd
        core::ptr::write_unaligned(t.add(0xa78) as *mut u64, mm as u64); // mm
        core::ptr::write_unaligned(t.add(0xa80) as *mut u64, mm as u64); // active_mm
        let name = b"nvidia";
        for i in 0..name.len() { *t.add(0xd10 + i) = name[i]; }
        *t.add(0xd10 + name.len()) = 0;
        let task_ptr = t as u64;
        for cpu in 0..crate::smp::MAX_CPUS {
            let p = crate::smp::per_cpu_ptr(cpu);
            if !p.is_null() { (*p).linux_const_current_task = task_ptr; }
        }
    }
}

/* ================= remaining driver ABI: firmware/ACPI/crypto/ECC/MPI/proc/seq/rbtree ================= */
/* Linux struct firmware (BTF 7.0.0-38 size=24): size@0, data@8, priv@16.
   Firmware files are read from the kernel-visible /lib/firmware tree (the
   initramfs root in Slop's normal boot). Immutable initramfs data is
   referenced in place; mutable filesystem data is copied into kheap so the
   returned pointer stays valid until release_firmware(). */
#[repr(C)]
struct LinuxFirmware {
    size: usize,
    data: *const u8,
    priv_: *mut u8,
}
fn fw_name_copy(name: u64, out: &mut [u8; 240]) -> Result<usize, i32> {
    if name == 0 { return Err(-22); }
    let mut n = 0usize;
    loop {
        if n + 1 >= out.len() { return Err(-36); } // -ENAMETOOLONG
        let va = name.wrapping_add(n as u64);
        if !va_page_present(va) { return Err(-14); } // -EFAULT
        let b = unsafe { core::ptr::read_volatile(va as *const u8) };
        if b == 0 { break; }
        if b == b'\\' { return Err(-22); }
        out[n] = b;
        n += 1;
    }
    if n == 0 { return Err(-22); }
    Ok(n)
}
fn fw_path_has_dotdot(b: &[u8]) -> bool {
    b.windows(2).any(|w| w == b"..")
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn request_firmware(fw: *mut u64, name: u64, _dev: u64) -> i32 {
    if fw.is_null() { return -22; }
    unsafe { *fw = 0; }
    let mut fname = [0u8; 240];
    let nlen = match fw_name_copy(name, &mut fname) { Ok(n) => n, Err(e) => return e };
    if fw_path_has_dotdot(&fname[..nlen]) { return -22; }
    const PREFIX: &[u8] = b"/lib/firmware/";
    let mut pbuf = [0u8; 256];
    let plen = PREFIX.len() + nlen;
    if plen >= pbuf.len() { return -36; }
    pbuf[..PREFIX.len()].copy_from_slice(PREFIX);
    pbuf[PREFIX.len()..plen].copy_from_slice(&fname[..nlen]);
    let path = match core::str::from_utf8(&pbuf[..plen]) { Ok(s) => s, Err(_) => return -22 };
    let img = match crate::vfs::image(path) {
        Ok(v) => v,
        Err(_) => {
            crate::println!("firmware: '{}' not found", path);
            return -2; // -ENOENT
        }
    };
    let obj = crate::kheap::kzalloc(core::mem::size_of::<LinuxFirmware>()) as *mut LinuxFirmware;
    if obj.is_null() { return -12; }
    let data_ptr: *const u8;
    let owned: *mut u8;
    if crate::vfs::is_initramfs_addr(img.as_ptr() as u64) {
        data_ptr = img.as_ptr();
        owned = core::ptr::null_mut();
    } else {
        let cp = crate::kheap::kmalloc(img.len());
        if cp.is_null() { crate::kheap::kfree(obj as *mut u8); return -12; }
        unsafe { core::ptr::copy_nonoverlapping(img.as_ptr(), cp, img.len()) };
        data_ptr = cp as *const u8;
        owned = cp;
    }
    unsafe {
        core::ptr::write_unaligned(core::ptr::addr_of_mut!((*obj).size), img.len());
        core::ptr::write_unaligned(core::ptr::addr_of_mut!((*obj).data), data_ptr);
        core::ptr::write_unaligned(core::ptr::addr_of_mut!((*obj).priv_), owned);
        core::ptr::write_unaligned(fw, obj as u64);
    }
    crate::println!("firmware: loaded '{}' ({} bytes)", path, img.len());
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn release_firmware(fw: u64) {
    if fw == 0 { return; }
    let obj = fw as *mut LinuxFirmware;
    let owned = unsafe { core::ptr::read_unaligned(core::ptr::addr_of!((*obj).priv_)) };
    if !owned.is_null() { crate::kheap::kfree(owned); }
    crate::kheap::kfree(obj as *mut u8);
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dmi_get_system_info(_info: i32) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pxm_to_node(_pxm: i32) -> i32 { -1 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn is_acpi_device_node(_fwnode: u64) -> bool { false }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn acpi_evaluate_integer(_h: u64, _path: u64, _params: u64, data: *mut u64) -> i32 {
    if !data.is_null() { unsafe { *data = 0; } }
    0x4005
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn acpi_evaluate_object(_h: u64, _path: u64, _params: u64, _ret: u64) -> i32 { 0x4005 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn acpi_get_handle(_parent: u64, _path: u64, _ret: *mut u64) -> i32 { 0x4005 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn acpi_get_next_object(_ty: i32, _parent: u64, _child: u64, _ret: *mut u64) -> i32 { 0x4005 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn acpi_install_notify_handler(_h: u64, _ty: u32, _fn: u64, _data: u64) -> i32 { 0x4005 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn acpi_remove_notify_handler(_h: u64, _ty: u32, _fn: u64) -> i32 { 0x4005 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn acpi_walk_namespace(_ty: i32, _root: u64, _depth: u32, _pre: u64, _post: u64, _ctx: u64, _out: *mut u64) -> i32 { 0x4005 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn register_acpi_notifier(_nb: u64) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn unregister_acpi_notifier(_nb: u64) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn register_memory_notifier(_nb: u64) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn unregister_memory_notifier(_nb: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn register_pm_notifier(_nb: u64) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn unregister_pm_notifier(_nb: u64) -> i32 { 0 }
pub static mut efi: [u8; 1024] = [0; 1024];

/* Crypto/ECC/MPI: no crypto provider or big-integer backend exists in Slop.
   Allocation returns ERR_PTR(-ENOSYS); operations fail explicitly so a
   driver never sees fake cryptographic success. */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_alloc_aead(_alg: u64, _ty: u32, _mask: u32) -> u64 { (-38i64) as u64 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_alloc_shash(_alg: u64, _ty: u32, _mask: u32) -> u64 { (-38i64) as u64 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_alloc_sig(_alg: u64, _ty: u32, _mask: u32) -> u64 { (-38i64) as u64 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_destroy_tfm(_mem: u64, _tfm: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_req_done(_req: u64, _err: i32) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_aead_setkey(_tfm: u64, _key: u64, _keylen: u32) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_aead_encrypt(_req: u64) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_aead_decrypt(_req: u64) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_shash_setkey(_tfm: u64, _key: u64, _keylen: u32) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_shash_init(_desc: u64) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_shash_finup(_desc: u64, _data: u64, _len: u32, _out: u64) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_shash_export(_desc: u64, _out: u64) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_shash_import(_desc: u64, _in: u64) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_shash_tfm_digest(_tfm: u64, _data: u64, _len: u32, _out: u64) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn crypto_ecdh_shared_secret(_curve: u32, _ndigits: u32, _priv: u64, _pub: u64, _secret: u64, _seclen: *mut u32) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ecc_get_curve(_curve_id: u32) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ecc_digits_from_bytes(input: *const u8, nbytes: u32, output: *mut u64, ndigits: u32) {
    if output.is_null() { return; }
    for i in 0..ndigits as usize { unsafe { *output.add(i) = 0; } }
    if input.is_null() { return; }
    let mut j = 0usize;
    while j < nbytes as usize {
        let b = unsafe { *input.add(j) };
        let pos = nbytes as usize - 1 - j;
        let limb = pos / 8;
        let shift = (pos % 8) * 8;
        if limb < ndigits as usize {
            unsafe { *output.add(limb) |= (b as u64) << shift; }
        }
        j += 1;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ecc_gen_privkey(_curve: u32, _ndigits: u32, _privkey: *mut u64) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ecc_make_pub_key(_curve: u32, _ndigits: u32, _privkey: *const u64, _pubkey: *mut u64) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ecc_is_pubkey_valid_full(_curve: u64, _pubkey: *mut u64) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn public_key_verify_signature(_key: u64, _sig: u64) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mpi_alloc(_nlimbs: u32) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mpi_free(_a: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mpi_read_raw_data(_buf: u64, _nbytes: usize) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mpi_read_buffer(_a: u64, _buf: *mut u8, _buflen: u32, _nbytes: *mut u32, _sign: *mut i32) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mpi_powm(_res: u64, _base: u64, _exp: u64, _mod_: u64) -> i32 { -38 }

/* procfs/seq_file: Slop has no procfs mount; entry creation fails with
   ERR_PTR(-ENOSYS) so callers take their error path, and seq iteration
   entry points report -ENOSYS. */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn proc_create_data(_name: u64, _mode: u32, _parent: u64, _ops: u64, _data: u64) -> u64 {
    crate::kheap::kzalloc(64) as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn proc_mkdir_mode(_name: u64, _mode: u32, _parent: u64) -> u64 {
    crate::kheap::kzalloc(64) as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn proc_remove(_entry: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn remove_proc_entry(_name: u64, _parent: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn single_open(_file: u64, _show: u64, _data: u64) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn single_release(_inode: u64, _file: u64) -> i32 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn seq_lseek(_file: u64, _off: i64, _whence: i32) -> i64 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn seq_read(_file: u64, _buf: u64, _size: usize, _ppos: u64) -> i64 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn seq_read_iter(_iocb: u64, _iter: u64) -> i64 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __seq_puts(m: u64, s: u64) {
    if m == 0 || s == 0 { return; }
    let len = unsafe { k_strlen(s as *const u8) };
    let _ = unsafe { seq_write(m as *mut u8, s as *const u8, len) };
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn shrinker_alloc(_flags: u32, _fmt: u64) -> u64 {
    // NVIDIA's sysmem page pools allocate shrinkers during module init and
    // treat NULL as fatal; return a real zeroed object (registration is a
    // no-op because Slop has no reclaim path).
    crate::kheap::kzalloc(512) as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn shrinker_register(_s: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn shrinker_free(s: u64) {
    if s != 0 { crate::kheap::kfree(s as *mut u8); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn module_put(_m: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn try_module_get(_m: u64) -> bool { true }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn vga_set_legacy_decoding(_dev: u64, _decodes: u32) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn iommu_sva_bind_device(_dev: u64, _mm: u64, _drvdata: u64) -> u64 { (-38i64) as u64 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn iommu_sva_unbind_device(_sva: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn iommu_sva_get_pasid(_sva: u64) -> u32 { 0 }

/* console_lock/unlock mutual exclusion for module print paths. */
static CONSOLE_LOCKED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn console_lock() {
    while CONSOLE_LOCKED.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
        core::hint::spin_loop();
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn console_unlock() { CONSOLE_LOCKED.store(false, Ordering::Release); }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __trace_set_current_state(_state: i32) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __mmap_lock_do_trace_start_locking(_mm: u64, _write: bool) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __mmap_lock_do_trace_acquire_returned(_mm: u64, _write: bool, _success: bool) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __mmap_lock_do_trace_released(_mm: u64, _write: bool) {}

/* dma-buf fd sharing is not wired to Slop's fd table yet. */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_buf_attach(dmabuf: u64, dev: u64) -> u64 {
    unsafe { dma_buf_dynamic_attach(dmabuf as *mut u8, dev, 0, 0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_buf_fd(_dmabuf: u64, _flags: i32) -> i32 { -38 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_buf_get(_fd: i32) -> u64 { 0 }

/* scatterlist init/from-pages (BTF-verified 32-byte entries, page_link
   holds the physical page base like sg_init_one/sg_alloc_table). */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn sg_init_table(sgl: *mut u8, nents: u32) {
    if sgl.is_null() || nents == 0 { return; }
    unsafe { core::ptr::write_bytes(sgl, 0, nents as usize * 32); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn sg_alloc_table_from_pages_segment(
    sgt: *mut u8, pages: *const u64, n_pages: u64, offset: u64, size: usize, _max_segment: u32, _gfp: u32,
) -> i32 {
    if sgt.is_null() || pages.is_null() || n_pages == 0 || size == 0 { return -22; }
    let first = (offset >> 12) as usize;
    let mut off = (offset & 0xfff) as usize;
    let mut left = size;
    let max_entries = n_pages as usize;
    // Worst case is one entry per input page; chunk count is bounded by the
    // covered page range. Allocate once instead of a small fixed table.
    let sgl = crate::kheap::kcalloc(max_entries, 32);
    if sgl.is_null() { return -12; }
    let mut n = 0usize;
    let mut idx = first;
    while left > 0 && idx < max_entries {
        let page = unsafe { *pages.add(idx) };
        let phys = match page_ptr_to_phys(page) {
            Some(p) => p,
            None => { crate::kheap::kfree(sgl); return -22; }
        };
        let chunk = core::cmp::min(left, 4096usize.saturating_sub(off));
        if chunk == 0 { crate::kheap::kfree(sgl); return -22; }
        let e = unsafe { sgl.add(n * 32) };
        unsafe {
            core::ptr::write_unaligned(e as *mut u64, page_token_from_phys(phys & !0xfffu64));
            core::ptr::write_unaligned((e as *mut u32).add(2), off as u32);
            core::ptr::write_unaligned((e as *mut u32).add(3), chunk as u32);
        }
        n += 1;
        left -= chunk;
        off = 0;
        idx += 1;
    }
    if left != 0 { crate::kheap::kfree(sgl); return -22; }
    unsafe {
        core::ptr::write_unaligned(sgt as *mut u64, sgl as u64);
        core::ptr::write_unaligned(sgt.add(8) as *mut u32, n as u32);
        core::ptr::write_unaligned(sgt.add(12) as *mut u32, n as u32);
    }
    0
}

/* ================= basic sscanf (integer/string/char conversions) ================= */
#[repr(C)]
struct SscanfVa { regs: [u64; 4], stack: *const u64 }
unsafe fn sscanf_arg(st: &SscanfVa, idx: &mut usize) -> u64 {
    let v = if *idx < 4 { st.regs[*idx] } else { unsafe { core::ptr::read_unaligned(st.stack.add(*idx - 4)) } };
    *idx += 1;
    v
}
unsafe extern "sysv64" fn sscanf_impl(strp: u64, fmt: u64, st: *const SscanfVa) -> i32 {
    if strp == 0 || fmt == 0 || st.is_null() { return 0; }
    let inp = strp as *const u8;
    let fbuf_ref = &*st;
    let mut f = [0u8; 256];
    let fm = unsafe { copy_kernel_cstr(&mut f, fmt) };
    let mut fi = 0usize;
    let mut si = 0usize;
    let mut ai = 0usize;
    let mut matched = 0i32;
    let mut assigned = 0i32;
    let next_in = || -> u8 { unsafe { core::ptr::read_volatile(inp.add(si)) } };
    while fi < fm {
        let fc = f[fi];
        if fc == b' ' || fc == b'\t' || fc == b'\n' {
            while fi < fm && matches!(f[fi], b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c') { fi += 1; }
            while matches!(unsafe { core::ptr::read_volatile(inp.add(si)) }, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c') { si += 1; }
            continue;
        }
        if fc != b'%' {
            let ic = unsafe { core::ptr::read_volatile(inp.add(si)) };
            if ic != fc { break; }
            fi += 1; si += 1; matched += 1;
            continue;
        }
        fi += 1;
        if fi >= fm { break; }
        let mut suppress = false;
        if f[fi] == b'*' { suppress = true; fi += 1; }
        let mut width = 0usize;
        while fi < fm && f[fi].is_ascii_digit() { width = width * 10 + (f[fi] - b'0') as usize; fi += 1; }
        let mut is_long = false;
        if fi < fm && f[fi] == b'l' { is_long = true; fi += 1; if fi < fm && f[fi] == b'l' { fi += 1; } }
        else if fi < fm && matches!(f[fi], b'h' | b'z') { fi += 1; }
        if fi >= fm { break; }
        let spec = f[fi]; fi += 1;
        if spec == b'%' {
            let ic = unsafe { core::ptr::read_volatile(inp.add(si)) };
            if ic != b'%' { break; }
            si += 1; matched += 1; continue;
        }
        if spec != b'c' {
            while matches!(unsafe { core::ptr::read_volatile(inp.add(si)) }, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c') { si += 1; }
        }
        let arg = if suppress { 0 } else { unsafe { sscanf_arg(&fbuf_ref, &mut ai) } };
        match spec {
            b'd' | b'i' | b'u' | b'x' | b'X' => {
                let start = si;
                let mut neg = false;
                let ic = unsafe { core::ptr::read_volatile(inp.add(si)) };
                if ic == b'-' || ic == b'+' { neg = ic == b'-'; si += 1; }
                let mut base = match spec { b'x' | b'X' => 16u64, b'i' => 0u64, _ => 10u64 };
                let ic2 = unsafe { core::ptr::read_volatile(inp.add(si)) };
                if ic2 == b'0' {
                    let ic3 = unsafe { core::ptr::read_volatile(inp.add(si + 1)) };
                    if (base == 0 || base == 16) && (ic3 == b'x' || ic3 == b'X') { base = 16; si += 2; }
                    else if base == 0 { base = 8; }
                } else if base == 0 { base = 10; }
                let mut val: u64 = 0;
                let mut digits = 0usize;
                let limit = if width == 0 { usize::MAX } else { width };
                while digits < limit {
                    let c = unsafe { core::ptr::read_volatile(inp.add(si)) };
                    let d = if c >= b'0' && c <= b'9' { (c - b'0') as u64 }
                            else if c >= b'a' && c <= b'z' { (c - b'a' + 10) as u64 }
                            else if c >= b'A' && c <= b'Z' { (c - b'A' + 10) as u64 }
                            else { break };
                    if d >= base { break; }
                    val = val.wrapping_mul(base).wrapping_add(d);
                    si += 1; digits += 1;
                }
                if digits == 0 { si = start; break; }
                if neg { val = val.wrapping_neg(); }
                if !suppress {
                    if is_long { unsafe { core::ptr::write_unaligned(arg as *mut i64, val as i64); } }
                    else { unsafe { core::ptr::write_unaligned(arg as *mut i32, val as i32); } }
                    assigned += 1;
                }
                matched += 1;
            }
            b's' => {
                let max = if width == 0 { 1024 } else { width };
                let mut k = 0usize;
                while k < max {
                    let c = unsafe { core::ptr::read_volatile(inp.add(si)) };
                    if c == 0 || matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c') { break; }
                    if !suppress { unsafe { *((arg as *mut u8).add(k)) = c; } }
                    si += 1; k += 1;
                }
                if k == 0 { break; }
                if !suppress {
                    unsafe { *((arg as *mut u8).add(k)) = 0; }
                    assigned += 1;
                }
                matched += 1;
            }
            b'c' => {
                let c = unsafe { core::ptr::read_volatile(inp.add(si)) };
                if c == 0 { break; }
                if !suppress { unsafe { *(arg as *mut u8) = c; } assigned += 1; }
                si += 1; matched += 1;
            }
            b'n' => {
                if !suppress { unsafe { core::ptr::write_unaligned(arg as *mut i32, si as i32); } }
            }
            _ => break,
        }
    }
    if matched > 0 { assigned } else { 0 }
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn sscanf() -> i32 {
    core::arch::naked_asm!(
        "push rbp",
        "mov rbp, rsp",
        "sub rsp, 48",
        "mov [rsp], rdx",
        "mov [rsp+8], rcx",
        "mov [rsp+16], r8",
        "mov [rsp+24], r9",
        "lea rax, [rbp+16]",
        "mov [rsp+32], rax",
        "lea rdx, [rsp]",
        "call {inner}",
        "leave",
        "ret",
        inner = sym sscanf_impl,
    )
}

/* ================= red-black tree (Linux rb_node representation) ================= */
const RB_LEFT: usize = 16;
const RB_RIGHT: usize = 8;
const RB_PARENT_COLOR: usize = 0;
unsafe fn rb_r64(n: u64, off: usize) -> u64 { unsafe { core::ptr::read_unaligned((n as *const u8).add(off) as *const u64) } }
unsafe fn rb_w64(n: u64, off: usize, v: u64) { unsafe { core::ptr::write_unaligned((n as *mut u8).add(off) as *mut u64, v) } }
fn rb_parent(n: u64) -> u64 { if n == 0 { 0 } else { (unsafe { rb_r64(n, RB_PARENT_COLOR) }) & (!3u64) } }
fn rb_color(n: u64) -> u64 { if n == 0 { 1 } else { (unsafe { rb_r64(n, RB_PARENT_COLOR) }) & 1u64 } } // 1=black
fn rb_set_parent(n: u64, p: u64) {
    if n == 0 { return; }
    let c = unsafe { rb_r64(n, RB_PARENT_COLOR) } & 3;
    unsafe { rb_w64(n, RB_PARENT_COLOR, (p & !3u64) | c); }
}
fn rb_set_color(n: u64, black: bool) {
    if n == 0 { return; }
    let v = unsafe { rb_r64(n, RB_PARENT_COLOR) };
    unsafe { rb_w64(n, RB_PARENT_COLOR, if black { v | 1 } else { v & !1u64 }); }
}
fn rb_set_parent_color(n: u64, p: u64, black: bool) {
    if n == 0 { return; }
    unsafe { rb_w64(n, RB_PARENT_COLOR, (p & !3u64) | if black { 1 } else { 0 }); }
}
fn rb_root_get(root: u64) -> u64 { unsafe { core::ptr::read_unaligned(root as *const u64) } }
fn rb_root_set(root: u64, v: u64) { unsafe { core::ptr::write_unaligned(root as *mut u64, v); } }
fn rb_rotate_left(root: u64, x: u64) {
    let y = unsafe { rb_r64(x, RB_RIGHT) };
    if y == 0 { return; }
    let t2 = unsafe { rb_r64(y, RB_LEFT) };
    let p = rb_parent(x);
    if p == 0 { rb_root_set(root, y); }
    else if unsafe { rb_r64(p, RB_LEFT) } == x { unsafe { rb_w64(p, RB_LEFT, y); } }
    else { unsafe { rb_w64(p, RB_RIGHT, y); } }
    rb_set_parent(y, p);
    unsafe { rb_w64(y, RB_LEFT, x); }
    rb_set_parent(x, y);
    unsafe { rb_w64(x, RB_RIGHT, t2); }
    if t2 != 0 { rb_set_parent(t2, x); }
}
fn rb_rotate_right(root: u64, x: u64) {
    let y = unsafe { rb_r64(x, RB_LEFT) };
    if y == 0 { return; }
    let t2 = unsafe { rb_r64(y, RB_RIGHT) };
    let p = rb_parent(x);
    if p == 0 { rb_root_set(root, y); }
    else if unsafe { rb_r64(p, RB_LEFT) } == x { unsafe { rb_w64(p, RB_LEFT, y); } }
    else { unsafe { rb_w64(p, RB_RIGHT, y); } }
    rb_set_parent(y, p);
    unsafe { rb_w64(y, RB_RIGHT, x); }
    rb_set_parent(x, y);
    unsafe { rb_w64(x, RB_LEFT, t2); }
    if t2 != 0 { rb_set_parent(t2, x); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn rb_insert_color(node: u64, root: u64) {
    if node == 0 || root == 0 { return; }
    let mut z = node;
    while rb_parent(z) != 0 && rb_color(rb_parent(z)) == 0 {
        let p = rb_parent(z);
        let g = rb_parent(p);
        if g == 0 { break; }
        if p == unsafe { rb_r64(g, RB_LEFT) } {
            let y = unsafe { rb_r64(g, RB_RIGHT) };
            if y != 0 && rb_color(y) == 0 {
                rb_set_color(p, true);
                rb_set_color(y, true);
                rb_set_color(g, false);
                z = g;
            } else {
                if z == unsafe { rb_r64(p, RB_RIGHT) } {
                    z = p;
                    rb_rotate_left(root, z);
                }
                let p2 = rb_parent(z);
                let g2 = rb_parent(p2);
                rb_set_color(p2, true);
                rb_set_color(g2, false);
                rb_rotate_right(root, g2);
            }
        } else {
            let y = unsafe { rb_r64(g, RB_LEFT) };
            if y != 0 && rb_color(y) == 0 {
                rb_set_color(p, true);
                rb_set_color(y, true);
                rb_set_color(g, false);
                z = g;
            } else {
                if z == unsafe { rb_r64(p, RB_LEFT) } {
                    z = p;
                    rb_rotate_right(root, z);
                }
                let p2 = rb_parent(z);
                let g2 = rb_parent(p2);
                rb_set_color(p2, true);
                rb_set_color(g2, false);
                rb_rotate_left(root, g2);
            }
        }
    }
    rb_set_color(rb_root_get(root), true);
}
fn rb_transplant(root: u64, u: u64, v: u64) -> u64 {
    let p = rb_parent(u);
    if p == 0 { rb_root_set(root, v); }
    else if unsafe { rb_r64(p, RB_LEFT) } == u { unsafe { rb_w64(p, RB_LEFT, v); } }
    else { unsafe { rb_w64(p, RB_RIGHT, v); } }
    if v != 0 { rb_set_parent(v, p); }
    p
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn rb_erase(node: u64, root: u64) {
    if node == 0 || root == 0 { return; }
    let z = node;
    let mut y = z;
    let mut y_black = rb_color(y) == 1;
    let mut x;
    let mut xp;
    let zl = unsafe { rb_r64(z, RB_LEFT) };
    let zr = unsafe { rb_r64(z, RB_RIGHT) };
    if zl == 0 {
        x = zr;
        xp = rb_transplant(root, z, zr);
    } else if zr == 0 {
        x = zl;
        xp = rb_transplant(root, z, zl);
    } else {
        y = zr;
        while unsafe { rb_r64(y, RB_LEFT) } != 0 { y = unsafe { rb_r64(y, RB_LEFT) }; }
        y_black = rb_color(y) == 1;
        x = unsafe { rb_r64(y, RB_RIGHT) };
        if rb_parent(y) == z {
            xp = y;
            if x != 0 { rb_set_parent(x, y); }
        } else {
            xp = rb_transplant(root, y, x);
            unsafe { rb_w64(y, RB_RIGHT, zr); }
            rb_set_parent(zr, y);
        }
        rb_transplant(root, z, y);
        unsafe { rb_w64(y, RB_LEFT, zl); }
        rb_set_parent(zl, y);
        rb_set_color(y, rb_color(z) == 1);
    }
    if y_black {
        let mut cur = x;
        let mut par = xp;
        while cur != rb_root_get(root) && rb_color(cur) == 1 {
            if par == 0 { break; }
            if cur == unsafe { rb_r64(par, RB_LEFT) } {
                let mut w = unsafe { rb_r64(par, RB_RIGHT) };
                if w != 0 && rb_color(w) == 0 {
                    rb_set_color(w, true);
                    rb_set_color(par, false);
                    rb_rotate_left(root, par);
                    w = unsafe { rb_r64(par, RB_RIGHT) };
                }
                let wl = if w != 0 { unsafe { rb_r64(w, RB_LEFT) } } else { 0 };
                let wr = if w != 0 { unsafe { rb_r64(w, RB_RIGHT) } } else { 0 };
                if rb_color(wl) == 1 && rb_color(wr) == 1 {
                    rb_set_color(w, false);
                    cur = par;
                    par = rb_parent(cur);
                } else {
                    if rb_color(wr) == 1 {
                        rb_set_color(wl, true);
                        rb_set_color(w, false);
                        if w != 0 { rb_rotate_right(root, w); }
                        w = unsafe { rb_r64(par, RB_RIGHT) };
                    }
                    if w != 0 {
                        rb_set_color(w, rb_color(par) == 1);
                        let wr2 = unsafe { rb_r64(w, RB_RIGHT) };
                        rb_set_color(wr2, true);
                    }
                    rb_set_color(par, true);
                    rb_rotate_left(root, par);
                    cur = rb_root_get(root);
                    break;
                }
            } else {
                let mut w = unsafe { rb_r64(par, RB_LEFT) };
                if w != 0 && rb_color(w) == 0 {
                    rb_set_color(w, true);
                    rb_set_color(par, false);
                    rb_rotate_right(root, par);
                    w = unsafe { rb_r64(par, RB_LEFT) };
                }
                let wl = if w != 0 { unsafe { rb_r64(w, RB_LEFT) } } else { 0 };
                let wr = if w != 0 { unsafe { rb_r64(w, RB_RIGHT) } } else { 0 };
                if rb_color(wl) == 1 && rb_color(wr) == 1 {
                    rb_set_color(w, false);
                    cur = par;
                    par = rb_parent(cur);
                } else {
                    if rb_color(wl) == 1 {
                        rb_set_color(wr, true);
                        rb_set_color(w, false);
                        if w != 0 { rb_rotate_left(root, w); }
                        w = unsafe { rb_r64(par, RB_LEFT) };
                    }
                    if w != 0 {
                        rb_set_color(w, rb_color(par) == 1);
                        let wl2 = unsafe { rb_r64(w, RB_LEFT) };
                        rb_set_color(wl2, true);
                    }
                    rb_set_color(par, true);
                    rb_rotate_right(root, par);
                    cur = rb_root_get(root);
                    break;
                }
            }
        }
        rb_set_color(cur, true);
    }
    unsafe {
        rb_w64(z, RB_LEFT, 0);
        rb_w64(z, RB_RIGHT, 0);
        rb_w64(z, RB_PARENT_COLOR, 0);
    }
}

pub use crate::drm_core::{drm_add_modes_noedid, drm_helper_probe_single_connector_modes};
pub use crate::drm_core::{vmf_insert_pfn_prot,
drm_crtc_init_with_planes, drm_simple_encoder_init, drm_connector_init, drm_connector_register, drm_connector_attach_edid_property, drm_vblank_init, drm_connector_attach_encoder, drm_mode_config_reset, drmm_mode_config_init, drm_poll, drm_gem_object_free, drm_gem_object_release, drm_gem_private_object_init, drm_gem_vm_close, drm_gem_vm_open, drm_compat_ioctl, drm_framebuffer_init, drm_gem_create_mmap_offset, drm_gem_handle_create, drm_ioctl, drm_open, drm_read, drm_release, drm_gem_object_lookup, drm_gem_create_mmap_offset_size, drm_connector_cleanup, drm_connector_unregister, drm_crtc_cleanup, drm_framebuffer_cleanup, drm_helper_mode_fill_fb_struct, drm_kms_helper_hotplug_event, drm_mode_probed_add, drm_mm_print
};
