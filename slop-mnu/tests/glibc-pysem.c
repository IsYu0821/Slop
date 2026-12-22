#include <stdio.h>
#include <pthread.h>
#include <semaphore.h>
#include <unistd.h>
static sem_t s;
static void *w(void *arg) {
    sem_wait(&s);
    fprintf(stderr, "W%ld acquired\n", (long)arg);
    sem_post(&s);
    return 0;
}
int main(int argc, char **argv) {
    setvbuf(stdout, 0, _IONBF, 0);
    int N = argc > 1 ? atoi(argv[1]) : 4;
    sem_init(&s, 0, 1);
    pthread_t t[8];
    for (long i = 0; i < N; i++) pthread_create(&t[i], 0, w, (void *)i);
    for (int i = 0; i < N; i++) pthread_join(t[i], 0);
    printf("SEM_OK\n");
    return 0;
}
