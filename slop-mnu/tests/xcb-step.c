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
    /* A: abstract + BLOCKING + read (no poll). If this hangs, abstract
       data path is broken. If it works, the bug is poll+nonblocking. */
    printf("s1 abstract blocking read\n");
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    const char *nm = "/tmp/.X11-unix/X0";
    size_t nl = strlen(nm);
    memcpy(a.sun_path + 1, nm, nl);
    socklen_t alen = (socklen_t)(sizeof(a.sun_family) + 1 + nl);
    if (connect(fd, (struct sockaddr *)&a, alen) != 0) { printf("s2 connect fail\n"); return 2; }
    printf("s2 connected, write setup\n");
    unsigned char setup[12] = {'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    /* blocking write with 2s alarm guard via poll-first (blocking poll tests poll too) */
    struct pollfd pfd = { .fd = fd, .events = POLLIN };
    int pr = poll(&pfd, 1, 1000);
    printf("s3 pre-poll=%d (expect 0, no data yet)\n", pr);
    ssize_t w = write(fd, setup, 12);
    printf("s4 write=%d\n", (int)w);
    unsigned char rep[8];
    ssize_t r = read(fd, rep, 8);
    printf("s5 read=%d st=%d %s\n", (int)r, r >= 1 ? rep[0] : -1, (r >= 8 && rep[0] == 1) ? "ABSTRACT_BLOCK_OK" : "ABSTRACT_BLOCK_FAIL");
    return 0;
}
