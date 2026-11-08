#include <stdio.h>
#include <string.h>
#include <pthread.h>
#include <time.h>
#include <errno.h>
void *fn(void *arg) {
    clockid_t cid;
    int rc = pthread_getcpuclockid(pthread_self(), &cid);
    printf("rc=%d errno=%s cid=%ld\n", rc, strerror(errno), (long)cid);
    if (rc == 0) {
        struct timespec ts;
        memset(&ts, 0, sizeof ts);
        rc = clock_gettime(cid, &ts);
        printf("clock_gettime rc=%d errno=%s tv_sec=%ld tv_nsec=%ld\n", rc, strerror(errno), (long)ts.tv_sec, (long)ts.tv_nsec);
        rc = clock_getres(cid, NULL);
        printf("clock_getres rc=%d errno=%s\n", rc, strerror(errno));
    }
    return NULL;
}
int main(void) {
    pthread_t t;
    if (pthread_create(&t, NULL, fn, NULL) != 0) { printf("pthread_create failed\n"); return 1; }
    pthread_join(t, NULL);
    printf("CLOCK_DONE\n");
    return 0;
}
