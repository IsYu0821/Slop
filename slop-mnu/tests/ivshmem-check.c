/* Slop ivshmem vertical: /dev/ivshmem0 shared-memory window.
 * 1) loopback: write pattern at off 0, read back, compare.
 * 2) host->guest: host pre-writes pattern at off 4096 (before boot);
 *    guest reads and verifies (proves host bytes reach guest BAR).
 * 3) guest->host: guest writes pattern at off 8192; harness verifies
 *    the backing file after QEMU exits (proves guest bytes reach host).
 * Prints IVSHMEM_OK on success. musl-static, no X linkage. */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>

#define DEV "/dev/ivshmem0"
#define SZ 1024

static int fails = 0;
#define CHECK(c, msg) do { \
    if (!(c)) { printf("ivshmem-check: FAIL %s errno=%d\n", msg, errno); fails++; } \
} while (0)

static void fill(unsigned char *b, unsigned n, unsigned seed) {
    for (unsigned i = 0; i < n; i++) b[i] = (unsigned char)((seed * 31 + i * 7) & 0xff);
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("ivshmem-check: start\n");
    int fd = open(DEV, O_RDWR);
    CHECK(fd >= 0, "open /dev/ivshmem0");
    if (fd < 0) return 1;

    unsigned char w[1024], r[1024];
    /* 1) loopback at off 0. */
    fill(w, SZ, 0x11);
    CHECK(pwrite(fd, w, SZ, 0) == (ssize_t)SZ, "loopback write");
    memset(r, 0, SZ);
    CHECK(pread(fd, r, SZ, 0) == (ssize_t)SZ, "loopback read");
    CHECK(memcmp(w, r, SZ) == 0, "loopback compare");
    printf("ivshmem-check: loopback ok\n");

    /* 2) host->guest at off 4096 (host pre-wrote seed 0x22). */
    fill(w, SZ, 0x22);
    memset(r, 0, SZ);
    CHECK(pread(fd, r, SZ, 4096) == (ssize_t)SZ, "host->guest read");
    CHECK(memcmp(w, r, SZ) == 0, "host->guest compare");
    printf("ivshmem-check: host->guest ok\n");

    /* 3) guest->host at off 8192 (harness verifies file after exit). */
    fill(w, SZ, 0x33);
    CHECK(pwrite(fd, w, SZ, 8192) == (ssize_t)SZ, "guest->host write");
    printf("ivshmem-check: guest->host wrote\n");

    close(fd);
    if (fails) {
        printf("ivshmem-check: FAILURES=%d\n", fails);
        return 1;
    }
    printf("IVSHMEM_OK\n");
    return 0;
}
