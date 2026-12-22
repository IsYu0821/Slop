#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/mman.h>
#include <sys/stat.h>
int main(int argc, char **argv){
 const char *path = argc > 1 ? argv[1] : "/mnt/t.so";
 int f = open(path, O_RDONLY);
 struct stat st; fstat(f, &st);
 long n = (long)st.st_size;
 unsigned char *m = mmap(0, n, PROT_READ, MAP_PRIVATE, f, 0);
 if(m == MAP_FAILED){ printf("MAPFAIL\n"); return 1; }
 for(long p = 0; p < n; p += 4096){
  unsigned long s = 0; long e = p + 4096 < n ? p + 4096 : n;
  for(long i = p; i < e; i++) s += m[i];
  printf("PAGE %ld SUM %lu HEAD %02x%02x%02x%02x\n", p/4096, s, m[p], m[p+1], m[p+2], m[p+3]);
 }
 return 0;
}
