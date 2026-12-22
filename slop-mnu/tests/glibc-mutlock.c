#include <stdio.h>
#include <pthread.h>
#include <unistd.h>
static pthread_mutex_t m = PTHREAD_MUTEX_INITIALIZER;
static int sum = 0;
static void *w(void *arg) {
    long id = (long)arg;
    for (int i = 0; i < 50; i++) {
        pthread_mutex_lock(&m);
        sum++;
        pthread_mutex_unlock(&m);
    }
    fprintf(stderr, "W%ld done sum=%d\n", id, sum);
    return 0;
}
int main(void) {
    setvbuf(stdout, 0, _IONBF, 0);
    pthread_t t[4];
    for (long i = 0; i < 4; i++) pthread_create(&t[i], 0, w, (void *)i);
    for (int i = 0; i < 4; i++) pthread_join(t[i], 0);
    printf("LOCK_OK sum=%d\n", sum);
    return 0;
}
