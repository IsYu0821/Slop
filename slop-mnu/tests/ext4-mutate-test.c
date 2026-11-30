#define _GNU_SOURCE
/* ext4 mutation test: create/write/read/hard-link/unlink/mkdir/rename/truncate
   on the virtio-blk ext4 image. Host checks e2fsck + content/free counts. */
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <sys/stat.h>
#include <sys/mount.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <dirent.h>
#include <stdint.h>
#include <time.h>
struct slop_statx_ts { int64_t tv_sec; uint32_t tv_nsec; uint32_t __reserved; };
struct slop_statx {
    uint32_t stx_mask, stx_blksize;
    uint64_t stx_attributes;
    uint32_t stx_nlink, stx_uid, stx_gid;
    uint16_t stx_mode; uint16_t __spare0;
    uint64_t stx_ino, stx_size, stx_blocks, stx_attributes_mask;
    struct slop_statx_ts stx_atime, stx_btime, stx_ctime, stx_mtime;
    uint32_t stx_rdev_major, stx_rdev_minor, stx_dev_major, stx_dev_minor;
    uint64_t __spare2[14];
};
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("ext4m: start\n");
    printf("ext4m: mkdir\n");
    if (mkdir("/mntw", 0755) != 0) { printf("ext4m: mkdir mntw failed\n"); return 1; }
    printf("ext4m: mount\n");
    if (mount("vda", "/mntw", "ext4", 0, NULL) != 0) { printf("ext4m: mount failed\n"); return 1; }
    {
        char target60[61], target61[62], readback[128];
        struct stat st = {0};
        int fd = -1;
        memset(target60, 'a', 60); target60[60] = 0;
        memset(target61, 'b', 61); target61[61] = 0;
        if (symlink("", "/mntw/xdiag4/empty-link") != -1 || errno != ENOENT) {
            printf("ext4m: empty symlink errno=%d\n", errno); return 1;
        }
        if (symlink("missing-exclusive-target", "/mntw/xdiag4/dangling-exclusive") ||
            open("/mntw/xdiag4/dangling-exclusive", O_CREAT|O_EXCL|O_RDWR, 0600) != -1 || errno != EEXIST ||
            lstat("/mntw/xdiag4/dangling-exclusive", &st) || !S_ISLNK(st.st_mode) ||
            readlink("/mntw/xdiag4/dangling-exclusive", readback, sizeof(readback)) != 24 ||
            memcmp(readback, "missing-exclusive-target", 24) ||
            stat("/mntw/xdiag4/missing-exclusive-target", &st) == 0 ||
            unlink("/mntw/xdiag4/dangling-exclusive")) {
            printf("ext4m: exclusive dangling symlink failed errno=%d\n", errno); return 1;
        }
        if (symlink(target60, "/mntw/xdiag4/link60") || symlink(target61, "/mntw/xdiag4/link61") ||
            readlink("/mntw/xdiag4/link60", readback, sizeof(readback)) != 60 ||
            memcmp(readback, target60, 60) != 0 ||
            readlink("/mntw/xdiag4/link61", readback, sizeof(readback)) != 61 ||
            memcmp(readback, target61, 61) != 0 ||
            unlink("/mntw/xdiag4/link60") || unlink("/mntw/xdiag4/link61")) {
            printf("ext4m: symlink boundary failed\n"); return 1;
        }
        if (mkdir("/mntw/xdiag4/sub2", 0755) != 0 ||
            mkdir("/mntw/xdiag4/sub2", 0755) != -1 || errno != EEXIST) {
            printf("ext4m: duplicate mkdir errno=%d\n", errno); return 1;
        }
        if (mkdir("/mntw/xdiag4/dir-src", 0755) || mkdir("/mntw/xdiag4/dir-dst", 0755) ||
            mkdir("/mntw/xdiag4/dir-parent", 0755) || mkdir("/mntw/xdiag4/dir-nonempty", 0755)) {
            printf("ext4m: directory rename setup failed\n"); return 1;
        }
        fd = open("/mntw/xdiag4/dir-src/child", O_CREAT|O_WRONLY, 0644);
        if (fd < 0 || write(fd, "child", 5) != 5) { printf("ext4m: directory child failed\n"); return 1; }
        close(fd);
        if (rename("/mntw/xdiag4/dir-src", "/mntw/xdiag4/dir-dst") ||
            stat("/mntw/xdiag4/dir-src", &st) == 0 || stat("/mntw/xdiag4/dir-dst", &st) ||
            !S_ISDIR(st.st_mode) || st.st_nlink != 2) {
            printf("ext4m: directory overwrite rename failed\n"); return 1;
        }
        fd = open("/mntw/xdiag4/dir-dst/child", O_RDONLY);
        if (fd < 0 || read(fd, readback, 5) != 5 || memcmp(readback, "child", 5)) {
            printf("ext4m: directory rename content bad\n"); return 1;
        }
        close(fd);
        if (rename("/mntw/xdiag4/dir-dst", "/mntw/xdiag4/dir-parent/moved") ||
            stat("/mntw/xdiag4/dir-parent/moved", &st) || st.st_nlink != 2) {
            printf("ext4m: cross-directory rename failed\n"); return 1;
        }
        fd = open("/mntw/xdiag4/dir-nonempty/file", O_CREAT|O_WRONLY, 0644);
        if (fd < 0) { printf("ext4m: nonempty setup failed\n"); return 1; }
        close(fd);
        if (rename("/mntw/xdiag4/dir-parent/moved", "/mntw/xdiag4/dir-nonempty") != -1 || errno != ENOTEMPTY ||
            rename("/mntw/xdiag4/dir-parent/moved", "/mntw/xdiag4/dir-parent/moved/inside") != -1 || errno != EINVAL ||
            rename("/mntw/xdiag4/dir-parent/moved", "/mntw/xdiag4/dir-parent") != -1 || errno != EINVAL) {
            printf("ext4m: directory rename rejection errno=%d\n", errno); return 1;
        }
        if (unlink("/mntw/xdiag4/dir-nonempty/file") || rmdir("/mntw/xdiag4/dir-nonempty") ||
            unlink("/mntw/xdiag4/dir-parent/moved/child") || rmdir("/mntw/xdiag4/dir-parent/moved") ||
            rmdir("/mntw/xdiag4/dir-parent")) {
            printf("ext4m: directory rename cleanup failed\n"); return 1;
        }
    }
    {
        const char *meta = "/mntw/xdiag4/meta.txt";
        struct stat st = {0};
        if (stat(meta, &st) || st.st_uid != 123 || st.st_gid != 456 ||
            (st.st_mode & 07777) != 0640 || st.st_rdev != 0 || st.st_blocks == 0) {
            printf("ext4m: seed metadata bad uid=%u gid=%u mode=%o rdev=%llu blocks=%lld\n",
                   (unsigned)st.st_uid, (unsigned)st.st_gid, st.st_mode & 07777,
                   (unsigned long long)st.st_rdev, (long long)st.st_blocks); return 1;
        }
        int fd = open(meta, O_RDONLY);
        if (fd < 0 || fstat(fd, &st) || st.st_uid != 123 || st.st_gid != 456) {
            printf("ext4m: fstat seed metadata failed\n"); return 1;
        }
        struct slop_statx sx;
        memset(&sx, 0, sizeof(sx));
        if (syscall(SYS_statx, AT_FDCWD, meta, 0, 0xFFFu, &sx) ||
            sx.stx_uid != 123 || sx.stx_gid != 456 || sx.stx_blocks != (uint64_t)st.st_blocks ||
            sx.stx_rdev_major || sx.stx_rdev_minor) {
            printf("ext4m: statx seed metadata bad\n"); return 1;
        }
        errno = 0;
        int direct_chmod_rc = fchmod(fd, 0600);
        int direct_chmod_errno = errno;
        if (direct_chmod_rc || fstat(fd, &st) || (st.st_mode & 07777) != 0600) {
            printf("ext4m: direct fchmod failed rc=%d errno=%d mode=%o\n",
                   direct_chmod_rc, direct_chmod_errno, st.st_mode & 07777); return 1;
        }
        errno = 0;
        int chmod_rc = (int)syscall(SYS_fchmodat, fd, "", 0640, AT_EMPTY_PATH);
        int chmod_errno = errno;
        int chmod_stat_rc = chmod_rc == 0 ? fstat(fd, &st) : -1;
        if (chmod_rc || chmod_stat_rc || (st.st_mode & 07777) != 0640) {
            printf("ext4m: fchmodat empty failed rc=%d errno=%d stat=%d mode=%o\n",
                   chmod_rc, chmod_errno, chmod_stat_rc, st.st_mode & 07777); return 1;
        }
        int chown_rc = (int)syscall(SYS_fchownat, fd, "", 321, 654, AT_EMPTY_PATH);
        int chown_errno = errno;
        int chown_stat_rc = chown_rc == 0 ? fstat(fd, &st) : -1;
        if (chown_rc || chown_stat_rc || st.st_uid != 321 || st.st_gid != 654) {
            printf("ext4m: fchownat empty failed rc=%d errno=%d stat=%d uid=%u gid=%u\n",
                   chown_rc, chown_errno, chown_stat_rc, (unsigned)st.st_uid, (unsigned)st.st_gid); return 1;
        }
        if (fchown(fd, 320, 653) || fstat(fd, &st) || st.st_uid != 320 || st.st_gid != 653) {
            printf("ext4m: fchown failed\n"); return 1;
        }
        if (chmod(meta, 0644) || chown(meta, 322, 655) || stat(meta, &st) ||
            (st.st_mode & 07777) != 0644 || st.st_uid != 322 || st.st_gid != 655) {
            printf("ext4m: path metadata failed\n"); return 1;
        }
        pid_t child = fork();
        if (child == 0) {
            if (setuid(999) || chmod(meta, 0777) != -1 || errno != EPERM ||
                chown(meta, 999, 999) != -1 || errno != EPERM) _exit(1);
            _exit(0);
        }
        int status;
        if (child < 0 || waitpid(child, &status, 0) != child || !WIFEXITED(status) || WEXITSTATUS(status)) {
            printf("ext4m: metadata permission check failed\n"); return 1;
        }
        if (symlink("meta.txt", "/mntw/xdiag4/meta-link") ||
            lchown("/mntw/xdiag4/meta-link", 111, 222) ||
            lstat("/mntw/xdiag4/meta-link", &st) || st.st_uid != 111 || st.st_gid != 222 ||
            stat(meta, &st) || st.st_uid != 322 || st.st_gid != 655 ||
            unlink("/mntw/xdiag4/meta-link")) {
            printf("ext4m: symlink metadata failed\n"); return 1;
        }
        struct timespec times[2] = {{1000000000, 0}, {1000000123, 0}};
        if (utimensat(AT_FDCWD, meta, times, 0) || stat(meta, &st) ||
            st.st_atim.tv_sec != 1000000000 || st.st_mtim.tv_sec != 1000000123) {
            printf("ext4m: metadata timestamps failed\n"); return 1;
        }
        errno = 0;
        if (ftruncate(fd, 1) != -1 || errno != EINVAL) {
            printf("ext4m: readonly ftruncate errno=%d\n", errno); return 1;
        }
        close(fd);
        fd = open(meta, O_RDWR);
        if (fd < 0 || ftruncate(fd, 8192) || fstat(fd, &st) || st.st_size != 8192) {
            printf("ext4m: ftruncate grow failed\n"); return 1;
        }
        char zero;
        if (pread(fd, &zero, 1, 4095) != 1 || zero != 0) {
            printf("ext4m: ftruncate hole nonzero\n"); return 1;
        }
        if (ftruncate(fd, 9) || fstat(fd, &st) || st.st_size != 9) {
            printf("ext4m: ftruncate shrink failed\n"); return 1;
        }
        close(fd);
        fd = open(meta, O_CREAT|O_WRONLY|O_TRUNC, 0644);
        if (fd < 0 || fstat(fd, &st) || st.st_size != 0) {
            printf("ext4m: open truncate failed\n"); return 1;
        }
        if (write(fd, "metadata\n", 9) != 9) {
            printf("ext4m: metadata restore write failed\n"); close(fd); return 1;
        }
        close(fd);
        if (chmod(meta, 0640) || chown(meta, 123, 456)) {
            printf("ext4m: metadata restore failed\n"); return 1;
        }
    }
    /* create + write + read */
    printf("ext4m: create\n");
    int fd = open("/mntw/xdiag4/newfile.bin", O_CREAT|O_RDWR, 0644);
    if (fd < 0) { printf("ext4m: create failed\n"); return 1; }
    char w[3000]; for (int i = 0; i < 3000; i++) w[i] = (char)(i * 5 + 3);
    printf("ext4m: write\n");
    if (write(fd, w, 3000) != 3000) { printf("ext4m: write failed\n"); close(fd); return 1; }
    close(fd);
    fd = open("/mntw/xdiag4/newfile.bin", O_RDONLY);
    if (fd < 0) { printf("ext4m: reopen failed\n"); return 1; }
    static char r[3000]; int t = 0, n;
    while (t < 3000 && (n = read(fd, r + t, 3000 - t)) > 0) t += n;
     close(fd);
     if (t != 3000 || memcmp(r, w, 3000)) { printf("ext4m: reread mismatch %d\n", t); return 1; }
    /* Hard links share the inode, link count, size and data blocks. */
    if (link("/mntw/xdiag4/newfile.bin", "/mntw/xdiag4/newfile.link") != 0) { printf("ext4m: link failed\n"); return 1; }
    struct stat st, alias_st;
    if (stat("/mntw/xdiag4/newfile.bin", &st) || stat("/mntw/xdiag4/newfile.link", &alias_st) ||
        st.st_ino != alias_st.st_ino || st.st_nlink != 2 || alias_st.st_nlink != 2) {
        printf("ext4m: link stat ino=%ld/%ld nlink=%ld/%ld\n", (long)st.st_ino,
               (long)alias_st.st_ino, (long)st.st_nlink, (long)alias_st.st_nlink); return 1;
    }
    fd = open("/mntw/xdiag4/newfile.link", O_RDONLY);
    if (fd < 0) { printf("ext4m: open link failed\n"); return 1; }
    memset(r, 0, sizeof(r)); t = 0;
    while (t < 3000 && (n = read(fd, r + t, 3000 - t)) > 0) t += n;
    close(fd);
    if (t != 3000 || memcmp(r, w, 3000)) { printf("ext4m: link read mismatch %d\n", t); return 1; }
    /* mkdir + create inside + rename + unlink */
    if (mkdir("/mntw/xdiag4/rename-sub", 0755) != 0) { printf("ext4m: rename mkdir failed\n"); return 1; }
    fd = open("/mntw/xdiag4/rename-sub/inner.txt", O_CREAT|O_RDWR, 0644);
    if (fd < 0) { printf("ext4m: create inner failed\n"); return 1; }
    if (write(fd, "inner-data", 10) != 10) { printf("ext4m: write inner failed\n"); close(fd); return 1; }
    close(fd);
    if (rename("/mntw/xdiag4/rename-sub/inner.txt", "/mntw/xdiag4/renamed.txt") != 0) { printf("ext4m: rename failed\n"); return 1; }
    fd = open("/mntw/xdiag4/renamed.txt", O_RDONLY);
    if (fd < 0) { printf("ext4m: open renamed failed\n"); return 1; }
    char rb[16] = {0};
    if (read(fd, rb, 10) != 10 || memcmp(rb, "inner-data", 10)) { printf("ext4m: renamed content bad\n"); close(fd); return 1; }
    close(fd);
    fd=open("/mntw/xdiag4/overwrite-src",O_CREAT|O_RDWR,0644);
    if(fd<0||write(fd,"SOURCE",6)!=6){printf("ext4m: overwrite src failed\n");return 1;}
    close(fd);
    fd=open("/mntw/xdiag4/overwrite-dst",O_CREAT|O_RDWR,0644);
    if(fd<0||write(fd,"DEST",4)!=4){printf("ext4m: overwrite dst failed\n");return 1;}
    int old_dst=fd;
    if(rename("/mntw/xdiag4/overwrite-src","/mntw/xdiag4/overwrite-dst")!=0){printf("ext4m: overwrite rename failed\n");return 1;}
    memset(rb,0,sizeof(rb));
    if(lseek(old_dst,0,SEEK_SET)!=0||read(old_dst,rb,4)!=4||memcmp(rb,"DEST",4)!=0){printf("ext4m: overwritten open fd changed\n");return 1;}
    close(old_dst);
    fd=open("/mntw/xdiag4/overwrite-dst",O_RDONLY);
    if(fd<0||read(fd,rb,6)!=6||memcmp(rb,"SOURCE",6)!=0){printf("ext4m: overwrite content bad\n");return 1;}
    close(fd);
    if(stat("/mntw/xdiag4/overwrite-src",&st)==0){printf("ext4m: overwrite source remains\n");return 1;}
    if(link("/mntw/xdiag4/overwrite-dst","/mntw/xdiag4/same-a")!=0||link("/mntw/xdiag4/overwrite-dst","/mntw/xdiag4/same-b")!=0){printf("ext4m: same inode links failed\n");return 1;}
    if(rename("/mntw/xdiag4/same-a","/mntw/xdiag4/same-b")!=0){printf("ext4m: same inode rename failed\n");return 1;}
    if(stat("/mntw/xdiag4/same-a",&st)||stat("/mntw/xdiag4/same-b",&alias_st)||st.st_ino!=alias_st.st_ino||st.st_nlink!=3){printf("ext4m: same inode rename changed links\n");return 1;}
    if(symlink("overwrite-dst","/mntw/xdiag4/rename-sym")!=0){printf("ext4m: symlink create failed\n");return 1;}
    if(rename("/mntw/xdiag4/rename-sym","/mntw/xdiag4/renamed-sym")!=0){printf("ext4m: symlink rename failed\n");return 1;}
    struct stat lst;
    if(lstat("/mntw/xdiag4/renamed-sym",&lst)||!S_ISLNK(lst.st_mode)){printf("ext4m: symlink type lost\n");return 1;}
    if(readlink("/mntw/xdiag4/renamed-sym",rb,sizeof(rb)-1)!=13||memcmp(rb,"overwrite-dst",13)!=0){printf("ext4m: symlink target bad\n");return 1;}
    if(unlink("/mntw/xdiag4/overwrite-dst")||unlink("/mntw/xdiag4/same-a")||unlink("/mntw/xdiag4/same-b")||unlink("/mntw/xdiag4/renamed-sym")){printf("ext4m: rename cleanup failed\n");return 1;}
    /* truncate the 3000B file to 100B */
    if (truncate("/mntw/xdiag4/newfile.bin", 100) != 0) { printf("ext4m: truncate failed\n"); return 1; }
    if (stat("/mntw/xdiag4/newfile.bin", &st) || st.st_size != 100) { printf("ext4m: stat size %ld\n", (long)st.st_size); return 1; }
    if (stat("/mntw/xdiag4/newfile.link", &alias_st) || alias_st.st_size != 100 || alias_st.st_nlink != 2) {
        printf("ext4m: alias truncate size=%ld nlink=%ld\n", (long)alias_st.st_size,(long)alias_st.st_nlink); return 1;
    }
    /* Unlink one alias; the inode and data remain accessible by the other. */
    if (unlink("/mntw/xdiag4/renamed.txt") != 0) { printf("ext4m: unlink renamed failed\n"); return 1; }
    if (unlink("/mntw/xdiag4/newfile.bin") != 0) { printf("ext4m: unlink newfile failed\n"); return 1; }
    if (stat("/mntw/xdiag4/newfile.link", &alias_st) || alias_st.st_nlink != 1 || alias_st.st_size != 100) {
        printf("ext4m: surviving link nlink=%ld size=%ld\n",(long)alias_st.st_nlink,(long)alias_st.st_size); return 1;
    }
    fd = open("/mntw/xdiag4/newfile.link", O_RDONLY);
    if (fd < 0 || read(fd, r, 100) != 100 || memcmp(r, w, 100)) { printf("ext4m: surviving link data bad\n"); if(fd>=0)close(fd); return 1; }
    close(fd);
    if (unlink("/mntw/xdiag4/newfile.link") != 0) { printf("ext4m: unlink link failed\n"); return 1; }
    {
        const char *life = "/mntw/xdiag4/lifetime.bin";
        fd = open(life, O_CREAT|O_RDWR, 0600);
        if (fd < 0 || write(fd, "before-unlink", 13) != 13) { printf("ext4m: lifetime create failed\n"); return 1; }
        int alias = open(life, O_RDONLY);
        if (alias < 0) { printf("ext4m: lifetime alias failed errno=%d\n", errno); return 1; }
        if (unlink(life)) { printf("ext4m: lifetime unlink failed errno=%d\n", errno); return 1; }
        if (stat(life, &st) == 0) { printf("ext4m: lifetime path remains\n"); return 1; }
        if (lseek(fd, 0, SEEK_SET) || read(fd, rb, 13) != 13 || memcmp(rb, "before-unlink", 13) ||
            write(fd, "-after", 6) != 6 || lseek(alias, 0, SEEK_SET) || read(alias, rb, 13) != 13 ||
            memcmp(rb, "before-unlink", 13)) { printf("ext4m: open-unlink io failed errno=%d\n", errno); return 1; }
        close(alias);
        if (fstat(fd, &st)) { printf("ext4m: orphan fstat failed errno=%d\n", errno); return 1; }
        if (st.st_nlink != 0 || st.st_size != 19) { printf("ext4m: orphan fstat bad nlink=%llu size=%lld\n", (unsigned long long)st.st_nlink, (long long)st.st_size); return 1; }
        close(fd);
    }
    {
        pid_t child = fork();
        if (child == 0) {
            const char *path = "/mntw/xdiag4/exit-orphan.bin";
            int fd = open(path, O_CREAT|O_RDWR, 0600);
            if (fd < 0 || write(fd, "orphan", 6) != 6 || unlink(path)) _exit(2);
            _exit(0);
        }
        int status;
        if (child < 0 || waitpid(child, &status, 0) != child || !WIFEXITED(status) || WEXITSTATUS(status)) {
            printf("ext4m: process-exit orphan failed\n"); return 1;
        }
    }
    if (rmdir("/mntw/xdiag4/rename-sub") != 0) { printf("ext4m: rmdir failed\n"); return 1; }
    if (rmdir("/mntw/xdiag4/sub2") != 0) { printf("ext4m: duplicate mkdir cleanup failed\n"); return 1; }
    if (mkdir("/mntw/xdiag4/open-dir", 0755) != 0) { printf("ext4m: open dir setup failed\n"); return 1; }
    int dirfd = open("/mntw/xdiag4/open-dir", O_RDONLY|O_DIRECTORY);
    if (dirfd < 0 || rmdir("/mntw/xdiag4/open-dir") != 0) { printf("ext4m: open dir rmdir failed\n"); return 1; }
    DIR *dir = fdopendir(dup(dirfd));
    if (!dir) { printf("ext4m: open dir fdopendir failed\n"); return 1; }
    struct dirent *de;
    int dots = 0;
    while ((de = readdir(dir)) != NULL) {
        if (!strcmp(de->d_name, ".") || !strcmp(de->d_name, "..")) dots++;
    }
    closedir(dir);
    close(dirfd);
    if (dots != 2) { printf("ext4m: open dir entries bad dots=%d\n", dots); return 1; }
    /* verify gone */
    if (open("/mntw/xdiag4/newfile.bin", O_RDONLY) >= 0) { printf("ext4m: newfile still exists\n"); return 1; }
    if (open("/mntw/xdiag4/newfile.link", O_RDONLY) >= 0) { printf("ext4m: link still exists\n"); return 1; }
    if (mkdir("/mntw/tmpfs-check", 0755) != 0 || mount("tmpfs", "/mntw/tmpfs-check", "tmpfs", 0, NULL) != 0) {
        printf("ext4m: tmpfs setup failed errno=%d\n", errno); return 1;
    }
    static unsigned char tail[4096];
    fd = open("/mntw/tmpfs-check/tail.bin", O_CREAT|O_RDWR, 0600);
    if (fd < 0) { printf("ext4m: tmpfs tail create failed\n"); return 1; }
    memset(tail, 0x6b, sizeof(tail));
    if (write(fd, tail, sizeof(tail)) != (ssize_t)sizeof(tail) || ftruncate(fd, 1) || ftruncate(fd, 4096) ||
        pread(fd, tail, sizeof(tail), 0) != (ssize_t)sizeof(tail) || tail[0] != 0x6b) {
        printf("ext4m: tmpfs tail truncate failed\n"); return 1;
    }
    for (size_t i = 1; i < sizeof(tail); i++) {
        if (tail[i] != 0) { printf("ext4m: tmpfs stale tail at=%zu\n", i); return 1; }
    }
    close(fd);
    if (unlink("/mntw/tmpfs-check/tail.bin")) { printf("ext4m: tmpfs tail unlink failed\n"); return 1; }
    if (umount("/mntw/tmpfs-check") || rmdir("/mntw/tmpfs-check")) { printf("ext4m: tmpfs cleanup failed errno=%d\n", errno); return 1; }
    {
        const char *limited = "/mntw/xdiag4/emfile-truncate.bin";
        int seed = open(limited, O_CREAT|O_RDWR, 0600);
        if (seed < 0 || write(seed, "012345678", 9) != 9) { printf("ext4m: emfile seed failed\n"); return 1; }
        close(seed);
        int held[600];
        int count = 0;
        while (count < 600) {
            int h = open(limited, O_RDONLY);
            if (h < 0) break;
            held[count++] = h;
        }
        if (count == 600 || errno != EMFILE) { printf("ext4m: fd exhaustion setup count=%d errno=%d\n", count, errno); return 1; }
        if (open(limited, O_WRONLY|O_TRUNC) != -1 || errno != EMFILE || stat(limited, &st) || st.st_size != 9) {
            printf("ext4m: truncate on EMFILE changed file errno=%d size=%lld\n", errno, (long long)st.st_size); return 1;
        }
        while (count > 0) close(held[--count]);
        if (unlink(limited)) { printf("ext4m: emfile cleanup failed\n"); return 1; }
    }
    printf("EXT4M_OK\n");
    return 0;
}
