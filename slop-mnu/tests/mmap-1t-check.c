#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#define SZ (256*1024)
#define ITERS 80
int main(void){
 printf("M1_START\n");
 void *base[ITERS];
 for(int i = 0; i < ITERS; i++){
  void *m = mmap(0, SZ, PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS, -1, 0);
  if(m == MAP_FAILED){ printf("M1_MMAP_FAIL\n"); return 1; }
  memset(m, i+1, SZ);
  base[i] = m;
 }
 for(int i = 0; i < ITERS; i++){
  unsigned char *b = (unsigned char*)base[i];
  for(int j = 0; j < SZ; j += 4096){
   if(b[j] != (unsigned char)(i+1)){ printf("M1_CORRUPT i=%d\n", i); return 1; }
  }
 }
 for(int i = 0; i < ITERS; i++){ if(munmap(base[i], SZ) != 0){ printf("M1_UNMAP_FAIL\n"); return 1; } }
 printf("M1_OK\n");
 return 0;
}
