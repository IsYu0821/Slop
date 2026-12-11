/* writev split matrix: which iovec splits break Slop delivery? */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <sys/socket.h>
#include <sys/uio.h>
int trial(int a, int b) {
    int sp[2];
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, sp) != 0) return -9;
    unsigned char s1[16], s2[16];
    for (int i = 0; i < 16; i++) { s1[i] = 0xA0 + i; s2[i] = 0xB0 + i; }
    struct iovec iov[2] = { { s1, (size_t)a }, { s2, (size_t)b } };
    ssize_t w = writev(sp[0], iov, 2);
    unsigned char buf[32] = {0};
    ssize_t r = read(sp[1], buf, 32);
    int ok = (w == a + b) && (r == a + b);
    if (ok) {
        for (int i = 0; i < a && ok; i++) if (buf[i] != (unsigned char)(0xA0 + i)) ok = 0;
        for (int i = 0; i < b && ok; i++) if (buf[a + i] != (unsigned char)(0xB0 + i)) ok = 0;
    }
    printf("wv [%d+%d] w=%d r=%d %s\n", a, b, (int)w, (int)r, ok ? "OK" : "BROKEN");
    close(sp[0]); close(sp[1]);
    return ok ? 0 : 1;
}
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int fails = 0;
    int splits[][2] = {{12,0},{0,12},{8,4},{4,8},{1,11},{11,1},{6,6},{2,10},{10,2},{3,9}};
    for (int i = 0; i < 10; i++) fails += trial(splits[i][0], splits[i][1]);
    printf("writev matrix done fails=%d\n", fails);
    return fails;
}
