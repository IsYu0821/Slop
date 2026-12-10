/* exec Xwayland.real with verbose init logging */
#include <unistd.h>
int main(int argc, char **argv) {
    static char *av[64];
    av[0] = "/usr/bin/Xwayland.real";
    av[1] = "-verbose";
    av[2] = "3";
    int i;
    for (i = 1; i < argc && i + 2 < 63; i++) av[i + 2] = argv[i];
    av[i + 2] = 0;
    execv("/usr/bin/Xwayland.real", av);
    return 127;
}
