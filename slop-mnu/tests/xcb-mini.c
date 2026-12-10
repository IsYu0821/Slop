/* Minimal libxcb smoke: connect, get setup roots, QueryExtension. */
#include <stdio.h>
#include <unistd.h>
#include <xcb/xcb.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    write(1, "xcbtest: start\n", 15);
    xcb_connection_t *c = xcb_connect(":0", NULL);
    if (xcb_connection_has_error(c)) { printf("xcbtest: FAIL connect\n"); return 1; }
    printf("xcbtest: connected\n");
    const xcb_setup_t *s = xcb_get_setup(c);
    if (!s) { printf("xcbtest: FAIL setup\n"); return 1; }
    printf("xcbtest: roots=%d\n", s->roots_len);
    xcb_query_extension_cookie_t ck = xcb_query_extension(c, 12, "BIG-REQUESTS");
    xcb_query_extension_reply_t *r = xcb_query_extension_reply(c, ck, NULL);
    if (!r) { printf("xcbtest: FAIL queryext\n"); return 1; }
    printf("xcbtest: bigreq present=%d\n", r->present);
    xcb_disconnect(c);
    printf("XCB_OK\n");
    return 0;
}
