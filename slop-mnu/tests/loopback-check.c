/* Minimal fd-passing + mmap, NO fork: socketpair loopback send/recv fd,
 * mmap received fd, verify, close, repeat. Isolates install/mmap from
 * fork/exit concurrency. Prints LOOPBACK_OK on success. */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <errno.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/wait.h>
#define SZ 65536
#define NLOOPS 2000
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
static int count_fds(void) {
    int n = 0;
    for (int fd = 0; fd < 1024; fd++)
        if (fcntl(fd, F_GETFD) >= 0) n++;
    return n;
}
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("loopback: start loops=%d\n", NLOOPS);
    int f0 = count_fds();
    for (int it = 0; it < NLOOPS; it++) {
        int sp[2];
        if (socketpair(AF_UNIX, SOCK_STREAM, 0, sp)) { printf("loopback: FAIL pair %d\n", errno); return 1; }
        int mfd = memfd_create("loopback", MFD_CLOEXEC);
        if (mfd < 0) { printf("loopback: FAIL memfd %d\n", errno); return 1; }
        if (ftruncate(mfd, SZ) != 0) { printf("loopback: FAIL trunc %d\n", errno); return 1; }
        /* send to self via loopback (no fork, no other process). */
        if (send_fd(sp[0], mfd) != 0) { printf("loopback: FAIL send %d\n", errno); return 1; }
        int got = recv_fd(sp[1]);
        if (got < 0) { printf("loopback: FAIL recv it=%d got=%d errno=%d\n", it, got, errno); return 1; }
        unsigned char *rm = mmap(NULL, SZ, PROT_READ | PROT_WRITE, MAP_SHARED, got, 0);
        if (rm == MAP_FAILED) { printf("loopback: FAIL rmap it=%d got=%d errno=%d\n", it, got, errno); return 1; }
        rm[0] = (unsigned char)it; rm[SZ - 1] = (unsigned char)(it ^ 0xff);
        if (rm[0] != (unsigned char)it || rm[SZ - 1] != (unsigned char)(it ^ 0xff)) {
            printf("shmfd: FAIL pat it=%d\n", it);
            return 1;
        }
        if (munmap(rm, SZ) != 0) { printf("loopback: FAIL unmap %d\n", errno); return 1; }
        if (close(got) != 0) { printf("loopback: FAIL close-got %d\n", errno); return 1; }
        if (close(mfd) != 0) { printf("loopback: FAIL close-mfd %d\n", errno); return 1; }
        close(sp[0]); close(sp[1]);
        if ((it % 200) == 0) printf("loopback: progress %d\n", it);
    }
    int f1 = count_fds();
    printf("loopback: fds %d->%d\n", f0, f1);
    if (f1 != f0) { printf("loopback: FAIL fd leak %d->%d\n", f0, f1); return 1; }
    printf("LOOPBACK_OK\n");
    return 0;
}
