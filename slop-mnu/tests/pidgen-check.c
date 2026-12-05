/* PID/waitpid staged matrix (no libwayland): add one subsystem per phase
 * and stop at the first stale-pid/wrong-reap. Each phase does NITERS
 * fork+waitpid cycles with exact-pid verification. Prints PIDGEN_OK
 * only if every phase passes. */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/types.h>
#include <sys/wait.h>
#define NITERS 200
#define SZ 65536
#define CHECKW(c, it, ph) do { \
    int __st = 0; pid_t __w = waitpid((c), &__st, 0); \
    if (__w != (c)) { printf("pidgen: FAIL ph%d it=%d c=%d w=%d errno=%d\n", \
        (ph), (it), (int)(c), (int)__w, errno); return -1; } \
    if (!WIFEXITED(__st) || WEXITSTATUS(__st) != 0) { \
        printf("pidgen: FAIL status ph%d it=%d st=%d\n", (ph), (it), __st); return -1; } \
} while (0)
static int send_fd(int sock, int fd) {
    char dummy = 'F';
    struct iovec iov = { .iov_base = &dummy, .iov_len = 1 };
    char cbuf[CMSG_SPACE(sizeof(int))];
    struct msghdr m;
    memset(&m, 0, sizeof m);
    m.msg_iov = &iov; m.msg_iovlen = 1;
    m.msg_control = cbuf; m.msg_controllen = sizeof cbuf;
    struct cmsghdr *c = CMSG_FIRSTHDR(&m);
    c->cmsg_level = SOL_SOCKET; c->cmsg_type = SCM_RIGHTS;
    c->cmsg_len = CMSG_LEN(sizeof(int));
    memcpy(CMSG_DATA(c), &fd, sizeof(int));
    return sendmsg(sock, &m, 0) == 1 ? 0 : -1;
}
static int recv_fd(int sock) {
    char dummy = 0;
    struct iovec iov = { .iov_base = &dummy, .iov_len = 1 };
    char cbuf[CMSG_SPACE(sizeof(int))];
    struct msghdr m;
    memset(&m, 0, sizeof m);
    m.msg_iov = &iov; m.msg_iovlen = 1;
    m.msg_control = cbuf; m.msg_controllen = sizeof cbuf;
    if (recvmsg(sock, &m, 0) != 1) return -1000;
    struct cmsghdr *c = CMSG_FIRSTHDR(&m);
    if (!c || c->cmsg_level != SOL_SOCKET || c->cmsg_type != SCM_RIGHTS) return -2000;
    int fd = -1;
    memcpy(&fd, CMSG_DATA(c), sizeof(int));
    return fd;
}
/* phase 0: fork + waitpid only */
static int ph0(void) {
    for (int it = 0; it < NITERS; it++) {
        pid_t c = fork();
        if (c < 0) return -1;
        if (c == 0) _exit(0);
        int st = 0; pid_t w = waitpid(c, &st, 0);
        if (w != c || !WIFEXITED(st) || WEXITSTATUS(st) != 0) return -1;
    }
    return 0;
}
/* phase 1: +pipe data (no fd passing) */
static int ph1(void) {
    for (int it = 0; it < NITERS; it++) {
        int pp[2];
        if (pipe(pp)) return -1;
        pid_t c = fork();
        if (c < 0) return -1;
        if (c == 0) {
            close(pp[0]);
            char b[16]; memset(b, (char)it, sizeof b);
            if (write(pp[1], b, sizeof b) != (ssize_t)sizeof b) _exit(11);
            close(pp[1]);
            _exit(0);
        }
        close(pp[1]);
        char b[16]; int got = 0;
        while (got < 16) { int n = read(pp[0], b + got, 16 - got); if (n <= 0) break; got += n; }
        close(pp[0]);
        if (got != 16 || b[0] != (char)it) return -1;
        int st = 0; pid_t w = waitpid(c, &st, 0);
        if (w != c || !WIFEXITED(st) || WEXITSTATUS(st) != 0) return -1;
    }
    return 0;
}
/* phase 2: +AF_UNIX data (no fd passing) */
static int ph2(void) {
    for (int it = 0; it < NITERS; it++) {
        int sp[2];
        if (socketpair(AF_UNIX, SOCK_STREAM, 0, sp)) return -1;
        pid_t c = fork();
        if (c < 0) return -1;
        if (c == 0) {
            close(sp[0]);
            char b[16]; memset(b, (char)it, sizeof b);
            if (write(sp[1], b, sizeof b) != (ssize_t)sizeof b) _exit(11);
            close(sp[1]);
            _exit(0);
        }
        close(sp[1]);
        char b[16]; int got = 0;
        while (got < 16) { int n = read(sp[0], b + got, 16 - got); if (n <= 0) break; got += n; }
        close(sp[0]);
        if (got != 16 || b[0] != (char)it) return -1;
        int st = 0; pid_t w = waitpid(c, &st, 0);
        if (w != c || !WIFEXITED(st) || WEXITSTATUS(st) != 0) return -1;
    }
    return 0;
}
/* phase 3: +memfd create/ftruncate/close (no mmap, no passing) */
static int ph3(void) {
    for (int it = 0; it < NITERS; it++) {
        int mfd = memfd_create("pidgen", MFD_CLOEXEC);
        if (mfd < 0) return -1;
        if (ftruncate(mfd, SZ) != 0) { close(mfd); return -1; }
        if (close(mfd) != 0) return -1;
        pid_t c = fork();
        if (c < 0) return -1;
        if (c == 0) _exit(0);
        int st = 0; pid_t w = waitpid(c, &st, 0);
        if (w != c || !WIFEXITED(st) || WEXITSTATUS(st) != 0) return -1;
    }
    return 0;
}
/* phase 4: +mmap/munmap memfd (no passing, no sharing check) */
static int ph4(void) {
    for (int it = 0; it < NITERS; it++) {
        int mfd = memfd_create("pidgen", MFD_CLOEXEC);
        if (mfd < 0) return -1;
        if (ftruncate(mfd, SZ) != 0) { close(mfd); return -1; }
        unsigned char *m = mmap(NULL, SZ, PROT_READ | PROT_WRITE, MAP_SHARED, mfd, 0);
        if (m == MAP_FAILED) { close(mfd); return -1; }
        m[0] = (unsigned char)it; m[SZ - 1] = (unsigned char)(it ^ 0xff);
        if (munmap(m, SZ) != 0) { close(mfd); return -1; }
        if (close(mfd) != 0) return -1;
        pid_t c = fork();
        if (c < 0) return -1;
        if (c == 0) _exit(0);
        int st = 0; pid_t w = waitpid(c, &st, 0);
        if (w != c || !WIFEXITED(st) || WEXITSTATUS(st) != 0) return -1;
    }
    return 0;
}
/* phase 5: +SCM_RIGHTS passing a pipe fd (no memfd) */
static int ph5(void) {
    for (int it = 0; it < NITERS; it++) {
        int sp[2], pp[2];
        if (socketpair(AF_UNIX, SOCK_STREAM, 0, sp)) return -1;
        if (pipe(pp)) return -1;
        pid_t c = fork();
        if (c < 0) return -1;
        if (c == 0) {
            close(sp[0]); close(pp[1]);
            if (send_fd(sp[1], pp[0]) != 0) _exit(11);
            close(pp[0]);
            close(sp[1]);
            _exit(0);
        }
        close(sp[1]); close(pp[0]); close(pp[1]);
        int got = recv_fd(sp[0]);
        close(sp[0]);
        if (got < 0) return -1;
        close(got);
        int st = 0; pid_t w = waitpid(c, &st, 0);
        if (w != c || !WIFEXITED(st) || WEXITSTATUS(st) != 0) return -1;
    }
    return 0;
}
/* phase 6: +SCM_RIGHTS passing memfd (no mmap of it) */
static int ph6(void) {
    for (int it = 0; it < NITERS; it++) {
        int sp[2];
        if (socketpair(AF_UNIX, SOCK_STREAM, 0, sp)) return -1;
        int mfd = memfd_create("pidgen", MFD_CLOEXEC);
        if (mfd < 0) return -1;
        if (ftruncate(mfd, SZ) != 0) { close(mfd); return -1; }
        pid_t c = fork();
        if (c < 0) return -1;
        if (c == 0) {
            close(sp[0]);
            if (send_fd(sp[1], mfd) != 0) _exit(11);
            close(sp[1]);
            _exit(0);
        }
        close(sp[1]);
        int got = recv_fd(sp[0]);
        close(sp[0]);
        if (got < 0) { close(mfd); return -1; }
        close(got);
        if (close(mfd) != 0) return -1;
        int st = 0; pid_t w = waitpid(c, &st, 0);
        if (w != c || !WIFEXITED(st) || WEXITSTATUS(st) != 0) return -1;
    }
    return 0;
}
/* phase 7: +mmap received fd (sender-first exit), verify, unmap */
static int ph7(void) {
    for (int it = 0; it < NITERS; it++) {
        int sp[2];
        if (socketpair(AF_UNIX, SOCK_STREAM, 0, sp)) return -1;
        int mfd = memfd_create("pidgen", MFD_CLOEXEC);
        if (mfd < 0) return -1;
        if (ftruncate(mfd, SZ) != 0) { close(mfd); return -1; }
        unsigned char *pm = mmap(NULL, SZ, PROT_READ | PROT_WRITE, MAP_SHARED, mfd, 0);
        if (pm == MAP_FAILED) { close(mfd); return -1; }
        for (unsigned i = 0; i < SZ; i++) pm[i] = (unsigned char)(i & 0xff);
        pid_t c = fork();
        if (c < 0) return -1;
        if (c == 0) {
            close(sp[0]);
            if (send_fd(sp[1], mfd) != 0) _exit(11);
            close(sp[1]);
            _exit(0);
        }
        close(sp[1]);
        int got = recv_fd(sp[0]);
        close(sp[0]);
        if (got < 0) return -1;
        int st = 0; pid_t w = waitpid(c, &st, 0);
        if (w != c || !WIFEXITED(st) || WEXITSTATUS(st) != 0) return -1;
        unsigned char *rm = mmap(NULL, SZ, PROT_READ | PROT_WRITE, MAP_SHARED, got, 0);
        if (rm == MAP_FAILED) return -1;
        for (unsigned i = 0; i < SZ; i += 4096) {
            if (rm[i] != (unsigned char)(i & 0xff)) return -1;
        }
        if (munmap(rm, SZ) != 0) return -1;
        if (close(got) != 0) return -1;
        if (munmap(pm, SZ) != 0) return -1;
        if (close(mfd) != 0) return -1;
    }
    return 0;
}
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("pidgen: start phases=8 iters=%d\n", NITERS);
    static int (*ph[])(void) = { ph0, ph1, ph2, ph3, ph4, ph5, ph6, ph7 };
    for (int p = 0; p < 8; p++) {
        printf("pidgen: phase %d start\n", p);
        if (ph[p]() != 0) { printf("pidgen: FAIL phase %d\n", p); return 1; }
        printf("pidgen: phase %d ok\n", p);
    }
    printf("PIDGEN_OK\n");
    return 0;
}
