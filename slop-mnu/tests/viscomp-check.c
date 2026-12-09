#define _GNU_SOURCE
/* Visual composition check (raw DRM ioctls, no libdrm): modeset a dumb
   buffer filled with a deterministic pixel pattern, flip it to the
   CRTC, then idle so the host can screendump the emulated display and
   verify the pixels. Pattern (XRGB8888): border color BG, inner rect
   IN, four 16x16 marker squares (red/green/blue/white) at fixed
   offsets. Prints VISCOMP_READY with geometry + expected colors. */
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

struct drm_version { int major, minor, patch; size_t name_len; char *name; size_t date_len; char *date; size_t desc_len; char *desc; };
struct drm_mode_info { u32 clock; uint16_t hdisplay, hsync_start, hsync_end, htotal, hskew, vdisplay, vsync_start, vsync_end, vtotal, vscan; u32 vrefresh, flags, type; char name[32]; };
struct drm_mode_card_res { u64 fb_p, crtc_p, conn_p, enc_p; u32 nf, nc, nco, ne, min_w, max_w, min_h, max_h; };
struct drm_mode_crtc { u64 conns_p; u32 n_conns, crtc_id, fb_id, x, y, gamma_size, mode_valid; struct drm_mode_info mode; };
struct drm_mode_get_conn { u64 enc_p, modes_p, props_p, prop_vals_p; u32 n_modes, n_props, n_enc, enc_id, conn_id, type, type_id, connection, mm_w, mm_h, subpixel, pad; };
struct drm_mode_fb2 { u32 id, w, h, fmt, flags, hnd[4], pitch[4], off[4]; u64 mod[4]; };
struct drm_mode_create_dumb { u32 h, w, bpp, flags, handle, pitch; u64 size; };
struct drm_mode_map_dumb { u32 handle, pad; u64 offset; };
struct drm_mode_flip { u32 crtc_id, fb_id, flags, resv; u64 user_data; };
struct drm_event { u32 type, length; };
struct drm_event_vblank { struct drm_event base; u64 user_data; u32 tv_sec, tv_usec, seq, crtc_id; };

#define DRM_IOCTL_BASE 'd'
#define D_IOWR(nr, t) _IOWR(DRM_IOCTL_BASE, nr, t)
#define D_IO(nr) _IO(DRM_IOCTL_BASE, nr)
#define DRM_IOCTL_VERSION D_IOWR(0x00, struct drm_version)
#define DRM_IOCTL_MODE_GETRESOURCES D_IOWR(0xa0, struct drm_mode_card_res)
#define DRM_IOCTL_MODE_GETCRTC D_IOWR(0xa1, struct drm_mode_crtc)
#define DRM_IOCTL_MODE_SETCRTC D_IOWR(0xa2, struct drm_mode_crtc)
#define DRM_IOCTL_MODE_GETCONNECTOR D_IOWR(0xa7, struct drm_mode_get_conn)
#define DRM_IOCTL_MODE_PAGE_FLIP D_IOWR(0xb0, struct drm_mode_flip)
#define DRM_IOCTL_MODE_CREATE_DUMB D_IOWR(0xb2, struct drm_mode_create_dumb)
#define DRM_IOCTL_MODE_MAP_DUMB D_IOWR(0xb3, struct drm_mode_map_dumb)
#define DRM_IOCTL_MODE_ADDFB2 D_IOWR(0xb8, struct drm_mode_fb2)
#define DRM_MODE_PAGE_FLIP_EVENT 0x01
#define DRM_EVENT_FLIP_COMPLETE 0x02
#define DRM_FORMAT_XRGB8888 0x34325258u

#define BG 0xff102030u
#define IN 0xff4060c0u
#define M_RED 0xffff0000u
#define M_GRN 0xff00ff00u
#define M_BLU 0xff0000ffu
#define M_WHT 0xffffffffu
#define M_OFF 32
#define M_SZ 16

static int fails = 0;
#define CHECK(c, msg) do { if (!(c)) { printf("viscomp: FAIL %s errno=%d\n", msg, errno); fails++; } } while (0)

static void fill_rect(u32 *px, u32 pitch4, int x, int y, int w, int h, u32 color) {
    for (int r = 0; r < h; r++)
        for (int c = 0; c < w; c++)
            px[(y + r) * (int)pitch4 + x + c] = color;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);

    int fd = open("/dev/dri/card0", O_RDWR);
    CHECK(fd >= 0, "open card0");
    if (fd < 0) return 1;

    struct drm_mode_card_res res;
    memset(&res, 0, sizeof(res));
    CHECK(ioctl(fd, DRM_IOCTL_MODE_GETRESOURCES, &res) == 0, "GETRESOURCES");
    u32 crtcs[4] = {0}, conns[4] = {0};
    res.crtc_p = (u64)(uintptr_t)crtcs;
    res.conn_p = (u64)(uintptr_t)conns;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_GETRESOURCES, &res) == 0, "GETRESOURCES ids");

    struct drm_mode_get_conn conn;
    memset(&conn, 0, sizeof(conn));
    conn.conn_id = conns[0];
    struct drm_mode_info modes[4];
    memset(modes, 0, sizeof(modes));
    u32 conn_enc[4] = {0};
    conn.modes_p = (u64)(uintptr_t)modes;
    conn.enc_p = (u64)(uintptr_t)conn_enc;
    conn.n_modes = 4;
    conn.n_enc = 4;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_GETCONNECTOR, &conn) == 0, "GETCONNECTOR");
    u32 W = modes[0].hdisplay, H = modes[0].vdisplay;
    printf("viscomp: mode %ux%u\n", W, H);
    CHECK(W >= 160 && H >= 120, "mode sane");
    if (W < 160 || H < 120) return 1;

    struct drm_mode_create_dumb cd;
    memset(&cd, 0, sizeof(cd));
    cd.w = W; cd.h = H; cd.bpp = 32;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_CREATE_DUMB, &cd) == 0, "CREATE_DUMB");
    struct drm_mode_map_dumb md;
    memset(&md, 0, sizeof(md));
    md.handle = cd.handle;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_MAP_DUMB, &md) == 0 && md.offset != 0, "MAP_DUMB");
    u32 *map = mmap(NULL, cd.size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, md.offset);
    CHECK(map != MAP_FAILED, "mmap dumb");
    if (map == MAP_FAILED) return 1;
    u32 pitch4 = cd.pitch / 4;

    fill_rect(map, pitch4, 0, 0, (int)W, (int)H, BG);
    fill_rect(map, pitch4, 16, 16, (int)W - 32, (int)H - 32, IN);
    fill_rect(map, pitch4, M_OFF, M_OFF, M_SZ, M_SZ, M_RED);
    fill_rect(map, pitch4, (int)W - M_OFF - M_SZ, M_OFF, M_SZ, M_SZ, M_GRN);
    fill_rect(map, pitch4, M_OFF, (int)H - M_OFF - M_SZ, M_SZ, M_SZ, M_BLU);
    fill_rect(map, pitch4, (int)W - M_OFF - M_SZ, (int)H - M_OFF - M_SZ, M_SZ, M_SZ, M_WHT);

    u64 hash = 1469598103934665603ULL;
    for (u32 y = 0; y < H; y++) {
        u32 *row = map + y * pitch4;
        for (u32 x = 0; x < W; x++) {
            hash ^= row[x];
            hash *= 1099511628211ULL;
        }
    }

    struct drm_mode_fb2 fb2;
    memset(&fb2, 0, sizeof(fb2));
    fb2.w = W; fb2.h = H; fb2.fmt = DRM_FORMAT_XRGB8888;
    fb2.hnd[0] = cd.handle; fb2.pitch[0] = cd.pitch;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_ADDFB2, &fb2) == 0 && fb2.id != 0, "ADDFB2");

    struct drm_mode_crtc crtc;
    memset(&crtc, 0, sizeof(crtc));
    crtc.crtc_id = crtcs[0];
    crtc.fb_id = fb2.id;
    crtc.mode_valid = 1;
    crtc.mode = modes[0];
    static u32 conn1[1];
    conn1[0] = conns[0];
    crtc.conns_p = (u64)(uintptr_t)conn1;
    crtc.n_conns = 1;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_SETCRTC, &crtc) == 0, "SETCRTC");

    /* Present the pattern. The fb console shares the scanout buffer:
       printing READY afterwards scrolls the image up one text row, so
       flip a second time (silently) to repaint a stable image for the
       host screendump. */
    struct drm_mode_flip flip;
    memset(&flip, 0, sizeof(flip));
    flip.crtc_id = crtcs[0];
    flip.fb_id = fb2.id;
    flip.flags = DRM_MODE_PAGE_FLIP_EVENT;
    flip.user_data = 0x4949;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_PAGE_FLIP, &flip) == 0, "PAGE_FLIP");
    struct pollfd pfd = { .fd = fd, .events = POLLIN };
    CHECK(poll(&pfd, 1, 5000) > 0, "flip poll");
    struct drm_event_vblank ev;
    CHECK(read(fd, &ev, sizeof(ev)) == (ssize_t)sizeof(ev) &&
          ev.base.type == DRM_EVENT_FLIP_COMPLETE, "flip event");

    if (fails == 0)
        printf("VISCOMP_READY w=%u h=%u pitch=%u hash=%llu bg=%08x in=%08x\n",
               W, H, cd.pitch, (unsigned long long)hash, BG, IN);
    else {
        printf("viscomp: %d failures\n", fails);
        return 1;
    }
    sleep(2);
    flip.user_data = 0x4950;
    CHECK(ioctl(fd, DRM_IOCTL_MODE_PAGE_FLIP, &flip) == 0, "PAGE_FLIP 2");
    CHECK(poll(&pfd, 1, 5000) > 0, "flip poll 2");
    CHECK(read(fd, &ev, sizeof(ev)) == (ssize_t)sizeof(ev) &&
          ev.base.type == DRM_EVENT_FLIP_COMPLETE, "flip event 2");
    for (;;) sleep(60);
    return 0;
}
