/* Slop select: does it see pre-existing data (level-triggered)? */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <sys/socket.h>
#include <sys/select.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int sp[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sp) != 0) { printf("sp fail\n"); return 9; }
    /* write BEFORE select: select must return immediately */
    write(sp[1], "X", 1);
    fd_set rf;
    FD_ZERO(&rf);
    FD_SET(sp[0], &rf);
    struct timeval tv = { .tv_sec = 3, .tv_usec = 0 };
    printf("s1 select with data waiting (expect 1)\n");
    int r = select(sp[0] + 1, &rf, NULL, NULL, &tv);
    printf("s2 select=%d e=%d isset=%d %s\n", r, errno, FD_ISSET(sp[0], &rf) ? 1 : 0,
        (r == 1 && FD_ISSET(sp[0], &rf)) ? "SELECT_OK" : "SELECT_BROKEN");
    /* now empty: must timeout (return 0), not hang */
    char b[8];
    read(sp[0], b, 1);
    FD_ZERO(&rf);
    FD_SET(sp[0], &rf);
    tv.tv_sec = 2; tv.tv_usec = 0;
    printf("s3 select empty (expect 0 after ~2s)\n");
    r = select(sp[0] + 1, &rf, NULL, NULL, &tv);
    printf("s4 select=%d e=%d %s\n", r, errno, r == 0 ? "TIMEOUT_OK" : "TIMEOUT_BROKEN");
    return 0;
}
