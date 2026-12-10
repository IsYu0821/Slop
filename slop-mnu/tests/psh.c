/* Minimal interactive shell: prompt, simple commands, pipes,
   background jobs (&, no wait + reap), cd/exit builtins,
   PATH lookup. SIGINT/SIGQUIT are ignored by the shell itself
   and reset to default in children (classic job-control-free
   behavior). musl-static, no line editing (the kernel canonical
   mode handles erase/kill). */
#define _POSIX_C_SOURCE 200809L
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <signal.h>
#include <sys/wait.h>
#include <fcntl.h>

#define MAXARGS 64
#define MAXLINE 4096
#define MAXSTAGES 8

static char line[MAXLINE];

static int readline_fd(char *buf, int cap) {
    int n = 0;
    while (n < cap - 1) {
        char c;
        ssize_t r = read(0, &c, 1);
        if (r <= 0) {
            if (n == 0) return (int)r;
            break;
        }
        buf[n++] = c;
        if (c == '\n') break;
    }
    buf[n] = 0;
    return n;
}

static int split(char *s, char **argv, int max) {
    int n = 0;
    char *p = s;
    while (*p == ' ' || *p == '\t') p++;
    while (*p && *p != '\n' && n < max - 1) {
        argv[n++] = p;
        while (*p && *p != ' ' && *p != '\t' && *p != '\n') p++;
        if (*p == 0 || *p == '\n') {
            if (*p == '\n') *p = 0; else *p = 0;
            break;
        }
        *p++ = 0;
        while (*p == ' ' || *p == '\t') p++;
    }
    argv[n] = 0;
    return n;
}

static void reap_bg(void) {
    int st;
    while (waitpid(-1, &st, WNOHANG) > 0) { }
}

static int builtin_echo(char **av) {
    for (int i = 1; av[i]; i++) {
        if (i > 1) write(1, " ", 1);
        write(1, av[i], strlen(av[i]));
    }
    write(1, "\n", 1);
    return 0;
}

static int run_pipeline(char ***stages, int ns, int bg) {
    int prev = -1;
    pid_t pids[MAXSTAGES];
    int np = 0;
    for (int i = 0; i < ns; i++) {
        int fds[2] = {-1, -1};
        int last = (i == ns - 1);
        if (!last && pipe(fds) != 0) {
            perror("psh: pipe");
            return 1;
        }
        pid_t p = fork();
        if (p < 0) {
            perror("psh: fork");
            if (!last) { close(fds[0]); close(fds[1]); }
            return 1;
        }
        if (p == 0) {
            signal(SIGINT, SIG_DFL);
            signal(SIGQUIT, SIG_DFL);
            if (prev != -1) {
                dup2(prev, 0);
                close(prev);
            }
            if (!last) {
                dup2(fds[1], 1);
                close(fds[0]);
                close(fds[1]);
            }
            char **av = stages[i];
            if (strcmp(av[0], "echo") == 0) {
                builtin_echo(av);
                _exit(0);
            }
            if (strcmp(av[0], "cd") == 0) {
                const char *d = av[1] ? av[1] : "/";
                if (chdir(d) != 0) dprintf(2, "psh: cd %s: %s\n", d, strerror(errno));
                _exit(0);
            }
            if (strcmp(av[0], "exit") == 0) {
                _exit(av[1] ? atoi(av[1]) : 0);
            }
            execvp(av[0], av);
            /* Fallback: /bin/<cmd>. */
            char path[256];
            snprintf(path, sizeof path, "/bin/%s", av[0]);
            execv(path, av);
            dprintf(2, "psh: not found: %s\n", av[0]);
            _exit(127);
        }
        if (prev != -1) close(prev);
        if (!last) {
            close(fds[1]);
            prev = fds[0];
        }
        pids[np++] = p;
    }
    if (bg) {
        printf("[%d]\n", (int)pids[np - 1]);
        fflush(stdout);
        return 0;
    }
    int rc = 0;
    for (int i = 0; i < np; i++) {
        int st = 0;
        if (waitpid(pids[i], &st, 0) > 0 && i == np - 1) {
            if (WIFEXITED(st)) rc = WEXITSTATUS(st);
            else if (WIFSIGNALED(st)) rc = 128 + WTERMSIG(st);
        }
    }
    return rc;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    signal(SIGINT, SIG_IGN);
    signal(SIGQUIT, SIG_IGN);
    for (;;) {
        reap_bg();
        if (write(1, "psh$ ", 5) < 0) return 0;
        int n = readline_fd(line, sizeof line);
        if (n <= 0) return 0;
        /* background? */
        int bg = 0;
        int len = (int)strlen(line);
        while (len > 0 && (line[len - 1] == '\n' || line[len - 1] == ' ' || line[len - 1] == '\t')) len--;
        if (len > 0 && line[len - 1] == '&') {
            bg = 1;
            line[len - 1] = 0;
        }
        /* split pipeline on '|' */
        char *stages[MAXSTAGES + 1];
        int ns = 0;
        {
            char *save = line;
            while (ns < MAXSTAGES && save) {
                char *bar = strchr(save, '|');
                if (bar) *bar = 0;
                stages[ns++] = save;
                save = bar ? bar + 1 : 0;
            }
        }
        if (ns == 0) continue;
        char *argvs[MAXSTAGES][MAXARGS];
        char **sv[MAXSTAGES + 1];
        int ok = 1;
        for (int i = 0; i < ns; i++) {
            if (split(stages[i], argvs[i], MAXARGS) == 0 || argvs[i][0][0] == 0) { ok = 0; break; }
            sv[i] = argvs[i];
        }
        if (!ok) {
            printf("psh: empty pipeline stage\n");
            continue;
        }
        /* builtins that must run in the shell (no fork): exit, cd */
        if (ns == 1 && strcmp(sv[0][0], "exit") == 0) {
            int code = sv[0][1] ? atoi(sv[0][1]) : 0;
            return code;
        }
        if (ns == 1 && strcmp(sv[0][0], "cd") == 0) {
            const char *d = sv[0][1] ? sv[0][1] : "/";
            if (chdir(d) != 0) printf("psh: cd %s: %s\n", d, strerror(errno));
            continue;
        }
        (void)run_pipeline(sv, ns, bg);
    }
    return 0;
}
