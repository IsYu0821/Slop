/* Minimal SHM/fd lifetime repro (no libwayland): AF_UNIX + SCM_RIGHTS +
 * memfd + MAP_SHARED mmap across fork, with sender-first exit, fd-close-
 * then-access, disconnect with queued fd, and fork-shared visibility.
 * Prints SHMFD_OK on success. */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/socket.h>
#include <sys/types.h>
#include <sys/wait.h>

#define SHMFD_SIZE (256u * 256u * 4u)
/* 1000 iterations: covers the VMA-merge bug (fails at iteration 0
   without the fix: pooled SHM views merged into one VMA), the
   memfd-leak (would exhaust MAX_NODES=512 inodes around iteration
   400 without free-on-last-close), and a former waitpid stale-PID
   failure around iteration 827 that turned out to be the same VMA
   frame-reuse corruption (fixed by the same VMA merge fix). */
#define NLOOPS 1000

static int fails;
#define CHECK(cond, msg) do { \
    if (!(cond)) { printf("shmfd: FAIL %s errno=%d\n", msg, errno); fails++; } \
} while (0)

static int count_fds(void) {
    int n = 0;
    for (int fd = 0; fd < 1024; fd++)
        if (fcntl(fd, F_GETFD) >= 0) n++;
    return n;
}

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

static int recv_fd_flags(int sock, int flags, int *got_trunc) {
    char dummy = 0;
    struct iovec iov = { .iov_base = &dummy, .iov_len = 1 };
    char cbuf[CMSG_SPACE(sizeof(int))];
    struct msghdr m;
    memset(&m, 0, sizeof m);
    m.msg_iov = &iov; m.msg_iovlen = 1;
    m.msg_control = cbuf; m.msg_controllen = sizeof cbuf;
    ssize_t n = recvmsg(sock, &m, flags);
    if (n != 1) return -1000 - (int)n;
    if (got_trunc) *got_trunc = (m.msg_flags & MSG_CTRUNC) != 0;
    struct cmsghdr *c = CMSG_FIRSTHDR(&m);
    if (!c || c->cmsg_level != SOL_SOCKET || c->cmsg_type != SCM_RIGHTS)
        return -2000;
    int fd = -1;
    memcpy(&fd, CMSG_DATA(c), sizeof(int));
    return fd;
}

static void fill_pat(unsigned char *p, unsigned seed) {
    unsigned x = seed ^ 0x9e3779b9u;
    for (unsigned i = 0; i < SHMFD_SIZE; i++) {
        x = x * 1103515245u + 12345u;
        p[i] = (unsigned char)((x >> 16) ^ i ^ seed);
    }
}

static int check_pat(unsigned char *p, unsigned seed) {
    unsigned x = seed ^ 0x9e3779b9u;
    for (unsigned i = 0; i < SHMFD_SIZE; i++) {
        unsigned char want;
        x = x * 1103515245u + 12345u;
        want = (unsigned char)((x >> 16) ^ i ^ seed);
        if (p[i] != want) {
            printf("shmfd: FAIL pat off=%u got=%02x want=%02x seed=%u\n",
                   i, p[i], want, seed);
            return -1;
        }
    }
    return 0;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("shmfd: start size=%u loops=%d\n", SHMFD_SIZE, NLOOPS);
    int f0 = count_fds();

    for (int it = 0; it < NLOOPS; it++) {
        unsigned seed = 0x1000u + (unsigned)it;
        int sp[2];
        if (socketpair(AF_UNIX, SOCK_STREAM, 0, sp)) {
            printf("shmfd: FAIL pair %d\n", errno);
            return 1;
        }
        int mfd = memfd_create("shmfd-test", MFD_CLOEXEC);
        if (mfd < 0) { printf("shmfd: FAIL memfd %d\n", errno); return 1; }
        if (ftruncate(mfd, SHMFD_SIZE) != 0) {
            printf("shmfd: FAIL trunc %d\n", errno);
            return 1;
        }
        unsigned char *pm = mmap(NULL, SHMFD_SIZE, PROT_READ | PROT_WRITE,
                                  MAP_SHARED, mfd, 0);
        if (pm == MAP_FAILED) { printf("shmfd: FAIL mmap %d\n", errno); return 1; }
        fill_pat(pm, seed);

        pid_t c = fork();
        if (c < 0) { printf("shmfd: FAIL fork %d\n", errno); return 1; }
        if (c == 0) {
            /* child = sender: pass fd, then exit immediately
               (sender-first exit; receiver must still map/use it). */
            close(sp[1]);
            if (send_fd(sp[0], mfd) != 0) _exit(11);
            close(sp[0]);
            _exit(0);
        }
        close(sp[0]);
        int flags = (it & 1) ? MSG_CMSG_CLOEXEC : 0;
        int trunc = 0;
        int got = recv_fd_flags(sp[1], flags, &trunc);
        if (got < 0) {
            printf("shmfd: FAIL recv it=%d got=%d errno=%d\n", it, got, errno);
            return 1;
        }
        { int vf = fcntl(got, F_GETFD); if (vf < 0) { printf("shmfd: FAIL recv-fd-invalid it=%d got=%d errno=%d\n", it, got, errno); return 1; } }
        if (trunc) { printf("shmfd: FAIL trunc it=%d\n", it); return 1; }
        if (flags) {
            int fl = fcntl(got, F_GETFD);
            if (!(fl & FD_CLOEXEC)) { printf("shmfd: FAIL cloexec it=%d\n", it); return 1; }
        }
        int st = 0;
        if (waitpid(c, &st, 0) != c || !WIFEXITED(st) || WEXITSTATUS(st) != 0) {
            printf("shmfd: FAIL child it=%d st=%d\n", it, st);
            return 1;
        }
        { int vf = fcntl(got, F_GETFD); if (vf < 0) { printf("shmfd: FAIL postwait-fd-invalid it=%d got=%d errno=%d\n", it, got, errno); return 1; } }
        /* sender is gone; mapping must still be valid. */
        unsigned char *rm = mmap(NULL, SHMFD_SIZE, PROT_READ | PROT_WRITE,
                                 MAP_SHARED, got, 0);
        if (rm == MAP_FAILED) {
            printf("shmfd: FAIL rmap it=%d got=%d errno=%d\n", it, got, errno);
            for (int f = 0; f < 12; f++) {
                struct stat stb;
                int sr = fstat(f, &stb);
                if (sr == 0) printf("shmfd: fdump it=%d fd=%d ino=%lu mode=%o size=%ld\n",
                    it, f, (unsigned long)stb.st_ino, (unsigned)stb.st_mode, (long)stb.st_size);
                else printf("shmfd: fdump it=%d fd=%d closed errno=%d\n", it, f, errno);
            }
            return 1;
        }
        if (check_pat(rm, seed)) return 1;
        /* fork-shared visibility: child writes via inherited mapping. */
        pid_t c2 = fork();
        if (c2 < 0) { printf("shmfd: FAIL fork2 %d\n", errno); return 1; }
        if (c2 == 0) {
            for (unsigned i = 0; i < SHMFD_SIZE; i++) rm[i] ^= 0x5a;
            _exit(0);
        }
        {
            pid_t w = waitpid(c2, &st, 0);
            if (w != c2 || !WIFEXITED(st) || WEXITSTATUS(st) != 0) {
                printf("shmfd: FAIL child2 it=%d\n", it);
                return 1;
            }
        }
        for (unsigned i = 0; i < SHMFD_SIZE; i++) rm[i] ^= 0x5a;
        if (check_pat(rm, seed)) return 1;
        /* receiver closes fd first, mapping must stay usable. */
        if (close(got) != 0) { printf("shmfd: FAIL close-got %d\n", errno); return 1; }
        fill_pat(rm, seed + 1);
        if (check_pat(rm, seed + 1)) return 1;
        /* sender closes its fd; receiver mapping must stay usable. */
        if (close(mfd) != 0) { printf("shmfd: FAIL close-mfd %d\n", errno); return 1; }
        if (check_pat(rm, seed + 1)) return 1;
        if (munmap(rm, SHMFD_SIZE) != 0) { printf("shmfd: FAIL unmap-r %d\n", errno); return 1; }
        if (munmap(pm, SHMFD_SIZE) != 0) { printf("shmfd: FAIL unmap-p %d\n", errno); return 1; }
        close(sp[1]);
        if ((it % 100) == 0) printf("shmfd: progress %d\n", it);
    }
    /* queued-fd-abandoned: sender passes fd and closes without receiver
       reading; receiver then closes without reading (kernel must drop). */
    int f1 = count_fds();
    for (int k = 0; k < 600; k++) {
        int sp[2];
        if (socketpair(AF_UNIX, SOCK_STREAM, 0, sp)) return 1;
        int mfd = memfd_create("shmfd-ab", MFD_CLOEXEC);
        if (mfd < 0) return 1;
        if (ftruncate(mfd, 4096) != 0) return 1;
        if (send_fd(sp[0], mfd) != 0) return 1;
        close(mfd);
        close(sp[0]);
        close(sp[1]);
    }
    /* memfd lifecycle stress (no mappings/forks): 600 create/close
       cycles must not exhaust the inode table (would fail at ~400
       without free-on-last-close). Directly verifies the leak fix. */
    for (int k = 0; k < 600; k++) {
        int mf = memfd_create("shmfd-life", MFD_CLOEXEC);
        if (mf < 0) { printf("shmfd: FAIL life create k=%d errno=%d\n", k, errno); fails++; break; }
        if (ftruncate(mf, 4096) != 0) { printf("shmfd: FAIL life trunc %d\n", errno); fails++; break; }
        if (close(mf) != 0) { printf("shmfd: FAIL life close %d\n", errno); fails++; break; }
    }
    if (fails == 0) printf("shmfd: lifecycle ok\n");
    int f2 = count_fds();
    printf("shmfd: fds start=%d mid=%d end=%d\n", f0, f1, f2);
    if (f1 != f0 || f2 != f0) {
        printf("shmfd: FAIL fd leak\n");
        fails++;
    }
    if (fails == 0)
        printf("SHMFD_OK\n");
    else
        printf("shmfd: %d failures\n", fails);
    return fails != 0;
}
