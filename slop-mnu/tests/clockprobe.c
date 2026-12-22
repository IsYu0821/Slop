/* Clock probe: prints CLOCK_MONOTONIC (nanoseconds) once per 100ms for
 * ~8 minutes of guest time, then exits. Used to detect a frozen vDSO
 * clock or a lost timer tick in the guest. */
#include <stdio.h>
#include <time.h>

int main(void) {
    struct timespec req = { .tv_sec = 0, .tv_nsec = 100000000 }; /* 100ms */
    long long t0_ns = -1;
    for (int i = 0; i < 4800; i++) {
        struct timespec ts;
        if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) { perror("clock_gettime"); return 1; }
        long long now = (long long)ts.tv_sec * 1000000000LL + ts.tv_nsec;
        if (t0_ns < 0) t0_ns = now;
        if (i % 20 == 0) {
            printf("CLOCKPROBE t=%lld.%03lld ms\n", (now - t0_ns) / 1000000, (now - t0_ns) % 1000000);
            fflush(stdout);
        }
        nanosleep(&req, NULL);
    }
    printf("CLOCKPROBE_DONE\n");
    return 0;
}
