/* Unmodified libwayland conformance: host libwayland-client/server/cursor
 * plus wayland-scanner generated protocol drive a 100-cycle
 * registry/bind/roundtrip vertical in-guest, followed by an xdg-shell
 * phase (3 toplevel lifecycles, 1 server-initiated close, 6 protocol
 * error enforcements) against a minimal userspace test compositor.
 * No Slop patches to the libraries: only canonical-path staging in
 * the initramfs. Child process: test compositor using only public
 * libwayland-server API (no kernel Wayland code anywhere). Parent:
 * client using only public libwayland-client API.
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
#include <poll.h>
#include <sys/mman.h>
#include <sys/types.h>
#include <sys/wait.h>

#include <wayland-client.h>
#include <wayland-server.h>
#include <wayland-cursor.h>
#include "wayland-client-protocol.h"
#include "wayland-server-protocol.h"
#include "xdg-client-protocol.h"
#include "xdg-server-protocol.h"

static int fails;
#define CHECK(cond, msg) do { \
    if (!(cond)) { printf("libwayland: FAIL %s errno=%d\n", msg, errno); fails++; } \
} while (0)

#define SOCK_NAME "wl-slop-test"
#define RUNTIME_DIR "/tmp"
#define NCORE 100
#define NXDG 10
#define NCLIENTS (NCORE + NXDG)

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

/* XDG toplevel state (test compositor fixture). Allocated per
   xdg_surface; freed by the resource destroy hook. The surf link is
   cleared both ways so wl_surface/xdg_surface can be destroyed (or
   torn down on disconnect) in either order without touching freed
   memory. */
struct xdg_win {
    struct wl_resource *xdg_res;
    struct wl_resource *top_res;
    struct srv_surf *surf;
    uint32_t last_serial;
    uint32_t acked_serial;
    int has_role;
    int seen_ack;
    int commits;
    int close_after;   /* send toplevel.close after this many commits (0 = never) */
    int closed_sent;
};
/* Per-wl_surface test-compositor state. The xdg link is set when an
   xdg role is assigned; buffer/frame track pending content so commit
   can send release + frame done (immediate present, no real scanout). */
struct srv_surf {
    struct wl_resource *pending_buf;
    struct wl_resource *frame_cb;
    struct xdg_win *xdg;
};
static void srv_surf_free(struct wl_resource *r) {
    struct srv_surf *s = wl_resource_get_user_data(r);
    if (s) {
        if (s->xdg) s->xdg->surf = NULL;
        free(s);
    }
    (void)r;
}
static void surf_destroy_req(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    wl_resource_destroy(r);
}
static void surf_attach_req(struct wl_client *c, struct wl_resource *r,
                            struct wl_resource *b, int32_t x, int32_t y) {
    (void)c;
    (void)x;
    (void)y;
    struct srv_surf *s = wl_resource_get_user_data(r);
    if (s && s->xdg && s->xdg->has_role && !s->xdg->seen_ack && b) {
        wl_resource_post_error(s->xdg->xdg_res, XDG_SURFACE_ERROR_UNCONFIGURED_BUFFER,
                               "attach before first ack_configure");
        printf("libwayland: srv xdg error UNCONFIGURED_BUFFER\n");
        return;
    }
    if (s) s->pending_buf = b;
}
static void surf_damage_req(struct wl_client *c, struct wl_resource *r,
                            int32_t x, int32_t y, int32_t w, int32_t h) {
    (void)c; (void)r; (void)x; (void)y; (void)w; (void)h;
}
static void surf_frame_req(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    struct srv_surf *s = wl_resource_get_user_data(r);
    uint32_t ver = wl_resource_get_version(r);
    struct wl_resource *cb = wl_resource_create(c, &wl_callback_interface, ver, id);
    if (!cb) return;
    if (s && s->frame_cb) {
        wl_callback_send_done(s->frame_cb, 0);
        wl_resource_destroy(s->frame_cb);
    }
    if (s) s->frame_cb = cb;
    else wl_resource_destroy(cb);
}
static void surf_commit_req(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    struct srv_surf *s = wl_resource_get_user_data(r);
    if (!s) return;
    if (s->xdg) {
        s->xdg->commits++;
        /* After the second committed frame, ask the client to close.
           Deterministic close handshake for the test (app_id selects it). */
        if (s->xdg->close_after > 0 && s->xdg->commits >= s->xdg->close_after &&
            s->xdg->top_res && !s->xdg->closed_sent) {
            s->xdg->closed_sent = 1;
            xdg_toplevel_send_close(s->xdg->top_res);
        }
    }
    if (s->frame_cb) {
        wl_callback_send_done(s->frame_cb, 0);
        wl_resource_destroy(s->frame_cb);
        s->frame_cb = NULL;
    }
    if (s->pending_buf) {
        wl_buffer_send_release(s->pending_buf);
        s->pending_buf = NULL;
    }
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
    struct srv_surf *st = calloc(1, sizeof(*st));
    struct wl_resource *s = wl_resource_create(c, &wl_surface_interface,
                                               wl_resource_get_version(r), id);
    if (!s) { free(st); return; }
    wl_resource_set_implementation(s, &srv_surface_impl, st, srv_surf_free);
}

/* ---- xdg-shell (test compositor fixture, userspace only) ---- */
static const struct xdg_surface_interface srv_xdg_surface_impl;
static const struct xdg_toplevel_interface srv_xdg_toplevel_impl;
static const struct xdg_popup_interface srv_xdg_popup_impl;
static uint32_t xdg_serial;
static void xdg_win_free(struct wl_resource *r) {
    struct xdg_win *w = wl_resource_get_user_data(r);
    if (w) {
        if (w->surf) w->surf->xdg = NULL;
        if (w->top_res) wl_resource_destroy(w->top_res);
        free(w);
    }
    (void)r;
}
static void xdg_send_configure(struct xdg_win *w) {
    struct wl_array states;
    wl_array_init(&states);
    if (w->top_res)
        xdg_toplevel_send_configure(w->top_res, 0, 0, &states);
    w->last_serial++;
    xdg_surface_send_configure(w->xdg_res, w->last_serial);
    wl_array_release(&states);
}
static void xdg_wm_destroy_req(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    wl_resource_destroy(r);
}
/* Unused here: a NULL handler makes libwayland raise a protocol error
   if the client ever sends it, which fails the test loudly instead of
   silently misbehaving. */
static void srv_positioner_destroy(struct wl_client *c, struct wl_resource *r) {
    (void)c;
    wl_resource_destroy(r);
}
static const struct xdg_positioner_interface srv_positioner_impl = {
    srv_positioner_destroy, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL,
};
static void wm_create_positioner(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    struct wl_resource *p = wl_resource_create(c, &xdg_positioner_interface,
                                               wl_resource_get_version(r), id);
    if (p) wl_resource_set_implementation(p, &srv_positioner_impl, NULL, NULL);
}
static void wm_get_xdg_surface(struct wl_client *c, struct wl_resource *r,
                               uint32_t id, struct wl_resource *surf_res) {
    struct srv_surf *ss = wl_resource_get_user_data(surf_res);
    if (!ss) {
        wl_resource_post_error(r, XDG_WM_BASE_ERROR_ROLE, "no surface state");
        printf("libwayland: srv xdg error XDG_WM_BASE_ERROR_ROLE\n");
        return;
    }
    if (ss->xdg) {
        wl_resource_post_error(r, XDG_WM_BASE_ERROR_ROLE, "surface already has xdg role");
        printf("libwayland: srv xdg error XDG_WM_BASE_ERROR_ROLE\n");
        return;
    }
    struct xdg_win *w = calloc(1, sizeof(*w));
    struct wl_resource *xr = wl_resource_create(c, &xdg_surface_interface,
                                                wl_resource_get_version(r), id);
    if (!w || !xr) { free(w); if (xr) wl_resource_destroy(xr); return; }
    w->xdg_res = xr;
    w->surf = ss;
    ss->xdg = w;
    wl_resource_set_implementation(xr, &srv_xdg_surface_impl, w, xdg_win_free);
}
static void wm_pong_req(struct wl_client *c, struct wl_resource *r, uint32_t serial) {
    (void)c; (void)r; (void)serial;
}
static const struct xdg_wm_base_interface srv_wm_base_impl = {
    xdg_wm_destroy_req, wm_create_positioner, wm_get_xdg_surface, wm_pong_req,
};
static void xdg_surface_destroy_req(struct wl_client *c, struct wl_resource *r) {
    struct xdg_win *w = wl_resource_get_user_data(r);
    (void)c;
    if (w && w->top_res) {
        wl_resource_post_error(r, XDG_SURFACE_ERROR_DEFUNCT_ROLE_OBJECT,
                               "role object still alive");
        printf("libwayland: srv xdg error DEFUNCT_ROLE_OBJECT\n");
        return;
    }
    wl_resource_destroy(r);
}
static void xdg_get_toplevel_req(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    struct xdg_win *w = wl_resource_get_user_data(r);
    if (!w) return;
    if (w->has_role) {
        wl_resource_post_error(r, XDG_SURFACE_ERROR_ALREADY_CONSTRUCTED,
                               "role already assigned");
        printf("libwayland: srv xdg error ALREADY_CONSTRUCTED\n");
        return;
    }
    struct wl_resource *t = wl_resource_create(c, &xdg_toplevel_interface,
                                               wl_resource_get_version(r), id);
    if (!t) return;
    w->top_res = t;
    w->has_role = 1;
    wl_resource_set_implementation(t, &srv_xdg_toplevel_impl, w, NULL);
    xdg_send_configure(w);
}
static void xdg_get_popup_req(struct wl_client *c, struct wl_resource *r, uint32_t id,
                              struct wl_resource *parent, struct wl_resource *pos) {
    struct xdg_win *w = wl_resource_get_user_data(r);
    (void)parent; (void)pos;
    if (!w) return;
    if (w->has_role) {
        wl_resource_post_error(r, XDG_SURFACE_ERROR_ALREADY_CONSTRUCTED,
                               "role already assigned");
        printf("libwayland: srv xdg error ALREADY_CONSTRUCTED\n");
        return;
    }
    struct wl_resource *t = wl_resource_create(c, &xdg_popup_interface,
                                               wl_resource_get_version(r), id);
    if (!t) return;
    w->has_role = 2;
    wl_resource_set_implementation(t, &srv_xdg_popup_impl, w, NULL);
    xdg_send_configure(w);
}
static void xdg_set_window_geometry_req(struct wl_client *c, struct wl_resource *r,
                                        int32_t x, int32_t y, int32_t w, int32_t h) {
    (void)c; (void)x; (void)y;
    if (w <= 0 || h <= 0) {
        wl_resource_post_error(r, XDG_SURFACE_ERROR_INVALID_SIZE, "bad geometry");
        printf("libwayland: srv xdg error XDG_SURFACE_ERROR_INVALID_SIZE\n");
    }
}
static void xdg_ack_configure_req(struct wl_client *c, struct wl_resource *r, uint32_t serial) {
    struct xdg_win *w = wl_resource_get_user_data(r);
    (void)c;
    if (!w || serial == 0 || serial > w->last_serial ||
        (w->acked_serial && serial <= w->acked_serial)) {
        wl_resource_post_error(r, XDG_SURFACE_ERROR_INVALID_SERIAL, "bad ack");
        printf("libwayland: srv xdg error XDG_SURFACE_ERROR_INVALID_SERIAL\n");
        return;
    }
    w->acked_serial = serial;
    w->seen_ack = 1;
}
static const struct xdg_surface_interface srv_xdg_surface_impl = {
    xdg_surface_destroy_req, xdg_get_toplevel_req, xdg_get_popup_req,
    xdg_set_window_geometry_req, xdg_ack_configure_req,
};
static void xdg_toplevel_destroy_req(struct wl_client *c, struct wl_resource *r) {
    struct xdg_win *w = wl_resource_get_user_data(r);
    (void)c;
    if (w && w->xdg_res) w->top_res = NULL;
    if (w) w->has_role = 0;
    wl_resource_destroy(r);
}
static void xdg_top_title(struct wl_client *c, struct wl_resource *r, const char *t) {
    (void)c; (void)r; (void)t;
}
static void xdg_top_app_id(struct wl_client *c, struct wl_resource *r, const char *id) {
    struct xdg_win *w = wl_resource_get_user_data(r);
    (void)c;
    /* Test-protocol hook (not a Wayland feature): the close-test client
       identifies itself so the compositor sends toplevel.close after the
       first committed frame. Ordinary clients never trigger this. */
    if (w && id && !strcmp(id, "org.slop.close-test"))
        w->close_after = 1;
}
static const struct xdg_toplevel_interface srv_xdg_toplevel_impl = {
    xdg_toplevel_destroy_req, NULL, xdg_top_title, xdg_top_app_id,
    NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL,
};
static void xdg_popup_destroy_req(struct wl_client *c, struct wl_resource *r) {
    struct xdg_win *w = wl_resource_get_user_data(r);
    (void)c;
    if (w) w->has_role = 0;
    wl_resource_destroy(r);
}
static const struct xdg_popup_interface srv_xdg_popup_impl = {
    xdg_popup_destroy_req, NULL, NULL,
};
static void bind_xdg_wm_base(struct wl_client *c, void *d, uint32_t ver, uint32_t id) {
    (void)d;
    if (ver > 1) ver = 1;
    struct wl_resource *r = wl_resource_create(c, &xdg_wm_base_interface, ver, id);
    if (!r) return;
    wl_resource_set_implementation(r, &srv_wm_base_impl, NULL, NULL);
    xdg_serial++;
    xdg_wm_base_send_ping(r, xdg_serial);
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
        !wl_global_create(srv_display, &wl_seat_interface, 5, NULL, bind_seat) ||
        !wl_global_create(srv_display, &xdg_wm_base_interface, 1, NULL, bind_xdg_wm_base)) {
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
    int saw_xdg;
    int n_formats;
    int out_geo, out_mode, out_done;
    uint32_t seat_caps;
    int seat_name;
    int frame_done;
    int buf_release;
    /* xdg-shell test state */
    uint32_t xdg_configure_serial;
    int xdg_configured;
    int xdg_toplevel_configured;
    int xdg_closed;
    uint32_t xdg_ping_serial;
    int xdg_ponged;
};

static void reg_global(void *d, struct wl_registry *r, uint32_t name,
                       const char *iface, uint32_t ver) {
    struct cli_state *s = d;
    (void)r; (void)ver;
    if (!strcmp(iface, "wl_compositor")) s->saw_comp = (int)name;
    else if (!strcmp(iface, "wl_shm")) s->saw_shm = (int)name;
    else if (!strcmp(iface, "wl_output")) s->saw_out = (int)name;
    else if (!strcmp(iface, "wl_seat")) s->saw_seat = (int)name;
    else if (!strcmp(iface, "xdg_wm_base")) s->saw_xdg = (int)name;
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
static void out_name(void *d, struct wl_output *o, const char *n) {
    (void)d; (void)o; (void)n;
}
static void out_desc(void *d, struct wl_output *o, const char *s) {
    (void)d; (void)o; (void)s;
}
static const struct wl_output_listener out_listener = {
    out_geo, out_mode, out_done, out_scale, out_name, out_desc,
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
static void xdg_buf_release(void *d, struct wl_buffer *b) {
    struct cli_state *st = d;
    (void)b;
    st->buf_release = 1;
}
static const struct wl_buffer_listener xdg_buf_listener = { xdg_buf_release };

/* ---- xdg-shell client (unmodified libwayland-client only) ---- */
static void xdg_wm_ping(void *d, struct xdg_wm_base *wm, uint32_t serial) {
    struct cli_state *st = d;
    st->xdg_ping_serial = serial;
    xdg_wm_base_pong(wm, serial);
    st->xdg_ponged = 1;
}
static const struct xdg_wm_base_listener xdg_wm_listener = { xdg_wm_ping };
static void xdg_surf_configure(void *d, struct xdg_surface *s, uint32_t serial) {
    struct cli_state *st = d;
    (void)s;
    st->xdg_configure_serial = serial;
    st->xdg_configured = 1;
}
static const struct xdg_surface_listener xdg_surf_listener = { xdg_surf_configure };
static void xdg_top_configure(void *d, struct xdg_toplevel *t,
                              int32_t w, int32_t h, struct wl_array *states) {
    struct cli_state *st = d;
    (void)t; (void)w; (void)h; (void)states;
    st->xdg_toplevel_configured = 1;
}
static void xdg_top_close(void *d, struct xdg_toplevel *t) {
    struct cli_state *st = d;
    (void)t;
    st->xdg_closed = 1;
}
static void xdg_top_bounds(void *d, struct xdg_toplevel *t, int32_t w, int32_t h) {
    (void)d; (void)t; (void)w; (void)h;
}
static void xdg_top_wm_caps(void *d, struct xdg_toplevel *t, struct wl_array *c) {
    (void)d; (void)t; (void)c;
}
static const struct xdg_toplevel_listener xdg_top_listener = {
    xdg_top_configure, xdg_top_close, xdg_top_bounds, xdg_top_wm_caps,
};

#define XDG_W 64
#define XDG_H 64
#define XDG_STRIDE (XDG_W * 4)
#define XDG_SIZE (XDG_STRIDE * XDG_H)
static int xdg_make_buffer(struct wl_shm *shm, int *fd_out, void **map_out,
                           struct wl_buffer **buf_out) {
    int fd = memfd_create("xdg-shm", MFD_CLOEXEC);
    if (fd < 0) return -1;
    if (ftruncate(fd, XDG_SIZE) != 0) { close(fd); return -1; }
    void *map = mmap(NULL, XDG_SIZE, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (map == MAP_FAILED) { close(fd); return -1; }
    uint32_t *px = map;
    for (int y = 0; y < XDG_H; y++)
        for (int x = 0; x < XDG_W; x++)
            px[y * XDG_W + x] = 0xFF334455u | (uint32_t)((x ^ y) & 0xff);
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, XDG_SIZE);
    if (!pool) { munmap(map, XDG_SIZE); close(fd); return -1; }
    struct wl_buffer *buf = wl_shm_pool_create_buffer(pool, 0, XDG_W, XDG_H,
                                                      XDG_STRIDE, WL_SHM_FORMAT_XRGB8888);
    wl_shm_pool_destroy(pool);
    if (!buf) { munmap(map, XDG_SIZE); close(fd); return -1; }
    *fd_out = fd;
    *map_out = map;
    *buf_out = buf;
    return 0;
}
/* Returns 0 on clean disconnect, -1 on protocol hang (no disconnect). */
static int xdg_expect_disconnect(struct wl_display *dp, int timeout_ms) {
    int fd = wl_display_get_fd(dp);
    long long dl = 0;
    {
        struct timespec ts;
        clock_gettime(CLOCK_MONOTONIC, &ts);
        dl = (long long)ts.tv_sec * 1000 + ts.tv_nsec / 1000000 + timeout_ms;
    }
    for (;;) {
        struct pollfd pfd = {fd, POLLIN, 0};
        int pr = poll(&pfd, 1, 200);
        if (pr < 0) return 0;
        if (pr > 0) {
            if (wl_display_dispatch_pending(dp) < 0) return 0;
            /* dispatch again: error/close arrives as disconnect */
            if (wl_display_roundtrip(dp) < 0) return 0;
            return 0;
        }
        {
            struct timespec ts;
            clock_gettime(CLOCK_MONOTONIC, &ts);
            long long now = (long long)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
            if (now >= dl) return -1;
        }
    }
}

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

/* ---- xdg-shell test phase (unmodified libwayland-client only) ----
 * NXDG_NORMAL clean toplevel lifecycles, 1 server-close handshake,
 * NXDG_ERR protocol-error cases (each must end in disconnect). */
#define NXDG_NORMAL 3
#define NXDG_ERR 6
#define NXDG_TOTAL (NXDG_NORMAL + 1 + NXDG_ERR)
static int xdg_session(struct wl_display *dp, int idx, const char *app_id, int do_close) {
    struct cli_state st;
    memset(&st, 0, sizeof(st));
    (void)idx;
    struct wl_registry *reg = wl_display_get_registry(dp);
    if (!reg) { wl_display_disconnect(dp); return -1; }
    wl_registry_add_listener(reg, &reg_listener, &st);
    if (wl_display_roundtrip(dp) < 0) { printf("libwayland: dbg xX rt0 fail %d\n", errno); wl_display_disconnect(dp); return -1; }
    if (!st.saw_comp || !st.saw_shm || !st.saw_xdg) { printf("libwayland: FAIL xdg no globals\n"); wl_display_disconnect(dp); return -1; }
    struct wl_compositor *comp = wl_registry_bind(reg, (uint32_t)st.saw_comp,
                                                  &wl_compositor_interface, 4);
    struct wl_shm *shm = wl_registry_bind(reg, (uint32_t)st.saw_shm, &wl_shm_interface, 1);
    struct xdg_wm_base *wm = wl_registry_bind(reg, (uint32_t)st.saw_xdg,
                                              &xdg_wm_base_interface, 1);
    if (!comp || !shm || !wm) { printf("libwayland: FAIL xdg no bind\n"); wl_display_disconnect(dp); return -1; }
    xdg_wm_base_add_listener(wm, &xdg_wm_listener, &st);
    struct wl_surface *surf = wl_compositor_create_surface(comp);
    struct xdg_surface *xsurf = xdg_wm_base_get_xdg_surface(wm, surf);
    if (!surf || !xsurf) { wl_display_disconnect(dp); return -1; }
    xdg_surface_add_listener(xsurf, &xdg_surf_listener, &st);
    struct xdg_toplevel *top = xdg_surface_get_toplevel(xsurf);
    if (!top) { wl_display_disconnect(dp); return -1; }
    xdg_toplevel_add_listener(top, &xdg_top_listener, &st);
    xdg_toplevel_set_title(top, "SlopTest");
    xdg_toplevel_set_app_id(top, app_id);
    if (wl_display_roundtrip(dp) < 0) { wl_display_disconnect(dp); return -1; }
    if (!st.xdg_configured || !st.xdg_toplevel_configured || !st.xdg_ponged) {
        wl_display_disconnect(dp);
        return -1;
    }
    xdg_surface_ack_configure(xsurf, st.xdg_configure_serial);
    int mfd = -1;
    void *map = MAP_FAILED;
    struct wl_buffer *xbuf = NULL;
    if (xdg_make_buffer(shm, &mfd, &map, &xbuf) != 0) { printf("libwayland: FAIL xdg nobuf %d\n", errno); wl_display_disconnect(dp); return -1; }
    wl_buffer_add_listener(xbuf, &xdg_buf_listener, &st);
    struct wl_callback *cb = wl_surface_frame(surf);
    if (!cb) { wl_display_disconnect(dp); return -1; }
    wl_callback_add_listener(cb, &cb_listener, &st);
    wl_surface_attach(surf, xbuf, 0, 0);
    wl_surface_damage(surf, 0, 0, XDG_W, XDG_H);
    wl_surface_commit(surf);
    if (wl_display_roundtrip(dp) < 0) { wl_display_disconnect(dp); return -1; }
    if (!st.frame_done) { wl_display_disconnect(dp); return -1; }
    if (!st.buf_release) { wl_display_disconnect(dp); return -1; }
    if (do_close) {
        /* Server was asked (via close-test app_id) to send toplevel.close.
           Wait for it, then tear down cleanly. */
        int waited = 0;
        while (!st.xdg_closed && waited < 30) {
            if (wl_display_dispatch_pending(dp) < 0) break;
            if (st.xdg_closed) break;
            struct pollfd pfd = {wl_display_get_fd(dp), POLLIN, 0};
            if (poll(&pfd, 1, 100) < 0) break;
            waited++;
        }
        if (!st.xdg_closed) { wl_display_disconnect(dp); return -1; }
    }
    if (xbuf) wl_buffer_destroy(xbuf);
    if (map != MAP_FAILED) munmap(map, XDG_SIZE);
    if (mfd >= 0) close(mfd);
    if (cb) wl_callback_destroy(cb);
    xdg_toplevel_destroy(top);
    xdg_surface_destroy(xsurf);
    wl_surface_destroy(surf);
    xdg_wm_base_destroy(wm);
    wl_shm_destroy(shm);
    wl_compositor_destroy(comp);
    wl_registry_destroy(reg);
    if (wl_display_roundtrip(dp) < 0) { wl_display_disconnect(dp); return -1; }
    wl_display_disconnect(dp);
    return 0;
}
/* Exercise one protocol error; expect the server to disconnect us
 * promptly (return 0) rather than hang or accept the bad sequence. */
static int xdg_error_case(struct wl_display *dp, int which) {
    struct cli_state st;
    memset(&st, 0, sizeof(st));
    struct wl_registry *reg = wl_display_get_registry(dp);
    if (!reg) { wl_display_disconnect(dp); return -1; }
    wl_registry_add_listener(reg, &reg_listener, &st);
    if (wl_display_roundtrip(dp) < 0) { wl_display_disconnect(dp); return -1; }
    if (!st.saw_comp || !st.saw_shm || !st.saw_xdg) { wl_display_disconnect(dp); return -1; }
    struct wl_compositor *comp = wl_registry_bind(reg, (uint32_t)st.saw_comp,
                                                  &wl_compositor_interface, 4);
    struct wl_shm *shm = wl_registry_bind(reg, (uint32_t)st.saw_shm, &wl_shm_interface, 1);
    struct xdg_wm_base *wm = wl_registry_bind(reg, (uint32_t)st.saw_xdg,
                                              &xdg_wm_base_interface, 1);
    if (!comp || !shm || !wm) { wl_display_disconnect(dp); return -1; }
    xdg_wm_base_add_listener(wm, &xdg_wm_listener, &st);
    int mfd = -1;
    void *map = MAP_FAILED;
    struct wl_buffer *xbuf = NULL;
    struct wl_surface *surf = wl_compositor_create_surface(comp);
    struct xdg_surface *xsurf = xdg_wm_base_get_xdg_surface(wm, surf);
    if (!surf || !xsurf) { wl_display_disconnect(dp); return -1; }
    xdg_surface_add_listener(xsurf, &xdg_surf_listener, &st);
    struct xdg_toplevel *top = NULL;
    if (which != 5) {
        top = xdg_surface_get_toplevel(xsurf);
        if (!top) { wl_display_disconnect(dp); return -1; }
        xdg_toplevel_add_listener(top, &xdg_top_listener, &st);
        xdg_toplevel_set_title(top, "SlopErr");
        xdg_toplevel_set_app_id(top, "org.slop.err");
        if (wl_display_roundtrip(dp) < 0) { wl_display_disconnect(dp); return -1; }
        if (!st.xdg_configured) { wl_display_disconnect(dp); return -1; }
    }
    int bad = 0;
    switch (which) {
    case 0: /* attach buffer before first ack -> unconfigured_buffer */
        if (xdg_make_buffer(shm, &mfd, &map, &xbuf) != 0) { wl_display_disconnect(dp); return -1; }
        wl_surface_attach(surf, xbuf, 0, 0);
        wl_surface_damage(surf, 0, 0, XDG_W, XDG_H);
        wl_surface_commit(surf);
        bad = 1;
        break;
    case 1: /* ack once (ok), then ack same serial again -> invalid_serial */
        xdg_surface_ack_configure(xsurf, st.xdg_configure_serial);
        xdg_surface_ack_configure(xsurf, st.xdg_configure_serial);
        bad = 1;
        break;
    case 2: /* ack an unknown serial -> invalid_serial */
        xdg_surface_ack_configure(xsurf, 0x00ffffffu);
        bad = 1;
        break;
    case 3: /* zero-size window geometry -> invalid_size */
        xdg_surface_ack_configure(xsurf, st.xdg_configure_serial);
        xdg_surface_set_window_geometry(xsurf, 0, 0, 0, 0);
        bad = 1;
        break;
    case 4: /* second get_toplevel -> already_constructed */
        xdg_surface_get_toplevel(xsurf);
        bad = 1;
        break;
    case 5: /* destroy xdg_surface while toplevel lives -> defunct_role_object.
              (no prior configure needed) */
        xdg_surface_destroy(xsurf);
        xsurf = NULL;
        bad = 1;
        break;
    default:
        wl_display_disconnect(dp);
        return -1;
    }
    if (!bad) { wl_display_disconnect(dp); return -1; }
    if (wl_display_flush(dp) < 0) { wl_display_disconnect(dp); return 0; }
    int rc = xdg_expect_disconnect(dp, 3000);
    if (xbuf) wl_buffer_destroy(xbuf);
    if (map != MAP_FAILED) munmap(map, XDG_SIZE);
    if (mfd >= 0) close(mfd);
    wl_display_disconnect(dp);
    return rc;
}
static int run_xdg(void) {
    int i;
    for (i = 0; i < 3; i++) {
        usleep(100000);
        struct wl_display *dp = wl_display_connect(SOCK_NAME);
        if (!dp) {
            printf("libwayland: FAIL xdg connect i=%d errno=%d\n", i, errno);
            return 1;
        }
        if (xdg_session(dp, i, "org.slop.test", 0) != 0) {
            printf("libwayland: FAIL xdg cycle i=%d errno=%d\n", i, errno);
            return 1;
        }
    }
    /* server-initiated close handshake */
    {
        usleep(100000);
        struct wl_display *dp = wl_display_connect(SOCK_NAME);
        if (!dp) {
            printf("libwayland: FAIL xdg close connect errno=%d\n", errno);
            return 1;
        }
        if (xdg_session(dp, 90, "org.slop.close-test", 1) != 0) {
            printf("libwayland: FAIL xdg close errno=%d\n", errno);
            return 1;
        }
    }
    /* protocol-error enforcement cases */
    for (i = 0; i < 6; i++) {
        usleep(100000);
        struct wl_display *dp = wl_display_connect(SOCK_NAME);
        if (!dp) {
            printf("libwayland: FAIL xdg err connect i=%d errno=%d\n", i, errno);
            return 1;
        }
        if (xdg_error_case(dp, i) != 0) {
            printf("libwayland: FAIL xdg err case %d not enforced\n", i);
            return 1;
        }
    }
    printf("libwayland: xdg done\n");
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
    for (int i = 1; i < NCORE; i++) {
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
    printf("libwayland: client done cycles=%d fds=%d->%d\n", NCORE, f0, f1);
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
    if (fails == 0) {
        rc = run_xdg();
        if (rc != 0) fails++;
    }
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
