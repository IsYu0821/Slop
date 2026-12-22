#define _GNU_SOURCE
#include <stdio.h>
#include <pthread.h>
#include <unistd.h>
#include <time.h>
#include <errno.h>
static pthread_mutex_t m=PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t c=PTHREAD_COND_INITIALIZER;
static int locked=0, holder=-1, bad=0, rounds=0;
static void to_abs(struct timespec *ts, long ms){
 clock_gettime(CLOCK_MONOTONIC, ts);
 ts->tv_sec += ms/1000; ts->tv_nsec += (ms%1000)*1000000;
 if(ts->tv_nsec>=1000000000){ts->tv_sec++;ts->tv_nsec-=1000000000;}
}
static void *w(void *a){
 long id=(long)a;
 for(int i=0;i<300;i++){
  pthread_mutex_lock(&m);
  while(locked){
   struct timespec ts; to_abs(&ts, 5);
   int r=pthread_cond_timedwait(&c,&m,&ts);
   if(r!=0&&r!=ETIMEDOUT){bad=100;pthread_mutex_unlock(&m);return 0;}
  }
  if(holder!=-1){bad=(int)id+1;pthread_mutex_unlock(&m);return 0;}
  holder=(int)id;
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
 printf("MONO_START\n");
 pthread_t t[4];
 for(long i=0;i<4;i++) if(pthread_create(&t[i],0,w,(void*)i)){printf("MONO_CREATE_FAIL\n");return 1;}
 for(int i=0;i<4;i++) pthread_join(t[i],0);
 if(bad){printf("MONO_TWO_HOLDERS bad=%d\n",bad);return 1;}
 if(rounds!=4){printf("MONO_BAD rounds=%d\n",rounds);return 1;}
 printf("MONO_OK\n");
 return 0;
}
