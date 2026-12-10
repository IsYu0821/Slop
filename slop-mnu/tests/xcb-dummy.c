/* Dummy X listener: logs exact bytes received from a client. */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <sys/socket.h>
#include <sys/un.h>
int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int abstract = argc > 1 && argv[1][0] == 'a';
    int ls = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    socklen_t alen;
    if (abstract) {
        const char *nm = "/tmp/slop-dummy";
        memcpy(a.sun_path + 1, nm, strlen(nm) + 1);
        alen = (socklen_t)(sizeof(a.sun_family) + 1 + strlen(nm));
    } else {
        snprintf(a.sun_path, sizeof a.sun_path, "/tmp/slop-dummy");
        alen = sizeof a;
        unlink("/tmp/slop-dummy");
    }
    if (bind(ls, (struct sockaddr *)&a, alen) != 0) { printf("bind fail e=%d\n", errno); return 9; }
    if (listen(ls, 5) != 0) { printf("listen fail\n"); return 9; }
    printf("dummy listening abstract=%d\n", abstract);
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
    /* reply like X Setup success (minimal) */
    if (total >= 12) {
        unsigned char rep[8] = {1, 0, 11, 0, 0, 0, 0, 0};
        write(c, rep, 8);
        printf("dummy replied\n");
    }
    sleep(1);
    close(c);
    close(ls);
    return 0;
}
