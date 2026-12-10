/* Minimal poll-timeout test on nonblocking unix socket. */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <poll.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    int fl = fcntl(fd, F_GETFL);
    fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    const char *nm = "/tmp/.X11-unix/X0";
    size_t nl = strlen(nm);
    memcpy(a.sun_path + 1, nm, nl);
    socklen_t alen = (socklen_t)(sizeof(a.sun_family) + 1 + nl);
    connect(fd, (struct sockaddr *)&a, alen);
    printf("p1 connected, poll 2s for read (expect timeout 0 or data)\n");
    struct pollfd pfd = { .fd = fd, .events = POLLIN };
    int r = poll(&pfd, 1, 2000);
    printf("p2 poll=%d e=%d rev=0x%x POLL_OK\n", r, errno, r > 0 ? (unsigned)pfd.revents : 0);
    return 0;
}
