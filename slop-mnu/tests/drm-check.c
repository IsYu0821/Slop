#define _GNU_SOURCE
/* Linux DRM/KMS UAPI conformance (raw ioctls, no libdrm): card0 open,
   version, resources, connector/mode, dumb buffers, mmap, solid fill,
   ADDFB2, modeset, double-buffer page flips with completion events,
   invalid ioctl handling, repeated open/close, leak-free teardown. */
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <stdint.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/poll.h>

typedef uint32_t u32;
typedef uint64_t u64;
typedef int32_t s32;

struct drm_version { int major, minor, patch; size_t name_len; char *name; size_t date_len; char *date; size_t desc_len; char *desc; };
struct drm_unique { size_t len; char *ptr; };
struct drm_get_cap { u64 cap, value; };
struct drm_set_client_cap { u64 cap, value; };
struct drm_mode_info { u32 clock; uint16_t hdisplay, hsync_start, hsync_end, htotal, hskew, vdisplay, vsync_start, vsync_end, vtotal, vscan; u32 vrefresh, flags, type; char name[32]; };
struct drm_mode_card_res { u64 fb_p, crtc_p, conn_p, enc_p; u32 nf, nc, nco, ne, min_w, max_w, min_h, max_h; };
struct drm_mode_crtc { u64 conns_p; u32 n_conns, crtc_id, fb_id, x, y, gamma_size, mode_valid; struct drm_mode_info mode; };
struct drm_mode_get_encoder { u32 id, type, crtc_id, possible_crtcs, possible_clones; };
struct drm_mode_get_conn { u64 enc_p, modes_p, props_p, prop_vals_p; u32 n_modes, n_props, n_enc, enc_id, conn_id, type, type_id, connection, mm_w, mm_h, subpixel, pad; };
struct drm_mode_fb { u32 id, w, h, pitch, bpp, depth, handle; };
struct drm_mode_fb2 { u32 id, w, h, fmt, flags, hnd[4], pitch[4], off[4]; u64 mod[4]; };
struct drm_mode_create_dumb { u32 h, w, bpp, flags, handle, pitch; u64 size; };
struct drm_mode_map_dumb { u32 handle, pad; u64 offset; };
struct drm_mode_get_plane_res { u64 plane_ptr; u32 n, pad; };
struct drm_mode_get_plane { u32 id, crtc_id, fb_id, poss, gamma, nfmt; u64 fmt_p; };
struct drm_mode_flip { u32 crtc_id, fb_id, flags, resv; u64 user_data; };
struct drm_event { u32 type, length; };
struct drm_event_vblank { struct drm_event base; u64 user_data; u32 tv_sec, tv_usec, seq, crtc_id; };

#define DRM_IOCTL_BASE 'd'
#define D_IOWR(nr, t) _IOWR(DRM_IOCTL_BASE, nr, t)
#define D_IOW(nr, t) _IOW(DRM_IOCTL_BASE, nr, t)
#define D_IO(nr) _IO(DRM_IOCTL_BASE, nr)
#define DRM_IOCTL_VERSION D_IOWR(0x00, struct drm_version)
#define DRM_IOCTL_GET_UNIQUE D_IOWR(0x01, struct drm_unique)
#define DRM_IOCTL_GET_CAP D_IOWR(0x0c, struct drm_get_cap)
#define DRM_IOCTL_SET_CLIENT_CAP D_IOW(0x0d, struct drm_set_client_cap)
#define DRM_IOCTL_SET_MASTER D_IO(0x1e)
#define DRM_IOCTL_DROP_MASTER D_IO(0x1f)
#define DRM_IOCTL_MODE_GETRESOURCES D_IOWR(0xa0, struct drm_mode_card_res)
#define DRM_IOCTL_MODE_GETCRTC D_IOWR(0xa1, struct drm_mode_crtc)
#define DRM_IOCTL_MODE_SETCRTC D_IOWR(0xa2, struct drm_mode_crtc)
#define DRM_IOCTL_MODE_GETENCODER D_IOWR(0xa6, struct drm_mode_get_encoder)
#define DRM_IOCTL_MODE_GETCONNECTOR D_IOWR(0xa7, struct drm_mode_get_conn)
#define DRM_IOCTL_MODE_GETFB D_IOWR(0xad, struct drm_mode_fb)
#define DRM_IOCTL_MODE_ADDFB D_IOWR(0xae, struct drm_mode_fb)
#define DRM_IOCTL_MODE_RMFB D_IOWR(0xaf, unsigned int)
#define DRM_IOCTL_MODE_PAGE_FLIP D_IOWR(0xb0, struct drm_mode_flip)
#define DRM_IOCTL_MODE_CREATE_DUMB D_IOWR(0xb2, struct drm_mode_create_dumb)
#define DRM_IOCTL_MODE_MAP_DUMB D_IOWR(0xb3, struct drm_mode_map_dumb)
#define DRM_IOCTL_MODE_DESTROY_DUMB D_IOWR(0xb4, uint32_t)
#define DRM_IOCTL_MODE_GETPLANERESOURCES D_IOWR(0xb5, struct drm_mode_get_plane_res)
#define DRM_IOCTL_MODE_GETPLANE D_IOWR(0xb6, struct drm_mode_get_plane)
#define DRM_IOCTL_MODE_ADDFB2 D_IOWR(0xb8, struct drm_mode_fb2)

#define DRM_CAP_DUMB_BUFFER 0x1
#define DRM_CAP_TIMESTAMP_MONOTONIC 0x6
#define DRM_CLIENT_CAP_UNIVERSAL_PLANES 2
#define DRM_MODE_FB_MODIFIERS (1<<1)
#define DRM_FORMAT_MOD_LINEAR 0ULL
#define DRM_MODE_PAGE_FLIP_EVENT 0x01
#define DRM_EVENT_FLIP_COMPLETE 0x02
#define DRM_FORMAT_XRGB8888 0x34325258u

static int fails = 0;
#define CHECK(c, msg) do { if (!(c)) { printf("drm: FAIL %s errno=%d\n", msg, errno); fails++; } } while (0)

static void fill_rect(uint32_t *px, uint32_t pitch4, int x, int y, int w, int h, uint32_t color) {
    for (int r = 0; r < h; r++)
        for (int c = 0; c < w; c++)
            px[(y + r) * pitch4 + x + c] = color;
}

static int wait_flip_event(int fd, uint64_t want_user) {
    struct pollfd pfd = { .fd = fd, .events = POLLIN };
    int pr = poll(&pfd, 1, 5000);
    if (pr <= 0 || !(pfd.revents & POLLIN)) {
        printf("drm: FAIL flip poll pr=%d rev=%d errno=%d\n", pr, pfd.revents, errno);
        return -1;
    }
    struct drm_event_vblank ev;
    ssize_t n = read(fd, &ev, sizeof(ev));
    if (n != (ssize_t)sizeof(ev)) {
        printf("drm: FAIL flip read n=%zd errno=%d\n", n, errno);
        return -1;
    }
    if (ev.base.type != DRM_EVENT_FLIP_COMPLETE || ev.base.length != sizeof(ev) || ev.user_data != want_user) {
        printf("drm: FAIL flip event type=%u len=%u user=%llu\n", ev.base.type, ev.base.length, (unsigned long long)ev.user_data);
        return -1;
    }
    return 0;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);

    int fd = open("/dev/dri/card0", O_RDWR);
    CHECK(fd >= 0, "open card0");
    if (fd < 0) return 1;

    struct drm_version v;
    char name[64], date[64], desc[128];
    memset(&v, 0, sizeof(v));
    v.name_len = sizeof(name); v.name = name;
    v.date_len = sizeof(date); v.date = date;
    v.desc_len = sizeof(desc); v.desc = desc;
    CHECK(ioctl(fd, DRM_IOCTL_VERSION, &v) == 0, "VERSION");
    CHECK(v.major == 1 && v.minor == 0, "version 1.0");
    CHECK(memcmp(name, "slop", 4) == 0, "driver name");
    printf("drm: driver=%.4s %d.%d.%d desc=%.24s\n", name, v.major, v.minor, v.patch, desc);

    struct drm_get_cap gc;
    memset(&gc, 0, sizeof(gc));
    gc.cap = DRM_CAP_DUMB_BUFFER;
    CHECK(ioctl(fd, DRM_IOCTL_GET_CAP, &gc) == 0 && gc.value == 1, "CAP_DUMB");
    gc.cap = DRM_CAP_TIMESTAMP_MONOTONIC;
    CHECK(ioctl(fd, DRM_IOCTL_GET_CAP, &gc) == 0 && gc.value == 1, "CAP_MONOTONIC");
    gc.cap = 0x7fffffff;
    CHECK(ioctl(fd, DRM_IOCTL_GET_CAP, &gc) != 0 && errno == EINVAL, "CAP unknown");

    struct drm_set_client_cap sc;
    sc.cap = DRM_CLIENT_CAP_UNIVERSAL_PLANES; sc.value = 1;
    CHECK(ioctl(fd, DRM_IOCTL_SET_CLIENT_CAP, &sc) == 0, "SET_CLIENT_CAP");
    sc.cap = 0x7fffffff; sc.value = 1;
    CHECK(ioctl(fd, DRM_IOCTL_SET_CLIENT_CAP, &sc) != 0 && errno == EINVAL, "SET_CLIENT_CAP unknown");

    struct drm_mode_card_res res;
    memset(&res, 0, sizeof(res));
    CHECK(ioctl(fd, DRM_IOCTL_MODE_GETRESOURCES, &res) == 0, "GETRESOURCES");
    CHECK(res.nc == 1 && res.nco == 1 && res.ne == 1, "one crtc/conn/enc");
    CHECK(res.max_w >= 64 && res.max_h >= 64, "max size sane");
    uint32_t crtcs[4] = {0}, conns[4] = {0}, encs[4] = {0}, fbs[8] = {0};
    res.crtc_p = (uint64_t)(uintptr_t)crtcs;
    res.conn_p = (uint64_t)(uintptr_t)conns;
    res.enc_p = (uint64_t)(uintptr_t)encs;
    res.fb_p = (uint64_t)(uintptr_t)fbs;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_GETRESOURCES, &res) == 0, "GETRESOURCES ids");
    CHECK(crtcs[0] != 0 && conns[0] != 0 && encs[0] != 0, "object ids");
    uint32_t crtc_id = crtcs[0], conn_id = conns[0];

    struct drm_mode_get_conn conn;
    memset(&conn, 0, sizeof(conn));
    conn.conn_id = conn_id;
    struct drm_mode_info modes[4];
    memset(modes, 0, sizeof(modes));
    uint32_t conn_enc[4] = {0};
    conn.modes_p = (uint64_t)(uintptr_t)modes;
    conn.enc_p = (uint64_t)(uintptr_t)conn_enc;
    conn.n_modes = 4;
    conn.n_enc = 4;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_GETCONNECTOR, &conn) == 0, "GETCONNECTOR");
    CHECK(conn.connection == 1, "connector connected");
    CHECK(conn.n_modes >= 1 && modes[0].hdisplay > 0 && modes[0].vdisplay > 0, "has mode");
    CHECK(conn.n_enc >= 1 && conn_enc[0] != 0, "connector encoder");
    uint32_t W = modes[0].hdisplay, H = modes[0].vdisplay;

    struct drm_mode_get_encoder enc;
    memset(&enc, 0, sizeof(enc));
    enc.id = conn_enc[0];
    CHECK(ioctl(fd, DRM_IOCTL_MODE_GETENCODER, &enc) == 0, "GETENCODER");
    CHECK(enc.crtc_id == crtc_id || enc.crtc_id == 0, "encoder crtc");

    struct drm_mode_get_plane_res pres;
    memset(&pres, 0, sizeof(pres));
    CHECK(ioctl(fd, DRM_IOCTL_MODE_GETPLANERESOURCES, &pres) == 0 && pres.n == 1, "GETPLANERESOURCES");
    uint32_t planes[4] = {0};
    pres.plane_ptr = (uint64_t)(uintptr_t)planes;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_GETPLANERESOURCES, &pres) == 0 && planes[0] != 0, "plane ids");
    struct drm_mode_get_plane pl;
    memset(&pl, 0, sizeof(pl));
    pl.id = planes[0];
    uint32_t fmts[8] = {0};
    pl.fmt_p = (uint64_t)(uintptr_t)fmts;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_GETPLANE, &pl) == 0, "GETPLANE");
    CHECK(pl.nfmt >= 1, "plane format count");
    if (pl.nfmt >= 1) {
        pl.fmt_p = (uint64_t)(uintptr_t)fmts;
        CHECK(ioctl(fd, DRM_IOCTL_MODE_GETPLANE, &pl) == 0, "GETPLANE formats");
        CHECK(fmts[0] == DRM_FORMAT_XRGB8888, "plane xrgb");
    }

    uint32_t fb_ids[2] = {0};
    uint32_t *maps[2] = {0, 0};
    uint32_t pitches[2] = {0, 0};
    uint64_t sizes[2] = {0, 0};
    uint32_t handles[2] = {0, 0};
    uint32_t colors[2] = {0xff204060u, 0xff103080u};
    for (int i = 0; i < 2; i++) {
        struct drm_mode_create_dumb cd;
        memset(&cd, 0, sizeof(cd));
        cd.w = W; cd.h = H; cd.bpp = 32;
        CHECK(ioctl(fd, DRM_IOCTL_MODE_CREATE_DUMB, &cd) == 0, "CREATE_DUMB");
        CHECK(cd.handle != 0 && cd.pitch >= W * 4 && cd.size >= (uint64_t)cd.pitch * H, "dumb geometry");
        pitches[i] = cd.pitch;
        CHECK(cd.pitch % 64 == 0 && cd.pitch >= W * 4, "dumb pitch");
        CHECK(pitches[i] == cd.pitch && pitches[i] >= W * 4, "pitch stored");
        sizes[i] = cd.size;
        handles[i] = cd.handle;
        struct drm_mode_map_dumb md;
        memset(&md, 0, sizeof(md));
        md.handle = cd.handle;
        CHECK(ioctl(fd, DRM_IOCTL_MODE_MAP_DUMB, &md) == 0 && md.offset != 0, "MAP_DUMB");
        void *map = mmap(NULL, cd.size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, md.offset);
        CHECK(map != MAP_FAILED, "mmap dumb");
        if (map == MAP_FAILED) return 1;
        maps[i] = map;
        fill_rect(map, cd.pitch / 4, 0, 0, W, H, 0xff101010u);
        fill_rect(map, cd.pitch / 4, 8, 8, W - 16 > 0 ? (int)W - 16 : 0, H - 16 > 0 ? (int)H - 16 : 0, colors[i]);
        struct drm_mode_fb2 fb2;
        memset(&fb2, 0, sizeof(fb2));
        fb2.w = W; fb2.h = H; fb2.fmt = DRM_FORMAT_XRGB8888;
        fb2.hnd[0] = cd.handle; fb2.pitch[0] = cd.pitch;
        CHECK(ioctl(fd, DRM_IOCTL_MODE_ADDFB2, &fb2) == 0 && fb2.id != 0, "ADDFB2");
        fb_ids[i] = fb2.id;
    }

    struct drm_mode_crtc crtc;
    memset(&crtc, 0, sizeof(crtc));
    crtc.crtc_id = crtc_id;
    crtc.fb_id = fb_ids[0];
    crtc.mode_valid = 1;
    crtc.mode = modes[0];
    static uint32_t conn1[1];
    conn1[0] = conn_id;
    crtc.conns_p = (uint64_t)(uintptr_t)conn1;
    crtc.n_conns = 1;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_SETCRTC, &crtc) == 0, "SETCRTC");
    memset(&crtc, 0, sizeof(crtc));
    crtc.crtc_id = crtc_id;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_GETCRTC, &crtc) == 0, "GETCRTC");
    CHECK(crtc.fb_id == fb_ids[0] && crtc.mode_valid == 1, "crtc state");

    struct drm_mode_flip flip;
    memset(&flip, 0, sizeof(flip));
    flip.crtc_id = crtc_id;
    flip.fb_id = fb_ids[1];
    flip.flags = DRM_MODE_PAGE_FLIP_EVENT;
    flip.user_data = 0x1111;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_PAGE_FLIP, &flip) == 0, "PAGE_FLIP 1");
    CHECK(wait_flip_event(fd, 0x1111) == 0, "flip event 1");
    flip.fb_id = fb_ids[0];
    flip.user_data = 0x2222;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_PAGE_FLIP, &flip) == 0, "PAGE_FLIP 2");
    CHECK(wait_flip_event(fd, 0x2222) == 0, "flip event 2");

    struct drm_mode_flip bad;
    memset(&bad, 0, sizeof(bad));
    bad.crtc_id = 0xffffff;
    bad.fb_id = fb_ids[0];
    CHECK(ioctl(fd, DRM_IOCTL_MODE_PAGE_FLIP, &bad) != 0 && errno == EINVAL, "flip bad crtc");
    CHECK(ioctl(fd, 0xdeadbeef, 0) != 0 && (errno == ENOTTY || errno == EINVAL), "invalid ioctl");

    for (int i = 0; i < 2; i++) {
        CHECK(ioctl(fd, DRM_IOCTL_MODE_RMFB, &fb_ids[i]) == 0, "RMFB");
    }
    for (int i = 0; i < 2; i++) {
        CHECK(munmap(maps[i], sizes[i]) == 0, "munmap dumb");
        CHECK(ioctl(fd, DRM_IOCTL_MODE_DESTROY_DUMB, &handles[i]) == 0, "DESTROY_DUMB");
    }
    int leak = 0;
    for (int i = 0; i < 100; i++) {
        int t = open("/dev/dri/card0", O_RDWR | O_CLOEXEC);
        if (t < 0) { leak = 1; break; }
        close(t);
    }
    CHECK(!leak, "repeated open/close");
    close(fd);

    if (fails == 0)
        printf("DRM_OK\n");
    else
        printf("drm: %d failures\n", fails);
    return fails != 0;
}
