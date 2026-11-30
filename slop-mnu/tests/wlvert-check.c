#define _GNU_SOURCE
/* Wayland minimum vertical: raw-protocol compositor + raw-protocol client
   in one binary (fork). Server: AF_UNIX socket, registry (compositor,
   shm, output, seat), shm pool via SCM_RIGHTS memfd, surface attach/
   damage/commit, frame callback + buffer release tied to a DRM page
   flip into a dumb buffer shown on the GOP scanout. Client: registry
   roundtrip, binds, full-mode shm buffer, commit, waits release+done,
   then 100 connect/registry/disconnect cycles. Prints WL_OK on success. */
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <stdint.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/mman.h>
#include <sys/epoll.h>
#include <poll.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <sys/stat.h>
#include <sys/ioctl.h>
#include <time.h>

static int fails = 0;
#define CHECK(c, msg) do { if (!(c)) { printf("wlvert: FAIL %s errno=%d\n", msg, errno); fails++; } } while (0)

#define SOCK_PATH "/tmp/wl-vert/wayland-0"
#define DRM_DEV "/dev/dri/card0"

#define DRM_IOCTL_BASE 'd'
#define D_IOWR(nr, t) _IOWR(DRM_IOCTL_BASE, nr, t)
#define D_IOW(nr, t) _IOW(DRM_IOCTL_BASE, nr, t)
#define D_IO(nr) _IO(DRM_IOCTL_BASE, nr)
#define DRM_IOCTL_MODE_GETRESOURCES D_IOWR(0xa0, struct drm_mode_card_res)
#define DRM_IOCTL_MODE_GETCONNECTOR D_IOWR(0xa7, struct drm_mode_get_conn)
#define DRM_IOCTL_MODE_SETCRTC D_IOWR(0xa2, struct drm_mode_crtc)
#define DRM_IOCTL_MODE_ADDFB2 D_IOWR(0xb8, struct drm_mode_fb2)
#define DRM_IOCTL_MODE_RMFB D_IOWR(0xaf, unsigned int)
#define DRM_IOCTL_MODE_PAGE_FLIP D_IOWR(0xb0, struct drm_mode_flip)
#define DRM_IOCTL_MODE_CREATE_DUMB D_IOWR(0xb2, struct drm_mode_create_dumb)
#define DRM_IOCTL_MODE_MAP_DUMB D_IOWR(0xb3, struct drm_mode_map_dumb)
#define DRM_IOCTL_MODE_DESTROY_DUMB D_IOWR(0xaf + 5, uint32_t)
#define DRM_MODE_PAGE_FLIP_EVENT 0x01
#define DRM_FORMAT_XRGB8888 0x34325258u

struct drm_mode_info { uint32_t clock; uint16_t hdisplay, hsync_start, hsync_end, htotal, hskew, vdisplay, vsync_start, vsync_end, vtotal, vscan; uint32_t vrr, flags, type; char name[32]; };
struct drm_mode_card_res { uint64_t fb_p, crtc_p, conn_p, enc_p; uint32_t nf, nc, nco, ne, minw, maxw, minh, maxh; };
struct drm_mode_crtc { uint64_t conns_p; uint32_t n_conns, crtc_id, fb_id, x, y, gamma, mode_valid; struct drm_mode_info mode; };
struct drm_mode_get_conn { uint64_t enc_p, modes_p, props_p, propvalsp; uint32_t n_modes, n_props, n_enc, enc_id, conn_id, type, type_id, connection, mm_w, mm_h, subpixel, pad; };
struct drm_mode_fb2 { uint32_t id, w, h, fmt, flags, hnd[4], pitch[4], off[4]; uint64_t mod[4]; };
struct drm_mode_create_dumb { uint32_t h, w, bpp, flags, handle, pitch; uint64_t size; };
struct drm_mode_map_dumb { uint32_t handle, pad; uint64_t offset; };
struct drm_mode_flip { uint32_t crtc_id, fb_id, flags, resv; uint64_t user_data; };

static uint32_t rd32(unsigned char **p) { uint32_t v; memcpy(&v, *p, 4); *p += 4; return v; }

struct msgbuf { unsigned char *d; size_t len, cap; int *fds; int nfds, fcap; };
static void mb_init(struct msgbuf *m) { m->d = NULL; m->len = m->cap = 0; m->fds = NULL; m->nfds = m->fcap = 0; }
static void mb_free(struct msgbuf *m) { free(m->d); free(m->fds); mb_init(m); }
static void mb_put(struct msgbuf *m, const void *p, size_t n) {
    if (m->len + n > m->cap) { m->cap = (m->len + n + 4095) & ~4095u; m->d = realloc(m->d, m->cap); }
    memcpy(m->d + m->len, p, n);
    m->len += n;
}
static void mb_u32(struct msgbuf *m, uint32_t v) { unsigned char b[4]; memcpy(b, &v, 4); mb_put(m, b, 4); }
static void mb_str(struct msgbuf *m, const char *s) {
    uint32_t n = strlen(s);
    mb_u32(m, n);
    mb_put(m, s, n);
    static const char z[4] = {0, 0, 0, 0};
    mb_put(m, z, (4 - (n & 3)) & 3);
}
static void mb_fd(struct msgbuf *m, int fd) {
    if (m->nfds == m->fcap) { m->fcap = m->fcap ? m->fcap * 2 : 4; m->fds = realloc(m->fds, m->fcap * sizeof(int)); }
    m->fds[m->nfds++] = fd;
}
static int mb_send(int sock, uint32_t sender, uint32_t op, struct msgbuf *m) {
    unsigned char hdr[8];
    memcpy(hdr, &sender, 4);
    uint32_t so = ((uint32_t)(m->len + 8) << 16) | op;
    memcpy(hdr + 4, &so, 4);
    struct iovec io[2] = { {hdr, 8}, {m->d, m->len} };
    struct msghdr mh;
    memset(&mh, 0, sizeof(mh));
    mh.msg_iov = io;
    mh.msg_iovlen = m->d ? 2 : 1;
    char ctrl[CMSG_SPACE(sizeof(int) * 4)];
    if (m->nfds > 0) {
        memset(ctrl, 0, sizeof(ctrl));
        mh.msg_control = ctrl;
        mh.msg_controllen = CMSG_SPACE(sizeof(int) * (size_t)m->nfds);
        struct cmsghdr *cm = CMSG_FIRSTHDR(&mh);
        cm->cmsg_level = SOL_SOCKET;
        cm->cmsg_type = SCM_RIGHTS;
        cm->cmsg_len = CMSG_LEN(sizeof(int) * (size_t)m->nfds);
        memcpy(CMSG_DATA(cm), m->fds, sizeof(int) * (size_t)m->nfds);
    }
    ssize_t n = sendmsg(sock, &mh, 0);
    return n < 0 ? -1 : 0;
}
struct inmsg { unsigned char *d; size_t len; int *fds; int nfds; };
static int msg_recv(int sock, struct inmsg *out) {
    static unsigned char buf[65536];
    static int fds[8];
    struct iovec io = {buf, sizeof(buf)};
    char ctrl[CMSG_SPACE(sizeof(int) * 8)];
    struct msghdr mh;
    memset(&mh, 0, sizeof(mh));
    mh.msg_iov = &io;
    mh.msg_iovlen = 1;
    mh.msg_control = ctrl;
    mh.msg_controllen = sizeof(ctrl);
    ssize_t n = recvmsg(sock, &mh, 0);
    if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) return -2;
    if (n == 0) { errno = 4096; return -1; }
    if (n < 0) return -1;
    out->d = buf;
    out->len = (size_t)n;
    out->fds = fds;
    out->nfds = 0;
    for (struct cmsghdr *c = CMSG_FIRSTHDR(&mh); c; c = CMSG_NXTHDR(&mh, c)) {
        if (c->cmsg_level == SOL_SOCKET && c->cmsg_type == SCM_RIGHTS) {
            size_t k = (c->cmsg_len - ((char *)CMSG_DATA(c) - (char *)c)) / sizeof(int);
            if (k > 8) k = 8;
            memcpy(fds, CMSG_DATA(c), k * sizeof(int));
            out->nfds = (int)k;
        }
    }
    return 0;
}

#define MAXW 1280
#define MAXH 800

struct object { uint32_t id; int kind; };
enum { K_DISPLAY = 1, K_REGISTRY, K_CALLBACK, K_COMPOSITOR, K_SHMPOOL, K_SHM, K_BUFFER, K_SURFACE, K_REGION, K_OUTPUT, K_SEAT, K_POINTER, K_KEYBOARD };

struct client_state {
    int fd;
    uint32_t next_server_id;
    struct object objs[64];
    int nobjs;
    struct wlbuf { uint32_t id; int fd; uint32_t w, h, stride, fmt; } bufs[16];
    int nbufs;
    struct wlsurf { uint32_t id; uint32_t pending_buf; uint32_t frame_cb; int has_frame; } surfs[16];
    int nsurfs;
    int got_release;
    int got_done;
};

static void obj_add(struct client_state *c, uint32_t id, int kind) {
    if (c->nobjs < 64) { c->objs[c->nobjs].id = id; c->objs[c->nobjs].kind = kind; c->nobjs++; }
}
static int obj_kind(struct client_state *c, uint32_t id) {
    if (id == 1) return K_DISPLAY;
    for (int i = 0; i < c->nobjs; i++) if (c->objs[i].id == id) return c->objs[i].kind;
    return 0;
}
static void send_u32(int fd, uint32_t sender, uint32_t op) {
    struct msgbuf m; mb_init(&m);
    mb_send(fd, sender, op, &m);
    mb_free(&m);
}
static void send_global(int fd, uint32_t reg, uint32_t name, const char *iface, uint32_t ver) {
    struct msgbuf m; mb_init(&m);
    mb_u32(&m, name);
    mb_str(&m, iface);
    mb_u32(&m, ver);
    mb_send(fd, reg, 0, &m);
    mb_free(&m);
}

static int drm_fd = -1;
static uint32_t drm_crtc, drm_w, drm_h;
static uint32_t dumb_handle, dumb_pitch;
static uint64_t dumb_size;
static void *dumb_map;
static uint32_t drm_fb;

static int drm_setup(void) {
    drm_fd = open(DRM_DEV, O_RDWR);
    CHECK(drm_fd >= 0, "open card0");
    if (drm_fd < 0) return -1;
    struct drm_mode_card_res res;
    memset(&res, 0, sizeof(res));
    CHECK(ioctl(drm_fd, DRM_IOCTL_MODE_GETRESOURCES, &res) == 0, "drm resources");
    uint32_t crtcs[4] = {0}, conns[4] = {0};
    res.crtc_p = (uint64_t)(uintptr_t)crtcs;
    res.conn_p = (uint64_t)(uintptr_t)conns;
    CHECK(ioctl(drm_fd, DRM_IOCTL_MODE_GETRESOURCES, &res) == 0, "drm resources ids");
    drm_crtc = crtcs[0];
    struct drm_mode_get_conn conn;
    memset(&conn, 0, sizeof(conn));
    conn.conn_id = conns[0];
    struct drm_mode_info modes[4];
    memset(modes, 0, sizeof(modes));
    uint32_t encs[4] = {0};
    conn.modes_p = (uint64_t)(uintptr_t)modes;
    conn.enc_p = (uint64_t)(uintptr_t)encs;
    conn.n_modes = 4; conn.n_enc = 4;
    CHECK(ioctl(drm_fd, DRM_IOCTL_MODE_GETCONNECTOR, &conn) == 0, "drm connector");
    drm_w = modes[0].hdisplay; drm_h = modes[0].vdisplay;
    CHECK(drm_w > 0 && drm_h > 0, "drm mode");
    struct drm_mode_create_dumb cd;
    memset(&cd, 0, sizeof(cd));
    cd.w = drm_w; cd.h = drm_h; cd.bpp = 32;
    CHECK(ioctl(drm_fd, DRM_IOCTL_MODE_CREATE_DUMB, &cd) == 0, "drm create dumb");
    struct drm_mode_map_dumb md;
    memset(&md, 0, sizeof(md));
    md.handle = cd.handle;
    CHECK(ioctl(drm_fd, DRM_IOCTL_MODE_MAP_DUMB, &md) == 0 && md.offset != 0, "drm map dumb");
    dumb_map = mmap(NULL, cd.size, PROT_READ | PROT_WRITE, MAP_SHARED, drm_fd, md.offset);
    CHECK(dumb_map != MAP_FAILED, "drm mmap");
    struct drm_mode_fb2 fb;
    memset(&fb, 0, sizeof(fb));
    fb.w = drm_w; fb.h = drm_h; fb.fmt = DRM_FORMAT_XRGB8888;
    fb.hnd[0] = cd.handle; fb.pitch[0] = cd.pitch;
    CHECK(ioctl(drm_fd, DRM_IOCTL_MODE_ADDFB2, &fb) == 0 && fb.id != 0, "drm addfb2");
    struct drm_mode_crtc crtc;
    memset(&crtc, 0, sizeof(crtc));
    crtc.crtc_id = drm_crtc;
    crtc.fb_id = fb.id;
    crtc.mode_valid = 1;
    crtc.mode = modes[0];
    crtc.conns_p = (uint64_t)(uintptr_t)&conns[0];
    crtc.n_conns = 1;
    CHECK(ioctl(drm_fd, DRM_IOCTL_MODE_SETCRTC, &crtc) == 0, "drm modeset");
    dumb_handle = cd.handle; dumb_pitch = cd.pitch; dumb_size = cd.size;
    drm_fb = fb.id;
    return 0;
}
static int drm_flipWait(uint64_t user) {
    struct drm_mode_flip flip;
    memset(&flip, 0, sizeof(flip));
    flip.crtc_id = drm_crtc; flip.fb_id = drm_fb;
    flip.flags = DRM_MODE_PAGE_FLIP_EVENT; flip.user_data = user;
    CHECK(ioctl(drm_fd, DRM_IOCTL_MODE_PAGE_FLIP, &flip) == 0, "drm flip");
    struct pollfd pfd = {drm_fd, POLLIN, 0};
    CHECK(poll(&pfd, 1, 5000) == 1, "drm flip poll");
    unsigned char ev[32];
    CHECK(read(drm_fd, ev, 32) == 32, "drm flip event");
    CHECK(*(uint32_t *)ev == 2, "flip event type");
    return 0;
}

static int handle_one(struct client_state *c, int *commit_seen) {
    struct inmsg m;
    int rr = msg_recv(c->fd, &m);
    if (rr == -2) return 0; /* spurious readiness: keep connection */
    if (rr != 0) return -1;
    unsigned char *p = m.d;
    while (p + 8 <= m.d + m.len) {
        uint32_t sender = rd32(&p);
        uint32_t so = rd32(&p);
        uint32_t size = so >> 16, op = so & 0xffff;
        unsigned char *end = p + (size - 8);
        if (end > m.d + m.len) break;
        unsigned char *q = p;
        int kind = obj_kind(c, sender);
        if (sender == 1 && op == 0) {
            uint32_t nid = rd32(&q);
            obj_add(c, nid, K_CALLBACK);
            struct msgbuf dm; mb_init(&dm);
            mb_u32(&dm, 0);
            mb_send(c->fd, nid, 0, &dm);
            mb_free(&dm);
        } else if (sender == 1 && op == 1) {
            uint32_t reg = rd32(&q);
            obj_add(c, reg, K_REGISTRY);
            send_global(c->fd, reg, 1, "wl_compositor", 4);
            send_global(c->fd, reg, 2, "wl_shm", 1);
            send_global(c->fd, reg, 3, "wl_output", 2);
            send_global(c->fd, reg, 4, "wl_seat", 1);
        } else if (kind == K_REGISTRY && op == 0) {
            uint32_t name = rd32(&q);
            uint32_t ilen = rd32(&q);
            char iface[64];
            if (ilen >= sizeof(iface)) ilen = sizeof(iface) - 1;
            memcpy(iface, q, ilen); iface[ilen] = 0;
            q += ilen + ((4 - (ilen & 3)) & 3);
            uint32_t ver = rd32(&q);
            uint32_t nid = rd32(&q);
            if (name == 1) obj_add(c, nid, K_COMPOSITOR);
            else if (name == 2) {
                obj_add(c, nid, K_SHM);
                struct msgbuf fm; mb_init(&fm);
                mb_u32(&fm, DRM_FORMAT_XRGB8888);
                mb_send(c->fd, nid, 0, &fm);
                mb_free(&fm);
            }
            else if (name == 3) {
                obj_add(c, nid, K_OUTPUT);
                struct msgbuf gm; mb_init(&gm);
                mb_u32(&gm, 0); mb_u32(&gm, 0);
                mb_u32(&gm, 600); mb_u32(&gm, 340);
                mb_u32(&gm, 0);
                mb_str(&gm, "Slop"); mb_str(&gm, "GOP-0"); mb_u32(&gm, 0);
                mb_send(c->fd, nid, 0, &gm);
                mb_free(&gm);
                struct msgbuf mm; mb_init(&mm);
                mb_u32(&mm, 1); mb_u32(&mm, drm_w); mb_u32(&mm, drm_h); mb_u32(&mm, 60000);
                mb_send(c->fd, nid, 1, &mm);
                mb_free(&mm);
                send_u32(c->fd, nid, 2);
                struct msgbuf sc; mb_init(&sc);
                mb_u32(&sc, 1);
                mb_send(c->fd, nid, 3, &sc);
                mb_free(&sc);
            }
            else if (name == 4) {
                obj_add(c, nid, K_SEAT);
                struct msgbuf cm; mb_init(&cm);
                mb_u32(&cm, 3);
                mb_send(c->fd, nid, 0, &cm);
                mb_free(&cm);
                (void)ver;
            }
        } else if (kind == K_COMPOSITOR && op == 0) {
            uint32_t nid = rd32(&q);
            obj_add(c, nid, K_SURFACE);
            if (c->nsurfs < 16) { c->surfs[c->nsurfs].id = nid; c->surfs[c->nsurfs].pending_buf = 0; c->surfs[c->nsurfs].frame_cb = 0; c->surfs[c->nsurfs].has_frame = 0; c->nsurfs++; }
        } else if (kind == K_COMPOSITOR && op == 1) {
            uint32_t nid = rd32(&q);
            obj_add(c, nid, K_REGION);
        } else if (kind == K_SHM && op == 0) {
            uint32_t nid = rd32(&q);
            int fdi = m.nfds > 0 ? m.fds[0] : -1;
            uint32_t sz = rd32(&q);
            obj_add(c, nid, K_SHMPOOL);
            (void)fdi; (void)sz;
            if (c->nbufs < 16) { c->bufs[c->nbufs].id = nid; c->bufs[c->nbufs].fd = fdi; c->nbufs++; }
        } else if (kind == K_SHMPOOL) {
            uint32_t pidx = 0;
            for (int i = 0; i < 16; i++) if (c->bufs[i].id == sender) pidx = i;
            if (op == 0) {
                uint32_t nid = rd32(&q);
                uint32_t off = rd32(&q), w = rd32(&q), h = rd32(&q), stride = rd32(&q), fmt = rd32(&q);
                obj_add(c, nid, K_BUFFER);
                struct wlbuf *b = NULL;
                for (int i = 0; i < 16; i++) if (c->bufs[i].id == 0 || c->bufs[i].id == nid) { b = &c->bufs[i]; break; }
                if (b) { b->id = nid; b->w = w; b->h = h; b->stride = stride; b->fmt = fmt; }
                (void)off;
            } else if (op == 1) {
                c->bufs[pidx].id = 0;
                if (c->bufs[pidx].fd >= 0) close(c->bufs[pidx].fd);
            }
        } else if (kind == K_SURFACE && op == 1) {
            uint32_t bid = rd32(&q);
            rd32(&q); rd32(&q);
            for (int i = 0; i < c->nsurfs; i++) if (c->surfs[i].id == sender) c->surfs[i].pending_buf = bid;
        } else if (kind == K_SURFACE && op == 3) {
            uint32_t nid = rd32(&q);
            obj_add(c, nid, K_CALLBACK);
            for (int i = 0; i < c->nsurfs; i++) if (c->surfs[i].id == sender) { c->surfs[i].frame_cb = nid; c->surfs[i].has_frame = 1; }
        } else if (kind == K_SURFACE && op == 6) {
            for (int i = 0; i < c->nsurfs; i++) if (c->surfs[i].id == sender) {
                uint32_t bid = c->surfs[i].pending_buf;
                if (bid != 0) {
                    struct wlbuf *b = NULL;
                    for (int j = 0; j < 16; j++) if (c->bufs[j].id == bid) b = &c->bufs[j];
                    if (b && b->fd >= 0 && (b->fmt == DRM_FORMAT_XRGB8888 || b->fmt == 0x34324241u)) {
                        unsigned char pix[8192];
                        uint32_t copyw = b->w < drm_w ? b->w : drm_w;
                        uint32_t copyh = b->h < drm_h ? b->h : drm_h;
                        for (uint32_t y = 0; y < copyh; y++) {
                            ssize_t n = pread(b->fd, pix, b->stride, (off_t)y * b->stride);
                            if (n != (ssize_t)b->stride) break;
                            uint32_t *dst = (uint32_t *)dumb_map;
                            uint32_t *src = (uint32_t *)pix;
                            for (uint32_t x = 0; x < copyw; x++) {
                                uint32_t v = src[x];
                                dst[y * (dumb_pitch / 4) + x] = ((v & 0xff) << 16) | (v & 0xff00) | ((v >> 16) & 0xff);
                            }
                        }
                        if (drm_flipWait(0x7777) == 0) {
                            struct msgbuf rm; mb_init(&rm);
                            mb_send(c->fd, bid, 0, &rm);
                            mb_free(&rm);
                            if (c->surfs[i].has_frame) {
                                struct msgbuf fm; mb_init(&fm);
                                struct timespec ts;
                                clock_gettime(CLOCK_MONOTONIC, &ts);
                                mb_u32(&fm, (uint32_t)(ts.tv_sec * 1000 + ts.tv_nsec / 1000000));
                                mb_send(c->fd, c->surfs[i].frame_cb, 0, &fm);
                                mb_free(&fm);
                                c->surfs[i].has_frame = 0;
                            }
                        }
                    }
                    *commit_seen = 1;
                }
            }
        } else if (kind == K_SEAT && (op == 0 || op == 1)) {
            uint32_t nid = rd32(&q);
            obj_add(c, nid, op == 0 ? K_POINTER : K_KEYBOARD);
        }
        p = end;
    }
    return 0;
}

static int run_server(int listen_fd) {
    if (drm_setup() != 0) return 1;
    int ep = epoll_create1(EPOLL_CLOEXEC);
    if (ep < 0) return 1;
    struct epoll_event ev = {.events = EPOLLIN, .data.u32 = 1};
    if (epoll_ctl(ep, EPOLL_CTL_ADD, listen_fd, &ev) != 0) return 1;
    struct client_state clients[8];
    memset(clients, 0, sizeof(clients));
    for (int i = 0; i < 8; i++) clients[i].fd = -1;
    int nclients = 0, commits = 0, done = 0;
    struct timespec start, last_active;
    clock_gettime(CLOCK_MONOTONIC, &start);
    last_active = start;
    while (!done) {
        struct epoll_event outs[16];
        int n = epoll_wait(ep, outs, 16, 1000);
        if (n < 0 && errno == EINTR) continue;
        if (n < 0) { printf("wlvert: server epoll error %d\n", errno); return 1; }
        for (int i = 0; i < n; i++) {
            if (outs[i].data.u32 == 1) {
                for (;;) {
                    int cfd = accept4(listen_fd, NULL, NULL, SOCK_CLOEXEC | SOCK_NONBLOCK);
                    if (cfd < 0) break;
                    int slot = -1;
                    for (int k = 0; k < 8; k++) if (clients[k].fd < 0) { slot = k; break; }
                    if (slot < 0) { close(cfd); continue; }
                    if (slot >= nclients) nclients = slot + 1;
                    memset(&clients[slot], 0, sizeof(clients[0]));
                    clients[slot].fd = cfd;
                    struct epoll_event e2 = {.events = EPOLLIN, .data.u32 = (uint32_t)(slot + 2)};
                    if (epoll_ctl(ep, EPOLL_CTL_ADD, cfd, &e2) != 0) {
                        close(cfd);
                        clients[slot].fd = -1;
                    }
                }
            } else {
                int idx = (int)outs[i].data.u32 - 2;
                if (idx < 0 || idx >= 8 || clients[idx].fd < 0) continue;
                int cs = 0;
                if (handle_one(&clients[idx], &cs) != 0) {
                    epoll_ctl(ep, EPOLL_CTL_DEL, clients[idx].fd, NULL);
                    close(clients[idx].fd);
                    clients[idx].fd = -1;
                } else {
                    clock_gettime(CLOCK_MONOTONIC, &last_active);
                }
                commits += cs;
            }
        }
        int open = 0;
        for (int i = 0; i < nclients; i++) if (clients[i].fd >= 0) open++;
        struct timespec now;
        clock_gettime(CLOCK_MONOTONIC, &now);
        long idle_ms = (now.tv_sec - last_active.tv_sec) * 1000 + (now.tv_nsec - last_active.tv_nsec) / 1000000;
        if (commits >= 1 && open == 0 && idle_ms > 5000) done = 1;
        if (now.tv_sec - start.tv_sec > 180) { printf("wlvert: server global timeout\n"); return 1; }
    }
    for (int i = 0; i < nclients; i++) if (clients[i].fd >= 0) close(clients[i].fd);
    return 0;
}

static int client_roundtrip(int sock, uint32_t *reg_out) {
    struct msgbuf m; mb_init(&m);
    mb_u32(&m, 2);
    mb_send(sock, 1, 1, &m);
    mb_free(&m);
    mb_init(&m);
    mb_u32(&m, 100);
    mb_send(sock, 1, 0, &m);
    mb_free(&m);
    int got_done = 0, got_globals = 0;
    for (int tries = 0; tries < 100 && (!got_done || got_globals < 4); tries++) {
        struct inmsg im;
        struct pollfd pfd = {sock, POLLIN, 0};
        int pr = poll(&pfd, 1, 2000);
        if (pr <= 0) break;
        int mr = msg_recv(sock, &im);
        if (mr != 0) {
            int soerr = 0; socklen_t sl = sizeof(soerr);
            int gr = getsockopt(sock, SOL_SOCKET, SO_ERROR, &soerr, &sl);
            char one = 0;
            ssize_t rn = recv(sock, &one, 1, MSG_DONTWAIT);
            int rne = errno;
            int fl = fcntl(sock, F_GETFL, 0);
            printf("wlvert: dbg cli diag fd=%d soerr_gr=%d soerr=%d dntwait=%zd dnte=%d fl=%d\n",
                   sock, gr, soerr, rn, rne, fl);
            break;
        }
        unsigned char *p = im.d;
        while (p + 8 <= im.d + im.len) {
            uint32_t sender = rd32(&p);
            uint32_t so = rd32(&p);
            uint32_t size = so >> 16, op = so & 0xffff;
            unsigned char *end = p + (size - 8);
            if (end > im.d + im.len) break;
            if (sender == 2 && op == 0) got_globals++;
            if (sender == 100 && op == 0) got_done = 1;
            p = end;
        }
    }
    mb_free(&m);
    (void)reg_out;
    return (got_done && got_globals >= 4) ? 0 : -1;
}

static int run_client_on(int sock) {
    CHECK(sock >= 0, "client socket");
    CHECK(client_roundtrip(sock, NULL) == 0, "registry roundtrip");
    uint32_t reg = 2, comp = 0, shm = 0, surf = 0, pool = 0, buf = 0, cb = 0;
    {
        struct msgbuf m; mb_init(&m);
        mb_u32(&m, 1); mb_str(&m, "wl_compositor"); mb_u32(&m, 4); mb_u32(&m, 10);
        mb_send(sock, reg, 0, &m); mb_free(&m);
        comp = 10;
    }
    {
        struct msgbuf m; mb_init(&m);
        mb_u32(&m, 2); mb_str(&m, "wl_shm"); mb_u32(&m, 1); mb_u32(&m, 11);
        mb_send(sock, reg, 0, &m); mb_free(&m);
        shm = 11;
    }
    {
        struct msgbuf m; mb_init(&m);
        mb_u32(&m, 20);
        mb_send(sock, comp, 0, &m); mb_free(&m);
        surf = 20;
    }
    uint32_t W = 640, H = 480, stride = W * 4;
    int mf = syscall(319, "wlvert", 0);
    CHECK(mf >= 0, "client memfd");
    CHECK(ftruncate(mf, (off_t)(stride * H)) == 0, "client ftruncate");
    {
        struct msgbuf m; mb_init(&m);
        mb_u32(&m, 21); mb_fd(&m, mf); mb_u32(&m, stride * H);
        mb_send(sock, shm, 0, &m); mb_free(&m);
        pool = 21;
    }
    {
        struct msgbuf m; mb_init(&m);
        mb_u32(&m, 22); mb_u32(&m, 0); mb_u32(&m, W); mb_u32(&m, H);
        mb_u32(&m, stride); mb_u32(&m, DRM_FORMAT_XRGB8888);
        mb_send(sock, pool, 0, &m); mb_free(&m);
        buf = 22;
    }
    unsigned char *px = mmap(NULL, stride * H, PROT_READ | PROT_WRITE, MAP_SHARED, mf, 0);
    CHECK(px != MAP_FAILED, "client mmap");
    for (uint32_t y = 0; y < H; y++)
        for (uint32_t x = 0; x < W; x++)
            ((uint32_t *)px)[y * W + x] = 0xff103080u;
    {
        struct msgbuf m; mb_init(&m);
        mb_u32(&m, buf); mb_u32(&m, 0); mb_u32(&m, 0);
        mb_send(sock, surf, 1, &m); mb_free(&m);
    }
    {
        struct msgbuf m; mb_init(&m);
        mb_u32(&m, 0); mb_u32(&m, 0); mb_u32(&m, W); mb_u32(&m, H);
        mb_send(sock, surf, 2, &m); mb_free(&m);
    }
    {
        struct msgbuf m; mb_init(&m);
        mb_u32(&m, 30);
        mb_send(sock, surf, 3, &m); mb_free(&m);
        cb = 30;
    }
    {
        struct msgbuf m; mb_init(&m);
        mb_send(sock, surf, 6, &m); mb_free(&m);
    }
    int got_release = 0, got_done = 0;
    for (int tries = 0; tries < 100 && (!got_release || !got_done); tries++) {
        struct pollfd pfd = {sock, POLLIN, 0};
        if (poll(&pfd, 1, 2000) <= 0) break;
        struct inmsg im;
        if (msg_recv(sock, &im) != 0) break;
        unsigned char *p = im.d;
        while (p + 8 <= im.d + im.len) {
            uint32_t sender = rd32(&p);
            uint32_t so = rd32(&p);
            uint32_t size = so >> 16, op = so & 0xffff;
            unsigned char *end = p + (size - 8);
            if (end > im.d + im.len) break;
            if (sender == buf && op == 0) got_release = 1;
            if (sender == cb && op == 0) got_done = 1;
            p = end;
        }
    }
    CHECK(got_release, "buffer release");
    CHECK(got_done, "frame callback");
    CHECK(munmap(px, stride * H) == 0, "client munmap");
    close(mf);
    close(sock);
    int cycle_refused = 0;
    for (int i = 0; i < 100; i++) {
        struct sockaddr_un addr;
        memset(&addr, 0, sizeof(addr));
        addr.sun_family = AF_UNIX;
        strcpy(addr.sun_path, SOCK_PATH);
        int s2 = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if (s2 < 0) { CHECK(0, "cycle socket"); break; }
        if (connect(s2, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
            int ce = errno;
            close(s2);
            if ((ce == ECONNREFUSED || ce == EMFILE) && cycle_refused < 200) { cycle_refused++; usleep(50000); i--; continue; }
            printf("wlvert: dbg cycle fail i=%d errno=%d\n", i, ce);
            CHECK(0, "cycle connect");
            break;
        }
        {
            struct msgbuf m; mb_init(&m);
            mb_u32(&m, 2);
            mb_send(s2, 1, 1, &m); mb_free(&m);
        }
        struct pollfd pfd = {s2, POLLIN, 0};
        if (poll(&pfd, 1, 2000) > 0) {
            struct inmsg im;
            if (msg_recv(s2, &im) == 0) { }
        }
        close(s2);
    }
    printf("wlvert: client done release=%d done=%d\n", got_release, got_done);
    return fails != 0;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("wlvert: start\n");
    mkdir("/tmp/wl-vert", 0700);
    unlink(SOCK_PATH);
    pid_t c = fork();
    CHECK(c >= 0, "fork");
    if (c == 0) {
        int ls = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if (ls < 0) { printf("wlvert: FAIL server socket errno=%d\n", errno); _exit(1); }
        struct sockaddr_un addr;
        memset(&addr, 0, sizeof(addr));
        addr.sun_family = AF_UNIX;
        strcpy(addr.sun_path, SOCK_PATH);
        if (bind(ls, (struct sockaddr *)&addr, sizeof(addr)) != 0) { printf("wlvert: FAIL bind errno=%d\n", errno); _exit(1); }
        if (listen(ls, 8) != 0) { printf("wlvert: FAIL listen errno=%d\n", errno); _exit(1); }
        int r = run_server(ls);
        printf("wlvert: server exit %d\n", r);
        _exit(r != 0);
    }
    int lsock = -1;
    for (int i = 0; i < 200; i++) {
        lsock = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if (lsock < 0) break;
        struct sockaddr_un addr;
        memset(&addr, 0, sizeof(addr));
        addr.sun_family = AF_UNIX;
        strcpy(addr.sun_path, SOCK_PATH);
        if (connect(lsock, (struct sockaddr *)&addr, sizeof(addr)) == 0) break;
        close(lsock);
        lsock = -1;
        if (errno != ECONNREFUSED && errno != ENOENT) break;
        usleep(50000);
    }
    CHECK(lsock >= 0, "client pre-connect");
    int rc = run_client_on(lsock);
    lsock = -1;
    int st = 0;
    pid_t w = waitpid(c, &st, 0);
    CHECK(w == c && WIFEXITED(st) && WEXITSTATUS(st) == 0, "server exit");
    unlink(SOCK_PATH);
    if (rc == 0 && fails == 0)
        printf("WL_OK\n");
    else
        printf("wlvert: %d failures\n", fails);
    return fails != 0;
}
