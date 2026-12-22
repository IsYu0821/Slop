/* Futex churn repro: 4 threads hammering a mutex+cond like the GIL does.
 * Prints FUTEX_CHURN_OK or hangs/crashes. No Python involved. */
#include <stdio.h>
#include <pthread.h>
#include <unistd.h>
#include <time.h>
static pthread_mutex_t m=PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t c=PTHREAD_COND_INITIALIZER;
static int locked=0, turns=0;
static void *w(void *a){
 long n=(long)a;
 for(int i=0;i<200;i++){
  pthread_mutex_lock(&m);
  while(locked) pthread_cond_wait(&c,&m);
  locked=1;
  turns++;
  locked=0;
  pthread_cond_signal(&c);
  pthread_mutex_unlock(&m);
  struct timespec ts={0,1000000};
  nanosleep(&ts,0);
 }
 return (void*)n;
}
int main(void){
 printf("FCHK_START\n");
 pthread_t t[4];
 for(long i=0;i<4;i++) if(pthread_create(&t[i],0,w,(void*)i)){printf("FCHK_CREATE_FAIL\n");return 1;}
 for(int i=0;i<4;i++) if(pthread_join(t[i],0)){printf("FCHK_JOIN_FAIL\n");return 1;}
 if(turns!=800){printf("FCHK_BAD turns=%d\n",turns);return 1;}
 printf("FUTEX_CHURN_OK\n");
 return 0;
}
