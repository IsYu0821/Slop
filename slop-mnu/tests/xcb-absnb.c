/* Pure-Slop abstract+nonblocking echo test (no X). */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <poll.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    unlink("/tmp/slop-abs-test");
    /* use abstract by binding with leading NUL */
    int ls = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    struct sockaddr_un la;
    memset(&la, 0, sizeof la);
    la.sun_family = AF_UNIX;
    const char *nm = "/tmp/slop-abs-test";
    memcpy(la.sun_path + 1, nm, strlen(nm));
    socklen_t alen = (socklen_t)(sizeof(la.sun_family) + 1 + strlen(nm));
    if (bind(ls, (struct sockaddr *)&la, alen) != 0) { printf("bind fail e=%d\n", errno); return 9; }
    if (listen(ls, 5) != 0) { printf("listen fail\n"); return 9; }
    pid_t srv = fork();
    if (srv == 0) {
        int c = accept(ls, NULL, NULL);
        if (c < 0) _exit(10);
        char b[16] = {0};
        ssize_t r = read(c, b, 11);
        if (r == 11 && memcmp(b, "HELLOWORLD!", 11) == 0) { write(c, "OK", 2); _exit(0); }
        _exit(1);
    }
    close(ls);
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    int fl = fcntl(fd, F_GETFL);
    fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    memcpy(a.sun_path + 1, nm, strlen(nm));
    int cr = connect(fd, (struct sockaddr *)&a, alen);
    printf("t1 connect=%d e=%d\n", cr, errno);
    if (cr != 0 && errno != EINPROGRESS) { printf("t1 connect fail\n"); return 2; }
    struct pollfd pw = { .fd = fd, .events = POLLOUT };
    int pr = poll(&pw, 1, 5000);
    printf("t2 poll-w=%d rev=0x%x\n", pr, pr > 0 ? (unsigned)pw.revents : 0);
    const char *p1 = "HELLO", *p2 = "WORLD!";
    struct iovec iov[2] = { { (void *)p1, 5 }, { (void *)p2, 6 } };
    ssize_t w = writev(fd, iov, 2);
    printf("t3 writev=%d e=%d\n", (int)w, errno);
    struct pollfd prp = { .fd = fd, .events = POLLIN };
    int pr2 = poll(&prp, 1, 5000);
    printf("t4 poll-r=%d rev=0x%x\n", pr2, pr2 > 0 ? (unsigned)prp.revents : 0);
    char rb[8] = {0};
    ssize_t rr = 0;
    if (pr2 == 1) rr = read(fd, rb, 2);
    printf("t5 read=%d data=%.2s %s\n", (int)rr, rb,
        (rr == 2 && memcmp(rb, "OK", 2) == 0) ? "ABS_NONBLOCK_OK" : "ABS_NONBLOCK_BROKEN");
    close(fd);
    int st = 0;
    waitpid(srv, &st, 0);
    printf("t6 server st=%x\n", (unsigned)st);
    return 0;
}
