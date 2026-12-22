/* TCP diag: accept path with forked client. */
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <sys/wait.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>

int main(void) {
    printf("diag start\n");
    int ls = socket(AF_INET, SOCK_STREAM, 0);
    if (ls < 0) { printf("DIAG listen-sock fail %d\n", errno); return 1; }
    struct sockaddr_in a;
    memset(&a, 0, sizeof a);
    a.sin_family = AF_INET;
    a.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    a.sin_port = htons(45397);
    int one = 1;
    setsockopt(ls, SOL_SOCKET, SO_REUSEADDR, &one, sizeof(one));
    if (bind(ls, (struct sockaddr *)&a, sizeof a) != 0) { printf("DIAG bind fail %d\n", errno); return 1; }
    if (listen(ls, 4) != 0) { printf("DIAG listen fail %d\n", errno); return 1; }
    printf("diag listening, forking\n");
    pid_t c = fork();
    if (c < 0) { printf("DIAG fork fail\n"); return 1; }
    if (c == 0) {
        int s = socket(AF_INET, SOCK_STREAM, 0);
        if (s < 0) _exit(10);
        if (connect(s, (struct sockaddr *)&a, sizeof a) != 0) _exit(11);
        if (send(s, "Hi", 2, 0) != 2) _exit(12);
        char rb[2] = {0};
        int got = 0;
        while (got < 2) { int n = recv(s, rb + got, 2 - got, 0); if (n <= 0) _exit(13); got += n; }
        if (memcmp(rb, "Yo", 2) != 0) _exit(14);
        close(s);
        _exit(0);
    }
    printf("diag parent accepting\n");
    int s = accept(ls, 0, 0);
    if (s < 0) { printf("DIAG accept fail %d\n", errno); return 1; }
    printf("diag accepted\n");
    char rb[8] = {0};
    int got = 0;
    while (got < 2) { int n = recv(s, rb + got, 2 - got, 0); if (n <= 0) { printf("DIAG recv fail\n"); return 1; } got += n; }
    if (send(s, "Yo", 2, 0) != 2) { printf("DIAG send fail\n"); return 1; }
    close(s);
    close(ls);
    int st = 0;
    if (waitpid(c, &st, 0) != c || !WIFEXITED(st) || WEXITSTATUS(st) != 0) {
        printf("DIAG child st=%d\n", st); return 1;
    }
    printf("DIAG_OK accept works\n");
    return 0;
}
