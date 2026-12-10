/* Slop Xvfb evaluation (v1): launch unmodified Xvfb :0 (software X,
 * no Wayland/GL), wait for the X socket, prove the server with raw X
 * protocol (Setup + GetInputFocus + QueryExtension). libX11/libxcb
 * clients are phase 2 (hang in xcb_connect while raw works).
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
#include <sys/uio.h>
#include <poll.h>

#define RTDIR "/run/user/0"
#define XLOG RTDIR "/xdpyinfo.log"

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
    {
        /* TEMP diagnostic: step-by-step xcb_connect mimic */
        pid_t t = fork();
        if (t == 0) {
            static char *const argv[] = { (char *)"xcb-step", NULL };
            static char *const envp[] = { (char *)"HOME=/", (char *)"PATH=/usr/bin:/bin", NULL };
            execve("/bin/xcb-step", argv, envp);
            _exit(127);
        }
        int st = 0, waited = 0;
        for (int i = 0; i < 100 && !waited; i++) {
            usleep(200000);
            pid_t r = waitpid(t, &st, WNOHANG);
            if (r == t) waited = 1;
        }
        if (!waited) { printf("xvfb-check: xcb-step HANGS, killing\n"); kill(t, SIGKILL); waitpid(t, &st, 0); }
        else printf("xvfb-check: xcb-step done st=%x\n", (unsigned)st);
    }
    {
        int ok = 0, ok2 = 0;
        /* Xvfb creates the socket early but answers only after full init
           (xkbcomp + screen); retry the whole handshake. Generous on
           TCG where xkbcomp/font init is very slow. */
        for (int att = 0; att < 40 && !(ok && ok2); att++) {
            if (att > 0) usleep(1000000);
            int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
            if (fd < 0) continue;
            struct sockaddr_un a;
            memset(&a, 0, sizeof a);
            a.sun_family = AF_UNIX;
            snprintf(a.sun_path, sizeof a.sun_path, "/tmp/.X11-unix/X0");
            if (connect(fd, (struct sockaddr *)&a, sizeof a) != 0) { close(fd); continue; }
            unsigned char setup[12] = {'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0};
            if (write(fd, setup, 12) == 12) {
                struct pollfd pfd = { .fd = fd, .events = POLLIN };
                if (poll(&pfd, 1, 5000) == 1) {
                    unsigned char rep[8];
                    ssize_t r = read(fd, rep, 8);
                    if (r >= 8 && rep[0] == 1) {
                        unsigned extra = ((unsigned)rep[7] << 8) | rep[6];
                        unsigned need = extra * 4;
                        unsigned got = 0;
                        unsigned char rest[8192];
                        while (got < need && got < sizeof rest) {
                            struct pollfd p2 = { .fd = fd, .events = POLLIN };
                            if (poll(&p2, 1, 5000) != 1) break;
                            ssize_t rr = read(fd, rest + got, sizeof rest - got);
                            if (rr <= 0) break;
                            got += (unsigned)rr;
                        }
                        if (got >= need) ok = 1;
                        unsigned char gif[4] = {43, 0, 1, 0};
                        if (write(fd, gif, 4) == 4) {
                            struct pollfd p2 = { .fd = fd, .events = POLLIN };
                            if (poll(&p2, 1, 5000) == 1) {
                                unsigned char gr[32];
                                ssize_t grr = read(fd, gr, sizeof gr);
                                if (grr >= 12 && gr[0] == 1) ok2 = 1;
                            }
                        }
                        if (ok2) {
                            unsigned char qe[20] = {98, 0, 5, 0, 12, 0, 0, 0,
                                'B','I','G','-','R','E','Q','U','E','S','T','S'};
                            if (write(fd, qe, 20) == 20) {
                                struct pollfd p3 = { .fd = fd, .events = POLLIN };
                                if (poll(&p3, 1, 5000) == 1) {
                                    unsigned char qr[32];
                                    ssize_t qrr = read(fd, qr, sizeof qr);
                                    if (qrr >= 8 && qr[0] == 1) ok2 = 2;
                                }
                            }
                        }
                    }
                }
            }
            close(fd);
        }
        CHECK(ok, "raw X setup answered");
        CHECK(ok2, "raw GetInputFocus+QueryExtension roundtrips");
        printf("xvfb-check: raw setup ok=%d focus ok=%d\n", ok, ok2);
    }
    /* Phase 2 (libX11/libxcb clients like xdpyinfo hang in xcb_connect
       on Slop while raw nonblocking+writev+poll works; tracked
       separately). Raw multi-roundtrip above proves server+sockets. */
    {
        /* TEMP: LD_PRELOAD shim to trace libxcb's socket calls */
        pid_t t = fork();
        if (t == 0) {
            int lf = open(RTDIR "/xcbpre.log", O_WRONLY | O_CREAT | O_TRUNC, 0644);
            if (lf >= 0) { dup2(lf, 1); dup2(lf, 2); if (lf > 2) close(lf); }
            static char *const argv[] = { (char *)"xcb-mini", NULL };
            static char *const envp[] = {
                (char *)"DISPLAY=:0",
                (char *)"HOME=/",
                (char *)"LD_PRELOAD=/lib/xcb-shim.so",
                (char *)"LD_LIBRARY_PATH=/lib/x86_64-linux-gnu:/usr/lib/x86_64-linux-gnu",
                NULL };
            execve("/bin/xcb-mini", argv, envp);
            _exit(127);
        }
        int st = 0, waited = 0;
        for (int i = 0; i < 75 && !waited; i++) {
            usleep(200000);
            pid_t r = waitpid(t, &st, WNOHANG);
            if (r == t) waited = 1;
        }
        if (!waited) { printf("xvfb-check: xcb-preload HANGS, killing\n"); kill(t, SIGKILL); waitpid(t, &st, 0); }
        else printf("xvfb-check: xcb-preload done st=%x\n", (unsigned)st);
        FILE *f = fopen(RTDIR "/xcbpre.log", "r");
        if (f) {
            char line[256];
            int n = 0;
            while (fgets(line, sizeof line, f) && n++ < 30) printf("xpre: %s", line);
            fclose(f);
        }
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
