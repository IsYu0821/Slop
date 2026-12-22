/* Nonblocking accept with pre-queued data: must not lose it. */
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
    unlink("/tmp/slop-nbacc2");
    int ls = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    snprintf(a.sun_path, sizeof a.sun_path, "/tmp/slop-nbaccept2");
    unlink("/tmp/slop-nbaccept2");
    if (bind(ls, (struct sockaddr *)&a, sizeof a) != 0) { printf("bind fail\n"); return 9; }
    if (listen(ls, 5) != 0) { printf("listen fail\n"); return 9; }
    int fl = fcntl(ls, F_GETFL);
    fcntl(ls, F_SETFL, fl | O_NONBLOCK);
    printf("nb srv listening nonblock\n");
    pid_t t = fork();
    if (t == 0) {
        /* client connects+sends immediately (server hasn't accepted yet) */
        usleep(100000);
        int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        struct sockaddr_un sa;
        memset(&sa, 0, sizeof sa);
        sa.sun_family = AF_UNIX;
        snprintf(sa.sun_path, sizeof sa.sun_path, "/tmp/slop-nbaccept2");
        if (connect(fd, (struct sockaddr *)&sa, sizeof sa) != 0) _exit(10);
        if (write(fd, "HELLO WORLD!", 12) != 12) _exit(11);
        /* wait for reply with timeout */
        struct pollfd pfd = { .fd = fd, .events = POLLIN };
        int pr = poll(&pfd, 1, 5000);
        char b[16] = {0};
        ssize_t r = -1;
        if (pr == 1) r = read(fd, b, 4);
        close(fd);
        int good = (pr == 1 && r == 4 && memcmp(b, "PONG", 4) == 0);
        printf("nb cli poll=%d read=%d %s\n", pr, (int)r, good ? "NB_PREACCEPT_OK" : "NB_PREACCEPT_FAIL");
        _exit(good ? 0 : 1);
    }
    /* server waits (ensuring client data queued pre-accept), then accepts */
    usleep(1000000);
    int c = -1;
    for (int i = 0; i < 40 && c < 0; i++) {
        c = accept(ls, NULL, NULL);
        if (c < 0 && errno != EAGAIN) break;
        if (c < 0) usleep(50000);
    }
    printf("srv accept=%d\n", c);
    int ok = 0;
    if (c >= 0) {
        char b[16] = {0};
        struct pollfd pfd = { .fd = c, .events = POLLIN };
        int pr = poll(&pfd, 1, 3000);
        printf("srv poll=%d\n", pr);
        if (pr == 1) {
            ssize_t r = read(c, b, 12);
            printf("srv read=%d %.12s\n", (int)r, b);
            if (r == 12 && memcmp(b, "HELLO WORLD!", 12) == 0) {
                write(c, "PONG", 4);
                ok = 1;
            }
        }
        close(c);
    }
    int st = 0;
    waitpid(t, &st, 0);
    printf("srv done child=%x %s\n", (unsigned)st, (ok && WIFEXITED(st) && WEXITSTATUS(st) == 0) ? "NB_PREACCEPT_OK" : "NB_PREACCEPT_BROKEN");
    unlink("/tmp/slop-nbaccept2");
    return (ok && WIFEXITED(st) && WEXITSTATUS(st) == 0) ? 0 : 1;
}
