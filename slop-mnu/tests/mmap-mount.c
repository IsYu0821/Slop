#include <stdio.h>
#include <unistd.h>
#include <sys/mount.h>
int main(void){
 mkdir("/mnt",0755);
 if(mount("vda","/mnt","ext4",0,NULL)!=0){printf("m: mount failed\n");return 1;}
 char *argv[]={"/bin/cow-check","/mnt/t.so",0};
 char *envp[]={0};
 execve("/bin/cow-check",argv,envp);
 printf("m: exec failed\n");
 return 1;
}
