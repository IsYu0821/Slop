/* TCP diag: bind+listen, then connect without accept. Handshake should
   complete (connect returns); accept is not exercised. */
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>

int main(void) {
    printf("diag start\n");
    int ls = socket(AF_INET, SOCK_STREAM, 0);
    if (ls < 0) { printf("DIAG socket fail %d\n", errno); return 1; }
    struct sockaddr_in a;
    memset(&a, 0, sizeof a);
    a.sin_family = AF_INET;
    a.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    a.sin_port = htons(45398);
    if (bind(ls, (struct sockaddr *)&a, sizeof a) != 0) { printf("DIAG bind fail %d\n", errno); return 1; }
    printf("diag bound\n");
    if (listen(ls, 4) != 0) { printf("DIAG listen fail %d\n", errno); return 1; }
    printf("diag listening\n");
    int s = socket(AF_INET, SOCK_STREAM, 0);
    if (s < 0) { printf("DIAG socket2 fail %d\n", errno); return 1; }
    printf("diag connecting\n");
    if (connect(s, (struct sockaddr *)&a, sizeof a) != 0) { printf("DIAG connect fail %d\n", errno); return 1; }
    printf("DIAG_OK connected\n");
    return 0;
}
