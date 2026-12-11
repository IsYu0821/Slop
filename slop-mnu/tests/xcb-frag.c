/* Fragmented Setup: 12 one-byte writes. If server answers, Slop
   coalesces correctly; if hang, Slop loses fragmented data. */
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
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd < 0) return 9;
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    snprintf(a.sun_path, sizeof a.sun_path, "/tmp/.X11-unix/X0");
    if (connect(fd, (struct sockaddr *)&a, sizeof a) != 0) { printf("connect fail\n"); return 9; }
    unsigned char setup[12] = {'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    for (int i = 0; i < 12; i++) {
        if (write(fd, setup + i, 1) != 1) { printf("write fail at %d\n", i); return 9; }
    }
    printf("sent 12x1\n");
    struct pollfd pfd = { .fd = fd, .events = POLLIN };
    int pr = poll(&pfd, 1, 8000);
    printf("poll=%d\n", pr);
    if (pr == 1) {
        unsigned char rep[8];
        ssize_t r = read(fd, rep, 8);
        printf("read=%d st=%d %s\n", (int)r, r >= 1 ? rep[0] : -1,
            (r >= 8 && rep[0] == 1) ? "FRAG_OK" : "FRAG_BROKEN");
        return (r >= 8 && rep[0] == 1) ? 0 : 1;
    }
    printf("FRAG_TIMEOUT\n");
    return 2;
}
