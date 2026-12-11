/* Nonblocking accept + sequential clients: does 2nd client work? */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <poll.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    unlink("/tmp/slop-nbaccept");
    int ls = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    snprintf(a.sun_path, sizeof a.sun_path, "/tmp/slop-nbaccept");
    if (bind(ls, (struct sockaddr *)&a, sizeof a) != 0) { printf("bind fail\n"); return 9; }
    if (listen(ls, 5) != 0) { printf("listen fail\n"); return 9; }
    /* nonblocking listener like X servers */
    int fl = fcntl(ls, F_GETFL);
    fcntl(ls, F_SETFL, fl | O_NONBLOCK);
    printf("srv: listening nonblocking\n");
    for (int cli = 0; cli < 3; cli++) {
        pid_t t = fork();
        if (t == 0) {
            /* client: connect, send, read reply, exit */
            int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
            struct sockaddr_un sa;
            memset(&sa, 0, sizeof sa);
            sa.sun_family = AF_UNIX;
            snprintf(sa.sun_path, sizeof sa.sun_path, "/tmp/slop-nbaccept");
            if (connect(fd, (struct sockaddr *)&sa, sizeof sa) != 0) _exit(10);
            if (write(fd, "PING", 4) != 4) _exit(11);
            char b[8] = {0};
            struct pollfd pfd = { .fd = fd, .events = POLLIN };
            if (poll(&pfd, 1, 3000) != 1) _exit(12);
            ssize_t r = read(fd, b, 4);
            close(fd);
            _exit((r == 4 && memcmp(b, "PONG", 4) == 0) ? 0 : 13);
        }
        /* server: accept (nonblocking, retry) then echo */
        int c = -1;
        for (int i = 0; i < 100 && c < 0; i++) {
            c = accept(ls, NULL, NULL);
            if (c < 0 && errno != EAGAIN) break;
            if (c < 0) usleep(50000);
        }
        int ok = 0;
        if (c >= 0) {
            char b[8] = {0};
            struct pollfd pfd = { .fd = c, .events = POLLIN };
            if (poll(&pfd, 1, 3000) == 1) {
                ssize_t r = read(c, b, 4);
                if (r == 4 && write(c, "PONG", 4) == 4) ok = 1;
            }
            close(c);
        }
        int st = 0;
        waitpid(t, &st, 0);
        int cok = WIFEXITED(st) && WEXITSTATUS(st) == 0;
        printf("round %d: server-ok=%d client-ok=%d %s\n", cli, ok, cok,
            (ok && cok) ? "ROUND_OK" : "ROUND_BROKEN");
        if (!ok || !cok) { printf("NONBLOCK_ACCEPT_BROKEN at round %d\n", cli); return 1; }
        usleep(200000);
    }
    printf("NONBLOCK_ACCEPT_OK\n");
    unlink("/tmp/slop-nbaccept");
    return 0;
}
