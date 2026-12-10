/* Infinite poll wakeup: data arrives AFTER poll starts. Must return. */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <poll.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int sp[2];
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, sp) != 0) { printf("sp fail\n"); return 9; }
    pid_t t = fork();
    if (t == 0) {
        usleep(500000);
        write(sp[1], "X", 1);
        _exit(0);
    }
    struct pollfd pfd = { .fd = sp[0], .events = POLLIN };
    printf("t1 poll(-1), data arrives in 0.5s\n");
    int r = poll(&pfd, 1, -1);
    printf("t2 poll=%d e=%d rev=0x%x %s\n", r, errno, r > 0 ? (unsigned)pfd.revents : 0,
        (r == 1) ? "WAKEUP_OK" : "WAKEUP_BROKEN");
    int st = 0;
    waitpid(t, &st, 0);
    return 0;
}
