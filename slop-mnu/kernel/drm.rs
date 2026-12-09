//! Linux DRM/KMS UAPI subset backed by the GOP framebuffer (software-only).
//!
//! UAPI version pinned to the layout in Linux drm.h / drm_mode.h shipped
//! with the host toolchain. One virtual connector, encoder, CRTC and
//! primary plane; the CRTC scans out from the GOP buffer. Dumb buffers are
//! real GEM-like objects with refcounted frames; page flip copies the new
//! framebuffer into the GOP buffer synchronously and then queues the
//! completion event, so an event is never delivered before the flip lands.
use crate::{errno, sync::SpinLock};

const DRM_IOCTL_BASE: u64 = 0x64;
const fn ioc(dir: u64, nr: u64, size: u64) -> u64 {
    (dir << 30) | (size << 16) | (DRM_IOCTL_BASE << 8) | nr
}
const DRM_IOCTL_VERSION: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmVersion>() as u64;
    ioc(3, 0x00, SZ)
};
const DRM_IOCTL_GET_UNIQUE: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmUnique>() as u64;
    ioc(3, 0x01, SZ)
};
const DRM_IOCTL_GET_CAP: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmGetCap>() as u64;
    ioc(3, 0x0c, SZ)
};
const DRM_IOCTL_SET_CLIENT_CAP: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmSetClientCap>() as u64;
    ioc(1, 0x0d, SZ)
};
const DRM_IOCTL_SET_MASTER: u64 = ioc(0, 0x1e, 0);
const DRM_IOCTL_DROP_MASTER: u64 = ioc(0, 0x1f, 0);
const DRM_IOCTL_MODE_GETRESOURCES: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeCardRes>() as u64;
    ioc(3, 0xa0, SZ)
};
const DRM_IOCTL_MODE_GETCRTC: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeCrtc>() as u64;
    ioc(3, 0xa1, SZ)
};
const DRM_IOCTL_MODE_SETCRTC: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeCrtc>() as u64;
    ioc(3, 0xa2, SZ)
};
const DRM_IOCTL_MODE_GETENCODER: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeGetEncoder>() as u64;
    ioc(3, 0xa6, SZ)
};
const DRM_IOCTL_MODE_GETCONNECTOR: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeGetConnector>() as u64;
    ioc(3, 0xa7, SZ)
};
const DRM_IOCTL_MODE_GETFB: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeFbCmd>() as u64;
    ioc(3, 0xad, SZ)
};
const DRM_IOCTL_MODE_ADDFB: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeFbCmd>() as u64;
    ioc(3, 0xae, SZ)
};
const DRM_IOCTL_MODE_RMFB: u64 = ioc(3, 0xaf, 4);
const DRM_IOCTL_MODE_PAGE_FLIP: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeCrtcPageFlip>() as u64;
    ioc(3, 0xb0, SZ)
};
const DRM_IOCTL_MODE_CREATE_DUMB: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeCreateDumb>() as u64;
    ioc(3, 0xb2, SZ)
};
const DRM_IOCTL_MODE_MAP_DUMB: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeMapDumb>() as u64;
    ioc(3, 0xb3, SZ)
};
const DRM_IOCTL_MODE_DESTROY_DUMB: u64 = ioc(3, 0xb4, 4);
const DRM_IOCTL_MODE_GETPLANERESOURCES: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeGetPlaneRes>() as u64;
    ioc(3, 0xb5, SZ)
};
const DRM_IOCTL_MODE_GETPLANE: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeGetPlane>() as u64;
    ioc(3, 0xb6, SZ)
};
const DRM_IOCTL_MODE_ADDFB2: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeFbCmd2>() as u64;
    ioc(3, 0xb8, SZ)
};
const DRM_IOCTL_MODE_GETFB2: u64 = {
    const SZ: u64 = core::mem::size_of::<DrmModeFbCmd2>() as u64;
    ioc(3, 0xce, SZ)
};

const DRM_CAP_DUMB_BUFFER: u64 = 0x1;
const DRM_CAP_TIMESTAMP_MONOTONIC: u64 = 0x6;
const DRM_CAP_ASYNC_PAGE_FLIP: u64 = 0x7;
const DRM_CAP_CURSOR_WIDTH: u64 = 0x8;
const DRM_CAP_CURSOR_HEIGHT: u64 = 0x9;
const DRM_CAP_DUMB_PREFERRED_DEPTH: u64 = 0x3;
const DRM_CAP_DUMB_PREFER_SHADOW: u64 = 0x4;
const DRM_CAP_CRTC_IN_VBLANK_EVENT: u64 = 0x12;
const DRM_CLIENT_CAP_STEREO_3D: u64 = 1;
const DRM_CLIENT_CAP_UNIVERSAL_PLANES: u64 = 2;
const DRM_MODE_FB_MODIFIERS: u32 = 1 << 1;
const DRM_FORMAT_MOD_LINEAR: u64 = 0;
const DRM_MODE_PAGE_FLIP_EVENT: u32 = 0x01;
const DRM_MODE_PAGE_FLIP_ASYNC: u32 = 0x02;
const DRM_MODE_PAGE_FLIP_TARGET: u32 = 0x04 | 0x08;
const DRM_EVENT_FLIP_COMPLETE: u32 = 0x02;
const DRM_MODE_CONNECTOR_VIRTUAL: u32 = 15;
const DRM_MODE_ENCODER_VIRTUAL: u32 = 5;
const DRM_MODE_CONNECTED: u32 = 1;
const DRM_MODE_TYPE_PREFERRED: u32 = 1 << 3;
const DRM_MODE_TYPE_DRIVER: u32 = 1 << 6;
const DRM_FORMAT_XRGB8888: u32 = 0x34325258;
const DRM_FORMAT_ARGB8888: u32 = 0x34325241;
const DRM_FORMAT_XBGR8888: u32 = 0x34324258;
const DRM_FORMAT_ABGR8888: u32 = 0x34324241;

pub const DRM_MAJOR: u32 = 226;

#[repr(C)]
#[derive(Clone, Copy)]
struct DrmVersion {
    major: i32,
    minor: i32,
    patch: i32,
    name_len: usize,
    name: u64,
    date_len: usize,
    date: u64,
    desc_len: usize,
    desc: u64,
}
const _: () = assert!(core::mem::size_of::<DrmVersion>() == 64);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmUnique {
    len: usize,
    ptr: u64,
}
const _: () = assert!(core::mem::size_of::<DrmUnique>() == 16);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmGetCap {
    cap: u64,
    value: u64,
}
const _: () = assert!(core::mem::size_of::<DrmGetCap>() == 16);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmSetClientCap {
    cap: u64,
    value: u64,
}
const _: () = assert!(core::mem::size_of::<DrmSetClientCap>() == 16);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeInfo {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    type_: u32,
    name: [u8; 32],
}
const _: () = assert!(core::mem::size_of::<DrmModeInfo>() == 68);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeCardRes {
    fb_ptr: u64,
    crtc_ptr: u64,
    conn_ptr: u64,
    enc_ptr: u64,
    n_fb: u32,
    n_crtc: u32,
    n_conn: u32,
    n_enc: u32,
    min_w: u32,
    max_w: u32,
    min_h: u32,
    max_h: u32,
}
const _: () = assert!(core::mem::size_of::<DrmModeCardRes>() == 64);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeCrtc {
    conns_ptr: u64,
    n_conns: u32,
    crtc_id: u32,
    fb_id: u32,
    x: u32,
    y: u32,
    gamma_size: u32,
    mode_valid: u32,
    mode: DrmModeInfo,
}
const _: () = assert!(core::mem::size_of::<DrmModeCrtc>() == 104);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeGetEncoder {
    encoder_id: u32,
    encoder_type: u32,
    crtc_id: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}
const _: () = assert!(core::mem::size_of::<DrmModeGetEncoder>() == 20);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeGetConnector {
    encoders_ptr: u64,
    modes_ptr: u64,
    props_ptr: u64,
    prop_values_ptr: u64,
    count_modes: u32,
    count_props: u32,
    count_encoders: u32,
    encoder_id: u32,
    connector_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    connection: u32,
    mm_width: u32,
    mm_height: u32,
    subpixel: u32,
    pad: u32,
}
const _: () = assert!(core::mem::size_of::<DrmModeGetConnector>() == 80);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeFbCmd {
    fb_id: u32,
    width: u32,
    height: u32,
    pitch: u32,
    bpp: u32,
    depth: u32,
    handle: u32,
}
const _: () = assert!(core::mem::size_of::<DrmModeFbCmd>() == 28);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeFbCmd2 {
    fb_id: u32,
    width: u32,
    height: u32,
    pixel_format: u32,
    flags: u32,
    handles: [u32; 4],
    pitches: [u32; 4],
    offsets: [u32; 4],
    modifier: [u64; 4],
}
const _: () = assert!(core::mem::size_of::<DrmModeFbCmd2>() == 104);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeCreateDumb {
    height: u32,
    width: u32,
    bpp: u32,
    flags: u32,
    handle: u32,
    pitch: u32,
    size: u64,
}
const _: () = assert!(core::mem::size_of::<DrmModeCreateDumb>() == 32);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeMapDumb {
    handle: u32,
    pad: u32,
    offset: u64,
}
const _: () = assert!(core::mem::size_of::<DrmModeMapDumb>() == 16);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeGetPlaneRes {
    plane_ptr: u64,
    count_planes: u32,
    pad: u32,
}
const _: () = assert!(core::mem::size_of::<DrmModeGetPlaneRes>() == 16);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeGetPlane {
    plane_id: u32,
    crtc_id: u32,
    fb_id: u32,
    possible_crtcs: u32,
    gamma_size: u32,
    count_format_types: u32,
    format_type_ptr: u64,
}
const _: () = assert!(core::mem::size_of::<DrmModeGetPlane>() == 32);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeCrtcPageFlip {
    crtc_id: u32,
    fb_id: u32,
    flags: u32,
    reserved: u32,
    user_data: u64,
}
const _: () = assert!(core::mem::size_of::<DrmModeCrtcPageFlip>() == 24);
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmEventVblank {
    type_: u32,
    length: u32,
    user_data: u64,
    tv_sec: u32,
    tv_usec: u32,
    sequence: u32,
    crtc_id: u32,
}
const _: () = assert!(core::mem::size_of::<DrmEventVblank>() == 32);

const CONNECTOR_ID: u32 = 1;
const ENCODER_ID: u32 = 2;
const CRTC_ID: u32 = 3;
const PLANE_ID: u32 = 4;
const MAX_DUMB: usize = 16;
const MAX_DUMB_PAGES: usize = 4096;
const MAX_DUMB_BYTES: u64 = (MAX_DUMB_PAGES as u64) * 4096;
const MAX_FB: usize = 32;
const MAX_FILES: usize = 64;
const MAX_EVENTS: usize = 8;

#[derive(Clone, Copy)]
struct DumbSlot {
    used: bool,
    dead: bool,
    handle: u32,
    refs: u32,
    width: u32,
    height: u32,
    pitch: u32,
    size: u64,
    npages: usize,
    frames: [u64; MAX_DUMB_PAGES],
    /* Owning DRM file: released when it closes (crash-safe). */
    creator: u32,
}
const EMPTY_DUMB: DumbSlot = DumbSlot {
    used: false,
    dead: false,
    handle: 0,
    refs: 0,
    width: 0,
    height: 0,
    pitch: 0,
    size: 0,
    npages: 0,
    frames: [0; MAX_DUMB_PAGES],
    creator: u32::MAX,
};
#[derive(Clone, Copy)]
struct FbSlot {
    used: bool,
    id: u32,
    width: u32,
    height: u32,
    pitch: u32,
    format: u32,
    dumb: usize,
    /* Owning DRM file: released when it closes (crash-safe). */
    creator: u32,
}
const EMPTY_FB: FbSlot = FbSlot {
    used: false,
    id: 0,
    width: 0,
    height: 0,
    pitch: 0,
    format: 0,
    dumb: 0,
    creator: u32::MAX,
};
#[derive(Clone, Copy)]
struct DrmFile {
    used: bool,
    pid: u32,
    master: bool,
    stereo: bool,
    universal: bool,
    ev_head: usize,
    ev_len: usize,
    ev: [[u8; 32]; MAX_EVENTS],
}
const EMPTY_FILE: DrmFile = DrmFile {
    used: false,
    pid: 0,
    master: false,
    stereo: false,
    universal: false,
    ev_head: 0,
    ev_len: 0,
    ev: [[0; 32]; MAX_EVENTS],
};
struct DrmState {
    master: Option<u32>,
    active_fb: u32,
    crtc_x: u32,
    crtc_y: u32,
    mode_valid: bool,
    encoder_on: bool,
    seq: u32,
    next_id: u32,
    dumb: [DumbSlot; MAX_DUMB],
    fbs: [FbSlot; MAX_FB],
    files: [DrmFile; MAX_FILES],
}
static STATE: SpinLock<DrmState> = SpinLock::new(DrmState {
    master: None,
    active_fb: 0,
    crtc_x: 0,
    crtc_y: 0,
    mode_valid: false,
    encoder_on: false,
    seq: 0,
    next_id: 16,
    dumb: [EMPTY_DUMB; MAX_DUMB],
    fbs: [EMPTY_FB; MAX_FB],
    files: [EMPTY_FILE; MAX_FILES],
});

fn read_struct<const N: usize>(arg: u64) -> Result<[u8; N], i64> {
    let mut b = [0u8; N];
    crate::usercopy::copy_from_user(&mut b, arg as usize).map_err(|_| errno::EFAULT)?;
    Ok(b)
}
fn write_struct(arg: u64, bytes: &[u8]) -> Result<(), i64> {
    crate::usercopy::copy_to_user(arg as usize, bytes).map_err(|_| errno::EFAULT)
}
fn get_u32(b: &[u8], off: usize) -> u32 {
    u32::from_ne_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}
fn get_u64(b: &[u8], off: usize) -> u64 {
    u64::from_ne_bytes([
        b[off],
        b[off + 1],
        b[off + 2],
        b[off + 3],
        b[off + 4],
        b[off + 5],
        b[off + 6],
        b[off + 7],
    ])
}
fn put_u32(b: &mut [u8], off: usize, v: u32) {
    b[off..off + 4].copy_from_slice(&v.to_ne_bytes())
}
fn put_u64(b: &mut [u8], off: usize, v: u64) {
    b[off..off + 8].copy_from_slice(&v.to_ne_bytes())
}

fn gop_geometry() -> Option<(u64, u64, u32, u32, u32, u32)> {
    crate::fb::geometry()
}
fn native_format(gop_format: u32) -> u32 {
    if gop_format == 1 {
        DRM_FORMAT_XBGR8888
    } else {
        DRM_FORMAT_XRGB8888
    }
}
fn format_bpp(format: u32) -> Option<u32> {
    match format {
        DRM_FORMAT_XRGB8888 | DRM_FORMAT_ARGB8888 | DRM_FORMAT_XBGR8888 | DRM_FORMAT_ABGR8888 => {
            Some(32)
        }
        _ => None,
    }
}
fn plane_formats(gop_format: u32, out: &mut [u32; 4]) -> usize {
    out[0] = DRM_FORMAT_XRGB8888;
    out[1] = DRM_FORMAT_ARGB8888;
    if gop_format == 1 {
        out[2] = DRM_FORMAT_XBGR8888;
        out[3] = DRM_FORMAT_ABGR8888;
        4
    } else {
        2
    }
}
fn mode_for_gop(w: u32, h: u32) -> DrmModeInfo {
    let hsync_start = w.saturating_add(16);
    let hsync_end = hsync_start.saturating_add(32);
    let htotal = hsync_end.saturating_add(64);
    let vsync_start = h.saturating_add(8);
    let vsync_end = vsync_start.saturating_add(8);
    let vtotal = vsync_end.saturating_add(16);
    let clock = htotal as u64 * vtotal as u64 * 60 / 1000;
    let mut name = [0u8; 32];
    let mut tmp = [0u8; 32];
    let mut n = 0usize;
    let mut v = w as u64;
    let mut digits = [0u8; 10];
    let mut nd = 0usize;
    if v == 0 {
        digits[0] = b'0';
        nd = 1;
    }
    while v > 0 && nd < digits.len() {
        digits[nd] = b'0' + (v % 10) as u8;
        nd += 1;
        v /= 10;
    }
    while nd > 0 && n < tmp.len() {
        nd -= 1;
        tmp[n] = digits[nd];
        n += 1;
    }
    if n < tmp.len() {
        tmp[n] = b'x';
        n += 1;
    }
    let mut v = h as u64;
    let mut digits = [0u8; 10];
    let mut nd = 0usize;
    if v == 0 {
        digits[0] = b'0';
        nd = 1;
    }
    while v > 0 && nd < digits.len() {
        digits[nd] = b'0' + (v % 10) as u8;
        nd += 1;
        v /= 10;
    }
    while nd > 0 && n < tmp.len() {
        nd -= 1;
        tmp[n] = digits[nd];
        n += 1;
    }
    name[..n].copy_from_slice(&tmp[..n]);
    DrmModeInfo {
        clock: clock as u32,
        hdisplay: w as u16,
        hsync_start: hsync_start as u16,
        hsync_end: hsync_end as u16,
        htotal: htotal as u16,
        hskew: 0,
        vdisplay: h as u16,
        vsync_start: vsync_start as u16,
        vsync_end: vsync_end as u16,
        vtotal: vtotal as u16,
        vscan: 0,
        vrefresh: 60,
        flags: 0,
        type_: DRM_MODE_TYPE_PREFERRED | DRM_MODE_TYPE_DRIVER,
        name,
    }
}
fn mode_bytes(m: &DrmModeInfo) -> [u8; 68] {
    let mut b = [0u8; 68];
    put_u32(&mut b, 0, m.clock);
    let put16 = |b: &mut [u8], off: usize, v: u16| {
        b[off..off + 2].copy_from_slice(&v.to_ne_bytes())
    };
    put16(&mut b, 4, m.hdisplay);
    put16(&mut b, 6, m.hsync_start);
    put16(&mut b, 8, m.hsync_end);
    put16(&mut b, 10, m.htotal);
    put16(&mut b, 12, m.hskew);
    put16(&mut b, 14, m.vdisplay);
    put16(&mut b, 16, m.vsync_start);
    put16(&mut b, 18, m.vsync_end);
    put16(&mut b, 20, m.vtotal);
    put16(&mut b, 22, m.vscan);
    put_u32(&mut b, 24, m.vrefresh);
    put_u32(&mut b, 28, m.flags);
    put_u32(&mut b, 32, m.type_);
    b[36..68].copy_from_slice(&m.name);
    b
}
fn mode_from_bytes(b: &[u8]) -> Option<DrmModeInfo> {
    if b.len() < 68 {
        return None;
    }
    let g16 = |off: usize| u16::from_ne_bytes([b[off], b[off + 1]]);
    let mut name = [0u8; 32];
    name.copy_from_slice(&b[36..68]);
    Some(DrmModeInfo {
        clock: get_u32(b, 0),
        hdisplay: g16(4),
        hsync_start: g16(6),
        hsync_end: g16(8),
        htotal: g16(10),
        hskew: g16(12),
        vdisplay: g16(14),
        vsync_start: g16(16),
        vsync_end: g16(18),
        vtotal: g16(20),
        vscan: g16(22),
        vrefresh: get_u32(b, 24),
        flags: get_u32(b, 28),
        type_: get_u32(b, 32),
        name,
    })
}

fn alloc_file_locked(st: &mut DrmState, pid: u32) -> Result<u32, i64> {
    let idx = st
        .files
        .iter()
        .position(|f| !f.used)
        .ok_or(errno::EMFILE)?;
    st.files[idx] = DrmFile {
        used: true,
        pid,
        master: false,
        stereo: false,
        universal: false,
        ev_head: 0,
        ev_len: 0,
        ev: [[0; 32]; MAX_EVENTS],
    };
    Ok(idx as u32)
}
pub fn open_kind() -> Result<crate::fd::OpenKind, i64> {
    let pid = crate::task::current_pid();
    let mut st = STATE.lock();
    let id = alloc_file_locked(&mut st, pid)?;
    if st.master.is_none() {
        st.master = Some(id);
        st.files[id as usize].master = true;
    }
    Ok(crate::fd::OpenKind::Drm(id))
}
pub fn close_file(id: u32) {
    let mut st = STATE.lock();
    if (id as usize) >= MAX_FILES || !st.files[id as usize].used {
        return;
    }
    st.files[id as usize].used = false;
    st.files[id as usize].ev_len = 0;
    if st.master == Some(id) {
        st.master = st.files.iter().position(|f| f.used).map(|i| i as u32);
        for i in 0..MAX_FILES {
            st.files[i].master = Some(i as u32) == st.master;
        }
    }
    /* A crashing client never calls DESTROY_DUMB/RMFB: release every
       framebuffer and dumb buffer owned by this file now, or their
       frames and slots leak permanently. Shared objects survive via
       refcounts (drop at zero) until their other owners close. */
    for i in 0..MAX_FB {
        if st.fbs[i].used && st.fbs[i].creator == id {
            st.fbs[i].used = false;
            if st.active_fb == st.fbs[i].id {
                st.active_fb = 0;
            }
            let dumb = st.fbs[i].dumb;
            drop_dumb_ref(&mut st, dumb);
        }
    }
    for i in 0..MAX_DUMB {
        if st.dumb[i].used && !st.dumb[i].dead && st.dumb[i].creator == id {
            st.dumb[i].dead = true;
            drop_dumb_ref(&mut st, i);
        }
    }
}
pub fn is_master(id: u32) -> bool {
    let st = STATE.lock();
    (id as usize) < MAX_FILES && st.files[id as usize].used && st.files[id as usize].master
}
pub fn has_event(id: u32) -> bool {
    let st = STATE.lock();
    (id as usize) < MAX_FILES && st.files[id as usize].used && st.files[id as usize].ev_len > 0
}
pub fn read_event(id: u32, dst: &mut [u8]) -> Result<usize, i64> {
    let mut st = STATE.lock();
    if (id as usize) >= MAX_FILES || !st.files[id as usize].used {
        return Err(errno::EBADF);
    }
    let f = &mut st.files[id as usize];
    if f.ev_len == 0 {
        return Ok(0);
    }
    let mut done = 0usize;
    while f.ev_len > 0 && done + 32 <= dst.len() {
        let slot = f.ev_head;
        dst[done..done + 32].copy_from_slice(&f.ev[slot]);
        done += 32;
        f.ev_head = (f.ev_head + 1) % MAX_EVENTS;
        f.ev_len -= 1;
    }
    Ok(done)
}
fn queue_flip_event(st: &mut DrmState, user_data: u64) {
    let now = crate::time::monotonic_ns();
    let mut ev = [0u8; 32];
    put_u32(&mut ev, 0, DRM_EVENT_FLIP_COMPLETE);
    put_u32(&mut ev, 4, 32);
    put_u64(&mut ev, 8, user_data);
    put_u32(&mut ev, 16, (now / 1_000_000_000) as u32);
    put_u32(&mut ev, 20, ((now / 1_000) % 1_000_000) as u32);
    put_u32(&mut ev, 24, st.seq);
    put_u32(&mut ev, 28, CRTC_ID);
    for i in 0..MAX_FILES {
        if !st.files[i].used {
            continue;
        }
        let f = &mut st.files[i];
        if f.ev_len >= MAX_EVENTS {
            continue;
        }
        let slot = (f.ev_head + f.ev_len) % MAX_EVENTS;
        f.ev[slot] = ev;
        f.ev_len += 1;
    }
}
fn find_dumb(st: &DrmState, handle: u32) -> Option<usize> {
    st.dumb
        .iter()
        .position(|d| d.used && !d.dead && d.handle == handle)
}
fn find_fb(st: &DrmState, id: u32) -> Option<usize> {
    st.fbs.iter().position(|f| f.used && f.id == id)
}
fn free_dumb_frames(d: &mut DumbSlot) {
    for i in 0..d.npages {
        if d.frames[i] != 0 {
            let _ = crate::memory::release_frame(d.frames[i]);
            d.frames[i] = 0;
        }
    }
    d.npages = 0;
    d.size = 0;
}
fn drop_dumb_ref(st: &mut DrmState, idx: usize) {
    if st.dumb[idx].refs > 0 {
        st.dumb[idx].refs -= 1;
    }
    if st.dumb[idx].refs == 0 {
        free_dumb_frames(&mut st.dumb[idx]);
        st.dumb[idx].used = false;
        st.dumb[idx].dead = false;
    }
}
fn blit_to_gop(fb: &FbSlot, dumb: &DumbSlot, gop: (u64, u64, u32, u32, u32, u32)) {

    let (base, size, gw, gh, gstride, gfmt) = gop;
    if base == 0 {
        return;
    }
    let st = STATE.lock();
    let ox = st.crtc_x as usize;
    let oy = st.crtc_y as usize;
    drop(st);
    let copy_w = core::cmp::min(fb.width as usize, gw as usize);
    let copy_h = core::cmp::min(fb.height as usize, gh as usize);
    let src_pitch = dumb.pitch as usize;
    let dst_pitch = gstride as usize * 4;
    let same = (gfmt == 1 && (fb.format == DRM_FORMAT_XBGR8888 || fb.format == DRM_FORMAT_ABGR8888))
        || (gfmt != 1 && (fb.format == DRM_FORMAT_XRGB8888 || fb.format == DRM_FORMAT_ARGB8888));
    for row in 0..copy_h {
        let dy = oy + row;
        if dy >= gh as usize {
            break;
        }
        if (row as u64) * src_pitch as u64 >= dumb.size {
            break;
        }
        for col in 0..copy_w {
            let dx = ox + col;
            if dx >= gw as usize {
                break;
            }
            let s_off = row * src_pitch + col * 4;
            let s_page = s_off / 4096;
            let s_in = s_off % 4096;
            if s_page >= dumb.npages {
                break;
            }
            let sva = crate::arch::x86_64::phys::phys_to_virt(dumb.frames[s_page]) + s_in as u64;
            let px = unsafe { core::ptr::read_volatile(sva as *const u32) };
            let out = if same {
                px
            } else {
                let r = (px >> 16) & 0xff;
                let b = px & 0xff;
                (px & 0xff00ff00) | (b << 16) | r
            };
            let d_off = dy * dst_pitch + dx * 4;
            if (d_off as u64) + 4 > size {
                break;
            }
            unsafe {
                core::ptr::write_volatile((base + d_off as u64) as *mut u32, out);
            }
        }
    }
}

fn err<T>(e: i64) -> Result<T, i64> {
    Err(e)
}

fn do_version(arg: u64) -> Result<(), i64> {
    let b = read_struct::<64>(arg)?;
    let name_len = get_u64(&b, 16) as usize;
    let name_ptr = get_u64(&b, 24);
    let date_len = get_u64(&b, 32) as usize;
    let date_ptr = get_u64(&b, 40);
    let desc_len = get_u64(&b, 48) as usize;
    let desc_ptr = get_u64(&b, 56);
    let name = b"slop";
    let date = b"20261130";
    let desc = b"Slop GOP software display";
    if name_ptr != 0 && name_len > 0 {
        let n = core::cmp::min(name_len, name.len());
        write_struct(name_ptr, &name[..n])?;
    }
    if date_ptr != 0 && date_len > 0 {
        let n = core::cmp::min(date_len, date.len());
        write_struct(date_ptr, &date[..n])?;
    }
    if desc_ptr != 0 && desc_len > 0 {
        let n = core::cmp::min(desc_len, desc.len());
        write_struct(desc_ptr, &desc[..n])?;
    }
    let mut out = [0u8; 64];
    put_u32(&mut out, 0, 1);
    put_u32(&mut out, 4, 0);
    put_u32(&mut out, 8, 0);
    put_u64(&mut out, 16, name_len as u64);
    put_u64(&mut out, 24, name_ptr);
    put_u64(&mut out, 32, date_len as u64);
    put_u64(&mut out, 40, date_ptr);
    put_u64(&mut out, 48, desc_len as u64);
    put_u64(&mut out, 56, desc_ptr);
    write_struct(arg, &out)
}
fn do_get_unique(arg: u64) -> Result<(), i64> {
    let b = read_struct::<16>(arg)?;
    let len = get_u64(&b, 0) as usize;
    let ptr = get_u64(&b, 8);
    let id = b"platform:slop-gop";
    if ptr != 0 && len > 0 {
        let n = core::cmp::min(len, id.len());
        write_struct(ptr, &id[..n])?;
    }
    let mut out = [0u8; 16];
    put_u64(&mut out, 0, len as u64);
    put_u64(&mut out, 8, ptr);
    write_struct(arg, &out)
}
fn do_get_cap(arg: u64) -> Result<(), i64> {
    let b = read_struct::<16>(arg)?;
    let cap = get_u64(&b, 0);
    let v = match cap {
        DRM_CAP_DUMB_BUFFER => 1,
        DRM_CAP_DUMB_PREFERRED_DEPTH => 32,
        DRM_CAP_DUMB_PREFER_SHADOW => 1,
        DRM_CAP_TIMESTAMP_MONOTONIC => 1,
        DRM_CAP_ASYNC_PAGE_FLIP => 0,
        DRM_CAP_CURSOR_WIDTH | DRM_CAP_CURSOR_HEIGHT => 0,
        DRM_CAP_CRTC_IN_VBLANK_EVENT => 1,
        _ => return err(errno::EINVAL),
    };
    let mut out = [0u8; 16];
    put_u64(&mut out, 0, cap);
    put_u64(&mut out, 8, v);
    write_struct(arg, &out)
}
fn do_set_client_cap(id: u32, arg: u64) -> Result<(), i64> {
    let b = read_struct::<16>(arg)?;
    let cap = get_u64(&b, 0);
    let val = get_u64(&b, 8);
    if val > 1 {
        return err(errno::EINVAL);
    }
    let mut st = STATE.lock();
    if (id as usize) >= MAX_FILES || !st.files[id as usize].used {
        return err(errno::EBADF);
    }
    match cap {
        DRM_CLIENT_CAP_STEREO_3D => st.files[id as usize].stereo = val == 1,
        DRM_CLIENT_CAP_UNIVERSAL_PLANES => st.files[id as usize].universal = val == 1,
        _ => return err(errno::EINVAL),
    }
    Ok(())
}
fn do_get_resources(arg: u64) -> Result<(), i64> {
    let b = read_struct::<64>(arg)?;
    let st = STATE.lock();
    let nfbs = st.fbs.iter().filter(|f| f.used).count() as u32;
    if get_u64(&b, 0) != 0 && get_u32(&b, 32) > 0 {
        let mut ids = [0u32; MAX_FB];
        let mut n = 0usize;
        for f in st.fbs.iter() {
            if f.used && n < ids.len() {
                ids[n] = f.id;
                n += 1;
            }
        }
        let want = core::cmp::min(get_u32(&b, 32) as usize, n);
        let mut tmp = [0u8; MAX_FB * 4];
        for i in 0..want {
            put_u32(&mut tmp, i * 4, ids[i]);
        }
        write_struct(get_u64(&b, 0), &tmp[..want * 4])?;
    }
    if get_u64(&b, 8) != 0 && get_u32(&b, 36) > 0 {
        let mut tmp = [0u8; 4];
        put_u32(&mut tmp, 0, CRTC_ID);
        write_struct(get_u64(&b, 8), &tmp)?;
    }
    if get_u64(&b, 16) != 0 && get_u32(&b, 40) > 0 {
        let mut tmp = [0u8; 4];
        put_u32(&mut tmp, 0, CONNECTOR_ID);
        write_struct(get_u64(&b, 16), &tmp)?;
    }
    if get_u64(&b, 24) != 0 && get_u32(&b, 44) > 0 {
        let mut tmp = [0u8; 4];
        put_u32(&mut tmp, 0, ENCODER_ID);
        write_struct(get_u64(&b, 24), &tmp)?;
    }
    drop(st);
    let (w, h) = match gop_geometry() {
        Some((_, _, w, h, _, _)) => (w, h),
        None => (0, 0),
    };
    let mut out = [0u8; 64];
    put_u64(&mut out, 0, get_u64(&b, 0));
    put_u64(&mut out, 8, get_u64(&b, 8));
    put_u64(&mut out, 16, get_u64(&b, 16));
    put_u64(&mut out, 24, get_u64(&b, 24));
    put_u32(&mut out, 32, nfbs);
    put_u32(&mut out, 36, 1);
    put_u32(&mut out, 40, 1);
    put_u32(&mut out, 44, 1);
    put_u32(&mut out, 48, 0);
    put_u32(&mut out, 52, w);
    put_u32(&mut out, 56, 0);
    put_u32(&mut out, 60, h);
    write_struct(arg, &out)
}
fn do_get_connector(arg: u64) -> Result<(), i64> {
    let b = read_struct::<80>(arg)?;
    if get_u32(&b, 48) != CONNECTOR_ID {
        return err(errno::EINVAL);
    }
    let want_modes = get_u32(&b, 32) as usize;
    let modes_ptr = get_u64(&b, 8);
    let want_enc = get_u32(&b, 40) as usize;
    let enc_ptr = get_u64(&b, 0);
    let (gw, gh) = match gop_geometry() {
        Some((_, _, w, h, _, _)) => (w, h),
        None => return err(errno::ENODEV),
    };
    if modes_ptr != 0 && want_modes > 0 {
        let m = mode_for_gop(gw, gh);
        let mb = mode_bytes(&m);
        write_struct(modes_ptr, &mb[..core::cmp::min(want_modes, 1) * 68])?;
    }
    if enc_ptr != 0 && want_enc > 0 {
        let mut tmp = [0u8; 4];
        put_u32(&mut tmp, 0, ENCODER_ID);
        write_struct(enc_ptr, &tmp)?;
    }
    let mm_w = gw * 254 / 960;
    let mm_h = gh * 254 / 960;
    let mut out = [0u8; 80];
    put_u64(&mut out, 0, enc_ptr);
    put_u64(&mut out, 8, modes_ptr);
    put_u64(&mut out, 16, get_u64(&b, 16));
    put_u64(&mut out, 24, get_u64(&b, 24));
    put_u32(&mut out, 32, 1);
    put_u32(&mut out, 36, 0);
    put_u32(&mut out, 40, 1);
    put_u32(&mut out, 44, ENCODER_ID);
    put_u32(&mut out, 48, CONNECTOR_ID);
    put_u32(&mut out, 52, DRM_MODE_CONNECTOR_VIRTUAL);
    put_u32(&mut out, 56, 0);
    put_u32(&mut out, 60, DRM_MODE_CONNECTED);
    put_u32(&mut out, 64, mm_w);
    put_u32(&mut out, 68, mm_h);
    put_u32(&mut out, 72, 0);
    put_u32(&mut out, 76, 0);
    write_struct(arg, &out)
}
fn do_get_crtc(arg: u64) -> Result<(), i64> {
    let b = read_struct::<104>(arg)?;
    if get_u32(&b, 12) != CRTC_ID {
        return err(errno::EINVAL);
    }
    let st = STATE.lock();
    let fb = st.active_fb;
    let x = st.crtc_x;
    let y = st.crtc_y;
    let valid = st.mode_valid;
    drop(st);
    let (gw, gh) = match gop_geometry() {
        Some((_, _, w, h, _, _)) => (w, h),
        None => return err(errno::ENODEV),
    };
    let mut out = [0u8; 104];
    put_u64(&mut out, 0, get_u64(&b, 0));
    put_u32(&mut out, 8, get_u32(&b, 8));
    put_u32(&mut out, 12, CRTC_ID);
    put_u32(&mut out, 16, fb);
    put_u32(&mut out, 20, x);
    put_u32(&mut out, 24, y);
    put_u32(&mut out, 28, 0);
    put_u32(&mut out, 32, if valid { 1 } else { 0 });
    if valid {
        let m = mode_for_gop(gw, gh);
        let mb = mode_bytes(&m);
        out[36..104].copy_from_slice(&mb[..68]);
    }
    write_struct(arg, &out)
}
fn do_set_crtc(id: u32, arg: u64) -> Result<(), i64> {
    if !is_master(id) {
        return err(errno::EACCES);
    }
    let b = read_struct::<104>(arg)?;
    if get_u32(&b, 12) != CRTC_ID {
        return err(errno::EINVAL);
    }
    let fb_id = get_u32(&b, 16);
    let x = get_u32(&b, 20);
    let y = get_u32(&b, 24);
    let mode_valid = get_u32(&b, 32);
    let mode = mode_from_bytes(&b[36..104]).ok_or(errno::EINVAL)?;
    let gop = gop_geometry().ok_or(errno::ENODEV)?;
    if fb_id != 0 {
        let st = STATE.lock();
        if find_fb(&st, fb_id).is_none() {
            return err(errno::EINVAL);
        }
        drop(st);
        if mode_valid != 0
            && (mode.hdisplay as u32 != gop.2 || mode.vdisplay as u32 != gop.3)
        {
            return err(errno::EINVAL);
        }
    }
    {
        let mut st = STATE.lock();
        st.active_fb = fb_id;
        st.crtc_x = x;
        st.crtc_y = y;
        if mode_valid != 0 {
            st.mode_valid = true;
        }
        if fb_id != 0 {
            st.encoder_on = true;
        } else {
            st.encoder_on = false;
        }
    }
    if fb_id != 0 {
        present_active_fb()?;
    }
    Ok(())
}
fn present_active_fb() -> Result<(), i64> {
    let gop = gop_geometry().ok_or(errno::ENODEV)?;
    let (fb, dumb) = {
        let st = STATE.lock();
        let fi = match find_fb(&st, st.active_fb) {
            Some(i) => i,
            None => return err(errno::EINVAL),
        };
        (st.fbs[fi], st.dumb[st.fbs[fi].dumb])
    };
    if !dumb.used {
        return err(errno::EINVAL);
    }
    blit_to_gop(&fb, &dumb, gop);
    Ok(())
}
fn do_get_encoder(arg: u64) -> Result<(), i64> {
    let b = read_struct::<20>(arg)?;
    if get_u32(&b, 0) != ENCODER_ID {
        return err(errno::EINVAL);
    }
    let st = STATE.lock();
    let crtc = if st.encoder_on { CRTC_ID } else { 0 };
    drop(st);
    let mut out = [0u8; 20];
    put_u32(&mut out, 0, ENCODER_ID);
    put_u32(&mut out, 4, DRM_MODE_ENCODER_VIRTUAL);
    put_u32(&mut out, 8, crtc);
    put_u32(&mut out, 12, 1);
    put_u32(&mut out, 16, 0);
    write_struct(arg, &out)
}
fn do_get_plane_res(arg: u64) -> Result<(), i64> {
    let b = read_struct::<16>(arg)?;
    if get_u64(&b, 0) != 0 && get_u32(&b, 8) > 0 {
        let mut tmp = [0u8; 4];
        put_u32(&mut tmp, 0, PLANE_ID);
        write_struct(get_u64(&b, 0), &tmp)?;
    }
    let mut out = [0u8; 16];
    put_u64(&mut out, 0, get_u64(&b, 0));
    put_u32(&mut out, 8, 1);
    put_u32(&mut out, 12, 0);
    write_struct(arg, &out)
}
fn do_get_plane(arg: u64) -> Result<(), i64> {
    let b = read_struct::<32>(arg)?;
    if get_u32(&b, 0) != PLANE_ID {
        return err(errno::EINVAL);
    }
    let st = STATE.lock();
    let crtc = if st.encoder_on { CRTC_ID } else { 0 };
    let fb = st.active_fb;
    drop(st);
    let gop_format = gop_geometry().map(|g| g.5).unwrap_or(0);
    let mut fmts = [0u32; 4];
    let nfmt = plane_formats(gop_format, &mut fmts);
    let want = get_u32(&b, 20) as usize;
    let ptr = get_u64(&b, 24);
    if ptr != 0 && want > 0 {
        let n = core::cmp::min(want, nfmt);
        let mut tmp = [0u8; 16];
        for i in 0..n {
            put_u32(&mut tmp, i * 4, fmts[i]);
        }
        write_struct(ptr, &tmp[..n * 4])?;
    }
    let mut out = [0u8; 32];
    put_u32(&mut out, 0, PLANE_ID);
    put_u32(&mut out, 4, crtc);
    put_u32(&mut out, 8, fb);
    put_u32(&mut out, 12, 1);
    put_u32(&mut out, 16, 0);
    put_u32(&mut out, 20, nfmt as u32);
    put_u64(&mut out, 24, ptr);
    write_struct(arg, &out)
}
fn alloc_dumb_locked(
    st: &mut DrmState,
    width: u32,
    height: u32,
    bpp: u32,
    creator: u32,
) -> Result<(u32, u32, u64), i64> {
    if bpp != 32 {
        return err(errno::EINVAL);
    }
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return err(errno::EINVAL);
    }
    let pitch = width
        .checked_mul(4)
        .and_then(|p| p.checked_add(63))
        .map(|p| p & !63)
        .ok_or(errno::EINVAL)?;
    let size = (pitch as u64).checked_mul(height as u64).ok_or(errno::EINVAL)?;
    if size == 0 || size > MAX_DUMB_BYTES {
        return err(errno::EINVAL);
    }
    let npages = (size as usize + 4095) / 4096;
    let idx = st.dumb.iter().position(|d| !d.used).ok_or(errno::ENOMEM)?;
    let handle = st.next_id;
    st.next_id = st.next_id.wrapping_add(1).max(16);
    let mut frames = [0u64; MAX_DUMB_PAGES];
    for i in 0..npages {
        let pa = crate::memory::alloc_frame().ok_or(errno::ENOMEM)?;
        unsafe {
            core::ptr::write_bytes(
                crate::arch::x86_64::phys::phys_to_virt(pa) as *mut u8,
                0,
                4096,
            );
        }
        frames[i] = pa;
    }
    st.dumb[idx] = DumbSlot {
        used: true,
        dead: false,
        handle,
        refs: 1,
        width,
        height,
        pitch,
        size,
        npages,
        frames,
        creator,
    };
    Ok((handle, pitch, size))
}
fn do_create_dumb(id: u32, arg: u64) -> Result<(), i64> {
    let b = read_struct::<32>(arg)?;
    let height = get_u32(&b, 0);
    let width = get_u32(&b, 4);
    let bpp = get_u32(&b, 8);
    let flags = get_u32(&b, 12);
    if flags != 0 {
        return err(errno::EINVAL);
    }
    let mut st = STATE.lock();
    let (handle, pitch, size) = alloc_dumb_locked(&mut st, width, height, bpp, id)?;
    drop(st);
    let mut out = [0u8; 32];
    put_u32(&mut out, 0, height);
    put_u32(&mut out, 4, width);
    put_u32(&mut out, 8, bpp);
    put_u32(&mut out, 12, 0);
    put_u32(&mut out, 16, handle);
    put_u32(&mut out, 20, pitch);
    put_u64(&mut out, 24, size);
    write_struct(arg, &out)
}
const DRM_MMAP_BASE: u64 = 0x6000_0000_0000;
const DRM_MMAP_STRIDE: u64 = 0x1000_0000;
fn dumb_mmap_offset(slot: usize) -> u64 {
    DRM_MMAP_BASE + slot as u64 * DRM_MMAP_STRIDE
}
fn do_map_dumb(arg: u64) -> Result<(), i64> {
    let b = read_struct::<16>(arg)?;
    let st = STATE.lock();
    let idx = match find_dumb(&st, get_u32(&b, 0)) {
        Some(i) => i,
        None => return err(errno::EINVAL),
    };
    let off = dumb_mmap_offset(idx);
    drop(st);
    let mut out = [0u8; 16];
    put_u32(&mut out, 0, get_u32(&b, 0));
    put_u32(&mut out, 4, 0);
    put_u64(&mut out, 8, off);
    write_struct(arg, &out)
}
fn do_destroy_dumb(arg: u64) -> Result<(), i64> {
    let mut handle = [0u8; 4];
    crate::usercopy::copy_from_user(&mut handle, arg as usize).map_err(|_| errno::EFAULT)?;
    let handle = u32::from_ne_bytes(handle);
    let mut st = STATE.lock();
    let idx = match find_dumb(&st, handle) {
        Some(i) => i,
        None => return err(errno::EINVAL),
    };
    st.dumb[idx].dead = true;
    drop_dumb_ref(&mut st, idx);
    Ok(())
}
fn check_fb_args(
    width: u32,
    height: u32,
    pitch: u32,
    format: u32,
    handle: u32,
    offset: u32,
) -> Result<usize, i64> {
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return err(errno::EINVAL);
    }
    let bpp = format_bpp(format).ok_or(errno::EINVAL)?;
    if (pitch as u64) < width as u64 * (bpp as u64) / 8 {
        return err(errno::EINVAL);
    }
    if offset != 0 {
        return err(errno::EINVAL);
    }
    let st = STATE.lock();
    let idx = match find_dumb(&st, handle) {
        Some(i) => i,
        None => return err(errno::EINVAL),
    };
    let need = (pitch as u64)
        .checked_mul(height as u64)
        .ok_or(errno::EINVAL)?;
    if need > st.dumb[idx].size {
        return err(errno::EINVAL);
    }
    Ok(idx)
}
fn register_fb(width: u32, height: u32, pitch: u32, format: u32, dumb: usize, creator: u32) -> Result<u32, i64> {
    let mut st = STATE.lock();
    let slot = st.fbs.iter().position(|f| !f.used).ok_or(errno::ENOMEM)?;
    let id = st.next_id;
    st.next_id = st.next_id.wrapping_add(1).max(16);
    st.fbs[slot] = FbSlot {
        used: true,
        id,
        width,
        height,
        pitch,
        format,
        dumb,
        creator,
    };
    st.dumb[dumb].refs = st.dumb[dumb].refs.saturating_add(1);
    Ok(id)
}
fn do_add_fb(id: u32, arg: u64) -> Result<(), i64> {
    let b = read_struct::<28>(arg)?;
    let width = get_u32(&b, 4);
    let height = get_u32(&b, 8);
    let pitch = get_u32(&b, 12);
    let bpp = get_u32(&b, 16);
    let depth = get_u32(&b, 20);
    let handle = get_u32(&b, 24);
    if bpp != 32 || depth != 24 {
        return err(errno::EINVAL);
    }
    let dumb = check_fb_args(width, height, pitch, DRM_FORMAT_XRGB8888, handle, 0)?;
    let fbid = register_fb(width, height, pitch, DRM_FORMAT_XRGB8888, dumb, id)?;
    let mut out = [0u8; 28];
    out.copy_from_slice(&b);
    put_u32(&mut out, 0, fbid);
    write_struct(arg, &out)
}
fn do_add_fb2(id: u32, arg: u64) -> Result<(), i64> {
    let b = read_struct::<104>(arg)?;
    let width = get_u32(&b, 4);
    let height = get_u32(&b, 8);
    let format = get_u32(&b, 12);
    let flags = get_u32(&b, 16);
    if flags & !DRM_MODE_FB_MODIFIERS != 0 {
        return err(errno::EINVAL);
    }
    if flags & DRM_MODE_FB_MODIFIERS != 0 {
        for i in 0..4 {
            if get_u64(&b, 68 + i * 8) != DRM_FORMAT_MOD_LINEAR {
                return err(errno::EINVAL);
            }
        }
    }
    let handle = get_u32(&b, 20);
    let pitch = get_u32(&b, 36);
    let offset = get_u32(&b, 52);
    for i in 1..4 {
        if get_u32(&b, 20 + i * 4) != 0 || get_u32(&b, 36 + i * 4) != 0 || get_u32(&b, 52 + i * 4) != 0
        {
            return err(errno::EINVAL);
        }
    }
    let dumb = check_fb_args(width, height, pitch, format, handle, offset)?;
    let fbid = register_fb(width, height, pitch, format, dumb, id)?;
    let mut out = [0u8; 104];
    out.copy_from_slice(&b);
    put_u32(&mut out, 0, fbid);
    write_struct(arg, &out)
}
fn do_get_fb(arg: u64, get2: bool) -> Result<(), i64> {
    if get2 {
        let b = read_struct::<104>(arg)?;
        let st = STATE.lock();
        let fi = match find_fb(&st, get_u32(&b, 0)) {
            Some(i) => i,
            None => return err(errno::EINVAL),
        };
        let f = st.fbs[fi];
        let handle = st.dumb[f.dumb].handle;
        drop(st);
        let mut out = [0u8; 104];
        out.copy_from_slice(&b);
        put_u32(&mut out, 4, f.width);
        put_u32(&mut out, 8, f.height);
        put_u32(&mut out, 12, f.format);
        put_u32(&mut out, 16, 0);
        for i in 0..4 {
            put_u32(&mut out, 20 + i * 4, if i == 0 { handle } else { 0 });
            put_u32(&mut out, 36 + i * 4, if i == 0 { f.pitch } else { 0 });
            put_u32(&mut out, 52 + i * 4, 0);
            put_u64(&mut out, 68 + i * 8, DRM_FORMAT_MOD_LINEAR);
        }
        write_struct(arg, &out)
    } else {
        let b = read_struct::<28>(arg)?;
        let st = STATE.lock();
        let fi = match find_fb(&st, get_u32(&b, 0)) {
            Some(i) => i,
            None => return err(errno::EINVAL),
        };
        let f = st.fbs[fi];
        let handle = st.dumb[f.dumb].handle;
        drop(st);
        let mut out = [0u8; 28];
        put_u32(&mut out, 0, get_u32(&b, 0));
        put_u32(&mut out, 4, f.width);
        put_u32(&mut out, 8, f.height);
        put_u32(&mut out, 12, f.pitch);
        put_u32(&mut out, 16, 32);
        put_u32(&mut out, 20, 24);
        put_u32(&mut out, 24, handle);
        write_struct(arg, &out)
    }
}
fn do_rm_fb(arg: u64) -> Result<(), i64> {
    let mut idb = [0u8; 4];
    crate::usercopy::copy_from_user(&mut idb, arg as usize).map_err(|_| errno::EFAULT)?;
    let id = u32::from_ne_bytes(idb);
    let mut st = STATE.lock();
    let fi = match find_fb(&st, id) {
        Some(i) => i,
        None => return err(errno::EINVAL),
    };
    let dumb = st.fbs[fi].dumb;
    st.fbs[fi].used = false;
    if st.active_fb == id {
        st.active_fb = 0;
    }
    drop_dumb_ref(&mut st, dumb);
    Ok(())
}
fn do_page_flip(id: u32, arg: u64) -> Result<(), i64> {
    if !is_master(id) {
        return err(errno::EACCES);
    }
    let b = read_struct::<24>(arg)?;
    let crtc_id = get_u32(&b, 0);
    let fb_id = get_u32(&b, 4);
    let flags = get_u32(&b, 8);
    let user_data = get_u64(&b, 16);
    if crtc_id != CRTC_ID {
        return err(errno::EINVAL);
    }
    if flags & !(DRM_MODE_PAGE_FLIP_EVENT | DRM_MODE_PAGE_FLIP_ASYNC | DRM_MODE_PAGE_FLIP_TARGET) != 0
        || flags & DRM_MODE_PAGE_FLIP_TARGET != 0
    {
        return err(errno::EINVAL);
    }
    if flags & DRM_MODE_PAGE_FLIP_ASYNC != 0 {
        return err(errno::EINVAL);
    }
    {
        let st = STATE.lock();
        if find_fb(&st, fb_id).is_none() {
            return err(errno::EINVAL);
        }
    }
    {
        let mut st = STATE.lock();
        st.active_fb = fb_id;
        st.mode_valid = true;
        st.encoder_on = true;
    }
    present_active_fb()?;
    if flags & DRM_MODE_PAGE_FLIP_EVENT != 0 {
        let mut st = STATE.lock();
        st.seq = st.seq.wrapping_add(1);
        queue_flip_event(&mut st, user_data);
    }
    Ok(())
}
pub fn ioctl(id: u32, cmd: u64, arg: u64) -> i64 {
    let cmd = cmd as u32 as u64;
    if (id as usize) >= MAX_FILES {
        return errno::neg(errno::EBADF);
    }
    {
        let st = STATE.lock();
        if !st.files[id as usize].used {
            return errno::neg(errno::EBADF);
        }
    }
    let r = match cmd {
        DRM_IOCTL_VERSION => do_version(arg),
        DRM_IOCTL_GET_UNIQUE => do_get_unique(arg),
        DRM_IOCTL_GET_CAP => do_get_cap(arg),
        DRM_IOCTL_SET_CLIENT_CAP => do_set_client_cap(id, arg),
        DRM_IOCTL_SET_MASTER => {
            let mut st = STATE.lock();
            if st.master != Some(id) {
                if st.master.is_some() {
                    return errno::neg(errno::EACCES);
                }
                st.master = Some(id);
                st.files[id as usize].master = true;
            }
            Ok(())
        }
        DRM_IOCTL_DROP_MASTER => {
            let mut st = STATE.lock();
            if st.master != Some(id) {
                return errno::neg(errno::EACCES);
            }
            st.master = None;
            st.files[id as usize].master = false;
            Ok(())
        }
        DRM_IOCTL_MODE_GETRESOURCES => do_get_resources(arg),
        DRM_IOCTL_MODE_GETCRTC => do_get_crtc(arg),
        DRM_IOCTL_MODE_SETCRTC => do_set_crtc(id, arg),
        DRM_IOCTL_MODE_GETENCODER => do_get_encoder(arg),
        DRM_IOCTL_MODE_GETCONNECTOR => do_get_connector(arg),
        DRM_IOCTL_MODE_GETFB => do_get_fb(arg, false),
        DRM_IOCTL_MODE_GETFB2 => do_get_fb(arg, true),
        DRM_IOCTL_MODE_ADDFB => do_add_fb(id, arg),
        DRM_IOCTL_MODE_ADDFB2 => do_add_fb2(id, arg),
        DRM_IOCTL_MODE_RMFB => do_rm_fb(arg),
        DRM_IOCTL_MODE_PAGE_FLIP => do_page_flip(id, arg),
        DRM_IOCTL_MODE_CREATE_DUMB => do_create_dumb(id, arg),
        DRM_IOCTL_MODE_MAP_DUMB => do_map_dumb(arg),
        DRM_IOCTL_MODE_DESTROY_DUMB => do_destroy_dumb(arg),
        DRM_IOCTL_MODE_GETPLANERESOURCES => do_get_plane_res(arg),
        DRM_IOCTL_MODE_GETPLANE => do_get_plane(arg),
        _ => return errno::neg(errno::EINVAL),
    };
    match r {
        Ok(()) => 0,
        Err(e) => errno::neg(e),
    }
}
pub fn mmap_dumb(
    id: u32,
    addr: usize,
    len: usize,
    prot: u64,
    flags: u64,
    off: u64,
) -> Result<usize, i64> {
    if (id as usize) >= MAX_FILES {
        return Err(errno::EBADF);
    }
    {
        let st = STATE.lock();
        if !st.files[id as usize].used {
            return Err(errno::EBADF);
        }
    }
    let (slot, npages) = {
        let st = STATE.lock();
        let mut found = None;
        for (i, d) in st.dumb.iter().enumerate() {
            if d.used && !d.dead && dumb_mmap_offset(i) == off {
                found = Some((i, d.npages));
                break;
            }
        }
        match found {
            Some(v) => v,
            None => return Err(errno::EINVAL),
        }
    };
    if len == 0 || len > npages * 4096 {
        return Err(errno::EINVAL);
    }
    if prot & !7 != 0 {
        return Err(errno::EINVAL);
    }
    let shared = flags & 0x01 != 0;
    let size = (len + 4095) & !4095;
    let (vf, writable) = {
        let mut f = crate::vm::VmFlags::USER;
        if prot & 1 != 0 {
            f.0 |= crate::vm::VmFlags::READ.0;
        }
        if prot & 2 != 0 {
            f.0 |= crate::vm::VmFlags::WRITE.0;
        }
        if prot & 4 != 0 {
            f.0 |= crate::vm::VmFlags::EXEC.0;
        }
        f.0 |= crate::vm::VmFlags::ANON.0;
        if shared {
            f.0 |= crate::vm::VmFlags::SHARED.0;
        }
        (f, prot & 2 != 0 && shared)
    };
    crate::task::with_current_vm(|p| {
        let base = if flags & 0x10 != 0 {
            if addr == 0 || addr & 4095 != 0 {
                return Err(crate::errno::EINVAL);
            }
            p.munmap(addr, size);
            p.vm.replace(addr, size, vf, crate::vm::VmKind::Anon, false)?;
            addr
        } else {
            p.vm.allocate(size, vf, crate::vm::VmKind::Anon, false)?
        };
        let root = p.root();
        let phys = crate::arch::x86_64::phys::Identity;
        let mut pte = crate::arch::x86_64::paging::USER;
        if writable {
            pte |= crate::arch::x86_64::paging::WRITABLE;
        } else {
            pte |= crate::arch::x86_64::paging::NX;
        }
        let st = STATE.lock();
        let d = &st.dumb[slot];
        let mut va = base as u64;
        let mut mapped = 0usize;
        for i in 0..npages {
            if mapped >= size {
                break;
            }
            if d.frames[i] == 0 {
                break;
            }
            crate::memory::refcount_inc(d.frames[i]);
            if root.map_page(&phys, va, d.frames[i], pte).is_err() {
                let _ = crate::memory::release_frame(d.frames[i]);
                drop(st);
                let mut uva = base as u64;
                while uva < base as u64 + mapped as u64 {
                    if let Ok(pa) = root.unmap_page(&phys, uva) {
                        let _ = crate::memory::release_frame(pa);
                    }
                    uva += 4096;
                }
                let _ = p.vm.remove(base, size);
                return Err(errno::ENOMEM);
            }
            mapped += 4096;
            va += 4096;
        }
        drop(st);
        if mapped < size {
            let mut uva = base as u64;
            while uva < base as u64 + mapped as u64 {
                if let Ok(pa) = root.unmap_page(&phys, uva) {
                    let _ = crate::memory::release_frame(pa);
                }
                uva += 4096;
            }
            let _ = p.vm.remove(base, size);
            return Err(errno::ENOMEM);
        }
        Ok(base)
    })
    .unwrap_or(Err(errno::ESRCH))
}
