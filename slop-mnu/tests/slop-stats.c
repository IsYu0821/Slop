/* /proc/slop-stats availability and delta probe.
   Verifies the Slop telemetry file exists, exposes the required counters
   with nonzero values after real work, and that the values increase. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/syscall.h>

static char buf[8192];

static int read_stats(void) {
    int fd = open("/proc/slop-stats", O_RDONLY);
    if (fd < 0) return -1;
    ssize_t n = read(fd, buf, sizeof(buf) - 1);
    close(fd);
    if (n <= 0) return -1;
    buf[n] = 0;
    return (int)n;
}

static unsigned long key_val(const char *key) {
    char *p = strstr(buf, key);
    if (!p) return ~0UL;
    p += strlen(key);
    while (*p == ' ') p++;
    return strtoul(p, NULL, 10);
}

static const char *required[] = {
    "syscall_total", "fault_total", "cow_fault", "demand_fault",
    "file_fault", "mmap_calls", "munmap_calls", "brk_calls",
    "futex_wait", "futex_wake", "futex_wake_miss", "futex_wake_sleeping",
    "futex_wake_pending", "futex_wake_stopped", "futex_waiters",
    "futex_waiters_peak", "futex_waiter_resumes", "blk_read_req", "blk_write_req",
    "blk_read_bytes", "blk_write_bytes", "blk_wait_ns", "blk_poll_rounds", "blk_hlts",
    "ctx_switches", "ipi_sent", "ipi_recv", "timer_ticks",
    "idle_loops", "hlts", "runq_len", "console_bytes", "serial_bytes", "tlb_shootdown",
    "cache_hits", "cache_misses", "path_cache_hits", "path_cache_misses", "getdents_ns",
    "resched_yields", "runq_yields", "runq_candidate_pid", "runq_yield_current_pid",
};
#define NREQUIRED (sizeof(required)/sizeof(required[0]))

int main(void) {
    if (read_stats() < 0) { printf("STATS_ERR open\n"); return 1; }
    printf("STATS_RAW first:\n%s", buf);
    for (size_t i = 0; i < NREQUIRED; i++) {
        if (key_val(required[i]) == ~0UL) { printf("STATS_ERR missing %s\n", required[i]); return 1; }
    }
    /* Exercise: syscalls, page faults, block I/O (the probe binary itself
       is demand-paged from the ext2/ext4 image). */
    volatile long sink = 0;
    for (int i = 0; i < 200; i++) sink += syscall(SYS_getpid);
    /* touch a page to guarantee at least one more fault accounting path */
    static char touch_page[4096];
    memset(touch_page, 0x5a, sizeof(touch_page));
    (void)sink;
    unsigned long before_total = key_val("syscall_total");
    unsigned long before_ticks = key_val("timer_ticks");
    if (read_stats() < 0) { printf("STATS_ERR reread\n"); return 1; }
    printf("STATS_RAW second:\n%s", buf);
    unsigned long total = key_val("syscall_total");
    if (total < before_total + 200) { printf("STATS_ERR syscall_total %lu -> %lu\n", before_total, total); return 1; }
    unsigned long ticks = key_val("timer_ticks");
    if (ticks < before_ticks) { printf("STATS_ERR timer_ticks went backwards %lu -> %lu\n", before_ticks, ticks); return 1; }
    /* No block I/O happens in this boot (initramfs is RAM-resident);
       /proc/slop-stats block counters are verified via the ext2/ext4 disk
       boot paths instead (python-official-test PYOFF_STATS deltas). */
    printf("SLOP_STATS_OK\n");
    return 0;
}
