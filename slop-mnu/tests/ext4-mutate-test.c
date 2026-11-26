/* ext4 mutation test: create/write/read/hard-link/unlink/mkdir/rename/truncate
   on the virtio-blk ext4 image. Host checks e2fsck + content/free counts. */
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <sys/stat.h>
#include <sys/mount.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("ext4m: start\n");
    printf("ext4m: mkdir\n");
    if (mkdir("/mntw", 0755) != 0) { printf("ext4m: mkdir mntw failed\n"); return 1; }
    printf("ext4m: mount\n");
    if (mount("vda", "/mntw", "ext4", 0, NULL) != 0) { printf("ext4m: mount failed\n"); return 1; }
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
    if (mkdir("/mntw/xdiag4/sub2", 0755) != 0) { printf("ext4m: mkdir failed\n"); return 1; }
    fd = open("/mntw/xdiag4/sub2/inner.txt", O_CREAT|O_RDWR, 0644);
    if (fd < 0) { printf("ext4m: create inner failed\n"); return 1; }
    if (write(fd, "inner-data", 10) != 10) { printf("ext4m: write inner failed\n"); close(fd); return 1; }
    close(fd);
    if (rename("/mntw/xdiag4/sub2/inner.txt", "/mntw/xdiag4/renamed.txt") != 0) { printf("ext4m: rename failed\n"); return 1; }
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
    if (rmdir("/mntw/xdiag4/sub2") != 0) { printf("ext4m: rmdir failed\n"); return 1; }
    /* verify gone */
    if (open("/mntw/xdiag4/newfile.bin", O_RDONLY) >= 0) { printf("ext4m: newfile still exists\n"); return 1; }
    if (open("/mntw/xdiag4/newfile.link", O_RDONLY) >= 0) { printf("ext4m: link still exists\n"); return 1; }
    printf("EXT4M_OK\n");
    return 0;
}
