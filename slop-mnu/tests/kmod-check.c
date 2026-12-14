/* Unmodified distro .ko load gate (virtio-rng 7.0.0-38-generic).
 * finit_module must succeed (init runs: virtio driver register +
 * hwrng register, no HW needed so no probe), delete_module must
 * succeed. Proves Slop resolves all undefined symbols of a real
 * distro .ko and runs its init cleanly. No fake success: any missing
 * symbol or init crash fails the gate. musl-static. */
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

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("kmod-check: start\n");
    int fd = open("/lib/virtio-rng.ko", O_RDONLY);
    if (fd < 0) { printf("kmod-check: FAIL open %d\n", errno); return 1; }
    long rc = syscall(SYS_finit_module, fd, "", 0);
    close(fd);
    if (rc != 0) { printf("kmod-check: FAIL finit %ld errno=%d\n", rc, errno); return 1; }
    printf("kmod-check: finit ok\n");
    rc = syscall(SYS_delete_module, "virtio_rng", 0);
    if (rc != 0) { printf("kmod-check: FAIL delete %ld errno=%d\n", rc, errno); return 1; }
    printf("kmod-check: delete ok\n");
    printf("KMOD_OK\n");
    return 0;
}
