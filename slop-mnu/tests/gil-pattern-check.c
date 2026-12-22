/* GIL-pattern repro: mutex + cond_timedwait acquire loop with holder check.
 * Detects two-holders (futex timed-wait spurious wakeup / state bug). */
#include <stdio.h>
#include <pthread.h>
#include <unistd.h>
#include <time.h>
#include <errno.h>
static pthread_mutex_t m=PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t c=PTHREAD_COND_INITIALIZER;
static int locked=0, holder=-1, bad=0, rounds=0;
static void *w(void *a){
 long id=(long)a;
 for(int i=0;i<300;i++){
  pthread_mutex_lock(&m);
  while(locked){
   struct timespec ts; clock_gettime(CLOCK_REALTIME,&ts);
   ts.tv_nsec+=5000000;
   if(ts.tv_nsec>=1000000000){ts.tv_sec++;ts.tv_nsec-=1000000000;}
   int r=pthread_cond_timedwait(&c,&m,&ts);
   if(r!=0&&r!=ETIMEDOUT){bad=100;pthread_mutex_unlock(&m);return 0;}
  }
  if(holder!=-1){bad=1;pthread_mutex_unlock(&m);return 0;}
  holder=(int)id;
  /* tiny critical section */
  for(volatile int k=0;k<100;k++){}
  holder=-1;
  locked=0;
  pthread_cond_signal(&c);
  pthread_mutex_unlock(&m);
  struct timespec ts={0,1000000};
  nanosleep(&ts,0);
 }
 __sync_fetch_and_add(&rounds,1);
 return 0;
}
int main(void){
 printf("GCHK_START\n");
 pthread_t t[4];
 for(long i=0;i<4;i++) if(pthread_create(&t[i],0,w,(void*)i)){printf("GCHK_CREATE_FAIL\n");return 1;}
 for(int i=0;i<4;i++) pthread_join(t[i],0);
 if(bad){printf("GCHK_TWO_HOLDERS bad=%d\n",bad);return 1;}
 if(rounds!=4){printf("GCHK_BAD rounds=%d\n",rounds);return 1;}
 printf("GIL_PATTERN_OK\n");
 return 0;
}
