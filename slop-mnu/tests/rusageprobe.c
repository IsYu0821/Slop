/* RUSAGE probe: reports what the guest's resource module returns for
 * RUSAGE_SELF and RUSAGE_CHILDREN, and whether getrusage accepts each. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/wait.h>

int main(void) {
    mkdir("/mntpy", 0755);
    if (mount("vda", "/mntpy", "ext4", 0, NULL) != 0 &&
        mount("vda", "/mntpy", "ext2", 0, NULL) != 0) {
        printf("RPROBE_FAIL mount\n");
        return 1;
    }
    pid_t pid = fork();
    if (pid == 0) {
        char *argv[] = {
            "/mntpy/usr/bin/python3", "-S", "-u", "-c",
            "import resource\n"
            "print('SELF', resource.RUSAGE_SELF, 'CHILDREN', resource.RUSAGE_CHILDREN, flush=True)\n"
            "try:\n"
            "    u = resource.getrusage(resource.RUSAGE_CHILDREN)\n"
            "    print('CHILDREN_OK', u.ru_utime, u.ru_stime, flush=True)\n"
            "except ValueError as e:\n"
            "    print('CHILDREN_VALUEERROR', e, flush=True)\n"
            "try:\n"
            "    u = resource.getrusage(resource.RUSAGE_SELF)\n"
            "    print('SELF_OK', u.ru_utime, u.ru_stime, flush=True)\n"
            "except ValueError as e:\n"
            "    print('SELF_VALUEERROR', e, flush=True)\n",
            0
        };
        char *envp[] = { "PYTHONDONTWRITEBYTECODE=1", 0 };
        execve("/mntpy/usr/bin/python3", argv, envp);
        _exit(127);
    }
    int st = 0;
    waitpid(pid, &st, 0);
    return 0;
}
