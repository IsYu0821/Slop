/* Standalone ext4 read-only battery (no network): superblock detect,
   extent mapping, directories, both symlink forms, EROFS on mutation.
   Native: EXT4MINI_BASE=/tmp/xdiag4. Guest: /mnt/xdiag4 via virtio-blk. */
#define _GNU_SOURCE
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <stdlib.h>
#include <fcntl.h>
#include <dirent.h>
#include <errno.h>
#include <sys/stat.h>
#include <sys/types.h>
static int fail(const char *what) { printf("EXT4MINI_FAIL %s errno=%d\n", what, errno); return 1; }
int main(void) {
    if (1) {
        const char *base = getenv("EXT4MINI_BASE");
        const char *guest_env = getenv("SLOP_MNU_DIFF");
        if (!base) base = guest_env ? "/mnt/xdiag4" : "/tmp/xdiag4";
        int guest = getenv("SLOP_MNU_DIFF") != 0;
        char hello[128], nested[128], asym[128], bsym[128], big[128], sub[128];
        snprintf(hello, sizeof hello, "%s/hello.txt", base);
        snprintf(nested, sizeof nested, "%s/sub/nested.txt", base);
        snprintf(asym, sizeof asym, "%s/a-sym", base);
        snprintf(bsym, sizeof bsym, "%s/b-sym", base);
        snprintf(big, sizeof big, "%s/big.bin", base);
        snprintf(sub, sizeof sub, "%s/sub", base);
        int f = open(hello, O_RDONLY);
        if (f < 0) return fail("ext4 open hello");
        char hbuf[35] = {0};
        if (read(f, hbuf, sizeof hbuf) != 35) return fail("ext4 hello size");
        if (memcmp(hbuf, "Hello from ext4.\nSecond line here.\n", 35) != 0) return fail("ext4 hello content");
        struct stat st;
        if (fstat(f, &st) != 0 || st.st_size != 35 || !S_ISREG(st.st_mode)) return fail("ext4 hello stat");
        close(f);
        int nf = open(nested, O_RDONLY);
        if (nf < 0) return fail("ext4 open nested");
        char nbuf[25] = {0};
        if (read(nf, nbuf, sizeof nbuf) != 25 || memcmp(nbuf, "nested content 0123456789\n", 25) != 0) return fail("ext4 nested content");
        close(nf);
        char rl[16] = {0};
        if (readlink(asym, rl, sizeof rl) != 9 || memcmp(rl, "hello.txt", 9) != 0) return fail("ext4 readlink fast");
        int af = open(asym, O_RDONLY);
        if (af < 0) return fail("ext4 open through fast link");
        char ab[5] = {0};
        if (read(af, ab, sizeof ab) != 5 || memcmp(ab, "Hello", 5) != 0) return fail("ext4 read through");
        close(af);
        char rb[104] = {0};
        if (readlink(bsym, rb, sizeof rb) != 100) return fail("ext4 readlink long");
        for (int i = 0; i < 100; i++) if (rb[i] != 'x') return fail("ext4 readlink long content");
        int bf = open(big, O_RDONLY);
        if (bf < 0) return fail("ext4 big open");
        if (fstat(bf, &st) != 0 || st.st_size != 102400) return fail("ext4 big size");
        for (int c = 0; c < 25; c++) {
            unsigned char rb2[4096];
            if (read(bf, rb2, sizeof rb2) != (ssize_t)sizeof rb2) return fail("ext4 big read");
            for (int i = 0; i < 4096; i++)
                if (rb2[i] != (unsigned char)((c * 131 + i * 7 + 3) & 0xff)) return fail("ext4 big content");
        }
        close(bf);
        DIR *dd = opendir(sub);
        if (!dd) return fail("ext4 opendir");
        int saw_nested = 0, entries = 0;
        struct dirent *de;
        while ((de = readdir(dd)) != NULL) {
            if (!strcmp(de->d_name, ".") || !strcmp(de->d_name, "..")) continue;
            entries++;
            if (!strcmp(de->d_name, "nested.txt")) saw_nested = 1;
        }
        closedir(dd);
        if (!saw_nested || entries != 1) return fail("ext4 readdir");
        struct stat ls, fs;
        if (lstat(asym, &ls) != 0 || !S_ISLNK(ls.st_mode) || ls.st_size != 9) return fail("ext4 lstat link");
        if (stat(asym, &fs) != 0 || !S_ISREG(fs.st_mode) || fs.st_size != 35) return fail("ext4 stat through");
        if (guest) {
            char nb[128], nl[128];
            snprintf(nb, sizeof nb, "%s/nope.txt", base);
            snprintf(nl, sizeof nl, "%s/nodir", base);
            /* In-place overwrite is allowed (staged ext4 writes); extending
               writes and metadata ops must fail. Restore the byte. */
            int wf = open(hello, O_WRONLY);
            if (wf < 0) return fail("ext4 open for overwrite");
            {
                char one = 'x';
                if (write(wf, &one, 1) != 1) { close(wf); return fail("ext4 inplace write"); }
                if (lseek(wf, 0, SEEK_SET) != 0) { close(wf); return fail("ext4 rewind"); }
                if (write(wf, "H", 1) != 1) { close(wf); return fail("ext4 restore"); }
                close(wf);
            }
            int we = open(hello, O_WRONLY);
            if (we < 0) return fail("ext4 open for extend");
            {
                char one = 'y';
                if (lseek(we, 35, SEEK_SET) != 35) { close(we); return fail("ext4 seek past end"); }
                if (write(we, &one, 1) >= 0) { close(we); return fail("ext4 extend allowed"); }
                close(we);
            }
            if (open(nb, O_WRONLY | O_CREAT | O_TRUNC, 0644) >= 0) return fail("ext4 create allowed");
            if (mkdir(nl, 0755) == 0) return fail("ext4 mkdir allowed");
            if (unlink(hello) == 0) return fail("ext4 unlink allowed");
            if (rmdir(sub) == 0) return fail("ext4 rmdir allowed");
            if (truncate(big, 100) == 0) return fail("ext4 truncate allowed");
            int ef = open(hello, O_WRONLY);
            if (ef >= 0) close(ef);
        }
        printf("EXT4MINI extensible-read path OK\n");
    }

    printf("EXT4MINI_OK\n");
    return 0;
}
