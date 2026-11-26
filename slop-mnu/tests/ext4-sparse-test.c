#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <sys/mount.h>

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (mkdir("/mntw", 0755) != 0 || mount("vda", "/mntw", "ext4", 0, NULL) != 0) {
        printf("ext4s: mount failed\n");
        return 1;
    }
    const char *path = "/mntw/xdiag4/sparse.bin";
    int fd = open(path, O_CREAT|O_RDWR, 0600);
    struct stat st;
    char buf[16];
    if (fd < 0 || ftruncate(fd, 1048576) || fstat(fd, &st) || st.st_size != 1048576 || st.st_blocks != 0) {
        printf("ext4s: initial truncate bad size=%lld blocks=%lld\n", (long long)st.st_size, (long long)st.st_blocks);
        return 1;
    }
    if (pwrite(fd, "TAIL", 4, 1048572) != 4 || pwrite(fd, "HEAD", 4, 0) != 4 ||
        pwrite(fd, "MID", 3, 65539) != 3 || fstat(fd, &st) || st.st_size != 1048576 || st.st_blocks != 24) {
        printf("ext4s: sparse writes bad size=%lld blocks=%lld\n", (long long)st.st_size, (long long)st.st_blocks);
        return 1;
    }
    if (pread(fd, buf, 4, 0) != 4 || memcmp(buf, "HEAD", 4) ||
        pread(fd, buf, 3, 65539) != 3 || memcmp(buf, "MID", 3) ||
        pread(fd, buf, 4, 1048572) != 4 || memcmp(buf, "TAIL", 4)) {
        printf("ext4s: sparse data mismatch\n");
        return 1;
    }
    const off_t holes[] = {4095, 32768, 65535, 98304, 700000};
    for (unsigned i = 0; i < sizeof(holes)/sizeof(holes[0]); i++) {
        if (pread(fd, buf, 1, holes[i]) != 1 || buf[0] != 0) {
            printf("ext4s: nonzero hole at %lld\n", (long long)holes[i]);
            return 1;
        }
    }
    if (ftruncate(fd, 70000) || fstat(fd, &st) || st.st_size != 70000 || st.st_blocks != 16 ||
        pread(fd, buf, 1, 69999) != 1 || buf[0] != 0 || pread(fd, buf, 1, 70000) != 0) {
        printf("ext4s: shrink bad size=%lld blocks=%lld\n", (long long)st.st_size, (long long)st.st_blocks);
        return 1;
    }
    if (pwrite(fd, "GAP", 3, 32768) != 3 || ftruncate(fd, 1048576) ||
        pwrite(fd, "TAIL", 4, 1048572) != 4 || fstat(fd, &st) ||
        st.st_size != 1048576 || st.st_blocks != 32 || st.st_nlink != 1) {
        printf("ext4s: regrow bad size=%lld blocks=%lld nlink=%llu\n",
               (long long)st.st_size, (long long)st.st_blocks, (unsigned long long)st.st_nlink);
        return 1;
    }
    if (pread(fd, buf, 4, 0) != 4 || memcmp(buf, "HEAD", 4) ||
        pread(fd, buf, 3, 32768) != 3 || memcmp(buf, "GAP", 3) ||
        pread(fd, buf, 3, 65539) != 3 || memcmp(buf, "MID", 3) ||
        pread(fd, buf, 4, 1048572) != 4 || memcmp(buf, "TAIL", 4)) {
        printf("ext4s: final data mismatch\n");
        return 1;
    }
    close(fd);
    printf("EXT4S_OK\n");
    return 0;
}
