/* Bisect the guest-side test_int stall: import each stage of
 *   test.support -> test.test_grammar -> test.test_int
 * in a child process each, with markers, to see exactly which import
 * stops making progress in the guest. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <signal.h>
#include <unistd.h>

static int run_import(const char *mod) {
    pid_t pid = fork();
    if (pid == 0) {
        char code[512];
        snprintf(code, sizeof code,
            "import sys,faulthandler\n"
            "faulthandler.enable()\n"
            "print('PYB %s START', flush=True)\n"
            "import %s\n"
            "print('PYB %s OK', flush=True)\n", mod, mod, mod);
        char *argv[] = { "/mntpy/usr/bin/python3", "-S", "-u", "-X", "faulthandler", "-c", code, 0 };
        char *envp[] = { "PYTHONDONTWRITEBYTECODE=1", 0 };
        execve("/mntpy/usr/bin/python3", argv, envp);
        _exit(127);
    }
    /* Wait with a deadline: if the child stalls, ask faulthandler to
     * dump where it is stuck. */
    int st = 0;
    int done = 0;
    for (int i = 0; i < 300; i++) {
        pid_t rc = waitpid(pid, &st, WNOHANG);
        if (rc == pid) { done = 1; break; }
        if (rc < 0) break;
        usleep(200000); /* 200ms */
        if (i == 150) { /* ~30s: ask for a traceback dump */
            printf("PYB %s STALL: sending SIGUSR1\n", mod);
            fflush(stdout);
            kill(pid, SIGUSR1);
        }
    }
    if (!done) {
        printf("PYB %s WEDGED; killing\n", mod);
        kill(pid, SIGKILL);
        waitpid(pid, &st, 0);
    }
    printf("PYB %s child_rc=%d\n", mod, WIFEXITED(st) ? WEXITSTATUS(st) : -1);
    fflush(stdout);
    return 0;
}

int main(void) {
    mkdir("/mntpy", 0755);
    if (mount("vda", "/mntpy", "ext4", 0, NULL) != 0 &&
        mount("vda", "/mntpy", "ext2", 0, NULL) != 0) {
        printf("PYB_FAIL mount\n");
        return 1;
    }
    const char *mods[] = {
        "unittest",
        "unittest.mock",
        "_pylong",
        "test.support",
        "test.test_grammar",
        "test.test_int",
    };
    for (size_t i = 0; i < sizeof mods / sizeof mods[0]; i++) run_import(mods[i]);
    printf("PYB_DONE\n");
    return 0;
}
