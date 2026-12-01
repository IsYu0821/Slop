/* Unmodified libwayland conformance: host libwayland-client/server/cursor
 * plus wayland-scanner generated protocol drive a 100-cycle
 * registry/bind/roundtrip vertical in-guest. No Slop patches to the
 * libraries: only canonical-path staging in the initramfs.
 * Child process: minimal compositor using only public libwayland-server
 * API. Parent: client using only public libwayland-client API.
 * Prints LIBWAYLAND_OK on success.
 */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <fcntl.h>
#include <time.h>
#include <sys/types.h>
#include <sys/wait.h>

#include <wayland-client.h>
#include <wayland-server.h>
#include <wayland-cursor.h>
#include "wayland-client-protocol.h"
#include "wayland-server-protocol.h"

static int fails;
#define CHECK(cond, msg) do { \
    if (!(cond)) { printf("libwayland: FAIL %s errno=%d\n", msg, errno); fails++; } \
} while (0)

#define SOCK_NAME "wl-slop-test"
#define RUNTIME_DIR "/tmp"
#define NCLIENTS 100

static int count_fds(void) {
    int n = 0;
    for (int fd = 0; fd < 1024; fd++) {
        if (fcntl(fd, F_GETFD) >= 0) n++;
    }
    return n;
}

/* ---------------- server (libwayland-server only) ---------------- */

static struct wl_display *srv_display;
static int srv_created, srv_destroyed;

static void surf_destroy_req(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    wl_resource_destroy(r);
}
static void surf_attach_req(struct wl_client *c, struct wl_resource *r,
                            struct wl_resource *b, int32_t x, int32_t y) {
    (void)c; (void)r; (void)b; (void)x; (void)y;
}
static void surf_damage_req(struct wl_client *c, struct wl_resource *r,
                            int32_t x, int32_t y, int32_t w, int32_t h) {
    (void)c; (void)r; (void)x; (void)y; (void)w; (void)h;
}
static void surf_frame_req(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    uint32_t ver = wl_resource_get_version(r);
    struct wl_resource *cb = wl_resource_create(c, &wl_callback_interface, ver, id);
    if (!cb) return;
    wl_callback_send_done(cb, 0);
    wl_resource_destroy(cb);
}
static void surf_commit_req(struct wl_client *c, struct wl_resource *r) {
    (void)c; (void)r;
}
static const struct wl_surface_interface srv_surface_impl = {
    .destroy = surf_destroy_req, .attach = surf_attach_req,
    .damage = surf_damage_req, .frame = surf_frame_req,
    .commit = surf_commit_req,
};
static void region_destroy_req(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    wl_resource_destroy(r);
}
static const struct wl_region_interface srv_region_impl = {
    .destroy = region_destroy_req,
};
static void comp_surface_req(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    struct wl_resource *s = wl_resource_create(c, &wl_surface_interface,
                                               wl_resource_get_version(r), id);
    if (s) wl_resource_set_implementation(s, &srv_surface_impl, NULL, NULL);
}
static void comp_region_req(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    struct wl_resource *g = wl_resource_create(c, &wl_region_interface,
                                               wl_resource_get_version(r), id);
    if (g) wl_resource_set_implementation(g, &srv_region_impl, NULL, NULL);
}
static const struct wl_compositor_interface srv_compositor_impl = {
    comp_surface_req, comp_region_req,
};
static void buf_destroy_req(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    wl_resource_destroy(r);
}
static const struct wl_buffer_interface srv_buffer_impl = {
    buf_destroy_req,
};
static void pool_buffer_req(struct wl_client *c, struct wl_resource *r, uint32_t id,
                            int32_t off, int32_t w, int32_t h, int32_t stride,
                            uint32_t fmt) {
    (void)off; (void)w; (void)h; (void)stride; (void)fmt;
    struct wl_resource *b = wl_resource_create(c, &wl_buffer_interface,
                                               wl_resource_get_version(r), id);
    if (b) wl_resource_set_implementation(b, &srv_buffer_impl, NULL, NULL);
}
static void pool_destroy_req(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    wl_resource_destroy(r);
}
static void pool_resize_req(struct wl_client *c, struct wl_resource *r, int32_t size) {
    (void)c; (void)r; (void)size;
}
static const struct wl_shm_pool_interface srv_pool_impl = {
    pool_buffer_req, pool_destroy_req, pool_resize_req,
};
static void shm_pool_req(struct wl_client *c, struct wl_resource *r, uint32_t id,
                         int32_t fd, int32_t size) {
    (void)size;
    if (fd >= 0) close(fd);
    struct wl_resource *p = wl_resource_create(c, &wl_shm_pool_interface,
                                               wl_resource_get_version(r), id);
    if (p) wl_resource_set_implementation(p, &srv_pool_impl, NULL, NULL);
}
static const struct wl_shm_interface srv_shm_impl = {
    shm_pool_req,
};
static void ptr_cursor_req(struct wl_client *c, struct wl_resource *r,
                           uint32_t serial, struct wl_resource *surf,
                           int32_t hx, int32_t hy) {
    (void)c; (void)r; (void)serial; (void)surf; (void)hx; (void)hy;
}
static void ptr_release_req(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    wl_resource_destroy(r);
}
static const struct wl_pointer_interface srv_pointer_impl = {
    ptr_cursor_req, ptr_release_req,
};
static void kbd_release_req(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    wl_resource_destroy(r);
}
static const struct wl_keyboard_interface srv_keyboard_impl = {
    .release = kbd_release_req,
};
static void touch_release_req(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    wl_resource_destroy(r);
}
static const struct wl_touch_interface srv_touch_impl = {
    touch_release_req,
};
static void seat_pointer_req(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    struct wl_resource *p = wl_resource_create(c, &wl_pointer_interface,
                                               wl_resource_get_version(r), id);
    if (p) wl_resource_set_implementation(p, &srv_pointer_impl, NULL, NULL);
}
static void seat_keyboard_req(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    struct wl_resource *k = wl_resource_create(c, &wl_keyboard_interface,
                                                wl_resource_get_version(r), id);
    if (k) wl_resource_set_implementation(k, &srv_keyboard_impl, NULL, NULL);
}
static void seat_touch_req(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    struct wl_resource *t = wl_resource_create(c, &wl_touch_interface,
                                                wl_resource_get_version(r), id);
    if (t) wl_resource_set_implementation(t, &srv_touch_impl, NULL, NULL);
}
static void seat_release_req(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    wl_resource_destroy(r);
}
static const struct wl_seat_interface srv_seat_impl = {
    seat_pointer_req, seat_keyboard_req, seat_touch_req, seat_release_req,
};
static void output_release_req(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    wl_resource_destroy(r);
}
static const struct wl_output_interface srv_output_impl = {
    .release = output_release_req,
};

static void bind_compositor(struct wl_client *c, void *d, uint32_t ver, uint32_t id) {
    (void)d;
    if (ver > 4) ver = 4;
    struct wl_resource *r = wl_resource_create(c, &wl_compositor_interface, ver, id);
    if (r) wl_resource_set_implementation(r, &srv_compositor_impl, NULL, NULL);
}
static void bind_shm(struct wl_client *c, void *d, uint32_t ver, uint32_t id) {
    (void)d; (void)ver;
    struct wl_resource *r = wl_resource_create(c, &wl_shm_interface, 1, id);
    if (!r) return;
    wl_resource_set_implementation(r, &srv_shm_impl, NULL, NULL);
    wl_shm_send_format(r, WL_SHM_FORMAT_XRGB8888);
    wl_shm_send_format(r, WL_SHM_FORMAT_ARGB8888);
}
static void bind_output(struct wl_client *c, void *d, uint32_t ver, uint32_t id) {
    (void)d; (void)ver;
    struct wl_resource *r = wl_resource_create(c, &wl_output_interface, 2, id);
    if (!r) return;
    wl_resource_set_implementation(r, &srv_output_impl, NULL, NULL);
    wl_output_send_geometry(r, 0, 0, 800, 600, 0, "Slop", "GOP-0", 0);
    wl_output_send_mode(r, WL_OUTPUT_MODE_CURRENT, 800, 600, 60000);
    wl_output_send_done(r);
}
static void bind_seat(struct wl_client *c, void *d, uint32_t ver, uint32_t id) {
    (void)d;
    if (ver > 5) ver = 5;
    struct wl_resource *r = wl_resource_create(c, &wl_seat_interface, ver, id);
    if (!r) return;
    wl_resource_set_implementation(r, &srv_seat_impl, NULL, NULL);
    wl_seat_send_capabilities(r, WL_SEAT_CAPABILITY_POINTER | WL_SEAT_CAPABILITY_KEYBOARD);
    if (ver >= 2) wl_seat_send_name(r, "slop-seat-0");
}

static void on_client_destroy(struct wl_listener *l, void *data) {
    (void)data;
    srv_destroyed++;
    if (srv_destroyed % 25 == 1) printf("libwayland: server progress created=%d destroyed=%d\n", srv_created, srv_destroyed);
    free(l);
}
static void on_client_created(struct wl_listener *l, void *data) {
    (void)l;
    struct wl_client *c = (struct wl_client *)data;
    struct wl_listener *dl = malloc(sizeof(*dl));
    if (!dl) return;
    dl->notify = on_client_destroy;
    wl_client_add_destroy_listener(c, dl);
    srv_created++;
}

static int run_server(void) {
    unlink(RUNTIME_DIR "/" SOCK_NAME);
    unlink(RUNTIME_DIR "/" SOCK_NAME ".lock");
    srv_display = wl_display_create();
    if (!srv_display) {
        printf("libwayland: FAIL display create\n");
        return 1;
    }
    struct wl_event_loop *loop = wl_display_get_event_loop(srv_display);
    if (wl_display_add_socket(srv_display, SOCK_NAME) != 0) {
        printf("libwayland: FAIL add socket errno=%d\n", errno);
        wl_display_destroy(srv_display);
        return 1;
    }
    if (!wl_global_create(srv_display, &wl_compositor_interface, 4, NULL, bind_compositor) ||
        !wl_global_create(srv_display, &wl_shm_interface, 1, NULL, bind_shm) ||
        !wl_global_create(srv_display, &wl_output_interface, 2, NULL, bind_output) ||
        !wl_global_create(srv_display, &wl_seat_interface, 5, NULL, bind_seat)) {
        printf("libwayland: FAIL globals\n");
        wl_display_destroy(srv_display);
        return 1;
    }
    static struct wl_listener created_listener;
    created_listener.notify = on_client_created;
    wl_display_add_client_created_listener(srv_display, &created_listener);
    printf("libwayland: server ready\n");
    int s0 = count_fds();
    time_t start = time(NULL);
    while (srv_destroyed < NCLIENTS) {
        wl_event_loop_dispatch(loop, 200);
        wl_display_flush_clients(srv_display);
        if (time(NULL) - start > 240) {
            printf("libwayland: FAIL server timeout created=%d destroyed=%d\n",
                   srv_created, srv_destroyed);
            wl_display_destroy(srv_display);
            return 1;
        }
    }
    int s1 = count_fds();
    printf("libwayland: server done created=%d destroyed=%d fds=%d->%d\n",
           srv_created, srv_destroyed, s0, s1);
    if (srv_created != NCLIENTS || srv_destroyed != NCLIENTS || s0 != s1) {
        printf("libwayland: FAIL server counts\n");
        wl_display_destroy(srv_display);
        return 1;
    }
    wl_display_destroy(srv_display);
    unlink(RUNTIME_DIR "/" SOCK_NAME);
    return 0;
}

/* ---------------- client (libwayland-client only) ---------------- */

struct cli_state {
    int saw_comp, saw_shm, saw_out, saw_seat;
    int n_formats;
    int out_geo, out_mode, out_done;
    uint32_t seat_caps;
    int seat_name;
    int frame_done;
    int buf_release;
};

static void reg_global(void *d, struct wl_registry *r, uint32_t name,
                       const char *iface, uint32_t ver) {
    struct cli_state *s = d;
    (void)r; (void)ver;
    if (!strcmp(iface, "wl_compositor")) s->saw_comp = (int)name;
    else if (!strcmp(iface, "wl_shm")) s->saw_shm = (int)name;
    else if (!strcmp(iface, "wl_output")) s->saw_out = (int)name;
    else if (!strcmp(iface, "wl_seat")) s->saw_seat = (int)name;
}
static void reg_remove(void *d, struct wl_registry *r, uint32_t name) {
    (void)d; (void)r; (void)name;
}
static const struct wl_registry_listener reg_listener = { reg_global, reg_remove };

static void shm_format(void *d, struct wl_shm *s, uint32_t fmt) {
    (void)s;
    struct cli_state *st = d;
    if (fmt == WL_SHM_FORMAT_XRGB8888 || fmt == WL_SHM_FORMAT_ARGB8888) st->n_formats++;
}
static const struct wl_shm_listener shm_listener = { shm_format };

static void out_geo(void *d, struct wl_output *o, int32_t x, int32_t y,
                    int32_t pw, int32_t ph, int32_t sub,
                    const char *make, const char *model, int32_t tr) {
    struct cli_state *st = d;
    (void)o; (void)x; (void)y; (void)pw; (void)ph; (void)sub;
    (void)make; (void)model; (void)tr;
    st->out_geo = 1;
}
static void out_mode(void *d, struct wl_output *o, uint32_t fl,
                     int32_t w, int32_t h, int32_t hz) {
    struct cli_state *st = d;
    (void)o;
    if ((fl & WL_OUTPUT_MODE_CURRENT) && w == 800 && h == 600 && hz == 60000)
        st->out_mode = 1;
}
static void out_done(void *d, struct wl_output *o) {
    struct cli_state *st = d;
    (void)o;
    st->out_done = 1;
}
static void out_scale(void *d, struct wl_output *o, int32_t f) {
    (void)d; (void)o; (void)f;
}
static const struct wl_output_listener out_listener = {
    out_geo, out_mode, out_done, out_scale,
};

static void seat_caps(void *d, struct wl_seat *s, uint32_t caps) {
    struct cli_state *st = d;
    (void)s;
    st->seat_caps = caps;
}
static void seat_name(void *d, struct wl_seat *s, const char *name) {
    struct cli_state *st = d;
    (void)s; (void)name;
    st->seat_name = 1;
}
static const struct wl_seat_listener seat_listener = { seat_caps, seat_name };

static void cb_done(void *d, struct wl_callback *c, uint32_t t) {
    struct cli_state *st = d;
    (void)c; (void)t;
    st->frame_done = 1;
}
static const struct wl_callback_listener cb_listener = { cb_done };

static int client_session(struct wl_display *dp, int idx) {
    struct cli_state st;
    memset(&st, 0, sizeof(st));
    struct wl_registry *reg = wl_display_get_registry(dp);
    if (!reg) { if (idx < 2) printf("libwayland: dbg i=%d no reg\n", idx); wl_display_disconnect(dp); return -1; }
    wl_registry_add_listener(reg, &reg_listener, &st);
    if (wl_display_roundtrip(dp) < 0) { if (idx < 2) printf("libwayland: dbg i=%d rt1 fail %d\n", idx, errno); wl_display_disconnect(dp); return -1; }
    if (!st.saw_comp || !st.saw_shm || !st.saw_out || !st.saw_seat) {
        if (idx < 2) printf("libwayland: dbg i=%d no globals\n", idx);
        wl_display_disconnect(dp);
        return -1;
    }
    struct wl_compositor *comp = wl_registry_bind(reg, (uint32_t)st.saw_comp,
                                                  &wl_compositor_interface, 4);
    struct wl_shm *shm = wl_registry_bind(reg, (uint32_t)st.saw_shm,
                                          &wl_shm_interface, 1);
    struct wl_output *out = wl_registry_bind(reg, (uint32_t)st.saw_out,
                                             &wl_output_interface, 2);
    struct wl_seat *seat = wl_registry_bind(reg, (uint32_t)st.saw_seat,
                                            &wl_seat_interface, 5);
    if (!comp || !shm || !out || !seat) { wl_display_disconnect(dp); return -1; }
    wl_shm_add_listener(shm, &shm_listener, &st);
    wl_output_add_listener(out, &out_listener, &st);
    wl_seat_add_listener(seat, &seat_listener, &st);
    struct wl_pointer *ptr = wl_seat_get_pointer(seat);
    struct wl_keyboard *kbd = wl_seat_get_keyboard(seat);
    if (wl_display_roundtrip(dp) < 0) { if (idx < 2) printf("libwayland: dbg i=%d rt2 fail %d\n", idx, errno); wl_display_disconnect(dp); return -1; }
    if (st.n_formats < 1 || !st.out_geo || !st.out_mode || !st.out_done ||
        st.seat_caps != (WL_SEAT_CAPABILITY_POINTER | WL_SEAT_CAPABILITY_KEYBOARD) ||
        !st.seat_name) {
        if (idx < 2) printf("libwayland: dbg i=%d no events\n", idx);
        wl_display_disconnect(dp);
        return -1;
    }
    struct wl_surface *surf = wl_compositor_create_surface(comp);
    struct wl_region *rg = wl_compositor_create_region(comp);
    if (!surf || !rg) { wl_display_disconnect(dp); return -1; }
    struct wl_callback *cb = wl_surface_frame(surf);
    if (!cb) { wl_display_disconnect(dp); return -1; }
    wl_callback_add_listener(cb, &cb_listener, &st);
    wl_surface_commit(surf);
    if (wl_display_roundtrip(dp) < 0) { if (idx < 2) printf("libwayland: dbg i=%d rt3 fail %d\n", idx, errno); wl_display_disconnect(dp); return -1; }
    if (!st.frame_done) { if (idx < 2) printf("libwayland: dbg i=%d no frame\n", idx); wl_display_disconnect(dp); return -1; }
    if (idx == 0 && shm) {
        struct wl_cursor_theme *theme = wl_cursor_theme_load("DMZ-White", 24, shm);
        if (theme) {
            struct wl_cursor *cur = wl_cursor_theme_get_cursor(theme, "left_ptr");
            if (cur && cur->image_count > 0 && cur->images[0]->width > 0)
                st.buf_release = 1;
            wl_cursor_theme_destroy(theme);
        }
    } else if (idx == 0) {
        st.buf_release = 1;
    }
    if (ptr) wl_pointer_destroy(ptr);
    if (kbd) wl_keyboard_destroy(kbd);
    wl_surface_destroy(surf);
    wl_region_destroy(rg);
    wl_seat_destroy(seat);
    wl_output_destroy(out);
    wl_shm_destroy(shm);
    wl_compositor_destroy(comp);
    wl_registry_destroy(reg);
    if (wl_display_roundtrip(dp) < 0) { if (idx < 2) printf("libwayland: dbg i=%d rt4 fail %d\n", idx, errno); wl_display_disconnect(dp); return -1; }
    wl_display_disconnect(dp);
    if (idx == 0 && !st.buf_release) return -2;
    return 0;
}

static int run_client(struct wl_display *first) {
    int f0 = count_fds();
    if (f0 < 0) {
        printf("libwayland: FAIL fd enumerate\n");
        return 1;
    }
    int r = client_session(first, 0);
    if (r == -2) {
        printf("libwayland: FAIL cursor theme i=0\n");
        return 1;
    }
    if (r != 0) {
        printf("libwayland: FAIL cycle i=0 errno=%d\n", errno);
        return 1;
    }
    for (int i = 1; i < NCLIENTS; i++) {
        usleep(100000);
        struct wl_display *dp = wl_display_connect(SOCK_NAME);
        if (!dp) {
            printf("libwayland: FAIL connect i=%d errno=%d\n", i, errno);
            return 1;
        }
        r = client_session(dp, i);
        if (r != 0) {
            printf("libwayland: FAIL cycle i=%d errno=%d\n", i, errno);
            return 1;
        }
    }
    int f1 = count_fds();
    printf("libwayland: client done cycles=%d fds=%d->%d\n", NCLIENTS, f0, f1);
    if (f1 != f0 - 1) {
        printf("libwayland: FAIL fd leak\n");
        return 1;
    }
    return 0;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("libwayland: start\n");
    setenv("XDG_RUNTIME_DIR", RUNTIME_DIR, 1);
    pid_t c = fork();
    if (c < 0) {
        printf("libwayland: FAIL fork errno=%d\n", errno);
        return 1;
    }
    if (c == 0) {
        int r = run_server();
        printf("libwayland: server exit %d\n", r);
        _exit(r != 0);
    }
    struct wl_display *first = NULL;
    for (int i = 0; i < 200 && !first; i++) {
        first = wl_display_connect(SOCK_NAME);
        if (!first) usleep(50000);
    }
    if (!first) {
        printf("libwayland: FAIL no server\n");
        return 1;
    }
    printf("libwayland: connected\n");
    int rc = run_client(first);
    if (rc != 0) fails++;
    int st = 0;
    pid_t w = waitpid(c, &st, 0);
    if (!(w == c && WIFEXITED(st) && WEXITSTATUS(st) == 0)) {
        printf("libwayland: FAIL server exit\n");
        fails++;
    }
    if (fails == 0)
        printf("LIBWAYLAND_OK\n");
    else
        printf("libwayland: %d failures\n", fails);
    return fails != 0;
}
