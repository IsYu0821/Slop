/* Dummy X server on abstract X98: replays recorded Setup, logs next. */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <poll.h>
int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    const char *nm = "/tmp/.X11-unix/X98";
    (void)argc; (void)argv;
    int ls = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    memcpy(a.sun_path + 1, nm, strlen(nm) + 1);
    socklen_t alen = (socklen_t)(sizeof(a.sun_family) + 1 + strlen(nm));
    if (bind(ls, (struct sockaddr *)&a, alen) != 0) { printf("bind fail e=%d\n", errno); return 9; }
    if (listen(ls, 5) != 0) { printf("listen fail\n"); return 9; }
    printf("dummy listening X98\n");
    int c = accept(ls, NULL, NULL);
    if (c < 0) { printf("accept fail\n"); return 9; }
    printf("dummy accepted\n");
    unsigned char buf[64] = {0};
    ssize_t total = 0;
    while (total < 12) {
        ssize_t r = read(c, buf + total, 12 - total);
        if (r <= 0) break;
        total += r;
    }
    printf("dummy got %d bytes: ", (int)total);
    for (int i = 0; i < total && i < 32; i++) printf("%02x", buf[i]);
    printf("\n");
    /* replay recorded real Setup reply */
    int rf = open("/run/user/0/setup.bin", O_RDONLY);
    if (rf >= 0 && total >= 12) {
        unsigned char rb[9000];
        ssize_t rn = 0, rr;
        while ((rr = read(rf, rb + rn, sizeof rb - rn)) > 0) rn += rr;
        close(rf);
        printf("dummy replaying %d bytes\n", (int)rn);
        ssize_t w = 0;
        while (w < rn) {
            ssize_t m = write(c, rb + w, rn - w);
            if (m <= 0) break;
            w += m;
        }
        printf("dummy replayed %d\n", (int)w);
    } else {
        printf("dummy no setup.bin\n");
    }
    /* wait for next request (QueryExtension?) */
    {
        struct pollfd pfd = { .fd = c, .events = POLLIN };
        int pr = poll(&pfd, 1, 10000);
        printf("dummy poll next=%d\n", pr);
        if (pr == 1) {
            unsigned char nb[64] = {0};
            ssize_t nr = read(c, nb, sizeof nb);
            printf("dummy next req %d bytes: ", (int)nr);
            for (int i = 0; i < nr && i < 32; i++) printf("%02x", nb[i]);
            printf("\n");
        }
    }
    sleep(1);
    close(c);
    close(ls);
    return 0;
}
