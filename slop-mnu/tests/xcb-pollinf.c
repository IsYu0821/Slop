/* Does poll(-1) wake on data? vs poll(finite). */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <poll.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int sp[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sp) != 0) { printf("sp fail\n"); return 9; }
    /* data already waiting, then infinite poll must return instantly */
    ssize_t wn = write(sp[1], "X", 1);
    printf("t0 write=%d e=%d\n", (int)wn, errno);
    struct pollfd pfd = { .fd = sp[0], .events = POLLIN };
    printf("t1 poll(-1) with data waiting\n");
    int r = poll(&pfd, 1, -1);
    printf("t2 poll(-1)=%d e=%d rev=0x%x %s\n", r, errno, r > 0 ? (unsigned)pfd.revents : 0,
        (r == 1) ? "INFINITE_OK" : "INFINITE_BROKEN");
    return 0;
}
