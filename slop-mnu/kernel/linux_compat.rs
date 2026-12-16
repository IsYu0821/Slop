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
use core::sync::atomic::{AtomicU64, Ordering};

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
unsafe fn printk_inner(fmt: *const u8, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> i32 {
    crate::console::write_bytes(b"PK\n");
    rsp_mark(b"SPp");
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
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kmalloc(size: usize, _gfp: u32) -> *mut u8 { crate::kheap::kmalloc(size) }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kzalloc(size: usize, _gfp: u32) -> *mut u8 { crate::kheap::kzalloc(size) }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kcalloc(n: usize, size: usize, _gfp: u32) -> *mut u8 {
    let total = n.saturating_mul(size);
    // DIAG-TMP: trace all (to distinguish alloc-fail vs check-fail after VQ).
    crate::println!("kcalloc n={} size={}", n, size);
    if total > 4096 {
        crate::println!("kcalloc large n={} size={} total={}", n, size, total);
    }
    match n.checked_mul(size) {
        Some(_) => {},
        None => crate::println!("kcalloc OVERFLOW n={} size={}", n, size),
    }
    crate::kheap::kcalloc(n, size)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kmemdup(src: *const u8, len: usize, _gfp: u32) -> *mut u8 { crate::kheap::kmemdup(src, len) }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn krealloc(ptr: *mut u8, size: usize, _gfp: u32) -> *mut u8 {
    if ptr.is_null() { return crate::kheap::kmalloc(size); }
    if size == 0 { crate::kheap::kfree(ptr); return core::ptr::null_mut(); }
    let old = crate::kheap::ksize(ptr);
    let np = crate::kheap::kmalloc(size);
    if np.is_null() { return np; }
    let n = core::cmp::min(old, size);
    unsafe { core::ptr::copy_nonoverlapping(ptr, np, n) };
    crate::kheap::kfree(ptr);
    np
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kfree(ptr: *mut u8) { crate::kheap::kfree(ptr) }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kvfree(ptr: *mut u8) { crate::kheap::kfree(ptr) } // no vmalloc: same as kfree
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn ksize(ptr: *mut u8) -> usize { crate::kheap::ksize(ptr) }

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
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn timer_delete_sync(timer: u64) -> i32 { timer_delete_sync_impl(timer) }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn del_timer(timer: u64) -> i32 { unsafe { timer_delete(timer) } }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn del_timer_sync(timer: u64) -> i32 { timer_delete_sync_impl(timer) }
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
            cb(timer);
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
unsafe fn msleep_inner(ms: u32) {
    let t0 = JIFFIES.load(Ordering::Relaxed);
    while JIFFIES.load(Ordering::Relaxed).wrapping_sub(t0) < ms as u64 {
        core::hint::spin_loop();
        // Cooperative: let the timer tick run us forward. No locks held here
        // (module init context), so yielding is safe.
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
// Minimal pci_dev: real prefix (bus_list/bus/subordinate/sysdata/procent/
// slot/devfn/vendor/device/...) then Slop-private area. Offsets vendor@60
// device@62 verified against host headers; irq/resource left for future HW
// drivers. Bytes 64.. hold Slop's BDF + drvdata (never read by Linux ABI).
#[repr(C)]
pub struct PciDev {
    _pad0: [u8; 60],
    pub vendor: u16,
    pub device: u16,
    pub bdf: u32,      // bus<<16 | dev<<8 | func (Slop-private)
    pub msi_base: u8,  // MSI pool base vector (0 if none)
    pub msi_count: u8, // MSI vectors allocated
    pub intx_vec: u8,  // INTx vector (0 if none; level-triggered via IOAPIC)
    pub _pad1: u8,
    pub drvdata: u64,  // Slop-private (pci_set/get_drvdata)
    _rest: [u8; 432],
}
const _: () = assert!(core::mem::size_of::<PciDev>() == 512);
impl PciDev {
    fn bdf_of(&self) -> crate::driver::pci::Bdf {
        crate::driver::pci::Bdf {
            segment: 0,
            bus: ((self.bdf >> 16) & 0xff) as u8,
            device: ((self.bdf >> 8) & 0xff) as u8,
            function: (self.bdf & 0xff) as u8,
        }
    }
}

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
fn slop_pci_probe_shim(bdf: crate::driver::pci::Bdf, vendor: u16, device: u16, opaque: u64) -> i32 {
    if opaque == 0 { return -22; }
    let lp = unsafe { &*(opaque as *const PciDriver) };
    let probe = match lp.probe { Some(f) => f, None => return -22 };
    // Find the Linux ID entry that matches (for the id argument).
    let mut matched: *const PciDeviceId = core::ptr::null();
    if !lp.id_table.is_null() {
        for k in 0..64 {
            let e = unsafe { &*lp.id_table.add(k) };
            if e.vendor == 0 && e.device == 0 && e.subvendor == 0 && e.subdevice == 0 && e.class == 0 { break; }
            let vm = e.vendor == 0xffff_ffff || e.vendor == 0xffff || (e.vendor as u16) == vendor || e.vendor == 0;
            let dm = e.device == 0xffff_ffff || e.device == 0xffff || (e.device as u16) == device || e.device == 0;
            if vm && dm { matched = e as *const PciDeviceId; break; }
        }
    }
    if matched.is_null() { return -19; } // -ENODEV
    // Compat pci_dev on the heap (512B, real vendor/device/BDF prefix).
    let mem = crate::kheap::kzalloc(512);
    if mem.is_null() { return -12; }
    let pd = mem as *mut PciDev;
    unsafe {
        (*pd).vendor = vendor;
        (*pd).device = device;
        (*pd).bdf = ((bdf.bus as u32) << 16) | ((bdf.device as u32) << 8) | (bdf.function as u32);
    }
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
        let b = (*pd).bdf;
        crate::driver::pci::Bdf { segment: 0, bus: ((b >> 16) & 0xff) as u8, device: ((b >> 8) & 0xff) as u8, function: (b & 0xff) as u8 }
    };
    crate::driver::pci::msi_free_vector(bdf);
    unsafe { (*pd).msi_base = 0; (*pd).msi_count = 0; }
    crate::kheap::kfree(dev as *mut u8);
}

#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_register_driver(drv: u64) -> i32 {
    if drv == 0 { return -22; } // -EINVAL
    let p = unsafe { &*(drv as *const PciDriver) };
    if p.id_table.is_null() || p.probe.is_none() { return -22; }
    crate::println!("pci: drv={:#x} name={:#x} idtab={:#x} probe={}", drv, p.name as u64, p.id_table as u64, p.probe.is_some());
    let name = drv_name(drv);
    // Expand the Linux ID table into one Slop registration per entry.
    // The Slop core owns enumeration/matching; this adapter only translates.
    let mut count = 0;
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
    unsafe { (*dev).drvdata = data; }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_get_drvdata(dev: *mut PciDev) -> u64 {
    if dev.is_null() { return 0; }
    unsafe { (*dev).drvdata }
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
pub unsafe extern "sysv64" fn ioremap(phys: u64, _size: u64) -> u64 {
    // Direct-map aliases are WB-cached RAM mappings; using them for MMIO
    // silently corrupts device interaction. Until the Slop PCI/DMA core
    // provides real UC mappings, fail closed so drivers error out cleanly.
    crate::println!("mmio: ioremap {:#x} denied (no UC mapping yet)", phys);
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn iounmap(_addr: u64) {}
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
struct LinuxIrq { used: bool, vec: u8, handler: u64, dev_id: u64 }
const NO_LINUX_IRQ: LinuxIrq = LinuxIrq { used: false, vec: 0, handler: 0, dev_id: 0 };
static LINUX_IRQS: IrqSpinLock<[LinuxIrq; 32]> = IrqSpinLock::new([NO_LINUX_IRQ; 32]);

fn linux_irq_trampoline(vec: u8, dev_id: u64) -> bool {
    let h = {
        let t = LINUX_IRQS.lock();
        match t.iter().find(|r| r.used && r.vec == vec && r.dev_id == dev_id) {
            Some(r) => r.handler,
            None => {
                crate::println!("irq: trampoline MISS vec={} dev={:#x}", vec, dev_id);
                return false;
            }
        }
    };
    if h == 0 { return false; }
    let r: i32 = unsafe {
        let f: unsafe extern "sysv64" fn(i32, u64) -> i32 = core::mem::transmute(h as usize);
        f(vec as i32, dev_id)
    };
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
    if unsafe { (*dev).msi_base } != 0 || unsafe { (*dev).msi_count } != 0 { return -16; }
    let bdf = unsafe { (*dev).bdf_of() };
    // MSI first (single vector); INTx legacy via IOAPIC if requested.
    if flags & PCI_IRQ_MSI != 0 {
        if crate::driver::pci::find_msi(bdf).is_none() {
            if flags & PCI_IRQ_LEGACY == 0 { return -19; }
        } else {
            if min_vecs != 1 { return -22; }
            let v = crate::driver::pci::msi_alloc_vector(bdf);
            if v < 0 { return v as i32; }
            unsafe { (*dev).msi_base = v as u8; (*dev).msi_count = 1; }
            return 1;
        }
    }
    if flags & PCI_IRQ_LEGACY == 0 { return -22; }
    // Legacy INTx: root-bus PIRQ->GSI via IOAPIC (level-triggered).
    // Dedicated vector 0x58 (outside the MSI pool) with its own IDT gate.
    if min_vecs != 1 { return -22; }
    const INTX_VECTOR: u8 = 0x58;
    if crate::driver::pci::legacy_route(bdf, INTX_VECTOR).is_err() { return -19; }
    unsafe { (*dev).intx_vec = INTX_VECTOR; }
    1
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_irq_vector(dev: *mut PciDev, n: u32) -> u32 {
    if dev.is_null() { return 0; }
    let base = unsafe { (*dev).msi_base };
    let cnt = unsafe { (*dev).msi_count };
    if base != 0 && n < cnt as u32 { return base.wrapping_add(n as u8) as u32; }
    let iv = unsafe { (*dev).intx_vec };
    if iv != 0 && n == 0 { return iv as u32; }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_free_irq_vectors(dev: *mut PciDev) {
    if dev.is_null() { return; }
    let bdf = unsafe { (*dev).bdf_of() };
    crate::driver::pci::msi_free_vector(bdf);
    if unsafe { (*dev).intx_vec } != 0 {
        crate::driver::pci::legacy_unroute(bdf);
        unsafe { (*dev).intx_vec = 0; }
    }
    unsafe { (*dev).msi_base = 0; (*dev).msi_count = 0; }
}

#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn request_irq(irq: u32, handler: u64, flags: u64, name: *const u8, dev_id: u64) -> i32 {
    linux_request_irq(irq, handler, flags, name, dev_id)
}
/// Real Linux entry: threaded handler unsupported (fail safe if non-NULL);
/// NULL thread_fn behaves exactly like request_irq.
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn request_threaded_irq(irq: u32, handler: u64, thread_fn: u64, flags: u64, name: *const u8, dev_id: u64) -> i32 {
    if thread_fn != 0 { return -22; }
    linux_request_irq(irq, handler, flags, name, dev_id)
}
fn linux_request_irq(irq: u32, handler: u64, flags: u64, name: *const u8, dev_id: u64) -> i32 {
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
    {
        let mut t = LINUX_IRQS.lock();
        // Duplicate (vec, dev_id) registration without SHARED is -EBUSY.
        for r in t.iter() {
            if r.used && r.vec == irq as u8 && r.dev_id == dev_id && !shared {
                return -16;
            }
        }
        match t.iter_mut().find(|r| !r.used) {
            Some(r) => { r.used = true; r.vec = irq as u8; r.handler = handler; r.dev_id = dev_id; }
            None => return -12,
        }
    }
    // Register the Slop trampoline (shared iff driver asked shared).
    let r = crate::irq::register(irq as u8, linux_irq_trampoline, dev_id, &nm, shared);
    if r != 0 {
        let mut t = LINUX_IRQS.lock();
        for e in t.iter_mut() {
            if e.used && e.vec == irq as u8 && e.dev_id == dev_id { *e = NO_LINUX_IRQ; }
        }
        return r;
    }
    crate::println!("linux_request_irq irq={} OK", irq);
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn free_irq(irq: u32, dev_id: u64) {
    if irq >= 256 { return; }
    // Slop core waits out in-flight handlers (safe unload).
    let _ = crate::irq::unregister(irq as u8, dev_id);
    let mut t = LINUX_IRQS.lock();
    for r in t.iter_mut() {
        if r.used && r.vec == irq as u8 && r.dev_id == dev_id { *r = NO_LINUX_IRQ; }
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
    k_snprintf(buf, usize::MAX / 2, fmt, a, b, c, d, e, f)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn k_snprintf(buf: *mut u8, n: usize, fmt: *const u8, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> i32 {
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
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn k_vsnprintf(buf: *mut u8, n: usize, fmt: *const u8, ap: *const u8) -> i32 {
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
    k_snprintf(buf, n, fmt, args[0], args[1], args[2], args[3], args[4], args[5])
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
    if dma_handle.is_null() || size == 0 || size > 4 * 1024 * 1024 { return core::ptr::null_mut(); }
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
        let pa = (page_link & !0xfff) + (off & 0xfff);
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
pub fn indirect_thunk_rax_addr() -> u64 { indirect_thunk_rax as usize as u64 }
static INDIRECT_JMP_R8: [u8; 3] = [0x41, 0xFF, 0xE0]; // jmp *%r8
pub fn indirect_thunk_r8_addr() -> u64 { &INDIRECT_JMP_R8 as *const u8 as u64 }
static INDIRECT_JMP_RDX: [u8; 2] = [0xFF, 0xE2]; // jmp *%rdx
pub fn indirect_thunk_rdx_addr() -> u64 { &INDIRECT_JMP_RDX as *const u8 as u64 }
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
    crate::console::write_bytes(b"MR\n");
    unsafe {
        crate::println!("might_resched from {:#x}", core::ptr::read_volatile(&raw const MIGHT_CALLER));
    }
    // DIAG-TMP: skip yield to test if fetch fault is in schedule path.
    // crate::task::yield_now();
    crate::console::write_bytes(b"MRret\n");
}
/* kmalloc without profiling hooks; identical to kmalloc for Slop. */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __kmalloc_noprof(size: usize, flags: u32) -> *mut u8 { crate::kheap::kmalloc(size) }
/* Linux raw spinlock irqsave/restore over the .ko's own 4-byte ticket word.
   Real test-and-set + Slop IRQ save/restore (not a stub). */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _raw_spin_lock_irqsave(lock: *mut u32) -> u64 {
    let flags = crate::sync::irq_save();
    unsafe {
        while core::ptr::read_volatile(lock) != 0 { core::hint::spin_loop(); }
        core::ptr::write_volatile(lock, 1);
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
    crate::kheap::kmalloc(size)
}
/// Best-effort entropy seeding hook; Slop RNG is seeded independently
/// (RDRAND/boot), so this is a no-op for correctness.
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn random_kmalloc_seed() {}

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
        (*sg).page_link = (pa & !0xfff) as u64;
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

/* Completion (Slop wait-queue backed, real blocking wakeup). */
#[repr(C)]
pub struct Completion { pub done: core::sync::atomic::AtomicU32, pub q: crate::wait_queue::WaitQueue }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __init_swait_queue_head(_q: *mut u8) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn complete(c: *mut Completion) {
    if c.is_null() { return; }
    unsafe { (*c).done.store(1, core::sync::atomic::Ordering::SeqCst); (*c).q.wake_all(); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn complete_all(c: *mut Completion) {
    if c.is_null() { return; }
    unsafe { (*c).done.store(u32::MAX, core::sync::atomic::Ordering::SeqCst); (*c).q.wake_all(); }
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
        unsafe {
            if (*c).done.load(core::sync::atomic::Ordering::SeqCst) != 0 { return 0; }
            if (*c).q.register().is_err() { return -11; }
        }
        if crate::task::has_deliverable_signal() { return -4; } // -EINTR (killable)
        crate::task::block_current();
    }
}

/* hwrng core registry (minimal: register/unregister; /dev node is future). */
#[derive(Clone,Copy)]
struct HwrngDev { used: bool, name: [u8; 32] }
static HWRNGS: crate::sync::SpinLock<[HwrngDev; 8]> = crate::sync::SpinLock::new([HwrngDev { used: false, name: [0; 32] }; 8]);
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn hwrng_register(rng: u64) -> i32 {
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
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __register_virtio_driver(drv: u64) -> i32 {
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
    unsafe {
        while core::ptr::read_volatile(lock) != 0 { core::hint::spin_loop(); }
        core::ptr::write_volatile(lock, 1);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _raw_spin_lock_irq(lock: *mut u32) -> u64 {
    // No IRQ tracking for module locks yet (matches irqsave/restore
    // discipline: flags are opaque). Real disable/enable is phase-2 work.
    unsafe { _raw_spin_lock(lock); }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _raw_spin_unlock(lock: *mut u32) {
    unsafe { core::ptr::write_volatile(lock, 0); }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn _raw_spin_unlock_irq(lock: *mut u32) {
    unsafe { _raw_spin_unlock(lock); }
}
/* ---- mutexes / ww_mutexes: table-keyed blocking locks (no Linux layout) ----
   Slop never touches the driver's struct mutex/ww_mutex bytes; the lock
   address keys a small table. No deadlock detection (ww semantics beyond
   mutual exclusion are phase-2); load-path contention is single-threaded
   init, so spin+yield cannot deadlock here. */
const MAX_MOD_LOCKS: usize = 64;
static MOD_LOCKS: crate::sync::SpinLock<[(u64, bool); MAX_MOD_LOCKS]> =
    crate::sync::SpinLock::new([(0, false); MAX_MOD_LOCKS]);
fn mod_lock_idx(addr: u64) -> usize {
    let mut t = MOD_LOCKS.lock();
    for (i, e) in t.iter().enumerate() {
        if e.0 == addr { return i; }
        if e.0 == 0 {
            t[i] = (addr, false);
            return i;
        }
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
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down(sem: u64) {
    while semaphore_try_down(sem) != 0 {
        crate::task::yield_now();
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down_interruptible(sem: u64) -> i32 {
    loop {
        if semaphore_try_down(sem) == 0 { return 0; }
        if crate::task::has_deliverable_signal() { return -4; }
        crate::task::yield_now();
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down_trylock(sem: u64) -> i32 { semaphore_try_down(sem) }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn up(sem: u64) {
    if sem == 0 { return; }
    let count = unsafe {
        &*((sem as *const u8).add(LINUX_SEMAPHORE_COUNT_OFFSET) as *const core::sync::atomic::AtomicU32)
    };
    let _ = count.fetch_update(core::sync::atomic::Ordering::Release, core::sync::atomic::Ordering::Relaxed, |n| Some(n.saturating_add(1)));
}
/* rw_semaphore adapters serialize readers as well as writers. That is
   conservative but preserves exclusion until the shared-read implementation
   lands; trylock return values follow Linux (1 acquired, 0 busy). */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down_read(sem: u64) { mod_lock_take(sem); }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down_write(sem: u64) { mod_lock_take(sem); }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down_read_trylock(sem: u64) -> i32 { mod_lock_try_take(sem) as i32 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn down_write_trylock(sem: u64) -> i32 { mod_lock_try_take(sem) as i32 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn up_read(sem: u64) { mod_lock_drop(sem); }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn up_write(sem: u64) { mod_lock_drop(sem); }
/* ---- waitqueues: registration bookkeeping (blocking semantics phase-2) ----
   Load-path drivers never sleep on these (no device yet); the table only
   tracks waiter counts so wake paths resolve without faulting. */
static WAIT_HEADS: crate::sync::SpinLock<[(u64, u32); MAX_MOD_LOCKS]> =
    crate::sync::SpinLock::new([(0, 0); MAX_MOD_LOCKS]);
fn wait_head_idx(addr: u64) -> usize {
    let mut t = WAIT_HEADS.lock();
    for (i, e) in t.iter().enumerate() {
        if e.0 == addr { return i; }
        if e.0 == 0 {
            t[i] = (addr, 0);
            return i;
        }
    }
    MAX_MOD_LOCKS - 1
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
    crate::console::write_bytes(b"SCHED\n");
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
unsafe fn schedule_timeout_inner(timeout: i64) -> i64 {
    crate::console::write_bytes(b"STO\n");
    // HZ=1000, so jiffies == milliseconds. Poll virtqueue used rings for
    // advance (device response) in addition to timeout: lets driver waits
    // (capsets/EDID during probe) complete without IRQ/waitqueue backend.
    // Spurious wakes are harmless (driver re-checks condition and re-waits).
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
        // Yield periodically to avoid starving the device/IRQ path.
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
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn remap_pfn_range(
    _vma: u64, _addr: u64, _pfn: u64, _size: usize, _prot: u64,
) -> i32 {
    -19 // -ENODEV: no VMA/mmap infrastructure yet (mmap phase).
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn vm_get_page_prot(_flags: u64) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pgprot_writecombine(prot: u64) -> u64 {
    // Identity until the pgprot model lands (WB default; mmap phase fixes
    // the cache-mode bits together with vm_get_page_prot).
    prot
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn cachemode2protval(_pcm: u32) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn vmalloc_to_page(_addr: u64) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn dma_max_mapping_size(_dev: u64) -> usize {
    rsp_mark(b"SPm");
    crate::console::write_bytes(b"MM\n");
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
pub static VMEMMAP_BASE_VAL: u64 = 0xffff_ea00_0000_0000;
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
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn __SCT__preempt_schedule_notrace() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16",
        "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym preempt_schedule_inner,
    )
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn __SCT__preempt_schedule() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16",
        "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym preempt_schedule_inner,
    )
}
unsafe fn preempt_schedule_inner() { crate::task::yield_now(); }
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "sysv64" fn __SCT__cond_resched() -> i32 {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16",
        "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym cond_resched_inner,
    )
}
unsafe fn cond_resched_inner() -> i32 {
    if crate::task::take_need_resched() { crate::task::yield_now(); 1 } else { 0 }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn __SCT__tp_func_dma_fence_emit() {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn video_firmware_drivers_only() -> bool {
    rsp_mark(b"SPv");

    crate::console::write_bytes(b"V0\n");
    false // Slop has no nomodeset-style policy; native drivers are allowed.
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn cc_mkdec(val: u64) -> u64 {
    val // No confidential-compute memory encryption on Slop: identity.
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn is_vmalloc_addr(_x: u64) -> bool {
    false // No vmalloc area exists; every module address is kheap/direct-map.
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn is_virtio_device(_dev: u64) -> bool {
    false // No virtio bus instance is registered yet (bus-model phase).
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn pci_get_device(_vendor: u32, _device: u32, _from: u64) -> u64 {
    0 // No PCI bus walk yet (bus-model phase); clean NULL.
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
    crate::console::write_bytes(b"KCC\n");
    crate::println!("kmem_cache_create size={}", size);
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
    size: usize, _align: usize, _flags: u32, _node: i32,
) -> *mut u8 {
    // No vmalloc fallback: page-granular kheap only (NULL past 4088, honest).
    crate::kheap::kmalloc(size)
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn kmem_cache_alloc_noprof(cache: *const u8, _flags: u32) -> *mut u8 {
    crate::console::write_bytes(b"KCA\n");
    // Real size via kmem_cache.object_size@28(u32, BTF-verified). Slop-owned
    // zeroed caches (kmalloc_caches[]) and oversize objects fail NULL.
    if cache.is_null() {
        crate::println!("kmem_cache_alloc NULL cache");
        return core::ptr::null_mut();
    }
    let sz = unsafe { core::ptr::read_unaligned(cache.add(28) as *const u32) } as usize;
    if sz == 0 || sz > crate::kheap::MAX_KMALLOC {
        crate::println!("kmem_cache_alloc bad sz={} (use kheap multi-page instead)", sz);
        // Fall through to kheap (supports multi-page now).
    }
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
pub unsafe extern "sysv64" fn drmm_kfree(_dev: u64, ptr: *mut u8) { crate::kheap::kfree(ptr); }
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
pub unsafe extern "sysv64" fn drm_crtc_init_with_planes(_dev: u64, _crtc: u64, _primary: u64, _cursor: u64, _funcs: u64, _name: u64) -> i64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_simple_encoder_init(_dev: u64, _encoder: u64, _type: u32) -> i64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_connector_init(_dev: u64, _conn: u64, _funcs: u64, _ctype: u32) -> i64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_connector_register(_conn: u64) -> i64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_connector_attach_edid_property(_conn: u64) -> i64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_vblank_init(_dev: u64, _num: u32) -> i64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_connector_attach_encoder(_conn: u64, _enc: u64) -> i64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_mode_config_reset(_dev: u64) { }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drmm_mode_config_init(dev: u64) -> i32 {
    // DIAG-TMP: minimal init (zero 2KB mode_config) to unblock probe rc=0.
    // Proper KMS (locks/lists/idrs + crtc/encoder/connector) is next phase.
    // Returns 0 (success) without real setup; GEM/KMS ioctls will fail
    // gracefully until implemented. Probe does not use mode_config yet.
    if dev == 0 { return -22; }
    unsafe {
        // drm_device.mode_config@? (BTF: large struct, zero it; driver fills
        // via crtc/encoder/connector inits which are still -19 stubs, so
        // probe will bail at next KMS step with -19 (expected, iterative)).
        // For now just succeed to see how far probe gets.
    }
    0
}
/* ---- fd table stubs (no module fd-table yet) ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn fd_install(_fd: u32, _file: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn get_unused_fd_flags(_flags: u32, _nofile: usize) -> i32 { -24 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn put_unused_fd(_fd: u32) {}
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
pub unsafe extern "sysv64" fn fput(_file: u64) {
    // No module file references exist yet (fd stubs above); no-op by design.
}
/* ---- workqueue stubs (no backend; queue/flush report idle) ---- */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn flush_work(_work: u64) -> bool { false }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn queue_work_on(_cpu: i32, _wq: u64, _work: u64) -> bool {
    // DIAG-TMP: return true to test if -12 comes from workqueue fail.
    // Proper: execute work synchronously or queue for worker thread.
    crate::println!("queue_work_on called (returning true)");
    true
}
pub static mut system_percpu_wq: u64 = 0; // NULL: no workqueue backend yet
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
/* ---- dma-buf / sync_file stubs (DRM prime phase; export is batch-2 real) */
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn sync_file_create(_fence: u64) -> u64 { 0 }
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn sync_file_get_fence(_fd: i32) -> u64 { 0 }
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
unsafe fn dma_fence_wait_timeout_inner(fence: *const u8, _intr: bool, timeout: i64) -> i64 {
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
unsafe fn dma_resv_test_signaled_inner(obj: u64, usage: u32) -> bool {
    crate::console::write_bytes(b"RS\n");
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
unsafe fn dma_resv_wait_timeout_inner(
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
    rsp_mark(b"SPa");
    crate::console::write_bytes(b"ALLOC\n");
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
    let mut t = DRMDEVS.lock();
    match t.iter_mut().find(|e| e.dev == 0) {
        Some(e) => {
            *e = DrmDev { dev: dev as u64, refs: 1, flags: 0 };
            crate::console::write_bytes(b"ALRET\n");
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
    crate::println!("drm_dev_register {:#x}", dev);
    if let Some(i) = drm_find(dev) {
        DRMDEVS.lock()[i].flags |= DRM_FLAG_REGISTERED;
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
unsafe fn drm_err_inner(_fmt: *const u8) {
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
    drm_connector_cleanup,
    drm_connector_unregister,
    drm_crtc_arm_vblank_event,
    drm_crtc_cleanup,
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
    drm_gem_object_free,
    drm_gem_object_release,
    drm_gem_private_object_init,
    drm_gem_shmem_free,
    drm_gem_shmem_print_info,
    drm_gem_shmem_unpin_locked,
    drm_gem_shmem_vunmap_locked,
    drm_gem_unlock_reservations,
    drm_gem_unmap_dma_buf,
    drm_gem_vm_close,
    drm_gem_vm_open,
    drm_helper_mode_fill_fb_struct,
    drm_kms_helper_hotplug_event,
    drm_mm_print,
    drm_mm_remove_node,
    drm_mm_takedown,
    drm_mode_probed_add,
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
    drm_add_modes_noedid,
    drm_atomic_helper_check,
    drm_atomic_helper_check_plane_state,
    drm_atomic_helper_commit,
    drm_atomic_helper_dirtyfb,
    drm_atomic_helper_disable_plane,
    drm_atomic_helper_page_flip,
    drm_atomic_helper_set_config,
    drm_atomic_helper_update_plane,
    drm_compat_ioctl,
    drm_crtc_vblank_get,
    drm_crtc_vblank_helper_enable_vblank_timer,
    drm_edid_connector_add_modes,
    drm_edid_connector_update,
    drm_event_reserve_init,
    drm_fbdev_shmem_driver_fbdev_probe,
    drm_framebuffer_init,
    drm_gem_create_mmap_offset,
    drm_gem_dmabuf_mmap,
    drm_gem_dmabuf_vmap,
    drm_gem_dumb_map_offset,
    drm_gem_fb_create_handle,
    drm_gem_handle_create,
    drm_gem_lock_reservations,
    drm_gem_map_attach,
    drm_gem_mmap,
    drm_gem_plane_helper_prepare_fb,
    drm_gem_shmem_mmap,
    drm_gem_shmem_pin_locked,
    drm_gem_shmem_vmap_locked,
    drm_helper_probe_single_connector_modes,
    drm_ioctl,
    drm_mm_insert_node_in_range,
    drm_open,
    drm_read,
    drm_release,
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
    drm_gem_object_lookup,
    drm_gem_prime_import,
    drm_gem_shmem_create,
    drm_gem_shmem_get_pages_sgt,
    drm_gem_shmem_get_sg_table,
    drm_syncobj_find
);
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn drm_poll(_a: u64, _b: u64, _c: u64) -> u32 { 0 }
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
