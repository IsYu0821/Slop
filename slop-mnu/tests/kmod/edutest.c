/* Load /lib/edu.ko via finit_module(313), verify probe, unload via
   delete_module(176). edu probe runs the full EDU vertical at load
   (MMIO IDENT, DMA matrix, INTx IRQ) and returns 0 only on success,
   so load rc==0 IS the vertical PASS. */
#define _GNU_SOURCE
#include <stdio.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/syscall.h>
#include <errno.h>
#include <string.h>

#ifndef SYS_finit_module
#define SYS_finit_module 313
#endif
#ifndef SYS_delete_module
#define SYS_delete_module 176
#endif

static int count_fds(void) {
    int n = 0;
    for (int fd = 0; fd < 1024; fd++) {
        if (fcntl(fd, F_GETFD) >= 0) n++;
    }
    return n;
}

int main(void) {
    int f0 = count_fds();
    for (int i = 0; i < 100; i++) {
        int fd = open("/lib/edu.ko", O_RDONLY);
        if (fd < 0) { printf("EDUTEST_FAIL open %d\n", errno); return 1; }
        long rc = syscall(SYS_finit_module, fd, "", 0);
        if (rc != 0) { printf("EDUTEST_FAIL finit i=%d %d\n", i, errno); return 1; }
        close(fd);
        rc = syscall(SYS_delete_module, "edu", 0);
        if (rc != 0) { printf("EDUTEST_FAIL delete i=%d %d\n", i, errno); return 1; }
        if ((i + 1) % 25 == 0) printf("EDUTEST progress %d\n", i + 1);
    }
    int f1 = count_fds();
    printf("EDUTEST_OK 100x reload fds=%d->%d\n", f0, f1);
    if (f1 != f0) { printf("EDUTEST_FAIL fd leak\n"); return 1; }
    printf("EDUTEST_OK unloaded\n");
    return 0;
}
