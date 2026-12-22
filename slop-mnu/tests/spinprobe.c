/* Spin probe: busy CPU loop (no sleep) reading CLOCK_MONOTONIC and raw
 * rdtsc periodically, printing both. Distinguishes "vDSO clock froze"
 * from "CPU stopped taking timer interrupts / starved". */
#include <stdio.h>
#include <time.h>
#include <stdint.h>
#include <x86intrin.h>

static inline uint64_t rd(void) { unsigned aux; return __builtin_ia32_rdtscp(&aux); }

int main(void) {
    uint64_t t0 = rd();
    struct timespec ts0;
    clock_gettime(CLOCK_MONOTONIC, &ts0);
    long long m0 = (long long)ts0.tv_sec * 1000000000LL + ts0.tv_nsec;
    uint64_t last = t0; long long last_m = m0, iters = 0;
    for (;;) {
        for (int i = 0; i < 20000000; i++) { iters += 13; iters ^= iters << 7; iters ^= iters >> 9; }
        uint64_t now = rd();
        struct timespec ts;
        clock_gettime(CLOCK_MONOTONIC, &ts);
        long long m = (long long)ts.tv_sec * 1000000000LL + ts.tv_nsec;
        /* print only if changed meaningfully to keep the log small */
        if (m != last_m) {
            printf("SPINPROBE iters=%lld tsc_delta=%llu mono_ns=%lld mono_delta=%lld\n",
                   (long long)(iters & 0xffffff), (unsigned long long)(now - t0),
                   m - m0, m - last_m);
            fflush(stdout);
            last = now; last_m = m;
        }
        if (m - m0 > 400000000000LL) { printf("SPINPROBE_DONE\n"); return 0; }
    }
}
