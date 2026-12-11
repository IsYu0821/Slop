/* Slop Xwayland evaluation (v1): launch unmodified weston (headless
 * backend) with --xwayland, wait for the X socket /tmp/.X11-unix/X0,
 * then run unmodified xdpyinfo against :0 and assert it reports screen
 * info. PASS = weston starts, Xwayland comes up, xdpyinfo succeeds.
 * Prints XWAYLAND_OK on success. musl-static, no X linkage. */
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
#define SOCK "wslop-0"
#define WLOG RTDIR "/weston.log"
#define XLOG RTDIR "/xdpyinfo.log"

static int fails = 0;
#define CHECK(c, msg) do { \
    if (!(c)) { printf("xwayland-check: FAIL %s errno=%d\n", msg, errno); fails++; } \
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
    printf("xwayland-check: start\n");
    mkdir_p(RTDIR);
    mkdir_p("/tmp/.X11-unix");
    chmod("/tmp/.X11-unix", 01777);
    setenv("XDG_RUNTIME_DIR", RTDIR, 1);
    {
        static const char fc[] =
            "<?xml version=\"1.0\"?>\n"
            "<!DOCTYPE fontconfig SYSTEM \"urn:fontconfig:fonts.dtd\">\n"
            "<fontconfig>\n</fontconfig>\n";
        int fdf = open(RTDIR "/fonts.conf", O_WRONLY | O_CREAT | O_TRUNC, 0644);
        if (fdf >= 0) {
            ssize_t nw = write(fdf, fc, sizeof fc - 1);
            (void)nw;
            close(fdf);
        }
    }

    pid_t w = -1;
    char sockpath[128];
    snprintf(sockpath, sizeof sockpath, RTDIR "/" SOCK);
    for (int att = 0; att < 3; att++) {
        unlink(sockpath);
        w = fork();
        if (w < 0) { printf("xwayland-check: FAIL fork weston\n"); return 1; }
        if (w == 0) {
            static char beflag[64], shflag[64];
            snprintf(beflag, sizeof beflag, "--backend=%s", "headless-backend.so");
            snprintf(shflag, sizeof shflag, "--shell=%s", "kiosk-shell.so");
            char *av[] = {
                (char *)"weston",
                beflag,
                shflag,
                (char *)"--xwayland",
                (char *)"--no-config",
                (char *)"--socket=" SOCK,
                (char *)"--log=" WLOG,
                NULL };
            static char *const envp[] = {
                (char *)"XDG_RUNTIME_DIR=" RTDIR,
                (char *)"HOME=/",
                (char *)"PATH=/usr/bin:/bin",
                (char *)"MALLOC_ARENA_MAX=1",
                (char *)"LC_ALL=C",
                (char *)"FONTCONFIG_FILE=/run/user/0/fonts.conf",
                (char *)"LIBGL_ALWAYS_SOFTWARE=1",
                (char *)"EGL_PLATFORM=surfaceless",
                (char *)"WAYLAND_DEBUG=1",
                NULL };
            execve("/usr/bin/weston", av, envp);
            _exit(127);
        }
        if (wait_socket(sockpath, 300) == 0) break;
        printf("xwayland-check: retry %d\n", att + 1);
        kill(w, SIGKILL);
        waitpid(w, NULL, 0);
        w = -1;
    }
    if (w < 0) {
        printf("xwayland-check: FAIL no weston socket\n");
        return 1;
    }
    printf("xwayland-check: weston up\n");

    if (wait_socket("/tmp/.X11-unix/X0", 300) != 0) {
        printf("xwayland-check: FAIL no X socket\n");
        FILE *f = fopen(WLOG, "r");
        if (f) {
            char line[512];
            int n = 0;
            while (fgets(line, sizeof line, f) && n++ < 40)
                printf("wlog: %s", line);
            fclose(f);
        }
    /* Report weston liveness on early failure. */
    {
        int wst = 0;
        pid_t wr = waitpid(w, &wst, WNOHANG);
        if (wr == w) printf("xwayland-check: weston already dead st=%x\n", (unsigned)wst);
        else if (kill(w, 0) != 0) printf("xwayland-check: weston gone (kill 0 errno=%d)\n", errno);
        else printf("xwayland-check: weston alive\n");
    }
    kill(w, SIGTERM);
        waitpid(w, NULL, 0);
        return 1;
    }
    printf("xwayland-check: X socket up\n");

    /* Hold an X client connection open: weston launches Xwayland
       on demand when an X client connects. A held connection (not a
       probe-and-close) guarantees the trigger cannot be missed. */
    int holdfd = -1;
    {
        struct sockaddr_un a;
        memset(&a, 0, sizeof a);
        a.sun_family = AF_UNIX;
        snprintf(a.sun_path, sizeof a.sun_path, "/tmp/.X11-unix/X0");
        holdfd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if (holdfd >= 0) {
            if (connect(holdfd, (struct sockaddr *)&a, sizeof a) != 0) { close(holdfd); holdfd = -1; }
            else {
                unsigned char setup[12] = {'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0};
                if (write(holdfd, setup, 12) != 12) { close(holdfd); holdfd = -1; }
                else printf("xwayland-check: trigger held\n");
            }
        }
    }


    /* raw X11 Setup handshake (bypass libX11): proves the server answers.
       Xwayland init is slow; retry patiently like the xvfb gate. */
    {
        int ok = 0;
        for (int att = 0; att < 6 && !ok; att++) {
            if (att > 0) sleep(1);
            /* Try abstract first, then filesystem; log precise errors. */
            for (int ns = 0; ns < 2 && !ok; ns++) {
            int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
            if (fd < 0) continue;
            struct sockaddr_un a;
            memset(&a, 0, sizeof a);
            a.sun_family = AF_UNIX;
            if (ns == 0) {
                a.sun_path[0] = 0;
                snprintf(a.sun_path + 1, sizeof a.sun_path - 1, "/tmp/.X11-unix/X0");
            } else {
                snprintf(a.sun_path, sizeof a.sun_path, "/tmp/.X11-unix/X0");
            }
            if (connect(fd, (struct sockaddr *)&a, sizeof a) != 0) { int e = errno; close(fd); if (att == 0) printf("xwayland-check: raw ns=%d connect errno=%d\n", ns, e); continue; }
            unsigned char setup[12] = {'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0};
            if (write(fd, setup, 12) == 12) {
                struct pollfd pfd = { .fd = fd, .events = POLLIN };
                if (poll(&pfd, 1, 10000) == 1) {
                    unsigned char rep[8];
                    ssize_t r = read(fd, rep, 8);
                    if (r >= 8 && rep[0] == 1) {
                        unsigned extra = ((unsigned)rep[7] << 8) | rep[6];
                        unsigned need = extra * 4, got = 0;
                        unsigned char rest[8192];
                        while (got < need && got < sizeof rest) {
                            struct pollfd p2 = { .fd = fd, .events = POLLIN };
                            if (poll(&p2, 1, 10000) != 1) break;
                            ssize_t rr = read(fd, rest + got, sizeof rest - got);
                            if (rr <= 0) break;
                            got += (unsigned)rr;
                        }
                        if (got >= need) ok = 1;
                    }
                }
            }
            close(fd);
            } /* ns loop */
        }
        CHECK(ok, "raw X setup answered");
        printf("xwayland-check: raw setup ok=%d\n", ok);
        /* Dump weston log on Setup stall (Xwayland launch/init diagnosis). */
        if (!ok) {
            FILE *wf = fopen(WLOG, "r");
            if (wf) {
                char line[512];
                /* print last 30 lines (death notice is at end). */
                char keep[30][512];
                int total = 0;
                while (fgets(line, sizeof line, wf)) {
                    for (int k = 29; k > 0; k--) memcpy(keep[k], keep[k-1], sizeof keep[k]);
                    snprintf(keep[0], sizeof keep[0], "%s", line);
                    total++;
                }
                int show = total < 30 ? total : 30;
                for (int k = show - 1; k >= 0; k--) printf("wlog: %s", keep[k]);
                fclose(wf);
            } else printf("wlog: (no weston.log)\n");
        }
    }

    pid_t c = fork();
    CHECK(c >= 0, "fork xdpyinfo");
    if (c == 0) {
        int lf = open(XLOG, O_WRONLY | O_CREAT | O_TRUNC, 0644);
        if (lf >= 0) { dup2(lf, 1); dup2(lf, 2); if (lf > 2) close(lf); }
        static char *const argv[] = { (char *)"xdpyinfo", (char *)"-display", (char *)":0", NULL };
        static char *const envp[] = {
            (char *)"XDG_RUNTIME_DIR=" RTDIR,
            (char *)"DISPLAY=:0",
            (char *)"HOME=/",
            NULL };
        execve("/usr/bin/xdpyinfo", argv, envp);
        _exit(127);
    }
    int cst = 0;
    int waited = 0;
    for (int i = 0; i < 150 && !waited; i++) {
        usleep(200000);
        pid_t r = waitpid(c, &cst, WNOHANG);
        if (r == c) waited = 1;
    }
    CHECK(waited, "xdpyinfo finished in 30s");
    if (!waited) {
        kill(c, SIGKILL);
        waitpid(c, &cst, 0);
    }
    CHECK(waited && WIFEXITED(cst) && WEXITSTATUS(cst) == 0, "xdpyinfo exits 0");

    int ok = 0;
    FILE *f = fopen(XLOG, "r");
    if (f) {
        char line[512];
        while (fgets(line, sizeof line, f)) {
            if (strstr(line, "number of screens") || strstr(line, "dimensions:")) ok++;
        }
        fclose(f);
    }
    CHECK(ok >= 2, "xdpyinfo reports screens");

    /* Dump weston tail at end (Xwayland death notice). */
    {
        FILE *wf = fopen(WLOG, "r");
        if (wf) {
            char line[512];
            char keep[30][512];
            int total = 0;
            for (int k = 0; k < 30; k++) keep[k][0] = 0;
            while (fgets(line, sizeof line, wf)) {
                for (int k = 29; k > 0; k--) memcpy(keep[k], keep[k-1], sizeof keep[k]);
                snprintf(keep[0], sizeof keep[0], "%s", line);
                total++;
            }
            int show = total < 30 ? total : 30;
            for (int k = show - 1; k >= 0; k--) if (keep[k][0]) printf("wlogend: %s", keep[k]);
            fclose(wf);
        }
    }
    /* Report weston liveness at end. */
    {
        int wst = 0;
        pid_t wr = waitpid(w, &wst, WNOHANG);
        if (wr == w) printf("xwayland-check: weston already dead st=%x\n", (unsigned)wst);
        else if (kill(w, 0) != 0) printf("xwayland-check: weston gone (kill 0 errno=%d)\n", errno);
        else printf("xwayland-check: weston alive\n");
    }
    kill(w, SIGTERM);
    waitpid(w, NULL, 0);
    if (fails) {
        printf("xwayland-check: FAILURES=%d\n", fails);
        return 1;
    }
    printf("XWAYLAND_OK\n");
    return 0;
}
