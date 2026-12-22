/* TCP diag: connect to closed port must fail fast with ECONNREFUSED. */
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>

int main(void) {
    printf("diag start\n");
    int s = socket(AF_INET, SOCK_STREAM, 0);
    if (s < 0) { printf("DIAG socket fail %d\n", errno); return 1; }
    printf("diag socket ok\n");
    struct sockaddr_in sa;
    memset(&sa, 0, sizeof sa);
    sa.sin_family = AF_INET;
    sa.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    sa.sin_port = htons(45399);
    printf("diag connecting\n");
    int r = connect(s, (struct sockaddr *)&sa, sizeof sa);
    printf("diag connect returned %d errno=%d\n", r, r < 0 ? errno : 0);
    if (r == 0) { printf("DIAG_UNEXPECTED_OK\n"); return 0; }
    if (errno == ECONNREFUSED) { printf("DIAG_OK refused as expected\n"); return 0; }
    printf("DIAG_FAIL errno=%d\n", errno);
    return 1;
}
