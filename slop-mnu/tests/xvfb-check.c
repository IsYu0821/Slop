/* Slop Xvfb evaluation (v1): launch unmodified Xvfb :0 (software X,
 * no Wayland/GL), wait for the X socket, prove the server with raw X
 * protocol (Setup + GetInputFocus + QueryExtension roundtrips).
 * Notes: `-noreset` avoids a server-reset stall that drops
 * post-first-client replies; sleep briefly after socket up because
 * immediate reconnects go unanswered. libX11/libxcb clients hang on
 * first connect while raw works with identical bytes; Xvfb accepts
 * but never replies to libxcb, wedging its single-threaded loop
 * (concurrent raw fails until libxcb is killed; server recovers).
 * Slop sockets/poll/epoll/writev/nonblocking/abstract/pre-accept
 * all verified working; repro tools in tests/xcb-*.c.
 * PASS = Xvfb answers all raw roundtrips. Prints XVFB_OK.
 * musl-static, no X linkage. */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <sys/stat.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <poll.h>

#define RTDIR "/run/user/0"

static int fails = 0;
#define CHECK(c, msg) do { \
    if (!(c)) { printf("xvfb-check: FAIL %s errno=%d\n", msg, errno); fails++; } \
} while (0)

static void mkdir_p(const char *p) {
    char tmp[128];
    snprintf(tmp, sizeof tmp, "%s", p);
    for (char *s = tmp + 1; *s; s++) {
        if (*s == '/') {
            *s = 0;
            mkdir(tmp, 0755);
            *s = '/';
        }
    }
    mkdir(tmp, 0700);
    chmod(tmp, 0700);
}

static int wait_socket(const char *path, int tries) {
    for (int i = 0; i < tries; i++) {
        int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if (fd >= 0) {
            struct sockaddr_un a;
            memset(&a, 0, sizeof a);
            a.sun_family = AF_UNIX;
            snprintf(a.sun_path, sizeof a.sun_path, "%s", path);
            if (connect(fd, (struct sockaddr *)&a, sizeof a) == 0) {
                close(fd);
                return 0;
            }
            close(fd);
        }
        usleep(50000);
    }
    return -1;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("xvfb-check: start\n");
    mkdir_p(RTDIR);
    mkdir_p("/tmp/.X11-unix");
    chmod("/tmp/.X11-unix", 01777);

    pid_t x = fork();
    CHECK(x >= 0, "fork Xvfb");
    if (x == 0) {
        int lf = open(RTDIR "/xvfb.log", O_WRONLY | O_CREAT | O_TRUNC, 0644);
        if (lf >= 0) { dup2(lf, 1); dup2(lf, 2); if (lf > 2) close(lf); }
        static char *const argv[] = {
            (char *)"Xvfb", (char *)":0",
            (char *)"-screen", (char *)"0", (char *)"1024x640x24",
            (char *)"-noreset",
            NULL };
        static char *const envp[] = {
            (char *)"HOME=/",
            (char *)"PATH=/usr/bin:/bin",
            NULL };
        execve("/usr/bin/Xvfb", argv, envp);
        _exit(127);
    }
    if (wait_socket("/tmp/.X11-unix/X0", 300) != 0) {
        printf("xvfb-check: FAIL no X socket\n");
        FILE *f = fopen(RTDIR "/xvfb.log", "r");
        if (f) {
            char line[512];
            int n = 0;
            while (fgets(line, sizeof line, f) && n++ < 30)
                printf("xvlog: %s", line);
            fclose(f);
        }
        kill(x, SIGTERM);
        waitpid(x, NULL, 0);
        return 1;
    }
    printf("xvfb-check: X socket up\n");
    /* Xvfb answers Setup early but needs more init before further
       requests (xkbcomp/fonts; very slow on TCG). Wait generously,
       then single connection with patient retries. */
    sleep(15);
    {
        int ok = 0, ok2 = 0;
        int fd = -1;
        for (int att = 0; att < 12 && fd < 0; att++) {
            if (att > 0) usleep(500000);
            fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
            if (fd < 0) continue;
            struct sockaddr_un a;
            memset(&a, 0, sizeof a);
            a.sun_family = AF_UNIX;
            snprintf(a.sun_path, sizeof a.sun_path, "/tmp/.X11-unix/X0");
            if (connect(fd, (struct sockaddr *)&a, sizeof a) != 0) { close(fd); fd = -1; }
        }
        if (fd >= 0) {
            unsigned char setup[12] = {'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0};
            if (write(fd, setup, 12) == 12) {
                struct pollfd pfd = { .fd = fd, .events = POLLIN };
                if (poll(&pfd, 1, 15000) == 1) {
                    unsigned char rep[8];
                    ssize_t r = read(fd, rep, 8);
                    if (r >= 8 && rep[0] == 1) {
                        unsigned extra = ((unsigned)rep[7] << 8) | rep[6];
                        unsigned need = extra * 4;
                        unsigned got = 0;
                        unsigned char rest[8192];
                        while (got < need && got < sizeof rest) {
                            struct pollfd p2 = { .fd = fd, .events = POLLIN };
                            if (poll(&p2, 1, 15000) != 1) break;
                            ssize_t rr = read(fd, rest + got, sizeof rest - got);
                            if (rr <= 0) break;
                            got += (unsigned)rr;
                        }
                        if (got >= need) ok = 1;
                        for (int att2 = 0; att2 < 8 && ok && ok2 < 1; att2++) {
                            unsigned char gif[4] = {43, 0, 1, 0};
                            if (write(fd, gif, 4) != 4) break;
                            struct pollfd p2 = { .fd = fd, .events = POLLIN };
                            if (poll(&p2, 1, 15000) != 1) continue;
                            unsigned char gr[32];
                            ssize_t grr = read(fd, gr, sizeof gr);
                            if (grr >= 12 && gr[0] == 1) ok2 = 1;
                        }
                        if (ok2) {
                            unsigned char qe[20] = {98, 0, 5, 0, 12, 0, 0, 0,
                                'B','I','G','-','R','E','Q','U','E','S','T','S'};
                            for (int att3 = 0; att3 < 4 && ok2 == 1; att3++) {
                                if (write(fd, qe, 20) != 20) break;
                                struct pollfd p3 = { .fd = fd, .events = POLLIN };
                                if (poll(&p3, 1, 15000) != 1) continue;
                                unsigned char qr[32];
                                ssize_t qrr = read(fd, qr, sizeof qr);
                                if (qrr >= 8 && qr[0] == 1) ok2 = 2;
                            }
                        }
                    }
                }
            }
            close(fd);
        }
        CHECK(ok, "raw X setup answered");
        CHECK(ok2 == 2, "raw GetInputFocus+QueryExtension roundtrips");
        printf("xvfb-check: raw setup ok=%d focus ok=%d\n", ok, ok2);
    }
    /* Real libxcb client last (unmodified distro libxcb): connect, Setup,
       QueryExtension. Requires correct setitimer units (a 5ms Xvfb timer
       firing every 5us starves the server with SIGALRM). Runs after raw
       so a server that goes away after serving libxcb cannot hide raw. */
    if (!fails) {
        pid_t t = fork();
        if (t == 0) {
            static char *const argv[] = { (char *)"xcb-mini", NULL };
            static char *const envp[] = {
                (char *)"DISPLAY=:0", (char *)"HOME=/",
                (char *)"LD_LIBRARY_PATH=/lib/x86_64-linux-gnu:/usr/lib/x86_64-linux-gnu", NULL };
            execve("/bin/xcb-mini", argv, envp);
            _exit(127);
        }
        int st = 0, waited = 0;
        for (int i = 0; i < 100 && !waited; i++) { usleep(200000); if (waitpid(t, &st, WNOHANG) == t) waited = 1; }
        if (!waited) { printf("xvfb-check: FAIL libxcb hangs\n"); kill(t, SIGKILL); waitpid(t, &st, 0); fails++; }
        else if (!WIFEXITED(st) || WEXITSTATUS(st) != 0) { printf("xvfb-check: FAIL libxcb st=%x\n", (unsigned)st); fails++; }
        else printf("xvfb-check: libxcb OK\n");
    }
    kill(x, SIGTERM);
    waitpid(x, NULL, 0);
    if (fails) {
        printf("xvfb-check: FAILURES=%d\n", fails);
        return 1;
    }
    printf("XVFB_OK\n");
    return 0;
}
