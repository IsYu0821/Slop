/* Pre-accept data: client sends BEFORE server accepts. Must not be lost. */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <poll.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    unlink("/tmp/slop-preaccept");
    int ls = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    snprintf(a.sun_path, sizeof a.sun_path, "/tmp/slop-preaccept");
    if (bind(ls, (struct sockaddr *)&a, sizeof a) != 0) { printf("bind fail\n"); return 9; }
    if (listen(ls, 5) != 0) { printf("listen fail\n"); return 9; }
    pid_t t = fork();
    if (t == 0) {
        /* client: connect + send immediately, no delay */
        int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        struct sockaddr_un sa;
        memset(&sa, 0, sizeof sa);
        sa.sun_family = AF_UNIX;
        snprintf(sa.sun_path, sizeof sa.sun_path, "/tmp/slop-preaccept");
        if (connect(fd, (struct sockaddr *)&sa, sizeof sa) != 0) { printf("cli connect fail\n"); _exit(2); }
        if (write(fd, "HELLO", 5) != 5) { printf("cli write fail\n"); _exit(3); }
        /* wait for reply */
        struct pollfd pfd = { .fd = fd, .events = POLLIN };
        int pr = poll(&pfd, 1, 5000);
        char b[8] = {0};
        ssize_t r = -1;
        if (pr == 1) r = read(fd, b, 5);
        printf("cli poll=%d read=%d data=%.5s %s\n", pr, (int)r, b,
            (r == 5 && memcmp(b, "WORLD", 5) == 0) ? "PREACCEPT_OK" : "PREACCEPT_BROKEN");
        close(fd);
        _exit(r == 5 ? 0 : 1);
    }
    /* server: delay accept to force pre-accept data */
    usleep(1000000);
    printf("srv accepting (client already sent)\n");
    int c = accept(ls, NULL, NULL);
    if (c < 0) { printf("srv accept fail\n"); return 8; }
    char b[8] = {0};
    ssize_t r = read(c, b, 5);
    printf("srv read=%d data=%.5s\n", (int)r, b);
    if (r == 5) write(c, "WORLD", 5);
    close(c);
    close(ls);
    int st = 0;
    waitpid(t, &st, 0);
    printf("srv done st=%x\n", (unsigned)st);
    unlink("/tmp/slop-preaccept");
    return 0;
}
