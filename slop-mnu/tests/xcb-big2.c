/* Large reply (300B) to NONBLOCKING abstract client. */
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
    const char *nm = "/tmp/slop-big2";
    int ls = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    memcpy(a.sun_path + 1, nm, strlen(nm) + 1);
    socklen_t al = (socklen_t)(sizeof(a.sun_family) + 1 + strlen(nm));
    if (bind(ls, (struct sockaddr *)&a, al) != 0) { printf("bind fail\n"); return 9; }
    if (listen(ls, 5) != 0) { printf("listen fail\n"); return 9; }
    pid_t srv = fork();
    if (srv == 0) {
        int c = accept(ls, NULL, NULL);
        if (c < 0) _exit(10);
        char b[8];
        if (read(c, b, 4) != 4) _exit(11);
        unsigned char big[300];
        for (int i = 0; i < 300; i++) big[i] = (unsigned char)(i & 0xff);
        ssize_t w = write(c, big, 300);
        printf("srv wrote=%d\n", (int)w);
        sleep(1);
        close(c);
        _exit(w == 300 ? 0 : 2);
    }
    close(ls);
    sleep(1);
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    int fl = fcntl(fd, F_GETFL);
    fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    struct sockaddr_un sa;
    memset(&sa, 0, sizeof sa);
    sa.sun_family = AF_UNIX;
    memcpy(sa.sun_path + 1, nm, strlen(nm) + 1);
    if (connect(fd, (struct sockaddr *)&sa, al) != 0 && errno != EINPROGRESS) { printf("conn fail\n"); return 9; }
    struct pollfd pw = { .fd = fd, .events = POLLOUT };
    poll(&pw, 1, 2000);
    if (write(fd, "PING", 4) != 4) { printf("write fail\n"); return 9; }
    struct pollfd pr = { .fd = fd, .events = POLLIN };
    int prr = poll(&pr, 1, 5000);
    printf("cli poll=%d\n", prr);
    unsigned char out[400] = {0};
    ssize_t total = 0, rr;
    if (prr == 1) while (total < 300 && (rr = read(fd, out + total, 300 - total)) > 0) total += rr;
    printf("cli got=%d %s\n", (int)total, total == 300 ? "BIG2_OK" : "BIG2_BROKEN");
    close(fd);
    int st = 0;
    waitpid(srv, &st, 0);
    return total == 300 ? 0 : 1;
}
