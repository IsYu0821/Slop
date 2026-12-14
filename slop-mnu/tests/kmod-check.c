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

static const char *paths[] = { "/lib/virtio-rng.ko", "/lib/virtio-input.ko", 0 };
static const char *names[] = { "virtio_rng", "virtio_input", 0 };

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("kmod-check: start\n");
    for (int m = 0; paths[m]; m++) {
        printf("kmod-check: trying %s (%s)\n", paths[m], names[m]);
        int fd = open(paths[m], O_RDONLY);
        if (fd < 0) { printf("kmod-check: FAIL open %s %d\n", paths[m], errno); return 1; }
        long rc = syscall(SYS_finit_module, fd, "", 0);
        close(fd);
        if (rc != 0) { printf("kmod-check: FAIL finit %s %ld errno=%d\n", names[m], rc, errno); return 1; }
        printf("kmod-check: finit ok %s\n", names[m]);
        rc = syscall(SYS_delete_module, names[m], 0);
        if (rc != 0) { printf("kmod-check: FAIL delete %s %ld errno=%d\n", names[m], rc, errno); return 1; }
        printf("kmod-check: delete ok %s\n", names[m]);
        printf("KMOD_OK %s\n", names[m]);
    }
    return 0;
}
