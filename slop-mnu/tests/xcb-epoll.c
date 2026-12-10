/* Slop epoll smoke: does epoll_wait see socket data? */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <sys/socket.h>
#include <sys/epoll.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int sp[2];
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, sp) != 0) { printf("sp fail\n"); return 9; }
    int efd = epoll_create1(0);
    printf("t1 epoll=%d e=%d\n", efd, errno);
    if (efd < 0) return 1;
    struct epoll_event ev = { .events = EPOLLIN, .data.fd = sp[0] };
    int cr = epoll_ctl(efd, EPOLL_CTL_ADD, sp[0], &ev);
    printf("t2 ctl=%d e=%d\n", cr, errno);
    write(sp[1], "X", 1);
    struct epoll_event out[4];
    printf("t3 wait (expect 1)\n");
    int n = epoll_wait(efd, out, 4, 3000);
    printf("t4 wait=%d e=%d %s\n", n, errno, n == 1 ? "EPOLL_OK" : "EPOLL_BROKEN");
    return 0;
}
