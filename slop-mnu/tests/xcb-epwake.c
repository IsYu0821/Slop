/* epoll wakeup: data arrives AFTER wait starts. Must return. */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <sys/socket.h>
#include <sys/epoll.h>
#include <sys/wait.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int sp[2];
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, sp) != 0) { printf("sp fail\n"); return 9; }
    int efd = epoll_create1(0);
    if (efd < 0) { printf("epoll fail e=%d\n", errno); return 9; }
    struct epoll_event ev = { .events = EPOLLIN, .data.fd = sp[0] };
    if (epoll_ctl(efd, EPOLL_CTL_ADD, sp[0], &ev) != 0) { printf("ctl fail e=%d\n", errno); return 9; }
    pid_t t = fork();
    if (t == 0) { usleep(500000); write(sp[1], "X", 1); _exit(0); }
    printf("w1 epoll_wait(-1), data arrives in 0.5s\n");
    struct epoll_event out[4];
    int r = epoll_wait(efd, out, 4, -1);
    printf("w2 epoll_wait=%d e=%d %s\n", r, errno, r == 1 ? "WAKEUP_OK" : "WAKEUP_BROKEN");
    int st = 0;
    waitpid(t, &st, 0);
    return r == 1 ? 0 : 1;
}
