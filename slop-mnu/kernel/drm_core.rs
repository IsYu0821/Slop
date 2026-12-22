//! Minimal Linux DRM core compatibility for nvidia-drm (render node, GEM,
//! custom NVIDIA ioctls, and structural KMS objects). Keeps only the state
//! needed by the real nvidia-drm driver and libdrm/GBM/EGL paths.
use crate::sync::SpinLock;

const DRM_MAJOR: u32 = 226;
const CARD_MINOR: u32 = 1;
const RENDER_MINOR: u32 = 128;
const DRM_COMMAND_BASE: u32 = 0x40;

unsafe fn rd64(p: u64, o: usize) -> u64 { unsafe { core::ptr::read_unaligned((p as *const u8).add(o) as *const u64) } }
unsafe fn wr64(p: u64, o: usize, v: u64) { unsafe { core::ptr::write_unaligned((p as *mut u8).add(o) as *mut u64, v) } }
unsafe fn rd32(p: u64, o: usize) -> u32 { unsafe { core::ptr::read_unaligned((p as *const u8).add(o) as *const u32) } }
unsafe fn wr32(p: u64, o: usize, v: u32) { unsafe { core::ptr::write_unaligned((p as *mut u8).add(o) as *mut u32, v) } }
unsafe fn rd8(p: u64, o: usize) -> u8 { unsafe { core::ptr::read_unaligned((p as *const u8).add(o)) } }
unsafe fn rd16(p: u64, o: usize) -> u16 { unsafe { core::ptr::read_unaligned((p as *const u8).add(o) as *const u16) } }
unsafe fn wr8(p: u64, o: usize, v: u8) { unsafe { core::ptr::write_unaligned((p as *mut u8).add(o), v) } }
unsafe fn zero(p: u64, n: usize) { unsafe { core::ptr::write_bytes(p as *mut u8, 0, n) } }
fn list_init(p: u64) { unsafe { wr64(p, 0, p); wr64(p, 8, p); } }

#[derive(Clone, Copy)]
struct DevRec { used: bool, dev: u64, driver: u64, fops: u64, primary: u64, render: u64, pmid: u32, rmid: u32 }
const NO_DEV: DevRec = DevRec { used: false, dev: 0, driver: 0, fops: 0, primary: 0, render: 0, pmid: CARD_MINOR, rmid: RENDER_MINOR };
static DEVS: SpinLock<[DevRec; 8]> = SpinLock::new([NO_DEV; 8]);

#[derive(Clone, Copy)]
struct DrmFileRec { used: bool, filp: u64, filep: u64, dev: u64, minor: u64, handles: [(u32, u64); 32], nh: usize }
const NO_FILE: DrmFileRec = DrmFileRec { used: false, filp: 0, filep: 0, dev: 0, minor: 0, handles: [(0, 0); 32], nh: 0 };
static FILES: SpinLock<[DrmFileRec; 64]> = SpinLock::new([NO_FILE; 64]);

#[derive(Clone, Copy)]
struct NodeRec { used: bool, node: u64, start: u64, pages: u64 }
const NO_NODE: NodeRec = NodeRec { used: false, node: 0, start: 0, pages: 0 };
static NODES: SpinLock<[NodeRec; 256]> = SpinLock::new([NO_NODE; 256]);
static NEXT_MOID: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);
static NEXT_OFFSET: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0x10000);

#[derive(Clone, Copy)]
struct ModeObjRec { used: bool, id: u32, typ: u32, ptr: u64 }
const NO_MO: ModeObjRec = ModeObjRec { used: false, id: 0, typ: 0, ptr: 0 };
static MODE_OBJS: SpinLock<[ModeObjRec; 512]> = SpinLock::new([NO_MO; 512]);
const OBJ_CRTC: u32 = 0xcccccccc;
const OBJ_CONN: u32 = 0xc0c0c0c0;
const OBJ_ENC: u32 = 0xe0e0e0e0;
const OBJ_PLANE: u32 = 0xeeeeeeee;
const OBJ_PROP: u32 = 0xb0b0b0b0;
const MAX_PROP_ENUMS: usize = 64;
const MAX_ENUM_VALS: usize = 16;
#[derive(Clone, Copy)]
struct PropEnumRec { prop: u64, count: usize, names: [[u8;32]; MAX_ENUM_VALS], vals: [u32; MAX_ENUM_VALS] }
const NO_PROP_ENUM: PropEnumRec = PropEnumRec { prop: 0, count: 0, names: [[0;32]; MAX_ENUM_VALS], vals: [0; MAX_ENUM_VALS] };
static PROP_ENUMS: SpinLock<[PropEnumRec; MAX_PROP_ENUMS]> = SpinLock::new([NO_PROP_ENUM; MAX_PROP_ENUMS]);

unsafe fn init_obj_props(base: u64) -> u64 {
    let p = crate::kheap::kzalloc(1032);
    if !p.is_null() { unsafe { wr64(base, 8, p as u64) }; }
    p as u64
}
unsafe fn new_mode_obj(base: u64, typ: u32) -> u32 {
    let id = NEXT_MOID.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    unsafe { wr32(base, 0, id); wr32(base, 4, typ); let _ = init_obj_props(base); wr32(base, 16, 1); }
    let mut t = MODE_OBJS.lock();
    if let Some(e) = t.iter_mut().find(|e| !e.used) {
        *e = ModeObjRec { used: true, id, typ, ptr: base };
    }
    id
}
unsafe fn init_mode_config(dev: u64) {
    let mc = dev + 368;
    unsafe { zero(mc, 1136) };
    for off in [216usize, 256, 320, 344, 368, 392, 408, 424, 592] {
        list_init(mc + off as u64);
    }
    unsafe { create_standard_properties(dev); }
}
static PN_EDID: &[u8] = b"EDID\0";
static PN_DPMS: &[u8] = b"DPMS\0";
static PN_PATH: &[u8] = b"PATH\0";
static PN_TILE: &[u8] = b"TILE\0";
static PN_PANEL_TYPE: &[u8] = b"panel orientation\0";
static PN_LINK_STATUS: &[u8] = b"link-status\0";
static PN_PLANE_TYPE: &[u8] = b"type\0";
static PN_SRC_X: &[u8] = b"SRC_X\0";
static PN_SRC_Y: &[u8] = b"SRC_Y\0";
static PN_SRC_W: &[u8] = b"SRC_W\0";
static PN_SRC_H: &[u8] = b"SRC_H\0";
static PN_CRTC_X: &[u8] = b"CRTC_X\0";
static PN_CRTC_Y: &[u8] = b"CRTC_Y\0";
static PN_CRTC_W: &[u8] = b"CRTC_W\0";
static PN_CRTC_H: &[u8] = b"CRTC_H\0";
static PN_FB_ID: &[u8] = b"FB_ID\0";
static PN_IN_FENCE: &[u8] = b"IN_FENCE_FD\0";
static PN_OUT_FENCE: &[u8] = b"OUT_FENCE_PTR\0";
static PN_CRTC_ID: &[u8] = b"CRTC_ID\0";
static PN_FB_DAMAGE: &[u8] = b"FB_DAMAGE_CLIPS\0";
static PN_ACTIVE: &[u8] = b"ACTIVE\0";
static PN_MODE_ID: &[u8] = b"MODE_ID\0";
static PN_VRR: &[u8] = b"vrr_capable\0";
unsafe fn init_std_prop(dev: u64, mc_off: usize, flags: u32, name: &[u8], nvals: u32) -> u64 {
    let mc = dev + 368;
    let p = unsafe { drm_property_create(dev, flags, name.as_ptr() as u64, nvals) };
    unsafe { wr64(mc, mc_off, p) };
    p
}
unsafe fn init_std_range(dev: u64, mc_off: usize, name: &[u8], min: u64, max: u64) -> u64 {
    let mc = dev + 368;
    let p = unsafe { drm_property_create_range(dev, 0, name.as_ptr() as u64, min, max) };
    unsafe { wr64(mc, mc_off, p) };
    p
}
unsafe fn create_standard_properties(dev: u64) {
    unsafe {
        // drm_mode_config standard property pointers (BTF offsets).
        init_std_prop(dev, 608, 1<<4, PN_EDID, 0);
        init_std_prop(dev, 616, 1<<3, PN_DPMS, 3);
        init_std_prop(dev, 624, 1<<4, PN_PATH, 0);
        init_std_prop(dev, 632, 1<<4, PN_TILE, 0);
        init_std_prop(dev, 640, 1<<3, PN_PANEL_TYPE, 8);
        init_std_prop(dev, 648, 1<<3, PN_LINK_STATUS, 2);
        init_std_prop(dev, 656, 1<<3, PN_PLANE_TYPE, 3);
        init_std_range(dev, 664, PN_SRC_X, 0, u32::MAX as u64);
        init_std_range(dev, 672, PN_SRC_Y, 0, u32::MAX as u64);
        init_std_range(dev, 680, PN_SRC_W, 0, u32::MAX as u64);
        init_std_range(dev, 688, PN_SRC_H, 0, u32::MAX as u64);
        init_std_range(dev, 696, PN_CRTC_X, (-1i64) as u64, i32::MAX as u64);
        init_std_range(dev, 704, PN_CRTC_Y, (-1i64) as u64, i32::MAX as u64);
        init_std_range(dev, 712, PN_CRTC_W, 0, u32::MAX as u64);
        init_std_range(dev, 720, PN_CRTC_H, 0, u32::MAX as u64);
        init_std_range(dev, 728, PN_FB_ID, 0, u32::MAX as u64);
        init_std_range(dev, 736, PN_IN_FENCE, (-1i64) as u64, i32::MAX as u64);
        init_std_range(dev, 744, PN_OUT_FENCE, 0, u64::MAX);
        init_std_range(dev, 752, PN_CRTC_ID, 0, u32::MAX as u64);
        init_std_prop(dev, 760, 1<<4, PN_FB_DAMAGE, 0);
        init_std_prop(dev, 768, 1<<1, PN_ACTIVE, 2);
        init_std_prop(dev, 776, 1<<4, PN_MODE_ID, 0);
        init_std_prop(dev, 784, 1<<1, PN_VRR, 2);
    }
}

pub unsafe fn init_device(dev: u64, driver: u64) {
    if dev == 0 || driver == 0 { return; }
    let feat = unsafe { rd32(driver, 168) };
    unsafe {
        wr32(dev, 120, feat);
        wr64(dev, 4 * 12, 0); // keep explicit field offsets below
    }
    // drm_device: dev->driver @56, dev->driver_features @120, mode_config @368
    unsafe { wr64(dev, 56, driver); wr32(dev, 120, feat); }
    unsafe { init_mode_config(dev) };
    // Allocate the VMA offset manager used by drm_gem / nv_drm_mmap.
    let mgr = crate::kheap::kzalloc(248) as u64;
    if mgr != 0 { unsafe { wr64(dev, 1560, mgr); } }
}

pub unsafe fn register_device(dev: u64) {
    let driver = unsafe { rd64(dev, 56) };
    let fops = if driver != 0 { unsafe { rd64(driver, 192) } } else { 0 };
    if fops == 0 { return; }
    let primary = crate::kheap::kzalloc(40) as u64;
    let render = crate::kheap::kzalloc(40) as u64;
    if primary == 0 || render == 0 { return; }
    unsafe {
        wr32(primary, 0, CARD_MINOR);
        wr32(primary, 4, 0);
        wr64(primary, 16, dev);
        wr32(render, 0, RENDER_MINOR);
        wr32(render, 4, 1);
        wr64(render, 16, dev);
        wr64(dev, 72, primary);
        wr64(dev, 80, render);
    }
    let mut t = DEVS.lock();
    if let Some(e) = t.iter_mut().find(|e| !e.used) {
        *e = DevRec { used: true, dev, driver, fops, primary, render, pmid: CARD_MINOR, rmid: RENDER_MINOR };
    }
    drop(t);
    // Register the Linux char-device fops for card1 and renderD128.
    crate::linux_compat::register_drm_cdev(CARD_MINOR, fops);
    crate::linux_compat::register_drm_cdev(RENDER_MINOR, fops);
    let _ = crate::vfs::mknod("/dev/dri/card1", 0o020000 | 0o666, ((DRM_MAJOR as u64) << 8) | CARD_MINOR as u64);
    let _ = crate::vfs::mknod("/dev/dri/renderD128", 0o020000 | 0o666, ((DRM_MAJOR as u64) << 8) | RENDER_MINOR as u64);
}

fn find_dev_by_minor(minor: u32) -> Option<DevRec> {
    let t = DEVS.lock();
    for d in t.iter() {
        if d.used && (minor == d.pmid || minor == d.rmid) { return Some(*d); }
    }
    None
}

pub unsafe extern "sysv64" fn drm_open(inode: u64, file: u64) -> i32 {
    if inode == 0 || file == 0 { return -22; }
    let rdev = unsafe { rd32(inode, 0x4c) };
    let minor = rdev & 0xfffff;
    let devrec = match find_dev_by_minor(minor) { Some(d) => d, None => return -19 };
    let filep = crate::kheap::kzalloc(400) as u64;
    if filep == 0 { return -12; }
    let minorp = if minor == devrec.rmid { devrec.render } else { devrec.primary };
    unsafe {
        list_init(filep + 144);
        list_init(filep + 160);
        wr64(filep, 72, minorp);
        wr64(filep, 80, filep + 80); // unused idr-ish placeholder
        wr64(filep, 128, file);
        wr64(file, 0x18, filep); // file->private_data
    }
    if let Some(open_fn) = {
        let dr = unsafe { rd64(devrec.driver, 8) };
        if dr != 0 { Some(dr) } else { None }
    } {
        let f: unsafe extern "sysv64" fn(u64, u64) -> i32 = unsafe { core::mem::transmute(open_fn) };
        let rc = f(devrec.dev, filep);
        if rc != 0 {
            unsafe { wr64(file, 0x18, 0) };
            crate::kheap::kfree(filep as *mut u8);
            return rc;
        }
    }
    let mut t = FILES.lock();
    if let Some(e) = t.iter_mut().find(|e| !e.used) {
        *e = DrmFileRec { used: true, filp: file, filep, dev: devrec.dev, minor: minorp, handles: [(0, 0); 32], nh: 0 };
        drop(t);
        0
    } else {
        drop(t);
        crate::kheap::kfree(filep as *mut u8);
        -24
    }
}

fn file_rec(filep: u64) -> Option<(usize, DrmFileRec)> {
    let t = FILES.lock();
    t.iter().position(|e| e.used && e.filep == filep).map(|i| (i, t[i]))
}

unsafe fn gem_put(obj: u64) {
    if obj == 0 { return; }
    let rc = unsafe { rd32(obj, 0) };
    if rc > 1 {
        unsafe { wr32(obj, 0, rc - 1) };
        return;
    }
    let funcs = unsafe { rd64(obj, 352) };
    if funcs != 0 {
        let free_fn = unsafe { rd64(funcs, 0) };
        if free_fn != 0 {
            let f: unsafe extern "sysv64" fn(u64) = unsafe { core::mem::transmute(free_fn) };
            f(obj);
            return;
        }
    }
    crate::kheap::kfree(obj as *mut u8);
}

unsafe fn gem_get(obj: u64) {
    if obj == 0 { return; }
    let rc = unsafe { rd32(obj, 0) };
    unsafe { wr32(obj, 0, rc.saturating_add(1)) };
}

pub unsafe extern "sysv64" fn drm_release(_inode: u64, file: u64) -> i32 {
    if file == 0 { return 0; }
    let filep = unsafe { rd64(file, 0x18) };
    if filep == 0 { return 0; }
    let rec = file_rec(filep);
    if let Some((idx, r)) = rec {
        for i in 0..r.nh {
            let (_, obj) = r.handles[i];
            if obj != 0 { unsafe { gem_put(obj) }; }
        }
        let post = unsafe { rd64(r.dev, 56) };
        if post != 0 {
            let pc = unsafe { rd64(post, 16) };
            if pc != 0 {
                let f: unsafe extern "sysv64" fn(u64, u64) = unsafe { core::mem::transmute(pc) };
                f(r.dev, filep);
            }
        }
        FILES.lock()[idx] = NO_FILE;
    }
    unsafe { wr64(file, 0x18, 0); crate::kheap::kfree(filep as *mut u8); }
    0
}

pub unsafe extern "sysv64" fn drm_poll(_file: u64, _wait: u64) -> u32 { 0 }

pub unsafe extern "sysv64" fn drm_read(_file: u64, _buf: u64, _count: usize, _ppos: u64) -> i64 { -11 }

unsafe fn copy_in(arg: u64, dst: &mut [u8]) -> bool {
    if dst.is_empty() { return true; }
    crate::usercopy::copy_from_user(dst, arg as usize).is_ok()
}
unsafe fn copy_out(arg: u64, src: &[u8]) -> bool {
    if src.is_empty() { return true; }
    crate::usercopy::copy_to_user(arg as usize, src).is_ok()
}
unsafe fn read_u32_user(arg: u64, off: usize) -> Option<u32> {
    let mut b = [0u8; 4];
    crate::usercopy::copy_from_user(&mut b, (arg as usize).checked_add(off)?).ok()?;
    Some(u32::from_ne_bytes(b))
}
unsafe fn read_u64_user(arg: u64, off: usize) -> Option<u64> {
    let mut b = [0u8; 8];
    crate::usercopy::copy_from_user(&mut b, (arg as usize).checked_add(off)?).ok()?;
    Some(u64::from_ne_bytes(b))
}
unsafe fn write_u32_user(arg: u64, off: usize, v: u32) -> bool {
    crate::usercopy::copy_to_user((arg as usize).wrapping_add(off), &v.to_ne_bytes()).is_ok()
}
unsafe fn write_u64_user(arg: u64, off: usize, v: u64) -> bool {
    crate::usercopy::copy_to_user((arg as usize).wrapping_add(off), &v.to_ne_bytes()).is_ok()
}

unsafe fn ioctl_version(filep: u64, arg: u64) -> i64 {
    let dev = unsafe { rd64(filep, 72) };
    let dev = unsafe { rd64(dev, 16) };
    let drv = unsafe { rd64(dev, 56) };
    let mut out = [0u8; 64];
    if !unsafe { copy_in(arg, &mut out) } { return -14; }
    unsafe {
        out[0..4].copy_from_slice(&(rd32(drv, 136) as u32).to_ne_bytes());
        out[4..8].copy_from_slice(&(rd32(drv, 140) as u32).to_ne_bytes());
        out[8..12].copy_from_slice(&(rd32(drv, 144) as u32).to_ne_bytes());
    }
    let name = unsafe { rd64(drv, 152) };
    let desc = unsafe { rd64(drv, 160) };
    let copy_str = |out: &mut [u8], dst_off: usize, src_ptr: u64| -> bool {
        let len = if src_ptr == 0 { 0 } else { let mut n = 0; while n < 256 && unsafe { rd8(src_ptr, n) } != 0 { n += 1; } n };
        let dst_ptr = u64::from_ne_bytes(out[dst_off..dst_off+8].try_into().unwrap());
        unsafe { core::ptr::write_unaligned(out.as_mut_ptr().add(dst_off - 8) as *mut usize, len); }
        if dst_ptr != 0 && len > 0 {
            let mut b = [0u8; 256];
            for i in 0..len { b[i] = unsafe { rd8(src_ptr, i) }; }
            let _ = crate::usercopy::copy_to_user(dst_ptr as usize, &b[..len]);
        }
        true
    };
    // layout: major0, minor4, patch8, name_len16, name_ptr24, date_len32, date_ptr40, desc_len48, desc_ptr56
    let name_len = if name == 0 { 0 } else { let mut n=0; while n<256 && unsafe{rd8(name,n)}!=0 {n+=1;} n };
    let desc_len = if desc == 0 { 0 } else { let mut n=0; while n<256 && unsafe{rd8(desc,n)}!=0 {n+=1;} n };
    unsafe {
        core::ptr::write_unaligned(out.as_mut_ptr().add(16) as *mut usize, name_len);
        core::ptr::write_unaligned(out.as_mut_ptr().add(32) as *mut usize, 0);
        core::ptr::write_unaligned(out.as_mut_ptr().add(48) as *mut usize, desc_len);
    }
    let in_name = unsafe { read_u64_user(arg, 24) }.unwrap_or(0);
    let in_desc = unsafe { read_u64_user(arg, 56) }.unwrap_or(0);
    if in_name != 0 && name != 0 { let mut b=[0u8;256]; for i in 0..name_len { b[i]=unsafe{rd8(name,i)}; } let _=crate::usercopy::copy_to_user(in_name as usize,&b[..name_len]); }
    if in_desc != 0 && desc != 0 { let mut b=[0u8;256]; for i in 0..desc_len { b[i]=unsafe{rd8(desc,i)}; } let _=crate::usercopy::copy_to_user(in_desc as usize,&b[..desc_len]); }
    if !unsafe { copy_out(arg, &out) } { return -14; }
    0
}

unsafe fn ioctl_get_cap(arg: u64) -> i64 {
    let cap = match unsafe { read_u64_user(arg, 0) } { Some(v) => v, None => return -14 };
    let val = match cap {
        1 => 1u64, // DUMB_BUFFER
        3 => 24,    // DUMB_PREFERRED_DEPTH
        4 => 0,     // DUMB_PREFER_SHADOW
        6 => 1,     // TIMESTAMP_MONOTONIC
        7 => 1,     // ASYNC_PAGE_FLIP
        8 => 64,    // CURSOR_WIDTH
        9 => 64,    // CURSOR_HEIGHT
        18 => 0,    // CRTC_IN_VBLANK_EVENT
        _ => return -22,
    };
    if !unsafe { write_u64_user(arg, 8, val) } { return -14; }
    0
}

unsafe fn gem_handle_delete(filep: u64, handle: u32) -> i32 {
    let idx = match FILES.lock().iter().position(|e| e.used && e.filep == filep) { Some(i) => i, None => return -22 };
    let obj;
    {
        let mut t = FILES.lock();
        let rec = &mut t[idx];
        let pos = match (0..rec.nh).find(|&i| rec.handles[i].0 == handle) { Some(p) => p, None => return -22 };
        obj = rec.handles[pos].1;
        for i in pos..rec.nh.saturating_sub(1) { rec.handles[i] = rec.handles[i+1]; }
        rec.nh = rec.nh.saturating_sub(1);
        if obj != 0 {
            let hc = unsafe { rd32(obj, 4) };
            if hc > 0 { unsafe { wr32(obj, 4, hc - 1) }; }
        }
    }
    unsafe { gem_put(obj) };
    0
}

unsafe fn ioctl_gem_close(filep: u64, arg: u64) -> i64 {
    let handle = match unsafe { read_u32_user(arg, 0) } { Some(v) => v, None => return -14 };
    unsafe { gem_handle_delete(filep, handle) as i64 }
}

unsafe fn ioctl_prime_handle_to_fd(filep: u64, arg: u64) -> i64 {
    let handle = match unsafe { read_u32_user(arg, 0) } { Some(v) => v, None => return -14 };
    let flags = unsafe { read_u32_user(arg, 4).unwrap_or(0) };
    let obj = unsafe { gem_lookup(filep, handle) };
    if obj == 0 { return -22; }
    let kind = crate::fd::OpenKind::DmaBuf(obj);
    let desc = match crate::fd::alloc_file(kind) {
        Ok(d) => d,
        Err(_) => { unsafe { gem_put(obj) }; return -24; }
    };
    let fd = match crate::task::with_current_process(|p| p.fds.install(desc)) {
        Some(Ok(fd)) => fd,
        Some(Err(e)) => { crate::fd::release(desc); unsafe { gem_put(obj) }; return -e; }
        None => { crate::fd::release(desc); unsafe { gem_put(obj) }; return -3; }
    };
    if flags & 1 != 0 {
        let _ = crate::task::with_current_process(|p| p.fds.set_close_exec(fd as usize, true));
    }
    if !unsafe { write_u32_user(arg, 8, fd as u32) } { return -14; }
    0
}
unsafe fn ioctl_prime_fd_to_handle(filep: u64, arg: u64) -> i64 {
    let prime_fd = match unsafe { read_u32_user(arg, 8) } { Some(v) => v as i32, None => return -14 };
    if prime_fd < 0 { return -9; }
    let desc = match crate::task::with_current_process(|p| p.fds.get(prime_fd as usize)).flatten() { Some(d) => d, None => return -9 };
    let obj = match crate::fd::kind(desc) { Some(crate::fd::OpenKind::DmaBuf(o)) => o, _ => return -22 };
    let mut h = 0u32;
    let rc = unsafe { drm_gem_handle_create(filep, obj, &mut h as *mut u32 as u64) };
    if rc != 0 { return rc as i64; }
    if !unsafe { write_u32_user(arg, 0, h) } { return -14; }
    0
}
pub fn dmabuf_release(obj: u64) { unsafe { gem_put(obj); } }
pub fn dmabuf_size(obj: u64) -> u64 { if obj == 0 { 0 } else { unsafe { rd64(obj, 216) } } }

unsafe fn gem_lookup(filep: u64, handle: u32) -> u64 {
    let t = FILES.lock();
    for rec in t.iter() {
        if rec.used && rec.filep == filep {
            for i in 0..rec.nh {
                if rec.handles[i].0 == handle { let o=rec.handles[i].1; drop(t); unsafe{gem_get(o)}; return o; }
            }
            break;
        }
    }
    0
}

pub unsafe extern "sysv64" fn drm_ioctl(filp: u64, cmd: u32, arg: u64) -> i64 {
    if filp == 0 { return -22; }
    let filep = unsafe { rd64(filp, 0x18) };
    if filep == 0 { return -22; }
    let minor = unsafe { rd64(filep, 72) };
    let dev = unsafe { rd64(minor, 16) };
    let nr = cmd & 0xff;
    if nr >= DRM_COMMAND_BASE as u32 && nr < 0xa0 {
        let drv = unsafe { rd64(dev, 56) };
        let table = if drv != 0 { unsafe { rd64(drv, 176) } } else { 0 };
        let n = if drv != 0 { unsafe { rd32(drv, 184) } } else { 0 };
        let idx = (nr - DRM_COMMAND_BASE) as usize;
        if table == 0 || idx >= n as usize { return -25; }
        let desc = table + (idx as u64) * 24;
        let func = unsafe { rd64(desc, 8) };
        if func == 0 { return -25; }
        let size = ((cmd >> 16) & 0x3fff) as usize;
        let size = size.min(8192);
        let mut buf = [0u8; 8192];
        if size > 0 && !unsafe { copy_in(arg, &mut buf[..size]) } { return -14; }
        let f: unsafe extern "sysv64" fn(u64, u64, u64) -> i64 = unsafe { core::mem::transmute(func) };
        let rc = unsafe { f(dev, buf.as_mut_ptr() as u64, filep) };
        if rc == 0 && size > 0 && !unsafe { copy_out(arg, &buf[..size]) } { return -14; }
        return rc;
    }
    let r = match nr {
        0x00 => unsafe { ioctl_version(filep, arg) },
        0x01 => 0, // GET_UNIQUE: return empty unique
        0x09 => unsafe { ioctl_gem_close(filep, arg) },
        0x0c => unsafe { ioctl_get_cap(arg) },
        0x0d => 0,
        0x2d => unsafe { ioctl_prime_handle_to_fd(filep, arg) },
        0x2e => unsafe { ioctl_prime_fd_to_handle(filep, arg) },
        0xa0 => unsafe { ioctl_mode_getresources(dev, arg) },
        0xa1 => unsafe { ioctl_mode_getcrtc(dev, arg) },
        0xa6 => unsafe { ioctl_mode_getencoder(dev, arg) },
        0xa7 => unsafe { ioctl_mode_getconnector(dev, arg) },
        0xaa => unsafe { ioctl_mode_getproperty(dev, arg) },
        0xb5 => unsafe { ioctl_mode_getplane_resources(dev, arg) },
        0xb6 => unsafe { ioctl_mode_getplane(dev, arg) },
        0xb9 => unsafe { ioctl_mode_obj_getproperties(dev, arg) },
        _ => {
            -25
        }
    };
    r
}

fn mode_obj_ptr(typ: u32, id: u32) -> u64 {
    if id == 0 { return 0; }
    let t = MODE_OBJS.lock();
    for e in t.iter() { if e.used && e.typ == typ && e.id == id { return e.ptr; } }
    0
}
fn mode_obj_count(typ: u32) -> u32 {
    let t = MODE_OBJS.lock();
    let mut n = 0u32;
    for e in t.iter() { if e.used && e.typ == typ { n += 1; } }
    n
}
fn fill_mode_ids(typ: u32, ptr: u64, cap: u32) -> u32 {
    let t = MODE_OBJS.lock();
    let mut ids = [0u32; 64];
    let mut n = 0usize;
    for e in t.iter() {
        if e.used && e.typ == typ && n < ids.len() { ids[n] = e.id; n += 1; }
    }
    drop(t);
    let mut out = 0u32;
    if ptr != 0 {
        let lim = n.min(cap as usize);
        for i in 0..lim { if unsafe { write_u32_user(ptr, i * 4, ids[i]) } { out += 1; } }
    }
    out
}
fn obj_props(obj_base: u64) -> u64 { if obj_base == 0 { 0 } else { unsafe { rd64(obj_base, 8) } } }
fn prop_id_of(prop: u64) -> u32 { if prop == 0 { 0 } else { unsafe { rd32(prop, 16) } } }
fn fill_prop_arrays(obj_base: u64, props_ptr: u64, vals_ptr: u64, cap_props: u32) -> u32 {
    let props = obj_props(obj_base);
    if props == 0 { return 0; }
    let cnt = unsafe { rd32(props, 0) as usize };
    let lim = cnt.min(cap_props as usize).min(64);
    if props_ptr != 0 && vals_ptr != 0 {
        for i in 0..lim {
            let pr = unsafe { rd64(props, 8 + i * 8) };
            let v = unsafe { rd64(props, 520 + i * 8) };
            let _ = unsafe { write_u32_user(props_ptr, i * 4, prop_id_of(pr)) };
            let _ = unsafe { write_u64_user(vals_ptr, i * 8, v) };
        }
    }
    cnt as u32
}
unsafe fn copy_mode_uapi(m: u64) -> [u8; 68] {
    let mut o = [0u8; 68];
    let clock = unsafe { rd32(m, 0) };
    o[0..4].copy_from_slice(&clock.to_ne_bytes());
    for (dst, off) in [(4usize, 4usize), (6, 6), (8, 8), (10, 10), (12, 12), (14, 14), (16, 16), (18, 18), (20, 20), (22, 22)] {
        let v = unsafe { rd16(m, off) };
        o[dst..dst+2].copy_from_slice(&v.to_ne_bytes());
    }
    let vd = unsafe { rd16(m, 14) } as u64;
    let ht = unsafe { rd16(m, 10) } as u64;
    let vt = unsafe { rd16(m, 20) } as u64;
    let refresh = if ht != 0 && vt != 0 { ((clock as u64) * 1000 + (ht * vt) / 2) / (ht * vt) } else { 0 };
    o[24..28].copy_from_slice(&(refresh as u32).to_ne_bytes());
    let flags = unsafe { rd32(m, 24) };
    o[28..32].copy_from_slice(&flags.to_ne_bytes());
    let mtype = unsafe { rd8(m, 62) } as u32;
    o[32..36].copy_from_slice(&mtype.to_ne_bytes());
    for i in 0..32usize { o[36 + i] = unsafe { rd8(m, 80 + i) }; }
    let _ = vd;
    o
}
unsafe fn list_count(head: u64) -> u32 {
    let mut n = 0u32;
    let mut node = unsafe { rd64(head, 0) };
    let mut g = 0;
    while node != head && node != 0 && g < 512 { n += 1; g += 1; node = unsafe { rd64(node, 0) }; }
    n
}
unsafe fn ioctl_mode_getresources(dev: u64, arg: u64) -> i64 {
    let mc = dev + 368;
    let p_fb = match unsafe { read_u64_user(arg, 0) } { Some(v) => v, None => return -14 };
    let p_crtc = match unsafe { read_u64_user(arg, 8) } { Some(v) => v, None => return -14 };
    let p_conn = match unsafe { read_u64_user(arg, 16) } { Some(v) => v, None => return -14 };
    let p_enc = match unsafe { read_u64_user(arg, 24) } { Some(v) => v, None => return -14 };
    let cap_fb = unsafe { read_u32_user(arg, 32).unwrap_or(0) };
    let cap_crtc = unsafe { read_u32_user(arg, 36).unwrap_or(0) };
    let cap_conn = unsafe { read_u32_user(arg, 40).unwrap_or(0) };
    let cap_enc = unsafe { read_u32_user(arg, 44).unwrap_or(0) };
    let fbs = unsafe { rd32(mc, 208) };
    let crtcs = mode_obj_count(OBJ_CRTC);
    let conns = mode_obj_count(OBJ_CONN);
    let encs = mode_obj_count(OBJ_ENC);
    if p_crtc != 0 { let _ = fill_mode_ids(OBJ_CRTC, p_crtc, cap_crtc); }
    if p_conn != 0 { let _ = fill_mode_ids(OBJ_CONN, p_conn, cap_conn); }
    if p_enc != 0 { let _ = fill_mode_ids(OBJ_ENC, p_enc, cap_enc); }
    let _ = (p_fb, cap_fb);
    if !unsafe { write_u32_user(arg, 32, fbs) } { return -14; }
    if !unsafe { write_u32_user(arg, 36, crtcs) } { return -14; }
    if !unsafe { write_u32_user(arg, 40, conns) } { return -14; }
    if !unsafe { write_u32_user(arg, 44, encs) } { return -14; }
    let min_w = unsafe { rd32(mc, 440) }; let min_h = unsafe { rd32(mc, 444) };
    let max_w = unsafe { rd32(mc, 448) }; let max_h = unsafe { rd32(mc, 452) };
    if !unsafe { write_u32_user(arg, 48, min_w) } { return -14; }
    if !unsafe { write_u32_user(arg, 52, max_w) } { return -14; }
    if !unsafe { write_u32_user(arg, 56, min_h) } { return -14; }
    if !unsafe { write_u32_user(arg, 60, max_h) } { return -14; }
    0
}
unsafe fn ioctl_mode_getcrtc(_dev: u64, arg: u64) -> i64 {
    let id = match unsafe { read_u32_user(arg, 12) } { Some(v) => v, None => return -14 };
    let base = mode_obj_ptr(OBJ_CRTC, id);
    if base == 0 { return -22; }
    let crtc = base - 96;
    // x/y at 400/404, mode at +160, mode_valid if clock != 0.
    let x = unsafe { rd32(crtc, 400) }; let y = unsafe { rd32(crtc, 404) };
    let mode_ptr = crtc + 160;
    let valid = unsafe { rd32(mode_ptr, 0) } != 0;
    let mut out = [0u8; 104];
    // preserve set_connectors_ptr/count_connectors? caller passed crtc_id only; fill crtc_id/fb_id/x/y/gamma/mode_valid/mode.
    let _ = unsafe { write_u32_user(arg, 12, id) };
    let _ = unsafe { write_u32_user(arg, 16, 0) };
    let _ = unsafe { write_u32_user(arg, 20, x) };
    let _ = unsafe { write_u32_user(arg, 24, y) };
    let _ = unsafe { write_u32_user(arg, 28, 0) };
    let _ = unsafe { write_u32_user(arg, 32, if valid { 1 } else { 0 }) };
    if valid {
        let m = unsafe { copy_mode_uapi(mode_ptr) };
        out[36..104].copy_from_slice(&m);
        if crate::usercopy::copy_to_user((arg as usize) + 36, &m).is_err() { return -14; }
    }
    0
}
unsafe fn ioctl_mode_getencoder(_dev: u64, arg: u64) -> i64 {
    let id = match unsafe { read_u32_user(arg, 0) } { Some(v) => v, None => return -14 };
    let base = mode_obj_ptr(OBJ_ENC, id);
    if base == 0 { return -22; }
    let enc = base - 24;
    let etype = unsafe { rd32(enc, 64) };
    let crtc = unsafe { rd64(enc, 80) };
    let crtc_id = if crtc != 0 { unsafe { rd32(crtc + 96, 0) } } else { 0 };
    let map_pc = unsafe { rd32(enc, 72) };
    let map_cl = unsafe { rd32(enc, 76) };
    let _ = unsafe { write_u32_user(arg, 0, id) };
    let _ = unsafe { write_u32_user(arg, 4, etype) };
    let _ = unsafe { write_u32_user(arg, 8, crtc_id) };
    let _ = unsafe { write_u32_user(arg, 12, map_pc) };
    let _ = unsafe { write_u32_user(arg, 16, map_cl) };
    0
}
unsafe fn ioctl_mode_getconnector(_dev: u64, arg: u64) -> i64 {
    let id = match unsafe { read_u32_user(arg, 48) } { Some(v) => v, None => return -14 };
    let base = mode_obj_ptr(OBJ_CONN, id);
    if base == 0 { return -22; }
    let conn = base - 64;
    let head = conn + 160;
    let mut status = unsafe { rd32(conn, 176) };
    if status == 0 { let _ = unsafe { drm_helper_probe_single_connector_modes(conn, 0, 0) }; status = unsafe { rd32(conn, 176) }; }
    let modes_count = unsafe { list_count(head) };
    let p_modes = unsafe { read_u64_user(arg, 8) }.unwrap_or(0);
    let cap_modes = unsafe { read_u32_user(arg, 32).unwrap_or(0) };
    let p_props = unsafe { read_u64_user(arg, 16) }.unwrap_or(0);
    let p_vals = unsafe { read_u64_user(arg, 24) }.unwrap_or(0);
    let cap_props = unsafe { read_u32_user(arg, 36).unwrap_or(0) };
    let p_encs = unsafe { read_u64_user(arg, 0) }.unwrap_or(0);
    let cap_encs = unsafe { read_u32_user(arg, 40).unwrap_or(0) };
    if p_modes != 0 && cap_modes > 0 {
        let mut node = unsafe { rd64(head, 0) };
        let mut g = 0u32;
        while node != head && node != 0 && g < cap_modes {
            let mode = node - 64;
            let m = unsafe { copy_mode_uapi(mode) };
            if crate::usercopy::copy_to_user((p_modes as usize) + (g as usize) * 68, &m).is_err() { return -14; }
            g += 1; node = unsafe { rd64(node, 0) };
        }
    }
    let prop_cnt = unsafe { fill_prop_arrays(base, p_props, p_vals, cap_props) };
    let encmask = unsafe { rd32(conn, 1736) };
    let mut enc_ids = [0u32; 32];
    let mut enc_cnt = 0usize;
    {
        let t = MODE_OBJS.lock();
        for e in t.iter() {
            if e.used && e.typ == OBJ_ENC && enc_cnt < 32 {
                let ep = e.ptr - 24;
                let idx = unsafe { rd32(ep, 68) };
                if idx < 32 && (encmask & (1u32 << idx)) != 0 { enc_ids[enc_cnt] = e.id; enc_cnt += 1; }
            }
        }
    }
    if p_encs != 0 && cap_encs > 0 {
        for i in 0..enc_cnt.min(cap_encs as usize) { let _ = unsafe { write_u32_user(p_encs, i * 4, enc_ids[i]) }; }
    }
    let cur_enc = unsafe { rd64(conn, 1744) };
    let cur_enc_id = if cur_enc != 0 { unsafe { rd32(cur_enc + 24, 0) } } else { 0 };
    let ctype = unsafe { rd32(conn, 140) };
    let ctype_id = unsafe { rd32(conn, 144) };
    let _ = unsafe { write_u32_user(arg, 32, modes_count) };
    let _ = unsafe { write_u32_user(arg, 36, prop_cnt) };
    let _ = unsafe { write_u32_user(arg, 40, enc_cnt as u32) };
    let _ = unsafe { write_u32_user(arg, 44, cur_enc_id) };
    let _ = unsafe { write_u32_user(arg, 48, id) };
    let _ = unsafe { write_u32_user(arg, 52, ctype) };
    let _ = unsafe { write_u32_user(arg, 56, ctype_id) };
    let _ = unsafe { write_u32_user(arg, 60, status) };
    0
}
unsafe fn ioctl_mode_getplane_resources(_dev: u64, arg: u64) -> i64 {
    let ptr = match unsafe { read_u64_user(arg, 0) } { Some(v) => v, None => return -14 };
    let cap = unsafe { read_u32_user(arg, 8).unwrap_or(0) };
    let cnt = mode_obj_count(OBJ_PLANE);
    if ptr != 0 { let _ = fill_mode_ids(OBJ_PLANE, ptr, cap); }
    if !unsafe { write_u32_user(arg, 8, cnt) } { return -14; }
    0
}
unsafe fn ioctl_mode_getplane(_dev: u64, arg: u64) -> i64 {
    let id = match unsafe { read_u32_user(arg, 0) } { Some(v) => v, None => return -14 };
    let base = mode_obj_ptr(OBJ_PLANE, id);
    if base == 0 { return -22; }
    let plane = base - 88;
    let pc = unsafe { rd32(plane, 120) };
    let crtc = unsafe { rd64(plane, 160) };
    let fb = unsafe { rd64(plane, 168) };
    let crtc_id = if crtc != 0 { unsafe { rd32(crtc + 96, 0) } } else { 0 };
    let fb_id = if fb != 0 { unsafe { rd32(fb, 16) } } else { 0 };
    let fmts = unsafe { rd64(plane, 128) };
    let fcnt = unsafe { rd32(plane, 136) };
    let p_fmt = unsafe { read_u64_user(arg, 24) }.unwrap_or(0);
    let cap_fmt = unsafe { read_u32_user(arg, 20).unwrap_or(0) };
    if p_fmt != 0 && fmts != 0 && cap_fmt >= fcnt {
        for i in 0..fcnt as usize { let v = unsafe { rd32(fmts, i * 4) }; let _ = unsafe { write_u32_user(p_fmt, i * 4, v) }; }
    }
    let _ = unsafe { write_u32_user(arg, 0, id) };
    let _ = unsafe { write_u32_user(arg, 4, crtc_id) };
    let _ = unsafe { write_u32_user(arg, 8, fb_id) };
    let _ = unsafe { write_u32_user(arg, 12, pc) };
    let _ = unsafe { write_u32_user(arg, 16, 0) };
    let _ = unsafe { write_u32_user(arg, 20, fcnt) };
    0
}
unsafe fn ioctl_mode_getproperty(_dev: u64, arg: u64) -> i64 {
    let id = match unsafe { read_u32_user(arg, 16) } { Some(v) => v, None => return -14 };
    let base = mode_obj_ptr(OBJ_PROP, id);
    if base == 0 { return -22; }
    let prop = base - 16;
    let flags = unsafe { rd32(prop, 48) };
    let nvals = unsafe { rd32(prop, 84) };
    let mut name = [0u8; 32];
    for i in 0..32usize { name[i] = unsafe { rd8(prop, 52 + i) }; }
    let p_values = unsafe { read_u64_user(arg, 0) }.unwrap_or(0);
    let p_enums = unsafe { read_u64_user(arg, 8) }.unwrap_or(0);
    let cap_values = unsafe { read_u32_user(arg, 56).unwrap_or(0) };
    let cap_enums = unsafe { read_u32_user(arg, 60).unwrap_or(0) };
    let mut count_values = 0u32;
    let mut count_enums = 0u32;
    if flags & (2 | 0x10) != 0 { // RANGE / SIGNED_RANGE
        count_values = 2;
        let vp = unsafe { rd64(prop, 88) };
        if p_values != 0 && cap_values >= 2 && vp != 0 {
            for i in 0..2usize { let v = unsafe { rd64(vp, i * 8) }; let _ = unsafe { write_u64_user(p_values, i * 8, v) }; }
        }
    } else if flags & (8 | 0x40) != 0 { // ENUM / BITMASK
        count_values = nvals;
        count_enums = nvals;
        let mut rec_name = [[0u8; 32]; MAX_ENUM_VALS];
        let mut rec_val = [0u32; MAX_ENUM_VALS];
        let mut rec_cnt = 0usize;
        {
            let t = PROP_ENUMS.lock();
            for e in t.iter() { if e.prop == prop { rec_name = e.names; rec_val = e.vals; rec_cnt = e.count; break; } }
        }
        if p_values != 0 && cap_values >= rec_cnt as u32 {
            for i in 0..rec_cnt { let _ = unsafe { write_u64_user(p_values, i * 8, rec_val[i] as u64) }; }
        }
        if p_enums != 0 && cap_enums >= rec_cnt as u32 {
            for i in 0..rec_cnt {
                let mut eb = [0u8; 40];
                eb[0..8].copy_from_slice(&(rec_val[i] as u64).to_ne_bytes());
                eb[8..40].copy_from_slice(&rec_name[i]);
                if crate::usercopy::copy_to_user((p_enums as usize) + i * 40, &eb).is_err() { return -14; }
            }
        }
    }
    if crate::usercopy::copy_to_user((arg as usize) + 24, &name).is_err() { return -14; }
    let _ = unsafe { write_u32_user(arg, 20, flags) };
    let _ = unsafe { write_u32_user(arg, 56, count_values) };
    let _ = unsafe { write_u32_user(arg, 60, count_enums) };
    0
}
unsafe fn ioctl_mode_obj_getproperties(_dev: u64, arg: u64) -> i64 {
    let obj_id = match unsafe { read_u32_user(arg, 20) } { Some(v) => v, None => return -14 };
    let obj_type = unsafe { read_u32_user(arg, 24).unwrap_or(0) };
    let base = if obj_type != 0 { mode_obj_ptr(obj_type, obj_id) } else {
        let mut p = 0; for t in [OBJ_CRTC, OBJ_CONN, OBJ_ENC, OBJ_PLANE] { p = mode_obj_ptr(t, obj_id); if p != 0 { break; } } p
    };
    if base == 0 { return -22; }
    let p_props = unsafe { read_u64_user(arg, 0) }.unwrap_or(0);
    let p_vals = unsafe { read_u64_user(arg, 8) }.unwrap_or(0);
    let cap = unsafe { read_u32_user(arg, 16).unwrap_or(0) };
    let cnt = unsafe { fill_prop_arrays(base, p_props, p_vals, cap) };
    let _ = unsafe { write_u32_user(arg, 16, cnt) };
    0
}

// ---- exported DRM core entry points ----
pub unsafe extern "sysv64" fn drmm_mode_config_init(dev: u64) -> i32 { if dev != 0 { unsafe { init_mode_config(dev); } } 0 }
pub unsafe extern "sysv64" fn drm_mode_config_init(dev: u64) -> i32 { if dev != 0 { unsafe { init_mode_config(dev); } } 0 }
pub unsafe extern "sysv64" fn drm_mode_config_reset(_dev: u64) {}
pub unsafe extern "sysv64" fn drm_mode_config_cleanup(_dev: u64) {}

fn cstr_len_limited(p: u64, max: usize) -> usize {
    if p == 0 { return 0; }
    let mut n = 0usize;
    while n < max && unsafe { rd8(p, n) } != 0 { n += 1; }
    n
}
fn alloc_property(dev: u64, flags: u32, name: u64, num_values: u32) -> u64 {
    let p = crate::kheap::kzalloc(120) as u64;
    if p == 0 { return 0; }
    let id = NEXT_MOID.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    unsafe {
        list_init(p);
        wr32(p, 16, id);
        wr32(p, 20, OBJ_PROP);
        wr64(p, 24, 0);
        wr32(p, 32, 1); // refcount in mode_object
        wr32(p, 48, flags);
        let n = cstr_len_limited(name, 31);
        if n > 0 { let mut b=[0u8;31]; for i in 0..n { b[i]=rd8(name,i); } core::ptr::copy_nonoverlapping(b.as_ptr(), (p+52) as *mut u8, n); }
        wr32(p, 84, num_values);
        wr64(p, 88, 0);
        wr64(p, 96, dev);
        list_init(p + 104);
    }
    let mut t = MODE_OBJS.lock();
    if let Some(e) = t.iter_mut().find(|e| !e.used) { *e = ModeObjRec { used: true, id, typ: OBJ_PROP, ptr: p + 16 }; }
    p
}
pub unsafe extern "sysv64" fn drm_property_create(dev: u64, flags: u32, name: u64, num_values: u32) -> u64 {
    alloc_property(dev, flags, name, num_values)
}
pub unsafe extern "sysv64" fn drm_property_create_range(dev: u64, flags: u32, name: u64, min: u64, max: u64) -> u64 {
    let p = alloc_property(dev, flags | 2, name, 2);
    if p != 0 {
        let vals = crate::kheap::kzalloc(16) as u64;
        if vals != 0 {
            unsafe { wr64(vals, 0, min); wr64(vals, 8, max); wr64(p, 88, vals); }
        }
    }
    p
}
pub unsafe extern "sysv64" fn drm_property_create_enum(dev: u64, flags: u32, name: u64, enum_list: u64, num_values: u32) -> u64 {
    let p = alloc_property(dev, flags | 8, name, num_values);
    if p != 0 && enum_list != 0 {
        let n = (num_values as usize).min(MAX_ENUM_VALS);
        let mut rec = PropEnumRec { prop: p, count: n, names: [[0;32]; MAX_ENUM_VALS], vals: [0; MAX_ENUM_VALS] };
        unsafe {
            for i in 0..n {
                rec.vals[i] = rd32(enum_list + (i as u64)*16, 0);
                let np = rd64(enum_list + (i as u64)*16, 8);
                if np != 0 {
                    let l = cstr_len_limited(np, 31);
                    for j in 0..l { rec.names[i][j] = rd8(np, j); }
                }
            }
        }
        let mut t = PROP_ENUMS.lock();
        if let Some(e) = t.iter_mut().find(|e| e.prop == 0) { *e = rec; }
    }
    p
}
pub unsafe extern "sysv64" fn drm_mode_create_dvi_i_properties(_dev: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_mode_create_dp_colorspace_property(_conn: u64, _supported: u64) -> i64 { 0 }
pub unsafe extern "sysv64" fn drm_mode_create_hdmi_colorspace_property(_conn: u64, _supported: u64) -> i64 { 0 }
pub unsafe extern "sysv64" fn drm_connector_attach_colorspace_property(_conn: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_connector_attach_hdr_output_metadata_property(_conn: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_connector_attach_vrr_capable_property(_conn: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_connector_set_vrr_capable_property(_conn: u64, _v: bool) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_connector_update_edid_property(_conn: u64, _edid: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_edid_override_connector_update(_conn: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_connector_attach_encoder(conn: u64, enc: u64) -> i32 {
    if conn == 0 || enc == 0 { return -22; }
    let idx = unsafe { rd32(enc, 68) };
    if idx < 32 { let m = unsafe { rd32(conn, 1736) }; unsafe { wr32(conn, 1736, m | (1u32 << idx)); } }
    0
}
pub unsafe extern "sysv64" fn drm_object_attach_property(obj: u64, prop: u64, init_val: u64) -> i32 {
    if obj == 0 || prop == 0 { return -22; }
    unsafe {
        let mut props = rd64(obj, 8);
        if props == 0 { props = init_obj_props(obj); if props == 0 { return -12; } }
        let cnt = rd32(props, 0);
        if cnt >= 64 { return -28; }
        wr64(props, 8 + (cnt as usize) * 8, prop);
        wr64(props, 520 + (cnt as usize) * 8, init_val);
        wr32(props, 0, cnt + 1);
    }
    0
}
pub unsafe extern "sysv64" fn drm_object_property_set_value(obj: u64, prop: u64, val: u64) -> i32 {
    if obj == 0 || prop == 0 { return -22; }
    unsafe {
        let props = rd64(obj, 8);
        if props == 0 { return -22; }
        let cnt = rd32(props, 0);
        for i in 0..cnt as u64 {
            if rd64(props, 8 + (i as usize) * 8) == prop { wr64(props, 520 + (i as usize) * 8, val); return 0; }
        }
    }
    -22
}
pub unsafe extern "sysv64" fn drm_mode_object_find(dev: u64, _file: u64, id: u32, typ: u32) -> u64 {
    let t = MODE_OBJS.lock();
    for e in t.iter() {
        if e.used && e.id == id && (typ == 0 || e.typ == typ) {
            let _ = dev;
            return e.ptr;
        }
    }
    0
}
pub unsafe extern "sysv64" fn drm_mode_object_put(_obj: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_mode_set_name(_m: u64) {}
pub unsafe extern "sysv64" fn drm_mode_vrefresh(_m: u64) -> i32 { 60 }
pub unsafe extern "sysv64" fn drm_mode_create(_dev: u64) -> u64 {
    let m = crate::kheap::kzalloc(128) as u64;
    if m != 0 { let h = m + 64; unsafe { wr64(h, 0, h); wr64(h, 8, h); } }
    m
}
pub unsafe extern "sysv64" fn drm_mode_probed_add(conn: u64, mode: u64) {
    if conn == 0 || mode == 0 { return; }
    let head = conn + 184;
    let node = mode + 64;
    unsafe {
        let tail = rd64(head, 8);
        wr64(node, 0, head);
        wr64(node, 8, tail);
        wr64(tail, 0, node);
        wr64(head, 8, node);
    }
}
pub unsafe extern "sysv64" fn drm_helper_hpd_irq_event(dev: u64) -> bool {
    if dev == 0 { return false; }
    let mc = dev + 368;
    let head = mc + 256;
    let mut changed = false;
    let mut node = unsafe { rd64(head, 0) };
    let mut guard = 0;
    while node != head && node != 0 && guard < 64 {
        guard += 1;
        let conn = node - 32;
        let before = unsafe { rd32(conn, 176) };
        unsafe { let _ = drm_helper_probe_single_connector_modes(conn, 0, 0); }
        let after = unsafe { rd32(conn, 176) };
        if before != after { changed = true; }
        node = unsafe { rd64(node, 0) };
    }
    changed
}
pub unsafe extern "sysv64" fn drm_helper_probe_single_connector_modes(conn: u64, _max_w: u32, _max_h: u32) -> i32 {
    if conn == 0 { return -22; }
    let funcs = unsafe { rd64(conn, 416) };
    let detect = if funcs != 0 { unsafe { rd64(funcs, 16) } } else { 0 };
    let dev = unsafe { rd64(conn, 0) };
    let mc = dev + 368;
    let mut status = 0u32;
    unsafe { crate::linux_compat::mutex_lock(mc as *mut u8) };
    if detect != 0 {
        let f: unsafe extern "sysv64" fn(u64, bool) -> u32 = unsafe { core::mem::transmute(detect) };
        status = unsafe { f(conn, true) };
    }
    unsafe { wr32(conn, 176, status); }
    if status != 1 {
        unsafe { crate::linux_compat::mutex_unlock(mc as *mut u8) };
        return 0;
    }
    // Clear previous probed modes.
    let phead = conn + 184;
    unsafe { list_init(phead); }
    let helper = unsafe { rd64(conn, 1576) };
    let get_modes = if helper != 0 { unsafe { rd64(helper, 0) } } else { 0 };
    let mut n = 0i32;
    if get_modes != 0 {
        let f: unsafe extern "sysv64" fn(u64) -> i32 = unsafe { core::mem::transmute(get_modes) };
        n = unsafe { f(conn) };
    }
    unsafe { crate::linux_compat::mutex_unlock(mc as *mut u8) };
    // Move probed modes to the final modes list.
    let mhead = conn + 160;
    unsafe { list_init(mhead); }
    let mut node = unsafe { rd64(phead, 0) };
    let mut guard = 0;
    let mut moved = 0i32;
    while node != phead && node != 0 && guard < 256 {
        guard += 1;
        let next = unsafe { rd64(node, 0) };
        unsafe {
            let tail = rd64(mhead, 8);
            wr64(node, 0, mhead);
            wr64(node, 8, tail);
            wr64(tail, 0, node);
            wr64(mhead, 8, node);
        }
        moved += 1;
        node = next;
    }
    if n < moved { n = moved; }
    n
}
pub unsafe extern "sysv64" fn drm_add_modes_noedid(_conn: u64, _max_w: u32, _max_h: u32) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_kms_helper_poll_init(_dev: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_kms_helper_poll_disable(_dev: u64) {}
pub unsafe extern "sysv64" fn drm_kms_helper_poll_enable(_dev: u64) {}
pub unsafe extern "sysv64" fn drm_kms_helper_poll_fini(_dev: u64) {}
pub unsafe extern "sysv64" fn drm_crtc_enable_color_mgmt(_crtc: u64, _a: u32, _b: bool, _d: u32) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_mode_crtc_set_gamma_size(_crtc: u64, _size: u32) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_plane_cleanup(_plane: u64) {}
pub unsafe extern "sysv64" fn drm_plane_create_alpha_property(_plane: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_plane_create_blend_mode_property(_plane: u64, _modes: u32) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_plane_create_color_properties(_plane: u64, _enc: u32, _rng: u32, _def_enc: u32, _def_rng: u32) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_plane_create_rotation_property(_plane: u64, _rot: u32, _support: u32) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_vblank_init(_dev: u64, _num: u32) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_crtc_init_with_planes(dev: u64, crtc: u64, primary: u64, cursor: u64, funcs: u64, name: u64) -> i32 {
    if crtc == 0 { return -22; }
    unsafe {
        wr64(crtc, 0, dev);
        list_init(crtc + 16);
        wr64(crtc, 32, name);
        wr64(crtc, 128, primary);
        wr64(crtc, 136, cursor);
        wr64(crtc, 408, funcs);
        list_init(crtc + 1496);
        let id = new_mode_obj(crtc + 96, OBJ_CRTC);
        let mc0 = dev + 368;
        for off in [768usize, 776, 744] { let pr = rd64(mc0, off); if pr != 0 { drm_object_attach_property(crtc + 96, pr, 0); } }
        let mc = dev + 368;
        let idx = rd32(mc, 384);
        wr32(crtc, 144, ((idx >> 31) << 16) | 0); // index placeholder
        // insert crtc into mode_config.crtc_list
        let head = mc + 392;
        let tail = rd64(head, 8);
        wr64(tail, 0, crtc + 16);
        wr64(crtc + 16, 8, tail);
        wr64(crtc + 16, 0, head);
        wr64(head, 8, crtc + 16);
        wr32(mc, 384, idx + 1);
        // primary/cursor possible_crtcs
        if primary != 0 { let pcc = rd32(primary, 120); wr32(primary, 120, pcc | 1); }
        if cursor != 0 { let ccc = rd32(cursor, 120); wr32(cursor, 120, ccc | 1); }
        let _ = id;
    }
    0
}
pub unsafe extern "sysv64" fn drm_universal_plane_init(dev: u64, plane: u64, possible_crtcs: u32, funcs: u64, formats: u64, format_count: u32) -> i32 {
    if plane == 0 { return -22; }
    unsafe {
        wr64(plane, 0, dev);
        list_init(plane + 8);
        wr32(plane, 120, possible_crtcs);
        wr64(plane, 128, formats);
        wr32(plane, 136, format_count);
        wr64(plane, 184, funcs);
        // type/index patches are finalized by the caller; default overlay
        let id = new_mode_obj(plane + 88, OBJ_PLANE);
        let mc = dev + 368;
        for off in [656usize, 664, 672, 680, 688, 696, 704, 712, 720, 728, 736, 744, 752, 760] { let pr = rd64(mc, off); if pr != 0 { drm_object_attach_property(plane + 88, pr, 0); } }
        let pidx = rd32(mc, 336);
        wr32(plane, 1228, pidx);
        let head = mc + 344;
        let tail = rd64(head, 8);
        wr64(tail, 0, plane + 8);
        wr64(plane + 8, 8, tail);
        wr64(plane + 8, 0, head);
        wr64(head, 8, plane + 8);
        let n = rd32(mc, 336);
        wr32(mc, 336, n + 1);
    }
    0
}
pub unsafe extern "sysv64" fn drm_connector_init(dev: u64, conn: u64, funcs: u64, ctype: u32) -> i32 {
    if conn == 0 { return -22; }
    unsafe {
        wr64(conn, 0, dev);
        list_init(conn + 32);
        list_init(conn + 48);
        wr64(conn, 416, funcs);
        wr32(conn, 140, ctype);
        list_init(conn + 160);
        list_init(conn + 184);
        wr64(conn, 432, 0);
        let id = new_mode_obj(conn + 64, OBJ_CONN);
        let mc = dev + 368;
        for off in [608usize, 616, 624, 632, 640, 648, 760] { let pr = rd64(mc, off); if pr != 0 { drm_object_attach_property(conn + 64, pr, if off == 616 { 0 } else { 0 }); } }
        list_init(conn + 160);
        list_init(conn + 184);
        let head = mc + 256;
        let tail = rd64(head, 8);
        wr64(tail, 0, conn + 32);
        wr64(conn + 32, 8, tail);
        wr64(conn + 32, 0, head);
        wr64(head, 8, conn + 32);
        let n = rd32(mc, 236);
        wr32(mc, 236, n + 1);
        wr32(conn, 136, n + 1); // connector index
        let _ = id;
    }
    0
}
pub unsafe extern "sysv64" fn drm_connector_register(_conn: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_connector_attach_edid_property(conn: u64) -> i32 {
    if conn == 0 { return -22; }
    let dev = unsafe { rd64(conn, 0) }; let mc = dev + 368;
    let pr = unsafe { rd64(mc, 608) };
    if pr != 0 { unsafe { let _ = drm_object_attach_property(conn + 64, pr, 0); } }
    0
}
pub unsafe extern "sysv64" fn drm_connector_cleanup(_conn: u64) {}
pub unsafe extern "sysv64" fn drm_connector_unregister(_conn: u64) {}
pub unsafe extern "sysv64" fn drm_encoder_init(dev: u64, enc: u64, funcs: u64, etype: u32, name: u64) -> i32 {
    if enc == 0 { return -22; }
    unsafe {
        wr64(enc, 0, dev);
        list_init(enc + 8);
        list_init(enc + 88);
        wr32(enc, 64, etype);
        wr64(enc, 56, name);
        wr64(enc, 104, funcs);
        let id = new_mode_obj(enc + 24, OBJ_ENC);
        let mc = dev + 368;
        let head = mc + 320;
        let tail = rd64(head, 8);
        wr64(tail, 0, enc + 8);
        wr64(enc + 8, 8, tail);
        wr64(enc + 8, 0, head);
        wr64(head, 8, enc + 8);
        let n = rd32(mc, 312);
        wr32(mc, 312, n + 1);
        wr32(enc, 68, n);
        let _ = id;
    }
    0
}
pub unsafe extern "sysv64" fn drm_encoder_cleanup(_enc: u64) {}
pub unsafe extern "sysv64" fn drm_simple_encoder_init(dev: u64, enc: u64, etype: u32) -> i32 {
    unsafe { drm_encoder_init(dev, enc, 0, etype, 0) }
}
pub unsafe extern "sysv64" fn drm_connector_list_iter_begin(dev: u64) -> u64 { dev }
pub unsafe extern "sysv64" fn drm_connector_list_iter_end(_it: u64) {}
pub unsafe extern "sysv64" fn drm_connector_list_iter_next(_it: u64) -> u64 { 0 }
pub unsafe extern "sysv64" fn drm_connector_atomic_hdr_metadata_equal(_a: u64, _b: u64) -> bool { true }

// ---- GEM ----
pub unsafe extern "sysv64" fn drm_gem_private_object_init(dev: u64, obj: u64, size: usize) {
    if obj == 0 { return; }
    unsafe {
        zero(obj, 384);
        wr32(obj, 0, 1);   // refcount
        wr32(obj, 4, 1);   // handle_count
        wr64(obj, 8, dev);
        wr64(obj, 16, 0);
        // vma_node @24: reset fields; vm_lock zero, vm_node @32 (start@40,size@48), vm_files @200?
        list_init(obj + 24 + 176);
        wr64(obj, 216, size as u64);
        wr32(obj, 224, 0);
    }
}
pub unsafe extern "sysv64" fn drm_gem_object_release(obj: u64) {
    if obj == 0 { return; }
    let node = obj + 24;
    let mut t = NODES.lock();
    for e in t.iter_mut() { if e.used && e.node == node { *e = NO_NODE; } }
}
pub unsafe extern "sysv64" fn drm_gem_object_free(kref: u64) {
    if kref == 0 { return; }
    let obj = kref; // kref is at obj+0
    unsafe {
        let funcs = rd64(obj, 352);
        if funcs != 0 {
            let ff = rd64(funcs, 0);
            if ff != 0 {
                let f: unsafe extern "sysv64" fn(u64) = core::mem::transmute(ff);
                f(obj);
                return;
            }
        }
        crate::kheap::kfree(obj as *mut u8);
    }
}
pub unsafe extern "sysv64" fn drm_gem_handle_create(filep: u64, obj: u64, handlep: u64) -> i32 {
    if filep == 0 || obj == 0 || handlep == 0 { return -22; }
    let idx = match FILES.lock().iter().position(|e| e.used && e.filep == filep) { Some(i) => i, None => return -22 };
    let handle;
    {
        let mut t = FILES.lock();
        let rec = &mut t[idx];
        if rec.nh >= rec.handles.len() { return -24; }
        handle = NEXT_MOID.fetch_add(1, core::sync::atomic::Ordering::Relaxed).max(1);
        rec.handles[rec.nh] = (handle, obj);
        rec.nh += 1;
    }
    unsafe {
        wr32(handlep, 0, handle);
        let hc = rd32(obj, 4);
        wr32(obj, 4, hc.saturating_add(1));
        gem_get(obj);
    }
    0
}
pub unsafe extern "sysv64" fn drm_gem_object_lookup(filep: u64, handle: u32) -> u64 {
    unsafe { gem_lookup(filep, handle) }
}
pub unsafe extern "sysv64" fn drm_gem_create_mmap_offset(obj: u64) -> i32 {
    if obj == 0 { return -22; }
    let node = obj + 24;
    let size = unsafe { rd64(obj, 216) };
    let pages = (size + 4095) / 4096;
    let start = NEXT_OFFSET.fetch_add(0x10000, core::sync::atomic::Ordering::Relaxed);
    unsafe {
        wr64(node, 16, start); // vm_node.start
        wr64(node, 24, pages); // vm_node.size
    }
    let mut t = NODES.lock();
    if let Some(e) = t.iter_mut().find(|e| !e.used) {
        *e = NodeRec { used: true, node, start, pages };
        drop(t);
        0
    } else { drop(t); -12 }
}
pub unsafe extern "sysv64" fn drm_gem_create_mmap_offset_size(obj: u64, size: usize) -> i32 {
    if obj != 0 { unsafe { wr64(obj, 216, size as u64); } }
    unsafe { drm_gem_create_mmap_offset(obj) }
}
pub unsafe extern "sysv64" fn drm_gem_free_mmap_offset(obj: u64) {
    if obj == 0 { return; }
    let node = obj + 24;
    let mut t = NODES.lock();
    for e in t.iter_mut() { if e.used && e.node == node { *e = NO_NODE; } }
}
pub unsafe extern "sysv64" fn drm_vma_offset_lookup_locked(_mgr: u64, start: u64, pages: u64) -> u64 {
    let t = NODES.lock();
    for e in t.iter() {
        if e.used && start >= e.start && start < e.start + e.pages && start + pages <= e.start + e.pages {
            return e.node;
        }
    }
    0
}
pub unsafe extern "sysv64" fn drm_vma_node_is_allowed(_node: u64, _file: u64) -> bool { true }
pub unsafe extern "sysv64" fn drm_vma_node_allow(_node: u64, _file: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_vma_node_allow_once(_node: u64, _file: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_vma_node_revoke(_node: u64, _file: u64) {}
pub unsafe extern "sysv64" fn drm_gem_mmap_obj(obj: u64, size: usize, vma: u64) -> i32 {
    if obj == 0 || vma == 0 { return -22; }
    unsafe {
        let funcs = rd64(obj, 352);
        let vm_ops = if funcs != 0 { rd64(funcs, 112) } else { 0 };
        wr64(vma, 72, vm_ops);
        wr64(vma, 96, obj); // vm_private_data
        wr64(vma, 80, (rd64(obj + 24, 16) << 12) >> 12); // pgoff preserved/start page
        let flags = rd64(vma, 32);
        wr64(vma, 32, flags | 0x00000040 | 0x00002000 | 0x00000000); // VM_DONTEXPAND|VM_DONTDUMP
        gem_get(obj);
        let _ = size;
    }
    0
}
pub unsafe extern "sysv64" fn drm_gem_vm_open(vma: u64) {
    if vma == 0 { return; }
    let obj = unsafe { rd64(vma, 96) };
    unsafe { gem_get(obj) };
}
pub unsafe extern "sysv64" fn drm_gem_vm_close(vma: u64) {
    if vma == 0 { return; }
    let obj = unsafe { rd64(vma, 96) };
    unsafe { gem_put(obj) };
}
pub unsafe extern "sysv64" fn drm_gem_mmap(_file: u64, _vma: u64) -> i32 { -22 }
pub unsafe extern "sysv64" fn drm_gem_map_attach(_obj: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_gem_map_detach(_obj: u64) {}
pub unsafe extern "sysv64" fn drm_gem_map_dma_buf(_a: u64, _d: u32) -> u64 { 0 }
pub unsafe extern "sysv64" fn drm_gem_unmap_dma_buf(_a: u64, _s: u64, _d: u32) {}
pub unsafe extern "sysv64" fn drm_gem_prime_import(_dev: u64, _dma: u64) -> u64 { 0 }
pub unsafe extern "sysv64" fn drm_gem_prime_export(_obj: u64, _flags: i32) -> u64 { 0 }
pub unsafe extern "sysv64" fn drm_gem_prime_import_sg_table(_dev: u64, _a: u64, _sgt: u64) -> u64 { 0 }
pub unsafe extern "sysv64" fn drm_gem_prime_fd_to_handle(_dev: u64, _file: u64, _fd: i32, _handle: u64) -> i32 { -38 }
pub unsafe extern "sysv64" fn drm_gem_prime_handle_to_fd(_dev: u64, _file: u64, _handle: u32, _flags: u32, _fd: u64) -> i32 { -38 }
pub unsafe extern "sysv64" fn drm_prime_gem_destroy(_obj: u64, _sgt: u64) {}
pub unsafe extern "sysv64" fn drm_prime_pages_to_sg(_dev: u64, _pages: u64, _nr: u32) -> u64 { 0 }
pub unsafe extern "sysv64" fn drm_framebuffer_init(_dev: u64, _fb: u64, _funcs: u64, _mode: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_framebuffer_cleanup(_fb: u64) {}
pub unsafe extern "sysv64" fn drm_helper_mode_fill_fb_struct(_dev: u64, _fb: u64, _mode: u64) {}

pub unsafe extern "sysv64" fn drm_modeset_acquire_init(_ctx: u64, _flags: u32) {}
pub unsafe extern "sysv64" fn drm_modeset_acquire_fini(_ctx: u64) {}
pub unsafe extern "sysv64" fn drm_modeset_drop_locks(_ctx: u64) {}
pub unsafe extern "sysv64" fn drm_modeset_backoff(_ctx: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_modeset_lock_all(_dev: u64) {}
pub unsafe extern "sysv64" fn drm_modeset_lock_all_ctx(_dev: u64, _ctx: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_modeset_unlock_all(_dev: u64) {}
pub unsafe extern "sysv64" fn drm_file_get_master(_file: u64) -> u64 { 0 }
pub unsafe extern "sysv64" fn drm_master_put(_m: u64) {}
pub unsafe extern "sysv64" fn drm_compat_ioctl(_file: u64, _cmd: u32, _arg: u64) -> i64 { -25 }
pub unsafe extern "sysv64" fn drm_format_info(_fmt: u32) -> u64 { 0 }

pub unsafe extern "sysv64" fn drm_mode_config_funcs_noop() {}

pub unsafe extern "sysv64" fn __drm_atomic_helper_connector_destroy_state(_a:u64,_b:u64) {}
pub unsafe extern "sysv64" fn __drm_atomic_helper_connector_duplicate_state(_a:u64) -> u64 { 0 }
pub unsafe extern "sysv64" fn __drm_atomic_helper_connector_reset(_a:u64,_b:u64) {}
pub unsafe extern "sysv64" fn __drm_atomic_helper_crtc_destroy_state(_a:u64,_b:u64) {}
pub unsafe extern "sysv64" fn __drm_atomic_helper_crtc_duplicate_state(_a:u64) -> u64 { 0 }
pub unsafe extern "sysv64" fn __drm_atomic_helper_plane_destroy_state(_a:u64,_b:u64) {}
pub unsafe extern "sysv64" fn drm_property_blob_put(_a:u64) {}
pub unsafe extern "sysv64" fn drm_property_blob_get(_a:u64) -> u64 { _a }
pub unsafe extern "sysv64" fn drm_property_lookup_blob(_dev:u64,_id:u32) -> u64 { 0 }
pub unsafe extern "sysv64" fn drm_fbdev_ttm_driver_fbdev_probe(_a:u64) -> i64 { -19 }
pub unsafe extern "sysv64" fn drm_atomic_helper_swap_state(_a:u64,_b:bool) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_plane_create_blend_mode_property_dummy() {}

pub unsafe extern "sysv64" fn drm_crtc_cleanup(_a:u64) {}
pub unsafe extern "sysv64" fn drm_kms_helper_hotplug_event(_a:u64) {}
pub unsafe extern "sysv64" fn drm_mm_print(_a:u64,_b:u64,_c:u64) {}
pub unsafe extern "sysv64" fn drm_helper_mode_fill_fb_struct_dummy() {}

pub unsafe extern "sysv64" fn drm_atomic_state_alloc(dev: u64) -> u64 {
    let st = crate::kheap::kzalloc(128) as u64;
    if st != 0 { unsafe { wr64(st, 8, dev); wr32(st, 0, 1); } }
    st
}
pub unsafe extern "sysv64" fn drm_atomic_state_init(_dev: u64, _st: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_atomic_state_default_clear(_st: u64) {}
pub unsafe extern "sysv64" fn drm_atomic_state_default_release(_st: u64) {}
pub unsafe extern "sysv64" fn __drm_atomic_state_free(kref: u64) {
    if kref != 0 { crate::kheap::kfree(kref as *mut u8); }
}
pub unsafe extern "sysv64" fn drm_atomic_commit(_st: u64) -> i32 { 0 }
pub unsafe extern "sysv64" fn drm_atomic_state_free(st: u64) { unsafe { __drm_atomic_state_free(st) }; }

pub unsafe extern "sysv64" fn vmf_insert_pfn(vma: u64, addr: u64, pfn: u64) -> i32 {
    if vma == 0 || addr & 4095 != 0 { return 2; }
    let prot = unsafe { rd64(vma, 24) };
    let mut flags = crate::arch::x86_64::paging::PRESENT | crate::arch::x86_64::paging::USER;
    if prot & 2 != 0 { flags |= crate::arch::x86_64::paging::WRITABLE; }
    if prot & (1 << 63) != 0 { flags |= crate::arch::x86_64::paging::NX; }
    if prot & (1 << 3) != 0 { flags |= 1 << 3; }
    if prot & (1 << 4) != 0 { flags |= 1 << 4; }
    let root = crate::arch::x86_64::paging::PageTableRoot::current();
    let phys = crate::arch::x86_64::phys::Identity;
    let pa = pfn << 12;
    match root.map_page(&phys, addr, pa, flags) {
        Ok(()) => 0x100,
        Err(e) if e == crate::errno::EEXIST => 0x100,
        Err(_) => 2,
    }
}
pub unsafe extern "sysv64" fn vmf_insert_mixed(vma: u64, addr: u64, pfn: u64) -> i32 {
    unsafe { vmf_insert_pfn(vma, addr, pfn) }
}
pub unsafe extern "sysv64" fn vmf_insert_pfn_prot(vma: u64, addr: u64, pfn: u64, _prot: u64) -> i32 {
    unsafe { vmf_insert_pfn(vma, addr, pfn) }
}
