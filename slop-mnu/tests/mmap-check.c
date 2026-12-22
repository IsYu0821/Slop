/* Kernel file-mmap repro: compare read() bytes vs mmap() bytes of a blob.
 * Prints MMAP_OK or MMAP_DIFF@<off> (first differing byte) / MMAP_READ_FAIL.
 * No Python involved: isolates Slop's file-backed private mapping path. */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <errno.h>
int main(int argc, char **argv){
 const char *path = argc > 1 ? argv[1] : "/lib/test-asyncio.so";
 struct stat st;
 if(stat(path, &st) != 0){ printf("MMAP_STAT_FAIL %d\n", errno); return 1; }
 long n = (long)st.st_size;
 unsigned char *rb = malloc(n > 0 ? n : 1);
 if(!rb){ printf("MMAP_NOMEM\n"); return 1; }
 int f = open(path, O_RDONLY);
 if(f < 0){ printf("MMAP_OPEN_FAIL %d\n", errno); return 1; }
 long got = 0;
 while(got < n){ long r = read(f, rb + got, n - got); if(r <= 0){ printf("MMAP_READ_FAIL %d\n", errno); return 1; } got += r; }
 unsigned long rsum = 0;
 for(long i = 0; i < n; i++) rsum += rb[i];
 void *m = mmap(0, n, PROT_READ, MAP_PRIVATE, f, 0);
 if(m == MAP_FAILED){ printf("MMAP_CALL_FAIL %d\n", errno); return 1; }
 unsigned char *mb = (unsigned char *)m;
 unsigned long msum = 0;
 for(long i = 0; i < n; i++) msum += mb[i];
 printf("MMAP_READ_SUM %lu MMAP_MAP_SUM %lu LEN %ld\n", rsum, msum, n);
 if(msum != rsum){
  long i;
  for(i = 0; i < n; i++) if(mb[i] != rb[i]) break;
  printf("MMAP_DIFF_AT %ld read=%02x mmap=%02x\n", i, rb[i], mb[i]);
  /* find extent of damage */
  long j = i;
  while(j < n && mb[j] != rb[j]) j++;
  printf("MMAP_DIFF_LEN %ld\n", j - i);
  return 2;
 }
 printf("MMAP_OK\n");
 return 0;
}
