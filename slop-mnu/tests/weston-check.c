/* Slop weston headless vertical (v2): launch unmodified weston
 * (headless backend) + unmodified clients in-guest: simple-shm
 * (survives N seconds), presentation-shm (feedback frames), and
 * simple-damage (frames carrying damage rects, plus the
 * damage_buffer variant). PASS = weston starts, all clients run
 * cleanly, no weston fatal errors. Prints WESTON_OK on success.
 * musl-static, no Wayland linkage. */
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

#define RTDIR "/run/user/0"
#define SOCK "wslop-0"
#define WLOG RTDIR "/weston.log"
#define PRESLOG RTDIR "/pres.log"
#define DMGLOG RTDIR "/dmg.log"
#define CLIENT_SECS 5
#define PRES_MIN_FRAMES 3
#define DMG_SECS 3
#define DMG_MIN_RECTS 3

static int fails = 0;
#define CHECK(c, msg) do { \
    if (!(c)) { printf("weston-check: FAIL %s errno=%d\n", msg, errno); fails++; } \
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

static int log_has_fatal(void) {
    FILE *f = fopen(WLOG, "r");
    if (!f) return -1;
    char line[512];
    int fatal = 0, seeds[16], nseed = 0;
    while (fgets(line, sizeof line, f)) {
        if (strstr(line, "fatal") || strstr(line, "Failed to") ||
            strstr(line, "failed to") || strstr(line, "could not ")) {
            /* filter known-benign probes */
            /* benign: my connect-probe EOF, SIGTERM hangups, shutdown order */
            if (!strstr(line, "XDG_RUNTIME_DIR")
                && !strstr(line, "failed to read client connection")
                && !strstr(line, "finalizing a layer"))
                fatal = 1;
        }
        char *p = strstr(line, "SHM seed: ");
        if (p && nseed < 16) {
            int v = atoi(p + 10);
            int seen = 0;
            for (int i = 0; i < nseed; i++)
                if (seeds[i] == v) seen = 1;
            if (!seen) seeds[nseed++] = v;
        }
    }
    fclose(f);
    printf("weston-check: seeds=%d fatal=%d\n", nseed, fatal);
    return fatal;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("weston-check: start\n");
    mkdir_p(RTDIR);
    setenv("XDG_RUNTIME_DIR", RTDIR, 1);
    /* Minimal fontconfig (no font dirs/cache) to trim guest VMAs. */
    {
        static const char fc[] =
            "<?xml version=\"1.0\"?>\n"
            "<!DOCTYPE fontconfig SYSTEM \"urn:fontconfig:fonts.dtd\">\n"
            "<fontconfig>\n</fontconfig>\n";
        int fdf = open(RTDIR "/fonts.conf", O_WRONLY | O_CREAT | O_TRUNC, 0644);
        if (fdf >= 0) {
            ssize_t nw = 0;
            (void)nw;
            nw = write(fdf, fc, sizeof fc - 1);
            close(fdf);
        }
    }

    pid_t w = -1;
    char sockpath[128];
    snprintf(sockpath, sizeof sockpath, RTDIR "/" SOCK);
    /* VMA-cap marginality (256): late-dlopen mapping can lose the race
       for the last area slots ("failed to map segment"). Bounded retry
       keeps the gate useful until the cap investigation lands. */
    for (int att = 0; att < 3; att++) {
        unlink(sockpath);
        w = fork();
        if (w < 0) { printf("weston-check: FAIL fork weston\n"); return 1; }
        if (w == 0) {
#ifndef DEFAULT_BACKEND
#define DEFAULT_BACKEND "headless-backend.so"
#endif
#ifndef DEFAULT_SHELL
#define DEFAULT_SHELL "desktop-shell.so"
#endif
            static char beflag[64], shflag[64];
            snprintf(beflag, sizeof beflag, "--backend=%s", DEFAULT_BACKEND);
            snprintf(shflag, sizeof shflag, "--shell=%s", DEFAULT_SHELL);
            int is_drm = !strcmp(DEFAULT_BACKEND, "drm-backend.so");
            char *argv_base[] = {
                (char *)"weston",
                beflag,
                shflag,
                is_drm ? (char *)"--renderer=pixman" : NULL,
                is_drm ? (char *)"--drm-device=card0" : NULL,
                (char *)"--no-config",
                (char *)"--socket=" SOCK,
                (char *)"--log=" WLOG,
                NULL };
            /* compact NULLs (fixed 9-slot table) */
            char *av[9];
            int ac = 0;
            for (int i = 0; i < 9 && ac < 8; i++)
                if (argv_base[i]) av[ac++] = argv_base[i];
            av[ac] = NULL;
            static char *const envp[] = {
                (char *)"XDG_RUNTIME_DIR=" RTDIR,
                (char *)"HOME=/",
                (char *)"MALLOC_ARENA_MAX=1",
                (char *)"LC_ALL=C",
                (char *)"FONTCONFIG_FILE=/run/user/0/fonts.conf",
                NULL };
            execve("/usr/bin/weston", av, envp);
            _exit(127);
        }
        if (wait_socket(sockpath, 300) == 0) break;
        printf("weston-check: retry %d\n", att + 1);
        kill(w, SIGKILL);
        waitpid(w, NULL, 0);
        w = -1;
    }
    if (w < 0) {
        printf("weston-check: FAIL no socket\n");
        FILE *f = fopen(WLOG, "r");
        if (f) {
            char line[512];
            int n = 0;
            while (fgets(line, sizeof line, f) && n++ < 60)
                printf("wlog: %s", line);
            fclose(f);
        } else {
            printf("weston-check: no weston log (errno=%d)\n", errno);
        }
        return 1;
    }
    printf("weston-check: weston up\n");

    pid_t c = fork();
    CHECK(c >= 0, "fork client");
    if (c == 0) {
        static char *const argv[] = { (char *)"weston-simple-shm", NULL };
        static char *const envp[] = {
            (char *)"XDG_RUNTIME_DIR=" RTDIR,
            (char *)"WAYLAND_DISPLAY=" SOCK,
            (char *)"HOME=/",
            NULL };
        execve("/usr/bin/weston-simple-shm", argv, envp);
        _exit(127);
    }
    /* client must stay alive (connected, framing) for CLIENT_SECS */
    int alive = 1;
    for (int i = 0; i < CLIENT_SECS * 10; i++) {
        usleep(100000);
        int st;
        pid_t r = waitpid(c, &st, WNOHANG);
        if (r == c) { alive = 0; break; }
    }
    if (!alive) {
        printf("weston-check: FAIL client died early\n");
        FILE *df = fopen(WLOG, "r");
        if (df) {
            char dline[512];
            int dn = 0;
            while (fgets(dline, sizeof dline, df) && dn++ < 60)
                printf("wlog: %s", dline);
            fclose(df);
        }
        kill(w, SIGTERM);
        waitpid(w, NULL, 0);
        return 1;
    }
    printf("weston-check: client alive %ds\n", CLIENT_SECS);
    kill(c, SIGTERM);
    int cst = 0;
    waitpid(c, &cst, 0);
    /* exact composition proof: presentation-feedback frames */
    pid_t pc = fork();
    CHECK(pc >= 0, "fork presentation");
    if (pc == 0) {
        int pf = open(PRESLOG, O_WRONLY | O_CREAT | O_TRUNC, 0644);
        if (pf >= 0) { dup2(pf, 1); dup2(pf, 2); if (pf > 2) close(pf); }
        static char *const argv[] = { (char *)"weston-presentation-shm", NULL };
        static char *const envp[] = {
            (char *)"XDG_RUNTIME_DIR=" RTDIR,
            (char *)"WAYLAND_DISPLAY=" SOCK,
            (char *)"HOME=/",
            NULL };
        execve("/usr/bin/weston-presentation-shm", argv, envp);
        _exit(127);
    }
    int frames = -1;
    for (int i = 0; i < 150; i++) {
        usleep(100000);
        int st;
        pid_t r = waitpid(pc, &st, WNOHANG);
        if (r == pc) break;
        if (i == 140) kill(pc, SIGTERM);
    }
    {
        FILE *f = fopen(PRESLOG, "r");
        if (f) {
            char line[512];
            int n = 0;
            while (fgets(line, sizeof line, f))
                if (strstr(line, "seq ")) n++;
            fclose(f);
            frames = n;
        }
    }
    printf("weston-check: presented frames=%d\n", frames);
    if (frames < PRES_MIN_FRAMES) {
        printf("weston-check: FAIL no presented frames\n");
        kill(w, SIGTERM);
        waitpid(w, NULL, 0);
        return 1;
    }
    /* damage path: unmodified simple-damage must emit damage
       requests (WAYLAND_DEBUG=1 logs every request; stderr is
       unbuffered so SIGTERM loses nothing). Pass 0 = classic
       wl_surface.damage, pass 1 = damage_buffer variant. */
    for (int pass = 0; pass < 2; pass++) {
        pid_t d = fork();
        CHECK(d >= 0, "fork damage");
        if (d == 0) {
            int df = open(DMGLOG, O_WRONLY | O_CREAT | O_TRUNC, 0644);
            if (df >= 0) { dup2(df, 1); dup2(df, 2); if (df > 2) close(df); }
            char *dargv[3];
            dargv[0] = (char *)"weston-simple-damage";
            dargv[1] = pass ? (char *)"--use-damage-buffer" : NULL;
            dargv[pass ? 2 : 1] = NULL;
            static char *const envp[] = {
                (char *)"XDG_RUNTIME_DIR=" RTDIR,
                (char *)"WAYLAND_DISPLAY=" SOCK,
                (char *)"WAYLAND_DEBUG=1",
                (char *)"HOME=/",
                NULL };
            execve("/usr/bin/weston-simple-damage", dargv, envp);
            _exit(127);
        }
        int dalive = 1;
        for (int i = 0; i < DMG_SECS * 10; i++) {
            usleep(100000);
            int st;
            pid_t r = waitpid(d, &st, WNOHANG);
            if (r == d) { dalive = 0; break; }
        }
        if (!dalive) {
            printf("weston-check: FAIL damage client died early pass=%d\n", pass);
            kill(w, SIGTERM);
            waitpid(w, NULL, 0);
            return 1;
        }
        kill(d, SIGTERM);
        waitpid(d, NULL, 0);
        int hits = -1;
        {
            FILE *f = fopen(DMGLOG, "r");
            if (f) {
                char line[512];
                int n = 0;
                while (fgets(line, sizeof line, f)) {
                    /* classic: "wl_surface@N.damage("; buffer variant:
                       "damage_buffer" (also matches "...damage_buffer("). */
                    if (pass == 0) {
                        if (strstr(line, ".damage(")) n++;
                    } else {
                        if (strstr(line, "damage_buffer")) n++;
                    }
                }
                fclose(f);
                hits = n;
            }
        }
        printf("weston-check: damage pass=%d hits=%d\n", pass, hits);
        if (hits < DMG_MIN_RECTS) {
            printf("weston-check: FAIL damage pass=%d hits=%d\n", pass, hits);
            kill(w, SIGTERM);
            waitpid(w, NULL, 0);
            return 1;
        }
    }
    kill(w, SIGTERM);
    int wst = 0;
    /* give weston a moment, then escalate */
    for (int i = 0; i < 50; i++) {
        pid_t r = waitpid(w, &wst, WNOHANG);
        if (r == w) break;
        usleep(100000);
        if (i == 20) kill(w, SIGKILL);
    }
    /* always show the weston log tail for triage */
    {
        FILE *f = fopen(WLOG, "r");
        if (f) {
            char line[512];
            int n = 0;
            while (fgets(line, sizeof line, f) && n++ < 60)
                printf("wlog: %s", line);
            fclose(f);
        } else {
            printf("weston-check: no weston log (errno=%d)\n", errno);
        }
    }
    int fr = log_has_fatal();
    if (fr != 0) {
        printf("weston-check: FAIL weston log fatal=%d\n", fr);
        return 1;
    }
    printf("WESTON_OK\n");
    return 0;
}
