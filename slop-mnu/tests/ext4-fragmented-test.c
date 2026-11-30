#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <sys/mount.h>
#include <errno.h>

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (mkdir("/mntw", 0755) != 0 || mount("vda", "/mntw", "ext4", 0, NULL) != 0) {
        printf("ext4f: mount failed errno=%d\n", errno);
        return 1;
    }
    struct stat st;
    unsigned char value;
    if (access("/mntw/xdiag4/fullshrink.bin", F_OK) == 0) {
        int fd = open("/mntw/xdiag4/fullshrink.bin", O_RDWR);
        unsigned char byte = 0;
        unsigned char buffer[65536];
        if (fd < 0 || fstat(fd, &st) || st.st_size != 45056 || st.st_blocks != 56) {
            printf("ext4f: full shrink setup bad size=%lld blocks=%lld\n", (long long)st.st_size, (long long)st.st_blocks);
            return 1;
        }
        int filler = open("/mntw/xdiag4/filler.bin", O_RDWR);
        if (filler < 0) { printf("ext4f: filler open failed errno=%d\n", errno); return 1; }
        memset(buffer, 0x5a, sizeof(buffer));
        off_t offset = 0;
        for (;;) {
            ssize_t written = pwrite(filler, buffer, sizeof(buffer), offset);
            if (written < 0) {
                if (errno == ENOSPC) break;
                printf("ext4f: filler write failed errno=%d\n", errno);
                return 1;
            }
            if (written == 0) { printf("ext4f: filler write made no progress\n"); return 1; }
            offset += written;
        }
        close(filler);
        if (offset == 0) { printf("ext4f: filler did not allocate\n"); return 1; }
        if (ftruncate(fd, 40960)) { printf("ext4f: full shrink failed errno=%d\n", errno); return 1; }
        if (fstat(fd, &st) || st.st_size != 40960 || st.st_blocks != 48) {
            printf("ext4f: full shrink bad size=%lld blocks=%lld\n", (long long)st.st_size, (long long)st.st_blocks);
            return 1;
        }
        for (unsigned block = 0; block <= 8; block += 2) {
            if (pread(fd, &byte, 1, (off_t)block * 4096) != 1 || byte != block + 1) {
                printf("ext4f: full shrink data bad block=%u\n", block);
                return 1;
            }
        }
        close(fd);
        printf("EXT4F_FULL_OK\n");
        return 0;
    }
    int fd = open("/mntw/xdiag4/fragmented.bin", O_CREAT|O_RDWR, 0600);
    if (fd < 0 || ftruncate(fd, 2867200)) { printf("ext4f: create failed\n"); return 1; }
    for (unsigned block = 0; block < 700; block += 2) {
        value = (unsigned char)(block * 13 + 7);
        if (pwrite(fd, &value, 1, (off_t)block * 4096) != 1) {
            printf("ext4f: write failed block=%u\n", block);
            return 1;
        }
    }
    value = (unsigned char)(339 * 13 + 7);
    if (pwrite(fd, &value, 1, (off_t)339 * 4096) != 1) {
        printf("ext4f: out-of-order first-leaf write failed\n");
        return 1;
    }
    value = (unsigned char)(341 * 13 + 7);
    if (pwrite(fd, &value, 1, (off_t)341 * 4096) != 1) {
        printf("ext4f: out-of-order second-leaf write failed\n");
        return 1;
    }
    if (fstat(fd, &st) || st.st_size != 2867200 || st.st_blocks != 2832) {
        printf("ext4f: depth1 stat bad size=%lld blocks=%lld\n", (long long)st.st_size, (long long)st.st_blocks);
        return 1;
    }
    const unsigned check[] = {0, 2, 168, 170, 339, 340, 341, 348, 696, 698};
    for (unsigned i = 0; i < sizeof(check)/sizeof(check[0]); i++) {
        unsigned block = check[i];
        value = (unsigned char)(block * 13 + 7);
        unsigned char actual = 0;
        if (pread(fd, &actual, 1, (off_t)block * 4096) != 1 || actual != value) {
            printf("ext4f: data mismatch block=%u\n", block);
            return 1;
        }
    }
    for (unsigned block = 1; block < 700; block += 2) {
        if (block == 339 || block == 341) continue;
        if (pread(fd, &value, 1, (off_t)block * 4096) != 1 || value != 0) {
            printf("ext4f: hole nonzero block=%u\n", block);
            return 1;
        }
    }
    if (ftruncate(fd, 716800) || fstat(fd, &st) || st.st_size != 716800 || st.st_blocks != 712) {
        printf("ext4f: leaf reclaim bad size=%lld blocks=%lld\n", (long long)st.st_size, (long long)st.st_blocks);
        return 1;
    }
    if (ftruncate(fd, 20480) || fstat(fd, &st) || st.st_size != 20480 || st.st_blocks != 24) {
        printf("ext4f: collapse bad size=%lld blocks=%lld\n", (long long)st.st_size, (long long)st.st_blocks);
        return 1;
    }
    for (unsigned block = 0; block <= 4; block += 2) {
        value = (unsigned char)(block * 13 + 7);
        unsigned char actual = 0;
        if (pread(fd, &actual, 1, (off_t)block * 4096) != 1 || actual != value) {
            printf("ext4f: collapsed data mismatch block=%u\n", block);
            return 1;
        }
    }
    {
        int partial = open("/mntw/xdiag4/partial.bin", O_CREAT|O_RDWR, 0600);
        unsigned char pattern[4096];
        if (partial < 0 || ftruncate(partial, 4096)) { printf("ext4f: partial setup failed\n"); return 1; }
        memset(pattern, 0xa5, sizeof(pattern));
        if (pwrite(partial, pattern, sizeof(pattern), 0) != sizeof(pattern)) { printf("ext4f: partial write failed\n"); return 1; }
        if (ftruncate(partial, 1) || ftruncate(partial, 4096)) { printf("ext4f: partial truncate failed\n"); return 1; }
        if (pread(partial, pattern, sizeof(pattern), 0) != sizeof(pattern) || pattern[0] != 0xa5) { printf("ext4f: partial head bad\n"); return 1; }
        for (unsigned i = 1; i < sizeof(pattern); i++) {
            if (pattern[i] != 0) { printf("ext4f: partial tail nonzero at=%u\n", i); return 1; }
        }
        close(partial);
        if (unlink("/mntw/xdiag4/partial.bin")) { printf("ext4f: partial unlink failed\n"); return 1; }
    }
    close(fd);
    fd = open("/mntw/xdiag4/depth1-keep.bin", O_CREAT|O_RDWR, 0600);
    if (fd < 0 || ftruncate(fd, 45056)) { printf("ext4f: keep setup failed\n"); return 1; }
    for (unsigned block = 0; block <= 10; block += 2) {
        value = (unsigned char)(block * 19 + 11);
        if (pwrite(fd, &value, 1, (off_t)block * 4096) != 1) { printf("ext4f: keep write failed\n"); return 1; }
    }
    if (fstat(fd, &st) || st.st_blocks != 56) { printf("ext4f: keep depth1 bad blocks=%lld\n", (long long)st.st_blocks); return 1; }
    close(fd);
    if (unlink("/mntw/xdiag4/xattr.bin") != -1 || errno != EOPNOTSUPP) { printf("ext4f: xattr unlink not rejected errno=%d\n", errno); return 1; }
    if (truncate("/mntw/xdiag4/xattr.bin", 0) != -1 || errno != EOPNOTSUPP) { printf("ext4f: xattr truncate not rejected errno=%d\n", errno); return 1; }
    fd = open("/mntw/xdiag4/depth1-unlink.bin", O_CREAT|O_RDWR, 0600);
    if (fd < 0 || ftruncate(fd, 2867200)) { printf("ext4f: unlink setup failed\n"); return 1; }
    for (unsigned block = 0; block < 700; block += 2) {
        value = (unsigned char)(block * 17 + 3);
        if (pwrite(fd, &value, 1, (off_t)block * 4096) != 1) {
            printf("ext4f: unlink write failed block=%u\n", block);
            return 1;
        }
    }
    if (fstat(fd, &st) || st.st_blocks != 2816 || unlink("/mntw/xdiag4/depth1-unlink.bin")) {
        printf("ext4f: depth1 unlink failed blocks=%lld\n", (long long)st.st_blocks);
        return 1;
    }
    close(fd);
    printf("EXT4F_OK\n");
    return 0;
}
