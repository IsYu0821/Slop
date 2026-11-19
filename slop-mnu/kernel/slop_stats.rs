//! Slop-internal performance telemetry counters.
//!
//! These counters exist so the guest can be measured the same way Linux
//! `/usr/bin/time -v` measures a native run: cheap relaxed atomics, no
//! locks, no allocation. /proc/slop-stats exposes a snapshot; test
//! harnesses read it before and after a test and diff the values.
//! Detailed logging (trace) is intentionally out of this path.

use core::sync::atomic::{AtomicU64, Ordering};

pub const MAX_SYSCALL_NR: usize = 512;

const ZERO: AtomicU64 = AtomicU64::new(0);

static FAULT_TOTAL: AtomicU64 = AtomicU64::new(0);
static COW_FAULT: AtomicU64 = AtomicU64::new(0);
static DEMAND_FAULT: AtomicU64 = AtomicU64::new(0);
static FILE_FAULT: AtomicU64 = AtomicU64::new(0);

static MMAP_CALLS: AtomicU64 = AtomicU64::new(0);
static MUNMAP_CALLS: AtomicU64 = AtomicU64::new(0);
static BRK_CALLS: AtomicU64 = AtomicU64::new(0);

static FUTEX_WAIT: AtomicU64 = AtomicU64::new(0);
static FUTEX_WAKE: AtomicU64 = AtomicU64::new(0);
static FUTEX_EAGAIN: AtomicU64 = AtomicU64::new(0);
static FUTEX_ETIMEDOUT: AtomicU64 = AtomicU64::new(0);
static FUTEX_WOKEN: AtomicU64 = AtomicU64::new(0);
static FUTEX_SPURIOUS: AtomicU64 = AtomicU64::new(0);

static BLK_READ_REQ: AtomicU64 = AtomicU64::new(0);
static BLK_WRITE_REQ: AtomicU64 = AtomicU64::new(0);
static BLK_FLUSH_REQ: AtomicU64 = AtomicU64::new(0);
static BLK_READ_BYTES: AtomicU64 = AtomicU64::new(0);
static BLK_WRITE_BYTES: AtomicU64 = AtomicU64::new(0);
static BLK_WAIT_NS: AtomicU64 = AtomicU64::new(0);
static BLK_POLL_ROUNDS: AtomicU64 = AtomicU64::new(0);
static BLK_HLTS: AtomicU64 = AtomicU64::new(0);

static TLB_SHOOTDOWN: AtomicU64 = AtomicU64::new(0);
static CONSOLE_BYTES: AtomicU64 = AtomicU64::new(0);
static SERIAL_BYTES: AtomicU64 = AtomicU64::new(0);
static GETDENTS_NS:AtomicU64=AtomicU64::new(0);
static RESCHED_YIELDS:AtomicU64=AtomicU64::new(0);
static RUNQ_YIELDS:AtomicU64=AtomicU64::new(0);
static SYSCALL_SAMPLE_COUNT:[AtomicU64;MAX_SYSCALL_NR]=[ZERO;MAX_SYSCALL_NR];
static SYSCALL_SAMPLE_CYCLES:[AtomicU64;MAX_SYSCALL_NR]=[ZERO;MAX_SYSCALL_NR];
static CACHE_HITS: AtomicU64 = AtomicU64::new(0);
static CACHE_MISSES: AtomicU64 = AtomicU64::new(0);
static PATH_CACHE_HITS: AtomicU64 = AtomicU64::new(0);
static PATH_CACHE_MISSES: AtomicU64 = AtomicU64::new(0);

#[inline(always)]
fn inc(c: &AtomicU64) {
    c.fetch_add(1, Ordering::Relaxed);
}

pub fn fault_total() {
    inc(&FAULT_TOTAL);
}
pub fn cow_fault() {
    inc(&COW_FAULT);
}
pub fn demand_fault() {
    inc(&DEMAND_FAULT);
}
pub fn file_fault() {
    inc(&FILE_FAULT);
}

pub fn mmap_call() {
    inc(&MMAP_CALLS);
}
pub fn munmap_call() {
    inc(&MUNMAP_CALLS);
}
pub fn brk_call() {
    inc(&BRK_CALLS);
}

pub fn futex_wait() {
    inc(&FUTEX_WAIT);
}
pub fn futex_wake() {
    inc(&FUTEX_WAKE);
}
pub fn futex_eagain() {
    inc(&FUTEX_EAGAIN);
}
pub fn futex_etimedout() {
    inc(&FUTEX_ETIMEDOUT);
}
pub fn futex_woken() {
    inc(&FUTEX_WOKEN);
}
pub fn futex_spurious() {
    inc(&FUTEX_SPURIOUS);
}

pub fn blk_read(bytes: u64, wait_ns: u64) {
    inc(&BLK_READ_REQ);
    BLK_READ_BYTES.fetch_add(bytes, Ordering::Relaxed);
    BLK_WAIT_NS.fetch_add(wait_ns, Ordering::Relaxed);
}
pub fn blk_write(bytes: u64, wait_ns: u64) {
    inc(&BLK_WRITE_REQ);
    BLK_WRITE_BYTES.fetch_add(bytes, Ordering::Relaxed);
    BLK_WAIT_NS.fetch_add(wait_ns, Ordering::Relaxed);
}
pub fn blk_flush(wait_ns: u64) {
    inc(&BLK_FLUSH_REQ);
    BLK_WAIT_NS.fetch_add(wait_ns, Ordering::Relaxed);
}
pub fn blk_poll_rounds(n: u64) {
    BLK_POLL_ROUNDS.fetch_add(n, Ordering::Relaxed);
}
pub fn blk_hlt() {
    inc(&BLK_HLTS);
}

pub fn tlb_shootdown() {
    inc(&TLB_SHOOTDOWN);
}

pub fn console_bytes(n: u64) {
    CONSOLE_BYTES.fetch_add(n, Ordering::Relaxed);
}
pub fn serial_bytes(n:u64){SERIAL_BYTES.fetch_add(n,Ordering::Relaxed);}
pub fn getdents_time(ns:u64){GETDENTS_NS.fetch_add(ns,Ordering::Relaxed);}
pub fn yield_reason(need_resched:bool,runq_nonempty:bool){if need_resched{inc(&RESCHED_YIELDS)}if runq_nonempty{inc(&RUNQ_YIELDS)}}
pub fn syscall_sample(nr:u64,cycles:u64){let n=nr as usize;if n<MAX_SYSCALL_NR{inc(&SYSCALL_SAMPLE_COUNT[n]);SYSCALL_SAMPLE_CYCLES[n].fetch_add(cycles,Ordering::Relaxed);}}

pub fn cache_hit() {
    inc(&CACHE_HITS);
}
pub fn cache_miss() {
    inc(&CACHE_MISSES);
}
pub fn path_cache_hit() {
    inc(&PATH_CACHE_HITS);
}
pub fn path_cache_miss() {
    inc(&PATH_CACHE_MISSES);
}

/// Snapshot of every nonzero counter as (name, value) pairs.
/// Scalar names are static byte strings; the per-syscall histogram is
/// returned separately so the renderer can print "syscall.<nr>" itself.
pub struct Scalar {
    pub scalars: [(&'static [u8], u64); 48],
    pub scalar_len: usize,
    pub syscall_hist: [u64; MAX_SYSCALL_NR],
    pub syscall_sample_count:[u64;MAX_SYSCALL_NR],
    pub syscall_sample_cycles:[u64;MAX_SYSCALL_NR],
}

pub fn snapshot() -> Scalar {
    let mut s = Scalar {
        scalars: [(b"", 0); 48],
        scalar_len: 0,
        syscall_hist: [0; MAX_SYSCALL_NR],
        syscall_sample_count:[0;MAX_SYSCALL_NR],
        syscall_sample_cycles:[0;MAX_SYSCALL_NR],
    };
    let (syscall_total,syscall_overflow)=crate::task::syscall_snapshot(&mut s.syscall_hist);
    for n in 0..MAX_SYSCALL_NR{
        s.syscall_sample_count[n]=SYSCALL_SAMPLE_COUNT[n].load(Ordering::Relaxed);
        s.syscall_sample_cycles[n]=SYSCALL_SAMPLE_CYCLES[n].load(Ordering::Relaxed);
    }
    let mut put = |name: &'static [u8], v: u64| {
        let i = s.scalar_len;
        if i < s.scalars.len() {
            s.scalars[i] = (name, v);
            s.scalar_len = i + 1;
        }
    };
    put(b"syscall_total", syscall_total);
    put(b"syscall_overflow", syscall_overflow);
    put(b"fault_total", FAULT_TOTAL.load(Ordering::Relaxed));
    put(b"cow_fault", COW_FAULT.load(Ordering::Relaxed));
    put(b"demand_fault", DEMAND_FAULT.load(Ordering::Relaxed));
    put(b"file_fault", FILE_FAULT.load(Ordering::Relaxed));
    put(b"mmap_calls", MMAP_CALLS.load(Ordering::Relaxed));
    put(b"munmap_calls", MUNMAP_CALLS.load(Ordering::Relaxed));
    put(b"brk_calls", BRK_CALLS.load(Ordering::Relaxed));
    put(b"futex_wait", FUTEX_WAIT.load(Ordering::Relaxed));
    put(b"futex_wake", FUTEX_WAKE.load(Ordering::Relaxed));
    put(b"futex_wake_miss",crate::futex::wake_misses());
    put(b"futex_wake_sleeping",crate::futex::wake_sleeping());
    put(b"futex_wake_pending",crate::futex::wake_pending());
    put(b"futex_wake_stopped",crate::futex::wake_stopped());
    put(b"futex_waiters",crate::futex::waiter_count());
    put(b"futex_waiters_peak",crate::futex::waiter_peak());
    put(b"futex_waiter_resumes",crate::futex::waiter_resumes());
    put(b"futex_eagain", FUTEX_EAGAIN.load(Ordering::Relaxed));
    put(b"futex_etimedout", FUTEX_ETIMEDOUT.load(Ordering::Relaxed));
    put(b"futex_woken", FUTEX_WOKEN.load(Ordering::Relaxed));
    put(b"futex_spurious", FUTEX_SPURIOUS.load(Ordering::Relaxed));
    put(b"blk_read_req", BLK_READ_REQ.load(Ordering::Relaxed));
    put(b"blk_write_req", BLK_WRITE_REQ.load(Ordering::Relaxed));
    put(b"blk_flush_req", BLK_FLUSH_REQ.load(Ordering::Relaxed));
    put(b"blk_read_bytes", BLK_READ_BYTES.load(Ordering::Relaxed));
    put(b"blk_write_bytes", BLK_WRITE_BYTES.load(Ordering::Relaxed));
    put(b"blk_wait_ns", BLK_WAIT_NS.load(Ordering::Relaxed));
    put(b"blk_poll_rounds", BLK_POLL_ROUNDS.load(Ordering::Relaxed));
    put(b"blk_hlts", BLK_HLTS.load(Ordering::Relaxed));
    put(b"tlb_shootdown", TLB_SHOOTDOWN.load(Ordering::Relaxed));
    put(b"console_bytes", CONSOLE_BYTES.load(Ordering::Relaxed));
    put(b"serial_bytes", SERIAL_BYTES.load(Ordering::Relaxed));
    put(b"getdents_ns",GETDENTS_NS.load(Ordering::Relaxed));
    put(b"resched_yields",RESCHED_YIELDS.load(Ordering::Relaxed));
    put(b"runq_yields",RUNQ_YIELDS.load(Ordering::Relaxed));
    put(b"tsc_hz",crate::time::tsc_hz());
    put(b"cache_hits", CACHE_HITS.load(Ordering::Relaxed));
    put(b"cache_misses", CACHE_MISSES.load(Ordering::Relaxed));
    put(b"path_cache_hits", PATH_CACHE_HITS.load(Ordering::Relaxed));
    put(b"path_cache_misses", PATH_CACHE_MISSES.load(Ordering::Relaxed));
    let (ctx, ipi_sent, ipi_recv, ticks, idle, hlts, runq) = crate::task::counter_sums();
    put(b"ctx_switches", ctx);
    put(b"ipi_sent", ipi_sent);
    put(b"ipi_recv", ipi_recv);
    put(b"timer_ticks", ticks);
    put(b"idle_loops", idle);
    put(b"hlts", hlts);
    put(b"runq_len", runq);
    put(b"runq_candidate_pid",crate::task::runqueue_candidate_pid() as u64);
    put(b"runq_yield_current_pid",crate::task::runqueue_yield_current_pid() as u64);
    s
}
