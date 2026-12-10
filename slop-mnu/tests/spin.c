/* Infinite spinner for signal/shell tests (killed by the harness). Yields
   each iteration so pending signals are delivered on syscall return; a pure
   no-syscall loop would never observe SIGINT on this kernel. */
#include <sched.h>
int main(void) {
    volatile unsigned long x = 0;
    for (;;) { x += 1; if ((x & 0xfff) == 0) sched_yield(); }
    return 0;
}
