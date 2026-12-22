#include <stdio.h>
#include <stdlib.h>
#include <pthread.h>
#include <unistd.h>
static pthread_barrier_t bar;
static void *w(void *arg) {
    long id = (long)arg;
    fprintf(stderr, "W%ld entering\n", id);
    int rc = pthread_barrier_wait(&bar);
    fprintf(stderr, "W%ld released rc=%d\n", id, rc);
    return 0;
}
int main(int argc, char **argv) {
    setvbuf(stdout, 0, _IONBF, 0);
    int N = argc > 1 ? atoi(argv[1]) : 4;
    pthread_barrier_init(&bar, NULL, N);
    pthread_t t[8];
    for (long i = 0; i < N; i++) pthread_create(&t[i], 0, w, (void *)i);
    for (int i = 0; i < N; i++) pthread_join(t[i], 0);
    printf("GLIBC_BARRIER_OK N=%d\n", N);
    return 0;
}
