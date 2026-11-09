/* Python microbenchmarks in the guest vs native Linux: arith, string,
 * dict, list, bigint. Identical code to run on both. */
#include <stdio.h>
#include <unistd.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <errno.h>
#include <string.h>

static double now(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}

int main(void) {
#ifndef PYBENCH_NATIVE
    mkdir("/mntpy", 0755);
    if (mount("vda", "/mntpy", "ext4", 0, NULL) != 0 &&
        mount("vda", "/mntpy", "ext2", 0, NULL) != 0) {
        printf("PYBENCH_FAIL mount\n");
        return 1;
    }
#define PYTHON_PATH "/mntpy/usr/bin/python3"
#else
#define PYTHON_PATH "/usr/bin/python3.12"
#endif
    double t0 = now();
    printf("PYBENCH t0=%.3f\n", t0);
    fflush(stdout);
    pid_t pid = fork();
    if (pid == 0) {
        char *argv[] = {
            PYTHON_PATH, "-S", "-u", "-c",
            "import time\n"
            "def bench(name, fn, n):\n"
            "    t=time.time()\n"
            "    r=fn(n)\n"
            "    print('PYBENCH %s %.3fs' % (name, time.time()-t), flush=True)\n"
            "def arith(n):\n"
            "    s=0\n"
            "    for i in range(n): s+=i*i\n"
            "    return s\n"
            "def string(n):\n"
            "    s=''\n"
            "    for i in range(n): s=s+str(i%10)\n"
            "    return len(s)\n"
            "def dic(n):\n"
            "    d={}\n"
            "    for i in range(n): d[i]=i*i\n"
            "    return len(d)\n"
            "def lst(n):\n"
            "    l=[]\n"
            "    for i in range(n): l.append(i*i)\n"
            "    return len(l)\n"
            "def big(n):\n"
            "    x=10**n\n"
            "    for i in range(100): x=x*3//2+1\n"
            "    return x\n"
            "bench('arith100000', arith, 100000)\n"
            "bench('string20000', string, 20000)\n"
            "bench('dict50000', dic, 50000)\n"
            "bench('list50000', lst, 50000)\n"
            "bench('big1000', big, 1000)\n"
            "import time\n"
            "t=time.monotonic(); c=time.process_time()\n"
            "import unittest, test.test_bool as tb\n"
            "print('PYBENCH test_bool_import wall=%.3fs cpu=%.3fs' % (time.monotonic()-t, time.process_time()-c), flush=True)\n"
            "t=time.monotonic(); c=time.process_time()\n"
            "suite=unittest.defaultTestLoader.loadTestsFromModule(tb)\n"
            "result=unittest.TextTestRunner(verbosity=2).run(suite)\n"
            "print('PYBENCH runpy_test_bool wall=%.3fs cpu=%.3fs' % (time.monotonic()-t, time.process_time()-c), flush=True)\n",
            0
        };
        char *envp[] = { "PYTHONDONTWRITEBYTECODE=1", 0 };
        int rc = execve(PYTHON_PATH, argv, envp);
        printf("PYBENCH exec errno=%d (%s)\n", errno, strerror(errno));
        fflush(stdout);
        _exit(127);
    }
    int st = 0;
    waitpid(pid, &st, 0);
    printf("PYBENCH child_done rc=%d dt=%.3f\n", WIFEXITED(st) ? WEXITSTATUS(st) : -1, now() - t0);
    fflush(stdout);
    return 0;
}
