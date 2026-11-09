/* Linux exit_group semantics: exiting a worker thread terminates every
   thread in that process, and the parent observes the supplied status. */
#define _GNU_SOURCE
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

static void *exit_worker(void *arg) {
    (void)arg;
    static const char marker[] = "EXIT_GROUP_THREAD\n";
    (void)write(STDOUT_FILENO, marker, sizeof(marker) - 1);
    syscall(SYS_exit_group, 37);
    _exit(99);
}

int main(void) {
    pid_t child = fork();
    if (child < 0) {
        perror("fork");
        return 1;
    }
    if (child == 0) {
        pthread_t thread;
        int err = pthread_create(&thread, NULL, exit_worker, NULL);
        if (err != 0) {
            printf("EXIT_GROUP_FAIL pthread_create=%d\n", err);
            _exit(2);
        }
        for (;;) pause();
    }
    int status = 0;
    if (waitpid(child, &status, 0) != child) {
        perror("waitpid");
        return 1;
    }
    if (WIFEXITED(status) && WEXITSTATUS(status) == 37) {
        puts("EXIT_GROUP_OK");
        return 0;
    }
    printf("EXIT_GROUP_FAIL status=%#x\n", status);
    return 1;
}
