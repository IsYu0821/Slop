/* LD_PRELOAD shim: log libxcb socket I/O + force BLOCKING (strip O_NONBLOCK). */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <poll.h>
static void lg(const char *m) { write(2, m, strlen(m)); }
int fcntl(int fd, int cmd, ...) {
    static int (*real)(int, int, long) = 0;
    if (!real) real = dlsym(RTLD_NEXT, "fcntl");
    va_list ap;
    va_start(ap, cmd);
    long arg = va_arg(ap, long);
    va_end(ap);
    if (cmd == F_SETFL && (arg & O_NONBLOCK)) {
        char b[64];
        int m = snprintf(b, sizeof b, "PRE: fcntl strips NONBLOCK (was 0x%lx)\n", arg);
        write(2, b, m);
        arg &= ~O_NONBLOCK;
    }
    return real(fd, cmd, arg);
}
int connect(int fd, const struct sockaddr *a, socklen_t l) {
    static int (*real)(int, const struct sockaddr *, socklen_t) = 0;
    if (!real) real = dlsym(RTLD_NEXT, "connect");
    char b[128];
    int m = snprintf(b, sizeof b, "PRE: connect fd=%d fam=%d\n", fd, a ? a->sa_family : -1);
    write(2, b, m);
    if (a && a->sa_family == AF_UNIX && l >= 3) {
        const char *p = ((const struct sockaddr_un *)a)->sun_path;
        char b2[160];
        int mm = snprintf(b2, sizeof b2, "PRE: unix path0=%d str=%s\n", (int)(unsigned char)p[0], p[0] ? p : "(abstract)");
        write(2, b2, mm);
    }
    int r = real(fd, a, l);
    m = snprintf(b, sizeof b, "PRE: connect -> %d e=%d\n", r, errno);
    write(2, b, m);
    return r;
}
ssize_t writev(int fd, const struct iovec *iov, int n) {
    static ssize_t (*real)(int, const struct iovec *, int) = 0;
    if (!real) real = dlsym(RTLD_NEXT, "writev");
    long tot = 0;
    for (int i = 0; i < n; i++) tot += iov[i].iov_len;
    char b[96];
    int m = snprintf(b, sizeof b, "PRE: writev fd=%d niov=%d tot=%ld\n", fd, n, tot);
    write(2, b, m);
    char hb[160];
    int hl = 0;
    long dumped = 0;
    for (int i = 0; i < n && dumped < 32; i++) {
        unsigned char *p = iov[i].iov_base;
        for (size_t j = 0; j < iov[i].iov_len && dumped < 32; j++, dumped++) {
            if (hl + 3 < (int)sizeof hb) { hl += snprintf(hb + hl, sizeof hb - hl, "%02x", p[j]); }
        }
    }
    if (hl > 0) { write(2, "PRE: bytes=", 11); write(2, hb, hl); write(2, "\n", 1); }
    ssize_t r = real(fd, iov, n);
    m = snprintf(b, sizeof b, "PRE: writev -> %d e=%d\n", (int)r, errno);
    write(2, b, m);
    return r;
}
int poll(struct pollfd *fds, nfds_t n, int t) {
    static int (*real)(struct pollfd *, nfds_t, int) = 0;
    if (!real) real = dlsym(RTLD_NEXT, "poll");
    char b[128];
    int m = snprintf(b, sizeof b, "PRE: poll n=%d fd=%d ev=0x%x t=%d\n", (int)n, n > 0 ? fds[0].fd : -1, n > 0 ? (unsigned)fds[0].events : 0, t);
    write(2, b, m);
    int r = real(fds, n, t);
    m = snprintf(b, sizeof b, "PRE: poll -> %d e=%d rev=0x%x\n", r, errno, (r > 0 && n > 0) ? (unsigned)fds[0].revents : 0);
    write(2, b, m);
    return r;
}
ssize_t recvfrom(int fd, void *buf, size_t n, int flags, struct sockaddr *a, socklen_t *l) {
    static ssize_t (*real)(int, void *, size_t, int, struct sockaddr *, socklen_t *) = 0;
    if (!real) real = dlsym(RTLD_NEXT, "recvfrom");
    char b[64];
    int m = snprintf(b, sizeof b, "PRE: recvfrom fd=%d len=%d\n", fd, (int)n);
    write(2, b, m);
    ssize_t r = real(fd, buf, n, flags, a, l);
    m = snprintf(b, sizeof b, "PRE: recvfrom -> %d e=%d\n", (int)r, errno);
    write(2, b, m);
    if (r > 0) {
        char hb[160];
        int hl = 0;
        for (ssize_t i = 0; i < r && i < 32 && hl + 3 < (int)sizeof hb; i++)
            hl += snprintf(hb + hl, sizeof hb - hl, "%02x", ((unsigned char *)buf)[i]);
        if (hl > 0) { write(2, "PRE: got=", 9); write(2, hb, hl); write(2, "\n", 1); }
    }
    return r;
}
__attribute__((constructor)) static void init(void) { lg("PRE: shim loaded\n"); }
