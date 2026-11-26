#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <sys/mount.h>

static unsigned char buffer[4096];

static int write_all(int fd, const unsigned char *data, size_t len) {
    size_t done = 0;
    while (done < len) {
        ssize_t n = write(fd, data + done, len - done);
        if (n <= 0) return -1;
        done += (size_t)n;
    }
    return 0;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (mkdir("/mntw", 0755) != 0 || mount("vda", "/mntw", "ext4", 0, NULL) != 0) {
        printf("ext4l: mount failed\n");
        return 1;
    }
    int fd = open("/mntw/xdiag4/large.bin", O_CREAT|O_RDWR, 0600);
    struct stat st;
    if (fd < 0) { printf("ext4l: create failed\n"); return 1; }
    for (unsigned block = 0; block < 512; block++) {
        for (unsigned i = 0; i < sizeof(buffer); i++) buffer[i] = (unsigned char)(block * 29 + i * 7);
        if (write_all(fd, buffer, sizeof(buffer))) { printf("ext4l: write failed block=%u\n", block); return 1; }
    }
    if (fstat(fd, &st) || st.st_size != 2097152 || st.st_blocks != 4096) {
        printf("ext4l: allocated stat bad size=%lld blocks=%lld\n", (long long)st.st_size, (long long)st.st_blocks);
        return 1;
    }
    const off_t samples[] = {0, 4095, 4096, 1048576, 2097151};
    for (unsigned i = 0; i < sizeof(samples)/sizeof(samples[0]); i++) {
        off_t off = samples[i];
        unsigned block = (unsigned)(off / 4096);
        unsigned index = (unsigned)(off % 4096);
        unsigned char expected = (unsigned char)(block * 29 + index * 7);
        unsigned char actual = 0;
        if (pread(fd, &actual, 1, off) != 1 || actual != expected) {
            printf("ext4l: sample mismatch off=%lld\n", (long long)off);
            return 1;
        }
    }
    close(fd);
    fd = open("/mntw/xdiag4/huge-sparse.bin", O_CREAT|O_RDWR, 0600);
    if (fd < 0 || ftruncate(fd, 5368709120LL) || pwrite(fd, "HEAD", 4, 0) != 4 ||
        pwrite(fd, "MID", 3, 2684354567LL) != 3 || pwrite(fd, "TAIL", 4, 5368709116LL) != 4 ||
        fstat(fd, &st) || st.st_size != 5368709120LL || st.st_blocks != 24) {
        printf("ext4l: huge sparse bad size=%lld blocks=%lld\n", (long long)st.st_size, (long long)st.st_blocks);
        return 1;
    }
    unsigned char actual[4];
    if (pread(fd, actual, 4, 0) != 4 || memcmp(actual, "HEAD", 4) ||
        pread(fd, actual, 3, 2684354567LL) != 3 || memcmp(actual, "MID", 3) ||
        pread(fd, actual, 4, 5368709116LL) != 4 || memcmp(actual, "TAIL", 4) ||
        pread(fd, actual, 1, 4294967296LL) != 1 || actual[0] != 0) {
        printf("ext4l: huge sparse readback bad\n");
        return 1;
    }
    close(fd);
    printf("EXT4L_OK\n");
    return 0;
}
