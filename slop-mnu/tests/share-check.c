/* Discriminator: parent owns a memfd MAP_SHARED mapping + stack canaries;
 * forks a child that writes the inherited shared mapping (and churns its
 * own anon memory), then exits; parent verifies its stack, shared data,
 * and waitpid. No sockets, no SCM_RIGHTS. Isolates "fork + inherited
 * shared memfd write" from fd-passing. Prints SHARE_OK on success. */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/mman.h>
#include <sys/types.h>
#include <sys/wait.h>
#define NLOOPS 1000
#define BIG (256u*1024u)
static volatile unsigned g_canary;
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("share: start loops=%d big=%u\n", NLOOPS, BIG);
    for (int it = 0; it < NLOOPS; it++) {
        volatile unsigned s0 = 0xa5a50000u ^ (unsigned)it;
        volatile unsigned s1 = 0x5a5a0000u | (unsigned)it;
        g_canary = 0x13570000u ^ (unsigned)it;
        unsigned *hp = (unsigned *)malloc(64 * sizeof(unsigned));
        if (!hp) return 1;
        for (int k = 0; k < 64; k++) hp[k] = 0xC0FFEEu ^ (unsigned)it ^ (unsigned)k;
        int mfd = memfd_create("share", MFD_CLOEXEC);
        if (mfd < 0) { printf("share: FAIL memfd %d\n", errno); return 1; }
        if (ftruncate(mfd, BIG) != 0) { printf("share: FAIL trunc %d\n", errno); return 1; }
        unsigned char *pm = mmap(NULL, BIG, PROT_READ | PROT_WRITE, MAP_SHARED, mfd, 0);
        if (pm == MAP_FAILED) { printf("share: FAIL mmap %d\n", errno); return 1; }
        for (unsigned i = 0; i < BIG; i += 4096) pm[i] = (unsigned char)(i ^ it);
        pid_t c = fork();
        if (c < 0) { printf("share: FAIL fork %d\n", errno); return 1; }
        if (c == 0) {
            /* write the inherited shared mapping (child's COW VMA points at
               the same memfd frames), plus churn own anon memory */
            for (unsigned i = 0; i < BIG; i += 4096) pm[i] ^= 0x5a;
            unsigned char *a = mmap(NULL, BIG, PROT_READ | PROT_WRITE,
                                    MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
            if (a != MAP_FAILED) {
                for (unsigned i = 0; i < BIG; i += 4096) a[i] = (unsigned char)(i ^ it);
                munmap(a, BIG);
            }
            _exit(0);
        }
        volatile pid_t v_fork = c;
        volatile pid_t v_arg = c;
        int st = 0;
        pid_t w = waitpid((pid_t)v_arg, &st, 0);
        volatile pid_t v_ret = w;
        if (w != c || !WIFEXITED(st) || WEXITSTATUS(st) != 0) {
            printf("share: FAIL wait it=%d fork=%d arg=%d ret=%d st=%d\n",
                   it, (int)v_fork, (int)v_arg, (int)v_ret, st);
            return 1;
        }
        if (s0 != (0xa5a50000u ^ (unsigned)it) || s1 != (0x5a5a0000u | (unsigned)it)) {
            printf("share: FAIL stack it=%d s0=%x s1=%x\n", it, s0, s1);
            return 1;
        }
        if (g_canary != (0x13570000u ^ (unsigned)it)) {
            printf("share: FAIL glob it=%d g=%x\n", it, g_canary);
            return 1;
        }
        for (int k = 0; k < 64; k++) {
            unsigned want = 0xC0FFEEu ^ (unsigned)it ^ (unsigned)k;
            if (hp[k] != want) { printf("share: FAIL heap it=%d k=%d got=%x want=%x\n", it, k, hp[k], want); return 1; }
        }
        /* child's shared writes must be visible to the parent */
        for (unsigned i = 0; i < BIG; i += 4096) {
            unsigned char want = (unsigned char)((i ^ it) ^ 0x5a);
            if (pm[i] != want) { printf("share: FAIL vis it=%d i=%u got=%x want=%x\n", it, i, pm[i], want); return 1; }
        }
        if (munmap(pm, BIG) != 0 || close(mfd) != 0) { printf("share: FAIL cleanup %d\n", errno); return 1; }
        free(hp);
        if ((it % 100) == 0) printf("share: progress %d\n", it);
    }
    printf("SHARE_OK\n");
    return 0;
}
