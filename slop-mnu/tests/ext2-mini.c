/* Minimal ext2 guest test (no network): create/write/read/truncate/unlink
   a file on the virtio-blk /mnt mount, verify content, print EXT2MINI_OK. */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <errno.h>

int main(void) {
    const char *base = getenv("EXT2MINI_BASE");
    if (!base) base = "/mnt";
    char p[128];
    snprintf(p, sizeof p, "%s/xdiag-mini.txt", base);
    unlink(p);
    int f = open(p, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (f < 0) { printf("EXT2MINI_FAIL open %d\n", errno); return 1; }
    if (write(f, "0123456789abcdef", 16) != 16) { printf("EXT2MINI_FAIL write\n"); return 1; }
    close(f);
    struct stat st;
    if (stat(p, &st) != 0 || st.st_size != 16) { printf("EXT2MINI_FAIL stat\n"); return 1; }
    f = open(p, O_RDONLY);
    if (f < 0) { printf("EXT2MINI_FAIL reopen\n"); return 1; }
    char buf[16] = {0};
    if (read(f, buf, 16) != 16 || memcmp(buf, "0123456789abcdef", 16) != 0) {
        printf("EXT2MINI_FAIL content\n"); return 1;
    }
    close(f);
    if (truncate(p, 4) != 0) { printf("EXT2MINI_FAIL truncate\n"); return 1; }
    if (stat(p, &st) != 0 || st.st_size != 4) { printf("EXT2MINI_FAIL truncstat\n"); return 1; }
    if (unlink(p) != 0) { printf("EXT2MINI_FAIL unlink\n"); return 1; }
    printf("EXT2MINI_OK\n");
    return 0;
}
