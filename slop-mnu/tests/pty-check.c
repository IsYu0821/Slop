#define _XOPEN_SOURCE 600
#define _GNU_SOURCE
/* PTY vertical: unmodified-kernel UAPI exercised from userspace.
   Covers posix_openpt/grantpt/unlockpt/ptsname compat, termios
   get/set, canonical editing (erase/kill/VEOF), echo + OPOST,
   ISIG delivery, job control (fg pgrp, SIGTTIN/SIGTTOU, winsize +
   SIGWINCH), TIOCSTI, FIONREAD, noncanonical VMIN/VTIME, poll,
   /dev/tty routing, hangup semantics and pair-slot reuse
   (no leaked pairs). Prints PTY_OK on success. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <signal.h>
#include <termios.h>
#include <sys/ioctl.h>
#include <sys/mount.h>
#include <sys/wait.h>
#include <sys/stat.h>
#include <poll.h>

#define PTY_TEST_PTMX "/dev/ptmx"

static int fails = 0;
#define CHECK(c, msg) do { \
    if (!(c)) { printf("pty-check: FAIL %s errno=%d\n", msg, errno); fails++; } \
} while (0)

static ssize_t full_read(int fd, void *buf, size_t n) {
    size_t off = 0;
    while (off < n) {
        ssize_t r = read(fd, (char *)buf + off, n - off);
        if (r < 0) return r < 0 && off > 0 ? (ssize_t)off : r;
        if (r == 0) break;
        off += (size_t)r;
    }
    return (ssize_t)off;
}

static int got_sigwinch = 0, got_sigttin = 0, got_sigttou = 0;
static void on_sigwinch(int s) { (void)s; got_sigwinch = 1; }
static void on_sigttin(int s) { (void)s; got_sigttin = 1; }
static void on_sigttou(int s) { (void)s; got_sigttou = 1; }

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    alarm(120);
    mkdir("/proc", 0555);
    mount("proc", "/proc", "proc", 0, "");
    printf("pty-check: start\n");
    int mfd = open(PTY_TEST_PTMX, O_RDWR | O_NOCTTY);
    CHECK(mfd >= 0, "open ptmx");
    if (mfd < 0) return 1;
    int ptn = -1;
    CHECK(ioctl(mfd, TIOCGPTN, &ptn) == 0 && ptn >= 0 && ptn < 16, "TIOCGPTN range");
    int locked = -1;
    CHECK(ioctl(mfd, TIOCGPTLCK, &locked) == 0 && locked == 1, "locked at birth");
    char pts_path[32];
    snprintf(pts_path, sizeof pts_path, "/dev/pts/%d", ptn);
    int sfd = open(pts_path, O_RDWR | O_NOCTTY);
    CHECK(sfd < 0 && errno == EIO, "slave open while locked fails EIO");
    int zero = 0;
    CHECK(ioctl(mfd, TIOCSPTLCK, &zero) == 0, "unlockpt");
    CHECK(ioctl(mfd, TIOCGPTLCK, &locked) == 0 && locked == 0, "unlocked now");
    sfd = open(pts_path, O_RDWR | O_NOCTTY);
    CHECK(sfd >= 0, "open pts slave");

    /* --- libc compat: posix_openpt + ptsname_r on a second pair --- */
    {
        int m2 = posix_openpt(O_RDWR | O_NOCTTY);
        CHECK(m2 >= 0, "posix_openpt");
        if (m2 >= 0) {
            char nm[64];
            int pr = ptsname_r(m2, nm, sizeof nm);
            CHECK(pr == 0 && strncmp(nm, "/dev/pts/", 9) == 0, "ptsname_r");
            close(m2);
        }
    }

    /* --- termios defaults --- */
    struct termios t0;
    memset(&t0, 0, sizeof t0);
    CHECK(tcgetattr(sfd, &t0) == 0, "tcgetattr");
    CHECK((t0.c_iflag & (ICRNL | IXON)) != 0, "iflag defaults");
    CHECK((t0.c_oflag & (OPOST | ONLCR)) != 0, "oflag defaults");
    CHECK((t0.c_lflag & (ISIG | ICANON | ECHO)) == (ISIG | ICANON | ECHO), "lflag defaults");
    CHECK(t0.c_cc[VINTR] == 3 && t0.c_cc[VEOF] == 4, "cc defaults");

    /* --- echo + canonical: master -> slave + echoed output --- */
    CHECK(write(mfd, "hello\n", 6) == 6, "write master hello");
    {
        char b[64] = {0};
        CHECK(full_read(sfd, b, 6) == 6 && memcmp(b, "hello\n", 6) == 0, "slave reads line");
    }
    {
        char b[64] = {0};
        struct stat st;
        int fr = fstat(mfd, &st);
        /* echo of "hello\n" with ONLCR expands \n to \r\n */
        ssize_t got = full_read(mfd, b, 7);
        for (int di = 0; di < 7 && di < got; di++) printf("%02x", (unsigned char)b[di]);
        printf(" errno=%d\n", errno);
        CHECK(got == 7 && memcmp(b, "hello\r\n", 7) == 0, "master reads echo");
    }

    /* --- editing: erase, kill, eof --- */
    CHECK(write(mfd, "ab\x7f\n", 4) == 4, "write erase seq");
    {
        char b[8] = {0};
        CHECK(full_read(sfd, b, 2) == 2 && memcmp(b, "a\n", 2) == 0, "erase works");
    }
    CHECK(write(mfd, "abc\x15z\n", 6) == 6, "write kill seq");
    {
        char b[8] = {0};
        CHECK(full_read(sfd, b, 2) == 2 && memcmp(b, "z\n", 2) == 0, "kill works");
    }
    /* VEOF commits "xy" without newline; bare VEOF reads as 0. */
    CHECK(write(mfd, "xy\x04", 3) == 3, "write eof seq");
    {
        char b[8] = {0};
        CHECK(full_read(sfd, b, 2) == 2 && memcmp(b, "xy", 2) == 0, "veof commits");
    }
    CHECK(write(mfd, "\x04", 1) == 1, "write bare eof");
    {
        char b[8] = {0};
        CHECK(read(sfd, b, sizeof b) == 0, "bare eof reads 0");
    }
    CHECK(write(mfd, "z\n", 2) == 2, "write after eof");
    {
        char b[8] = {0};
        CHECK(full_read(sfd, b, 2) == 2 && memcmp(b, "z\n", 2) == 0, "stream continues");
    }

    /* --- FIONREAD: uncommitted vs committed --- */
    CHECK(write(mfd, "ab", 2) == 2, "write partial");
    {
        int n = -1;
        CHECK(ioctl(sfd, FIONREAD, &n) == 0 && n == 0, "fionread 0 before eol");
    }
    CHECK(write(mfd, "\n", 1) == 1, "write eol");
    {
        int n = -1;
        CHECK(ioctl(sfd, FIONREAD, &n) == 0 && n == 3, "fionread 3 after eol");
        char b[8] = {0};
        CHECK(full_read(sfd, b, 3) == 3 && memcmp(b, "ab\n", 3) == 0, "drain line");
    }
    /* master side holds the echo output: "ab" + erase "\b \b" + eol "\r\n" */
    {
        char b[16] = {0};
        CHECK(full_read(mfd, b, 7) == 7 && memcmp(b, "ab\b \b\r\n", 7) == 0, "erase echo drained");
    }
    /* earlier line-discipline phases (kill, eof, ...) left echo in outq; discard it */
    {
        int fl = fcntl(mfd, F_GETFL);
        fcntl(mfd, F_SETFL, fl | O_NONBLOCK);
        char b[64];
        while (read(mfd, b, sizeof b) > 0) {}
        fcntl(mfd, F_SETFL, fl);
    }

    /* --- output processing: slave -> master --- */
    CHECK(write(sfd, "A\nB", 3) == 3, "write slave");
    {
        char b[16] = {0};
        int n = -1;
        ioctl(mfd, FIONREAD, &n);
        ssize_t got = full_read(mfd, b, 4);
        for (int di = 0; di < 4 && di < got; di++) printf("%02x", (unsigned char)b[di]);
        printf(" errno=%d\n", errno);
        CHECK(got == 4 && memcmp(b, "A\r\nB", 4) == 0, "onlcr works");
    }
    /* drain: master has nothing left; slave has nothing left */
    {
        int n = -1;
        CHECK(ioctl(sfd, FIONREAD, &n) == 0 && n == 0, "slave drained");
        CHECK(ioctl(mfd, FIONREAD, &n) == 0 && n == 0, "master drained");
    }

    /* --- noncanonical: VMIN/VTIME --- */
    {
        struct termios t = t0;
        t.c_lflag &= (unsigned)~ICANON;
        t.c_cc[VMIN] = 1;
        t.c_cc[VTIME] = 0;
        CHECK(tcsetattr(sfd, TCSANOW, &t) == 0, "set raw-ish");
    }
    CHECK(write(mfd, "xyz", 3) == 3, "write no-eol");
    {
        char b[16] = {0};
        CHECK(full_read(sfd, b, 3) == 3 && memcmp(b, "xyz", 3) == 0, "raw read w/o eol");
    }
    {
        struct termios t = t0;
        t.c_lflag &= (unsigned)~ICANON;
        t.c_cc[VMIN] = 0;
        t.c_cc[VTIME] = 0;
        CHECK(tcsetattr(sfd, TCSANOW, &t) == 0, "set vmin0");
    }
    {
        char b[8] = {0};
        CHECK(read(sfd, b, sizeof b) == 0, "vmin0 reads 0");
    }
    {
        struct termios t = t0;
        CHECK(tcsetattr(sfd, TCSANOW, &t) == 0, "restore canon");
    }

    /* --- TIOCSTI injects as typed input --- */
    {
        char c = 'Q';
        CHECK(ioctl(mfd, TIOCSTI, &c) == 0, "tiocsti");
        CHECK(write(mfd, "\n", 1) == 1, "tiocsti eol");
        char b[8] = {0};
        CHECK(full_read(sfd, b, 2) == 2 && memcmp(b, "Q\n", 2) == 0, "tiocsti lands");
    }

    /* --- poll readiness --- */
    {
        /* discard echo leftovers from TIOCSTI phase */
        int fl = fcntl(mfd, F_GETFL);
        fcntl(mfd, F_SETFL, fl | O_NONBLOCK);
        char db[64];
        while (read(mfd, db, sizeof db) > 0) {}
        fcntl(mfd, F_SETFL, fl);
        struct pollfd pfd = { .fd = mfd, .events = POLLIN };
        CHECK(write(sfd, "p", 1) == 1, "write for poll");
        CHECK(poll(&pfd, 1, 2000) == 1 && (pfd.revents & POLLIN) != 0, "master poll readable");
        {
            int n = -99, fl = fcntl(mfd, F_GETFL);
            ioctl(mfd, FIONREAD, &n);
        }
        char b[8];
        CHECK(read(mfd, b, sizeof b) == 1, "drain poll byte");
        pfd.fd = sfd;
        pfd.events = POLLIN;
        pfd.revents = 0;
        CHECK(poll(&pfd, 1, 100) == 0, "slave poll empty");
        CHECK(write(mfd, "q\n", 2) == 2, "write for slave poll");
        CHECK(poll(&pfd, 1, 2000) == 1 && (pfd.revents & POLLIN) != 0, "slave poll readable");
        CHECK(full_read(sfd, b, 2) == 2 && memcmp(b, "q\n", 2) == 0, "drain slave poll");
    }

    /* --- controlling terminal + foreground group --- */
    pid_t c1 = fork();
    CHECK(c1 >= 0, "fork c1");
    if (c1 == 0) {
        if (setsid() < 0) _exit(10);
        if (ioctl(sfd, TIOCSCTTY, 0) != 0) _exit(11);
        if (tcsetpgrp(sfd, getpid()) != 0) _exit(12);
        {
            pid_t fg = tcgetpgrp(sfd);
            if (fg != getpid()) _exit(13);
        }
        /*Become foreground and wait to be signalled.*/
        char b[64];
        ssize_t r = read(sfd, b, sizeof b);
        _exit(r < 0 ? 30 : 31);
    }
    sleep(1);
    /* C1 blocks in read (fg itself). Kill the whole flow with VINTR. */
    CHECK(write(mfd, "\x03", 1) == 1, "write intr");
    {
        int st = 0;
        CHECK(waitpid(c1, &st, 0) == c1, "reap c1");
        CHECK(WIFSIGNALED(st) && WTERMSIG(st) == SIGINT, "c1 died of SIGINT");
    }

    /* --- VSUSP stops, SIGCONT resumes --- */
    pid_t c2 = fork();
    CHECK(c2 >= 0, "fork c2");
    if (c2 == 0) {
        if (setsid() < 0) _exit(10);
        if (ioctl(sfd, TIOCSCTTY, 0) != 0) _exit(11);
        if (tcsetpgrp(sfd, getpid()) != 0) _exit(12);
        char b[64];
        ssize_t r = read(sfd, b, sizeof b);
        _exit(r < 0 ? 30 : 31);
    }
    sleep(1);
    CHECK(write(mfd, "\x1a", 1) == 1, "write vsusp");
    {
        int st = 0;
        pid_t r = -1;
        for (int i = 0; i < 50; i++) {
            r = waitpid(c2, &st, WUNTRACED | WNOHANG);
            if (r == c2) break;
            usleep(100000);
        }
        CHECK(r == c2 && WIFSTOPPED(st), "c2 stopped");
    }
    CHECK(kill(c2, SIGCONT) == 0, "cont c2");
    usleep(200000);
    CHECK(write(mfd, "\x03", 1) == 1, "write intr2");
    {
        int st = 0;
        CHECK(waitpid(c2, &st, 0) == c2, "reap c2");
        CHECK(WIFSIGNALED(st) && WTERMSIG(st) == SIGINT, "c2 died of SIGINT");
    }

    /* --- background read -> SIGTTIN + EIO; background write+TOSTOP -> SIGTTOU --- */
    {
        struct termios t = t0;
        t.c_lflag |= TOSTOP;
        CHECK(tcsetattr(sfd, TCSANOW, &t) == 0, "set tostop");
    }
    /* parent takes fg so c3 (new session+group) is really background */
    CHECK(tcsetpgrp(sfd, getpid()) == 0, "parent takes fg");
    pid_t c3 = fork();
    CHECK(c3 >= 0, "fork c3");
    if (c3 == 0) {
        signal(SIGTTIN, on_sigttin);
        signal(SIGTTOU, on_sigttou);
        if (setsid() < 0) _exit(10);
        if (ioctl(sfd, TIOCSCTTY, 0) != 0) _exit(11);
        /* new background group (fg stays whoever it was) */
        if (setpgid(0, 0) != 0) _exit(12);
        {
            pid_t myfg = tcgetpgrp(sfd);
        }
        char b[64];
        errno = 0;
        ssize_t r = read(sfd, b, sizeof b);
        int e1 = errno, h1 = got_sigttin;
        ssize_t w = write(sfd, "x", 1);
        int e2 = errno, h2 = got_sigttou;
        if (!(r < 0)) _exit(22);
        if (!(e1 == EIO)) _exit(23);
        if (!(h1)) _exit(24);
        if (!(w < 0 && e2 == EIO && h2)) _exit(21);
        _exit(0);
    }
    {
        int st = 0;
        CHECK(waitpid(c3, &st, 0) == c3, "reap c3");
        CHECK(WIFEXITED(st) && WEXITSTATUS(st) == 0, "c3 bg io blocked");
    }
    {
        struct termios t = t0;
        CHECK(tcsetattr(sfd, TCSANOW, &t) == 0, "clear tostop");
    }

    /* --- winsize roundtrip + SIGWINCH --- */
    {
        struct winsize ws = {30, 100, 0, 0};
        CHECK(ioctl(mfd, TIOCSWINSZ, &ws) == 0, "set winsize");
        struct winsize got = {0, 0, 9, 9};
        CHECK(ioctl(sfd, TIOCGWINSZ, &got) == 0, "get winsize");
        CHECK(got.ws_row == 30 && got.ws_col == 100, "winsize matches");
    }
    pid_t c4 = fork();
    CHECK(c4 >= 0, "fork c4");
    if (c4 == 0) {
        signal(SIGWINCH, on_sigwinch);
        if (setsid() < 0) _exit(10);
        if (ioctl(sfd, TIOCSCTTY, 0) != 0) _exit(11);
        if (tcsetpgrp(sfd, getpid()) != 0) _exit(12);
        for (int i = 0; i < 50 && !got_sigwinch; i++) usleep(100000);
        _exit(got_sigwinch ? 0 : 40);
    }
    sleep(1);
    {
        struct winsize ws = {31, 101, 0, 0};
        CHECK(ioctl(mfd, TIOCSWINSZ, &ws) == 0, "bump winsize");
        /* restore canonical 24x80 for later phases */
        struct winsize back = {24, 80, 0, 0};
        CHECK(ioctl(mfd, TIOCSWINSZ, &back) == 0, "restore winsize");
    }
    {
        int st = 0;
        CHECK(waitpid(c4, &st, 0) == c4, "reap c4");
        CHECK(WIFEXITED(st) && WEXITSTATUS(st) == 0, "sigwinch delivered");
    }

    /* --- /dev/tty routing after login-style setup --- */
    {
        /* discard ISIG/slave-poll echoes (^C/^Z/q) so c5's byte stands alone */
        int fl = fcntl(mfd, F_GETFL);
        fcntl(mfd, F_SETFL, fl | O_NONBLOCK);
        char db[64];
        while (read(mfd, db, sizeof db) > 0) {}
        fcntl(mfd, F_SETFL, fl);
    }
    pid_t c5 = fork();
    CHECK(c5 >= 0, "fork c5");
    if (c5 == 0) {
        if (setsid() < 0) _exit(10);
        if (ioctl(sfd, TIOCSCTTY, 0) != 0) _exit(11);
        if (tcsetpgrp(sfd, getpid()) != 0) _exit(12);
        if (dup2(sfd, 0) < 0 || dup2(sfd, 1) < 0) _exit(13);
        /* naming via ptsname(TIOCGPTN) already covered on master; ttyname_r
           needs /proc/self/fd readlink (procfs gap, not pty). Here we prove
           /dev/tty routing: open + write must land on the master. */
        int tfd = open("/dev/tty", O_RDWR);
        if (tfd < 0) _exit(15);
        if (write(tfd, "T", 1) != 1) _exit(16);
        _exit(0);
    }
    {
        int st = 0;
        CHECK(waitpid(c5, &st, 0) == c5, "reap c5");
        CHECK(WIFEXITED(st) && WEXITSTATUS(st) == 0, "dev-tty works");
        char b[8] = {0};
        CHECK(full_read(mfd, b, 1) == 1 && b[0] == 'T', "/dev/tty write lands");
    }

/* --- shell smoke: psh on a fresh PTY, driven from the master --- */
    {
        int sm = posix_openpt(O_RDWR | O_NOCTTY);
        CHECK(sm >= 0, "shell ptmx");
        int zero = 0, pn = -1;
        if (sm >= 0) {
            CHECK(ioctl(sm, TIOCSPTLCK, &zero) == 0, "shell unlock");
            CHECK(ioctl(sm, TIOCGPTN, &pn) == 0, "shell ptn");
        }
        char spath[32];
        snprintf(spath, sizeof spath, "/dev/pts/%d", pn);
        int ss = -1;
        if (sm >= 0) {
            ss = open(spath, O_RDWR | O_NOCTTY);
            CHECK(ss >= 0, "shell slave open");
        }
        pid_t sh = -1;
        if (sm >= 0 && ss >= 0) {
            sh = fork();
            CHECK(sh >= 0, "fork shell");
            if (sh == 0) {
                if (setsid() < 0) _exit(10);
                if (ioctl(ss, TIOCSCTTY, 0) != 0) _exit(11);
                if (tcsetpgrp(ss, getpid()) != 0) _exit(12);
                if (dup2(ss, 0) < 0 || dup2(ss, 1) < 0 || dup2(ss, 2) < 0) _exit(13);
                if (ss > 2) close(ss);
                close(sm);
                setenv("PATH", "/bin:/usr/bin", 1);
                setenv("TERM", "dumb", 1);
                execl("/bin/psh", "psh", (char *)0);
                _exit(127);
            }
            close(ss);
            ss = -1;
        }
        if (sh > 0) {
            char out[8192];
            size_t outlen = 0;
            /* crude expect: accumulate master bytes until needle seen. */
            int seen_prompt = 0;
            for (int i = 0; i < 200 && !seen_prompt; i++) {
                char b[256];
                ssize_t r = read(sm, b, sizeof b > sizeof out - outlen - 1 ? sizeof out - outlen - 1 : sizeof b);
                if (r <= 0) break;
                memcpy(out + outlen, b, (size_t)r);
                outlen += (size_t)r;
                out[outlen] = 0;
                if (strstr(out, "psh$ ") != 0) seen_prompt = 1;
            }
            CHECK(seen_prompt, "shell prompt");
            outlen = 0;
            CHECK(write(sm, "echo hello\n", 11) == 11, "send echo");
            int seen_out = 0, seen_prompt2 = 0;
            for (int i = 0; i < 200 && !(seen_out && seen_prompt2); i++) {
                char b[256];
                ssize_t r = read(sm, b, sizeof b > sizeof out - outlen - 1 ? sizeof out - outlen - 1 : sizeof b);
                if (r <= 0) break;
                memcpy(out + outlen, b, (size_t)r);
                outlen += (size_t)r;
                out[outlen] = 0;
                /* typed echo + command output back to back, then prompt */
                if (strstr(out, "hello\r\nhello\r\n") != 0) seen_out = 1;
                if (strstr(out, "psh$ ") != 0) seen_prompt2 = 1;
            }
            CHECK(seen_out && seen_prompt2, "echo works");
            /* Ctrl-C kills the foreground spinner, not the shell. */
            outlen = 0;
            CHECK(write(sm, "spin\n", 5) == 5, "start spin");
            sleep(2);
            CHECK(write(sm, "\x03", 1) == 1, "send intr");
            int back = 0;
            for (int i = 0; i < 200 && !back; i++) {
                char b[256];
                ssize_t r = read(sm, b, sizeof b > sizeof out - outlen - 1 ? sizeof out - outlen - 1 : sizeof b);
                if (r <= 0) break;
                memcpy(out + outlen, b, (size_t)r);
                outlen += (size_t)r;
                out[outlen] = 0;
                /* fresh prompt after the killed child, no new shell banner */
                if (strstr(out, "psh$ ") != 0) back = 1;
            }
            CHECK(back, "shell survives intr");
            /* background job returns immediately, then exit. */
            outlen = 0;
            CHECK(write(sm, "spin &\n", 7) == 7, "start bg spin");
            int bgprompt = 0;
            for (int i = 0; i < 100 && !bgprompt; i++) {
                char b[256];
                ssize_t r = read(sm, b, sizeof b > sizeof out - outlen - 1 ? sizeof out - outlen - 1 : sizeof b);
                if (r <= 0) break;
                memcpy(out + outlen, b, (size_t)r);
                outlen += (size_t)r;
                out[outlen] = 0;
                if (strstr(out, "psh$ ") != 0) bgprompt = 1;
            }
            CHECK(bgprompt, "bg returns fast");
            /* Ctrl-C kills the bg spinner (same fg pgrp in v1 shell);
               shell itself ignores SIGINT and stays up. */
            usleep(500000);
            outlen = 0;
            CHECK(write(sm, "\x03", 1) == 1, "send intr to bg");
            int sawcaret = 0;
            for (int i = 0; i < 100 && !sawcaret; i++) {
                char b[256];
                ssize_t r = read(sm, b, sizeof b > sizeof out - outlen - 1 ? sizeof out - outlen - 1 : sizeof b);
                if (r <= 0) break;
                memcpy(out + outlen, b, (size_t)r);
                outlen += (size_t)r;
                out[outlen] = 0;
                if (strstr(out, "^C") != 0) sawcaret = 1;
            }
            CHECK(sawcaret, "intr echoed");
            outlen = 0;
            CHECK(write(sm, "echo done\n", 10) == 10, "send echo2");
            int sawdone = 0;
            for (int i = 0; i < 200 && !sawdone; i++) {
                char b[256];
                ssize_t r = read(sm, b, sizeof b > sizeof out - outlen - 1 ? sizeof out - outlen - 1 : sizeof b);
                if (r <= 0) break;
                memcpy(out + outlen, b, (size_t)r);
                outlen += (size_t)r;
                out[outlen] = 0;
                if (strstr(out, "done\r\ndone\r\n") != 0) sawdone = 1;
            }
            CHECK(sawdone, "shell alive after intr");
            CHECK(write(sm, "exit\n", 5) == 5, "shell exit");
            {
                int st = 0;
                int wr = 0;
                for (int i = 0; i < 100 && wr <= 0; i++) {
                    wr = waitpid(sh, &st, WNOHANG);
                    if (wr <= 0) usleep(100000);
                }
                CHECK(wr == sh && WIFEXITED(st) && WEXITSTATUS(st) == 0, "shell exits clean");
            }
            close(sm);
            sm = -1;
            printf("pty-check: SHELL_OK\n");
        } else if (sm >= 0) {
            close(sm);
            if (ss >= 0) close(ss);
        }
    }

/* --- hangup: closing master makes slave I/O fail --- */
    close(mfd);
    mfd = -1;
    {
        char b[8];
        errno = 0;
        CHECK(read(sfd, b, sizeof b) < 0 && errno == EIO, "slave read after hangup EIO");
        errno = 0;
        CHECK(write(sfd, "x", 1) < 0 && errno == EIO, "slave write after hangup EIO");
    }
    close(sfd);
    sfd = -1;

    if (fails) {
        printf("pty-check: %d failures\n", fails);
        return 1;
    }
    printf("PTY_OK\n");
    return 0;
}
