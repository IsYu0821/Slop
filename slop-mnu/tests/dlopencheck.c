/* glibc dlopen isolation: does ld.so complete dlopen+dlsym of an ext4 .so?
 * Prints DLOPEN_OK / DLSYM_OK or the dlopen error. No Python involved. */
#include <stdio.h>
#include <dlfcn.h>
int main(int argc, char **argv){
 const char *path = argc > 1 ? argv[1] : "/mnt/t.so";
 printf("DLOPEN_TRY %s\n", path);
 void *h = dlopen(path, RTLD_NOW);
 if(!h){ printf("DLOPEN_FAIL %s\n", dlerror()); return 1; }
 printf("DLOPEN_OK\n", path);
 void *sym = dlsym(h, "PyInit__asyncio");
 if(!sym){ printf("DLSYM_FAIL %s\n", dlerror()); return 1; }
 printf("DLSYM_OK %p\n", sym);
 return 0;
}
