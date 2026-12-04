/* COW isolation check: private stack/heap must not leak across fork.
 * Parent sets canaries, forks; child corrupts its copies + touches stack
 * deeply; parent verifies its own copies unchanged, then reaps by exact pid.
 * Prints COW_OK on success. */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <unistd.h>
#include <sys/types.h>
#include <sys/wait.h>
#define NLOOPS 1000
static void __attribute__((noinline)) child_touch(volatile unsigned *p, unsigned seed) {
    volatile char buf[2048];
    for (int i = 0; i < 2048; i++) buf[i] = (char)(seed + i);
    unsigned s = 0;
    for (int i = 0; i < 2048; i++) s += (unsigned char)buf[i];
    *p = seed ^ s ^ 0xdeadbeefu;
}
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("cow: start loops=%d\n", NLOOPS);
    for (int it = 0; it < NLOOPS; it++) {
        volatile unsigned canary = 0x12340000u | (unsigned)it;
        volatile unsigned heapv = 0x56780000u | (unsigned)it;
        unsigned *hp = (unsigned *)malloc(sizeof *hp);
        if (!hp) { printf("cow: FAIL nomem it=%d\n", it); return 1; }
        *hp = heapv;
        pid_t c = fork();
        if (c < 0) { printf("cow: FAIL fork it=%d errno=%d\n", it, errno); return 1; }
        if (c == 0) {
            canary = 0xdead0000u | (unsigned)it;
            *hp = 0xbeef0000u | (unsigned)it;
            child_touch((volatile unsigned *)hp, (unsigned)it);
            _exit(7);
        }
        if (canary != (0x12340000u | (unsigned)it)) {
            printf("cow: FAIL stack it=%d got=%x\n", it, canary);
            return 1;
        }
        if (*hp != heapv) {
            printf("cow: FAIL heap it=%d got=%x want=%x\n", it, *hp, heapv);
            return 1;
        }
        int st = 0;
        pid_t w = waitpid(c, &st, 0);
        if (w != c) { printf("cow: FAIL wait it=%d c=%d w=%d errno=%d\n", it, (int)c, (int)w, errno); return 1; }
        if (!WIFEXITED(st) || WEXITSTATUS(st) != 7) { printf("cow: FAIL status it=%d st=%d\n", it, st); return 1; }
        if (canary != (0x12340000u | (unsigned)it) || *hp != heapv) {
            printf("cow: FAIL postwait it=%d\n", it);
            return 1;
        }
        free(hp);
        if ((it % 500) == 0) printf("cow: progress %d\n", it);
    }
    printf("COW_OK\n");
    return 0;
}
