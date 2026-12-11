/* Minimal libxcb-pattern: nonblocking abstract connect + writev + poll(-1). */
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
int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int use_writev = !(argc > 1 && argv[1][0] == '1');
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd < 0) return 9;
    /* BLOCKING variant for bisection */
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    const char *nm = "/tmp/.X11-unix/X0";
    memcpy(a.sun_path + 1, nm, strlen(nm) + 1);
    socklen_t al = (socklen_t)(sizeof(a.sun_family) + 1 + strlen(nm));
    printf("m1 connect abstract nonblock\n");
    int cr = connect(fd, (struct sockaddr *)&a, al);
    printf("m2 connect=%d e=%d\n", cr, errno);
    if (cr != 0 && errno != EINPROGRESS) return 2;
    struct pollfd pw = { .fd = fd, .events = POLLOUT };
    int pr = poll(&pw, 1, 5000);
    printf("m3 poll-w=%d\n", pr);
    if (pr != 1) return 3;
    unsigned char s1[8] = {'l', 0, 11, 0, 0, 0, 0, 0};
    unsigned char s2[4] = {0, 0, 0, 0};
    unsigned char sall[12] = {'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    ssize_t w;
    if (use_writev) {
        struct iovec iov[2] = { { s1, 8 }, { s2, 4 } };
        w = writev(fd, iov, 2);
    } else {
        w = write(fd, sall, 12);
    }
    printf("m4 write=%d (writev=%d)\n", (int)w, use_writev);
    struct pollfd prp = { .fd = fd, .events = POLLIN };
    printf("m5 poll(-1) for reply\n");
    int pr2 = poll(&prp, 1, -1);
    printf("m6 poll=%d e=%d\n", pr2, errno);
    if (pr2 == 1) {
        unsigned char rep[8];
        ssize_t r = read(fd, rep, 8);
        printf("m7 read=%d st=%d %s\n", (int)r, r >= 1 ? rep[0] : -1, (r >= 8 && rep[0] == 1) ? "MINIMAL_OK" : "MINIMAL_BROKEN");
        return (r >= 8 && rep[0] == 1) ? 0 : 4;
    }
    printf("m6 TIMEOUT (should not happen with -1)\n");
    return 5;
}
