/* Generic callee-saved register ABI stress (not Wayland specific).
 * Holds random patterns in RBX/R12/R13/R14/R15 (SysV AMD64 callee-saved)
 * across high-frequency signal delivery, blocking syscalls (nanosleep,
 * waitpid), sched_yield, and multithreaded context switches, then verifies
 * they are unchanged. Catches context-switch / signal-frame / syscall-return
 * corruption of callee-saved registers used by shared-library callbacks.
 * Prints ABI_STRESS_OK on success. */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <unistd.h>
#include <signal.h>
#include <time.h>
#include <pthread.h>
#include <sched.h>
#include <sys/time.h>
#include <sys/types.h>
#include <sys/wait.h>

static volatile sig_atomic_t g_sig;
static void on_sig(int s) { (void)s; g_sig++; }

#define P0 0x1122334455667788UL
#define P1 0x99aabbccddeeff00UL
#define P2 0x0f0f0f0f0f0f0f0fUL
#define P3 0xf0f0f0f0f0f0f0f0UL
#define P4 0xdead0000beef0000UL

#define EXP_A(i) (P0 ^ (unsigned long)(i))
#define EXP_B(i) (P1 + (unsigned long)(i))
#define EXP_C(i) (P2 ^ ((unsigned long)(i) << 7))
#define EXP_D(i) (P3 + ((unsigned long)(i) >> 3))
#define EXP_E(i) (P4 ^ (unsigned long)(i) * 2654435761UL)

/* One stress iteration: hold callee-saved regs, deliver signals during a
 * blocking nanosleep, do a sched_yield and periodic fork+waitpid, verify. */
static int abi_iter(long i, const char *tag) {
    register unsigned long a asm("rbx") = EXP_A(i);
    register unsigned long b asm("r12") = EXP_B(i);
    register unsigned long c asm("r13") = EXP_C(i);
    register unsigned long d asm("r14") = EXP_D(i);
    register unsigned long e asm("r15") = EXP_E(i);
    asm volatile("" : "+r"(a), "+r"(b), "+r"(c), "+r"(d), "+r"(e));

    struct timespec ts; ts.tv_sec = 0; ts.tv_nsec = 200000;
    nanosleep(&ts, 0);           /* sleeps; SIGALRM fires and returns */
    sched_yield();
    if ((i & 7) == 0) {
        pid_t ch = fork();
        if (ch == 0) { struct timespec t2; t2.tv_sec = 0; t2.tv_nsec = 100000; nanosleep(&t2, 0); _exit(0); }
        int stt = 0; waitpid(ch, &stt, 0);   /* blocking syscall + switch + reap */
    }
    asm volatile("" : "+r"(a), "+r"(b), "+r"(c), "+r"(d), "+r"(e));

    if (a != EXP_A(i) || b != EXP_B(i) || c != EXP_C(i) || d != EXP_D(i) || e != EXP_E(i)) {
        printf("abistress: FAIL %s i=%ld a=%lx/%lx b=%lx/%lx c=%lx/%lx d=%lx/%lx e=%lx/%lx\n",
               tag, i, a, EXP_A(i), b, EXP_B(i), c, EXP_C(i), d, EXP_D(i), e, EXP_E(i));
        return -1;
    }
    return 0;
}

struct th_arg { int iters; int id; int rc; };
static void *worker(void *p) {
    struct th_arg *t = p;
    for (int i = 0; i < t->iters; i++)
        if (abi_iter((long)i + t->id * 100003L, "thread") != 0) { t->rc = -1; return NULL; }
    t->rc = 0;
    return NULL;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int iters = argc > 1 ? atoi(argv[1]) : 8000;
    printf("abistress: start iters=%d\n", iters);

    struct sigaction sa;
    memset(&sa, 0, sizeof sa);
    sa.sa_handler = on_sig;
    sigemptyset(&sa.sa_mask);
    sa.sa_flags = SA_RESTART;
    if (sigaction(SIGALRM, &sa, NULL) != 0) { printf("abistress: FAIL sigaction\n"); return 1; }
    struct itimerval itv;
    itv.it_interval.tv_sec = 0; itv.it_interval.tv_usec = 300;
    itv.it_value = itv.it_interval;
    setitimer(ITIMER_REAL, &itv, NULL);

    for (int i = 0; i < iters; i++) {
        if (abi_iter(i, "single") != 0) return 1;
        if ((i % 2000) == 0) printf("abistress: single progress %d sig=%d\n", i, (int)g_sig);
    }

    int nth = 4;
    pthread_t th[8]; struct th_arg args[8];
    for (int k = 0; k < nth; k++) {
        args[k].iters = iters / 8; args[k].id = k; args[k].rc = -1;
        if (pthread_create(&th[k], NULL, worker, &args[k]) != 0) {
            printf("abistress: FAIL pthread_create %d errno=%d\n", k, errno); return 1;
        }
    }
    for (int k = 0; k < nth; k++) pthread_join(th[k], NULL);
    for (int k = 0; k < nth; k++)
        if (args[k].rc != 0) { printf("abistress: FAIL worker %d\n", k); return 1; }

    itv.it_interval.tv_usec = 0; itv.it_value.tv_usec = 0;
    setitimer(ITIMER_REAL, &itv, NULL);
    printf("abistress: sig=%d\n", (int)g_sig);
    printf("ABI_STRESS_OK\n");
    return 0;
}
