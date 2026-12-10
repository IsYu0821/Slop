/* Step-by-step xcb_connect mimic with progress prints. */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/uio.h>
#include <poll.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    /* writev multi-iovec correctness: 2 iovecs via socketpair, verify bytes */
    int sp[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sp) != 0) { printf("sp fail\n"); return 9; }
    const char a[] = "HELLO";
    const char b[] = "WORLD!";
    struct iovec iov[2] = { { (void *)a, 5 }, { (void *)b, 6 } };
    ssize_t w = writev(sp[0], iov, 2);
    char buf[16] = {0};
    ssize_t r = read(sp[1], buf, sizeof buf);
    printf("writev2 w=%d r=%d data=%.11s %s\n", (int)w, (int)r, buf,
        (w == 11 && r == 11 && memcmp(buf, "HELLOWORLD!", 11) == 0) ? "WRITEV_OK" : "WRITEV_BAD");
    return 0;
}
