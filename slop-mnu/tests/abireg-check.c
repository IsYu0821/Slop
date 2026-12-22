/* Callee-saved register integrity across a blocking wait4 whose child
 * runs and clobbers registers before exit. If the kernel restores the
 * parent from the wrong task's frame on context switch, the parent's
 * RBX/R12-R15 change. This is a generic Linux ABI check, not Wayland.
 * Prints ABIREG_OK on success. */
#define _GNU_SOURCE
#include <stdio.h>
#include <unistd.h>
#include <errno.h>
#include <sys/types.h>
#include <sys/wait.h>
#define NLOOPS 3000
#define MAGIC 0x1122334455667788UL
#define MAGIC2 0x99aabbccddeeff00UL
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("abireg: start loops=%d\n", NLOOPS);
    for (int it = 0; it < NLOOPS; it++) {
        register unsigned long rbxv asm("rbx") = MAGIC + (unsigned long)it;
        register unsigned long r12v asm("r12") = MAGIC2 ^ (unsigned long)it;
        register unsigned long r13v asm("r13") = 0x0f0f0f0f00000000UL | (unsigned long)it;
        asm volatile("" : "+r"(rbxv), "+r"(r12v), "+r"(r13v));
        pid_t c = fork();
        if (c < 0) { printf("abireg: FAIL fork %d\n", errno); return 1; }
        if (c == 0) {
            /* Child clobbers callee-saved registers with junk, then exits.
               A correct kernel keeps these in the child only. */
            register unsigned long b asm("rbx") = 0xdeadbeefdeadbeefUL;
            register unsigned long d asm("r13") = 0xcafebabecafebabeUL;
            unsigned long acc = 0;
            for (int k = 0; k < 5000; k++) {
                acc = acc * 6364136223846793005UL + (unsigned long)k;
                asm volatile("" : "+r"(b), "+r"(d));
                b ^= acc; d += acc ^ 0x9e37UL;
            }
            asm volatile("" : "+r"(b), "+r"(d));
            (void)acc;
            _exit(0);
        }
        int st = 0;
        pid_t w = waitpid(c, &st, 0);
        asm volatile("" : "+r"(rbxv), "+r"(r12v), "+r"(r13v));
        if (w != c || !WIFEXITED(st) || WEXITSTATUS(st) != 0) {
            printf("abireg: FAIL wait it=%d c=%d w=%d st=%d\n", it, (int)c, (int)w, st);
            return 1;
        }
        if (rbxv != (MAGIC + (unsigned long)it)) {
            printf("abireg: FAIL rbx it=%d got=%lx want=%lx\n", it, rbxv, MAGIC + (unsigned long)it);
            return 1;
        }
        if (r12v != (MAGIC2 ^ (unsigned long)it)) {
            printf("abireg: FAIL r12 it=%d got=%lx want=%lx\n", it, r12v, MAGIC2 ^ (unsigned long)it);
            return 1;
        }
        if (r13v != (0x0f0f0f0f00000000UL | (unsigned long)it)) {
            printf("abireg: FAIL r13 it=%d got=%lx want=%lx\n", it, r13v, 0x0f0f0f0f00000000UL | (unsigned long)it);
            return 1;
        }
        if ((it % 500) == 0) printf("abireg: progress %d\n", it);
    }
    printf("ABIREG_OK\n");
    return 0;
}
