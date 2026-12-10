/* Abstract vs filesystem x nonblocking poll matrix. */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <poll.h>
static int trial(const char *name, int abstract, int nonblock) {
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd < 0) return -9;
    if (nonblock) {
        int fl = fcntl(fd, F_GETFL);
        fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    }
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    const char *nm = "/tmp/.X11-unix/X0";
    socklen_t alen;
    if (abstract) {
        size_t nl = strlen(nm);
        memcpy(a.sun_path + 1, nm, nl);
        alen = (socklen_t)(sizeof(a.sun_family) + 1 + nl);
    } else {
        snprintf(a.sun_path, sizeof a.sun_path, "%s", nm);
        alen = sizeof a;
    }
    if (connect(fd, (struct sockaddr *)&a, alen) != 0) { close(fd); return -8; }
    unsigned char setup[12] = {'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    if (write(fd, setup, 12) != 12) { close(fd); return -7; }
    struct pollfd pfd = { .fd = fd, .events = POLLIN };
    int pr = poll(&pfd, 1, 8000);
    int ok = 0;
    if (pr == 1) {
        unsigned char rep[8];
        ssize_t r = read(fd, rep, 8);
        if (r >= 8 && rep[0] == 1) ok = 1;
    }
    printf("xvfb-check: matrix %s poll=%d rev=0x%x ok=%d\n", name, pr, pr > 0 ? (unsigned)pfd.revents : 0, ok);
    close(fd);
    return ok ? 0 : 1;
}
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int r1 = trial("fs+block", 0, 0);
    int r2 = trial("fs+nonblock", 0, 1);
    int r3 = trial("abs+block", 1, 0);
    int r4 = trial("abs+nonblock", 1, 1);
    printf("xvfb-check: matrix done %d %d %d %d\n", r1, r2, r3, r4);
    return 0;
}
