/* Python speed probe: mounts the guest root disk and times a fixed
 * CPU-bound loop in the unmodified CPython on disk. Prints guest
 * wall-clock deltas so boot-to-exit timing is visible in the serial log. */
#include <stdio.h>
#include <unistd.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>

static double now(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}

int main(void) {
    mkdir("/mntpy", 0755);
    if (mount("vda", "/mntpy", "ext4", 0, NULL) != 0 &&
        mount("vda", "/mntpy", "ext2", 0, NULL) != 0) {
        printf("PYTIME_FAIL mount\n");
        return 1;
    }
    double t0 = now();
    printf("PYTIME t0=%.3f\n", t0);
    fflush(stdout);
    pid_t pid = fork();
    if (pid == 0) {
        char *argv[] = {
            "/mntpy/usr/bin/python3", "-S", "-u", "-c",
            "import time\n"
            "t=time.time()\n"
            "s=0\n"
            "for i in range(200000): s+=i*i\n"
            "print('PYTIME_LOOP %.3f s=%d' % (time.time()-t, s))\n",
            0
        };
        char *envp[] = { "PYTHONDONTWRITEBYTECODE=1", 0 };
        execve("/mntpy/usr/bin/python3", argv, envp);
        _exit(127);
    }
    int st = 0;
    waitpid(pid, &st, 0);
    printf("PYTIME child_done rc=%d dt=%.3f\n", WIFEXITED(st) ? WEXITSTATUS(st) : -1, now() - t0);
    fflush(stdout);
    return 0;
}
