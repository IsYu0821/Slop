/* Thread-spawn stress repro: 4 pthreads, TLS + shared result, join.
 * Prints PTHREAD4_OK or the failure point. No Python involved. */
#include <stdio.h>
#include <pthread.h>
#include <unistd.h>
static __thread int tls_v;
static int res[4][2];
static void *w(void *a){
 long n=(long)a;
 tls_v=(int)(n*10);
 usleep(50000);
 res[n][0]=(int)n;
 res[n][1]=tls_v;
 return 0;
}
int main(void){
 printf("PTH4_START\n");
 pthread_t ts[4];
 for(long i=0;i<4;i++){ if(pthread_create(&ts[i],0,w,(void*)i)!=0){printf("PTH4_CREATE_FAIL %ld\n",i);return 1;} }
 for(int i=0;i<4;i++){ if(pthread_join(ts[i],0)!=0){printf("PTH4_JOIN_FAIL %d\n",i);return 1;} }
 for(int i=0;i<4;i++){ if(res[i][0]!=i||res[i][1]!=i*10){printf("PTH4_BAD %d %d %d\n",i,res[i][0],res[i][1]);return 1;} }
 printf("PTHREAD4_OK\n");
 return 0;
}
