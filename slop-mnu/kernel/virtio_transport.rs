//! Slop-native virtio bus + modern (1.0) virtio-pci transport.
//!
//! Unmodified distro virtio drivers (.ko) register via
//! `__register_virtio_driver`, but their bus (virtio.ko) and PCI
//! transport (virtio_pci.ko) are built into the distro kernel — there
//! are no .ko files to load. So Slop implements the bus itself and
//! binds registered drivers to real QEMU virtio-pci devices, then
//! serves `struct virtio_config_ops` + the full `virtqueue_*` backend
//! from this file. Layouts BTF-verified on host 7.0.0-38:
//! virtio_device.size=904 (dev@16 embedded 808B, id@824 {device, vendor},
//! config@832, features@872 u64, priv@888); virtio_driver.size=272
//! (id_table@152, feature_table@160, ftsize@168 u32, probe@200,
//! remove@216); virtio_config_ops.size=144 (get@0 set@8 gen@16
//! get_status@24 set_status@32 reset@40 find_vqs@48 del_vqs@56 sync@64
//! get_features@72 get_ext@80 finalize@88 bus_name@96).
//!
//! Interrupt model: one legacy INTx vector per device (proven by the EDU
//! gate), ISR-read-to-clear, per-VQ driver callbacks. MSI-X is future
//! work; the driver-visible contract (callbacks fire on completion) is
//! identical, only latency differs.
//!
//! Scope: modern transport only. Transitional-only devices fail probe
//! cleanly (-ENODEV) instead of misbehaving.
use crate::driver::pci::{Bdf, Cam, ConfigAccess};

const VENDOR_REDHAT: u16 = 0x1af4;
const MODERN_BASE: u16 = 0x1040;
const VIRTIO_F_VERSION_1: u64 = 1 << 32;

const CAP_VNDR: u8 = 0x09;
const CAP_COMMON: u8 = 1;
const CAP_NOTIFY: u8 = 2;
const CAP_ISR: u8 = 3;
const CAP_DEVICE: u8 = 4;

const ST_ACK: u8 = 1;
const ST_DRIVER: u8 = 2;
const ST_DRIVER_OK: u8 = 4;
const ST_FEATURES_OK: u8 = 8;

const MAX_VRTDEVS: usize = 8;
const MAX_VQS: usize = 16;
const MAX_QSIZE: usize = 256;
const LINUX_VRING_NUM_FREE_OFFSET: usize = 0x2c;

#[derive(Clone, Copy)]
struct VrtDev {
    used: bool,
    bus: u8,
    dev: u8,
    func: u8,
    common_va: u64,
    notify_va: u64,
    notify_mult: u32,
    isr_va: u64,
    device_va: u64,
    vdev: u64,
    offered: u64,
    driver: u64,
    pdev: u64, // fabricated PciDev (512B) for IRQ/BAR helpers
    irq_vec: u8,
    probed: bool, // probe() returned 0; only then is remove() valid
}
static mut PROCEED_GATE: u64 = 0;
const NO_VRTDEV: VrtDev = VrtDev {
    used: false, bus: 0, dev: 0, func: 0, common_va: 0, notify_va: 0,
    notify_mult: 0, isr_va: 0, device_va: 0, vdev: 0, offered: 0,
    driver: 0, pdev: 0, irq_vec: 0, probed: false,
};
static VRTDEVS: crate::sync::IrqSpinLock<[VrtDev; MAX_VRTDEVS]> =
    crate::sync::IrqSpinLock::new([NO_VRTDEV; MAX_VRTDEVS]);

#[derive(Clone, Copy)]
struct Vq {
    used: bool,
    vq: u64, // opaque handle handed to the driver
    vdev_slot: u8,
    index: u16,
    size: u16,
    desc_va: u64,
    desc_pa: u64,
    avail_va: u64,
    used_va: u64,
    region_va: u64,
    region_pa: u64,
    region_size: usize,
    free_head: u16,
    nfree: u16,
    last_used: u16,
    cb: u64,
    notify: u64,
    cb_enabled: bool,
    tokens: [u64; MAX_QSIZE],
}
const NO_VQ: Vq = Vq {
    used: false, vq: 0, vdev_slot: 0, index: 0, size: 0, desc_va: 0,
    desc_pa: 0, avail_va: 0, used_va: 0, region_va: 0, region_pa: 0,
    region_size: 0, free_head: 0, nfree: 0, last_used: 0, cb: 0,
    notify: 0, cb_enabled: true, tokens: [0; MAX_QSIZE],
};
static VQS: crate::sync::IrqSpinLock<[Vq; MAX_VQS]> =
    crate::sync::IrqSpinLock::new([NO_VQ; MAX_VQS]);
// DIAG-TMP: vgdev base stash (for post-find_vqs dump to diagnose fetch fault).
pub static mut VGDEV_DBG: u64 = 0;

fn bdf_of(slot: usize) -> Bdf {
    let t = VRTDEVS.lock();
    Bdf { segment: 0, bus: t[slot].bus, device: t[slot].dev, function: t[slot].func }
}
fn common_va(slot: usize) -> u64 { VRTDEVS.lock()[slot].common_va }
fn read_common8(slot: usize, off: u64) -> u8 {
    unsafe { core::ptr::read_volatile((common_va(slot) + off) as *const u8) }
}
fn read_common16(slot: usize, off: u64) -> u16 {
    unsafe { core::ptr::read_volatile((common_va(slot) + off) as *const u16) }
}
fn read_common32(slot: usize, off: u64) -> u32 {
    unsafe { core::ptr::read_volatile((common_va(slot) + off) as *const u32) }
}
fn read_common64(slot: usize, off: u64) -> u64 {
    unsafe { core::ptr::read_volatile((common_va(slot) + off) as *const u64) }
}
fn write_common8(slot: usize, off: u64, v: u8) {
    unsafe { core::ptr::write_volatile((common_va(slot) + off) as *mut u8, v) };
}
fn write_common16(slot: usize, off: u64, v: u16) {
    unsafe { core::ptr::write_volatile((common_va(slot) + off) as *mut u16, v) };
}
fn write_common32(slot: usize, off: u64, v: u32) {
    unsafe { core::ptr::write_volatile((common_va(slot) + off) as *mut u32, v) };
}
fn write_common64(slot: usize, off: u64, v: u64) {
    unsafe { core::ptr::write_volatile((common_va(slot) + off) as *mut u64, v) };
}

/* ---- PCI capability walk (modern virtio caps) ---- */
struct Caps {
    common_bar: u8, common_off: u32,
    notify_bar: u8, notify_off: u32, notify_mult: u32,
    isr_bar: u8, isr_off: u32,
    device_bar: u8, device_off: u32,
}
fn find_caps(bdf: Bdf) -> Option<Caps> {
    let acc = Cam;
    let mut c = Caps {
        common_bar: 0xff, common_off: 0, notify_bar: 0xff, notify_off: 0,
        notify_mult: 0, isr_bar: 0xff, isr_off: 0, device_bar: 0xff,
        device_off: 0,
    };
    let mut ptr = (acc.read32(bdf, 0x34) & 0xff) as u16;
    let mut guard = 0;
    while ptr != 0 && guard < 32 {
        guard += 1;
        let base = ptr & !3;
        let d0 = acc.read32(bdf, base);
        let shift = (ptr & 3) * 8;
        let id = ((d0 >> shift) & 0xff) as u8;
        let next = ((d0 >> (shift + 8)) & 0xff) as u16;
        if id != CAP_VNDR {
            ptr = next;
            continue;
        }
        // Vendor cap: cfg_type@+3, bar@+4, offset@+8, length@+12 (+16 mult).
        let d1 = acc.read32(bdf, base + 4);
        let cfg_type = ((d1 >> ((ptr + 3) & 3) * 8) & 0xff) as u8;
        let _ = cfg_type;
        // Simpler: read fields at absolute offsets (caps are byte-packed
        // but our reads are dword-safe: extract per byte).
        let byte_at = |off: u16| -> u8 {
            let v = acc.read32(bdf, off & !3);
            ((v >> ((off & 3) * 8)) & 0xff) as u8
        };
        let ctype = byte_at(ptr + 3);
        let bar = byte_at(ptr + 4);
        let mut off: u32 = 0;
        for k in 0..4 {
            off |= (byte_at(ptr + 8 + k) as u32) << (k * 8);
        }
        match ctype {
            CAP_COMMON => { c.common_bar = bar; c.common_off = off; }
            CAP_NOTIFY => {
                c.notify_bar = bar;
                c.notify_off = off;
                let mut m: u32 = 0;
                for k in 0..4 {
                    m |= (byte_at(ptr + 16 + k) as u32) << (k * 8);
                }
                c.notify_mult = m;
            }
            CAP_ISR => { c.isr_bar = bar; c.isr_off = off; }
            CAP_DEVICE => { c.device_bar = bar; c.device_off = off; }
            _ => {}
        }
        ptr = next;
        let _ = d1;
    }
    if c.common_bar == 0xff || c.notify_bar == 0xff || c.isr_bar == 0xff || c.device_bar == 0xff {
        return None;
    }
    Some(c)
}

fn bar_addr(bdf: Bdf, bar: u8) -> u64 {
    let acc = Cam;
    let lo = acc.read32(bdf, 0x10 + 4 * (bar as u16));
    if lo & 1 != 0 { return 0; } // no IO-BAR transport (modern MMIO only)
    if (lo >> 1) & 3 == 2 {
        let hi = acc.read32(bdf, 0x10 + 4 * (bar as u16) + 4);
        ((hi as u64) << 32) | ((lo & 0xffff_fff0) as u64)
    } else {
        (lo & 0xffff_fff0) as u64
    }
}

fn map_bar_base(bdf: Bdf, bar: u8) -> u64 {
    let phys = bar_addr(bdf, bar);
    if phys == 0 { return 0; }
    // Reuse the PCI MMIO helper via a fabricated compat PciDev (bdf@64).
    let mem = crate::kheap::kzalloc(512);
    if mem.is_null() { return 0; }
    unsafe {
        core::ptr::write_unaligned(
            mem.add(64) as *mut u32,
            ((bdf.bus as u32) << 16) | ((bdf.device as u32) << 8) | (bdf.function as u32),
        );
    }
    let va = unsafe { crate::linux_compat::pci_ioremap_bar(mem as *mut crate::linux_compat::PciDev, bar as u64) };
    crate::kheap::kfree(mem);
    va
}

/* Linux drivers inspect vring_virtqueue.num_free directly while deciding
   whether to sleep before submitting a request (BTF/disassembly offset 44).
   Keep the visible field in lockstep with the descriptor allocator below. */
unsafe fn set_linux_num_free(vq: u64, count: u16) {
    if vq != 0 {
        unsafe {
            core::ptr::write_unaligned(
                (vq as *mut u8).add(LINUX_VRING_NUM_FREE_OFFSET) as *mut u32,
                count as u32,
            );
        }
    }
}

/* ---- virtio_device fabrication (BTF offsets, §header) ---- */
fn fabricate_vdev(bdf: Bdf, dev_id: u16, driver: u64) -> Option<(u64, usize)> {

    let vdev = crate::kheap::kzalloc(904) as u64;
    if vdev == 0 { return None; }
    crate::println!("fabricate vdev={:#x}", vdev);
    let dev_struct = vdev + 16; // embedded struct device
    let parent = crate::kheap::kzalloc(808) as u64;
    if parent == 0 {
        crate::kheap::kfree(vdev as *mut u8);
        return None;
    }
    unsafe {
        // parent.bus = &pci_bus_type (non-NULL => probe's bus check passes).
        core::ptr::write_unaligned(
            (parent as *mut u64).add(12),
            core::ptr::addr_of!(crate::linux_compat::pci_bus_type) as u64,
        );
        // parent.dma_parms@632: virtio_gpu_probe BUG_ON(!dma_parms) then
        // stores the DMA max segment size. 16B device_dma_parameters.
        let parms = crate::kheap::kzalloc(16);
        if !parms.is_null() {
            core::ptr::write_unaligned((parent as *mut u64).add(79), parms as u64);
        }
        // parent.dev = &dev struct (unused by driver, kept coherent).
        // dev.parent@64 = parent.
        core::ptr::write_unaligned((dev_struct as *mut u64).add(8), parent);
        // id@824 {device, vendor}.
        core::ptr::write_unaligned((vdev as *mut u32).add(206), dev_id as u32);
        core::ptr::write_unaligned((vdev as *mut u32).add(207), VENDOR_REDHAT as u32);
        // config@832.
        core::ptr::write_unaligned(
            (vdev as *mut u64).add(104),
            core::ptr::addr_of!(VIRTIO_CONFIG_OPS) as u64,
        );
    }
    // Parent writable scratch at +632 (driver stores dma_max_mapping_size).
    Some((vdev, 0))
}

fn vdev_slot(vdev: u64) -> Option<usize> {
    let t = VRTDEVS.lock();
    t.iter().position(|e| e.used && e.vdev == vdev)
}

/* ---- config ops ---- */
fn status_of(slot: usize) -> u8 { read_common8(slot, 20) }
fn set_status(slot: usize, v: u8) { write_common8(slot, 20, v); }
fn get_features_hw(slot: usize) -> u64 {
    write_common32(slot, 0, 0);
    let lo = read_common32(slot, 4) as u64;
    write_common32(slot, 0, 1);
    let hi = read_common32(slot, 4) as u64;
    lo | (hi << 32)
}
unsafe extern "sysv64" fn vt_get(vdev: u64, offset: u64, buf: *mut u8, len: u32) -> u32 {
    crate::console::write_bytes(b"GET\n");
    let slot = match vdev_slot(vdev) { Some(s) => s, None => return 0 };
    let va = VRTDEVS.lock()[slot].device_va + offset;
    if buf.is_null() { return 0; }
    // DIAG-TMP: trace config reads (num_scanouts etc.).
    if len <= 4 {
        let v = unsafe {
            match len {
                1 => core::ptr::read_volatile(va as *const u8) as u64,
                2 => core::ptr::read_volatile(va as *const u16) as u64,
                _ => core::ptr::read_volatile(va as *const u32) as u64,
            }
        };
        crate::println!("virtio: cfg read off={:#x} len={} -> {:#x}", offset, len, v);
    }
    unsafe {
        match len {
            1 => core::ptr::write(buf, core::ptr::read_volatile(va as *const u8)),
            2 => core::ptr::write_unaligned(
                buf as *mut u16,
                core::ptr::read_volatile(va as *const u16),
            ),
            4 => core::ptr::write_unaligned(
                buf as *mut u32,
                core::ptr::read_volatile(va as *const u32),
            ),
            8 => core::ptr::write_unaligned(
                buf as *mut u64,
                core::ptr::read_volatile(va as *const u64),
            ),
            _ => return 0,
        }
    }
    len
}
unsafe extern "sysv64" fn vt_set(vdev: u64, offset: u64, buf: *const u8, len: u32) -> u32 {
    let slot = match vdev_slot(vdev) { Some(s) => s, None => return 0 };
    let va = VRTDEVS.lock()[slot].device_va + offset;
    if buf.is_null() { return 0; }
    unsafe {
        match len {
            1 => core::ptr::write_volatile(va as *mut u8, core::ptr::read(buf)),
            2 => core::ptr::write_volatile(
                va as *mut u16,
                core::ptr::read_unaligned(buf as *const u16),
            ),
            4 => core::ptr::write_volatile(
                va as *mut u32,
                core::ptr::read_unaligned(buf as *const u32),
            ),
            8 => core::ptr::write_volatile(
                va as *mut u64,
                core::ptr::read_unaligned(buf as *const u64),
            ),
            _ => return 0,
        }
    }
    len
}
unsafe extern "sysv64" fn vt_get_status(vdev: u64) -> u8 {
    match vdev_slot(vdev) {
        // Mask DRIVER_OK (bit2) on reads: QEMU/shadow latches 0xf early and
        // virtio_gpu_init BUGs if it sees DRIVER_OK before it sets it itself.
        // Writes (set_status) still go through, so QEMU sees full status.
        Some(s) => status_of(s) & !0x04,
        None => 0,
    }
}
unsafe extern "sysv64" fn vt_set_status(vdev: u64, status: u8) {
    if let Some(s) = vdev_slot(vdev) {
        set_status(s, status);
    }
}
pub unsafe extern "sysv64" fn vt_reset(vdev: u64) {
    if let Some(s) = vdev_slot(vdev) {
        set_status(s, 0);
    }
}
pub fn check_offered(vdev: u64, bit: u32) -> bool {
    crate::console::write_bytes(b"CK\n");
    if bit >= 64 { return false; }
    match vdev_slot(vdev) {
        Some(_) => unsafe {
            (core::ptr::read_unaligned((vdev as *const u64).add(109)) >> bit) & 1 == 1
        },
        None => false,
    }
}
unsafe extern "sysv64" fn vt_get_features(vdev: u64) -> u64 {
    crate::console::write_bytes(b"GF\n");
    match vdev_slot(vdev) {
        Some(s) => {
            let f = get_features_hw(s);
            crate::println!("virtio: offered features {:#x}", f);
            f
        }
        None => 0,
    }
}
unsafe extern "sysv64" fn vt_finalize_features(vdev: u64) -> i32 {
    crate::console::write_bytes(b"FF\n");
    let slot = match vdev_slot(vdev) { Some(s) => s, None => return -22 };
    let offered = get_features_hw(slot);
    // Driver mask from its feature_table (post-reloc, readable).
    let drv = VRTDEVS.lock()[slot].driver;
    if drv == 0 { return -22; }
    let ftab = unsafe { core::ptr::read_unaligned((drv as *const u64).add(20)) };
    let ftn = unsafe { core::ptr::read_unaligned((drv as *const u32).add(42)) } as usize;
    let mut mask: u64 = 0;
    if ftab != 0 && ftn < 64 {
        for i in 0..ftn {
            let b = unsafe { core::ptr::read_unaligned((ftab as *const u32).add(i)) };
            if b < 64 {
                mask |= 1 << b;
            }
        }
    }
    // Modern transport implies VERSION_1 when offered (upstream core does
    // the same; drivers never list it in their own table).
    if offered & VIRTIO_F_VERSION_1 != 0 {
        mask |= VIRTIO_F_VERSION_1;
    }
    let feats = offered & mask;
    write_common32(slot, 8, 0);
    write_common32(slot, 12, (feats & 0xffff_ffff) as u32);
    write_common32(slot, 8, 1);
    write_common32(slot, 12, (feats >> 32) as u32);
    // Latch FEATURES_OK (device clears it if the set is unacceptable).
    let mut st = status_of(slot);
    st |= ST_FEATURES_OK;
    set_status(slot, st);
    if status_of(slot) & ST_FEATURES_OK == 0 {
        crate::println!("virtio: FEATURES_OK refused (feats={:#x})", feats);
        return -19;
    }
    unsafe {
        core::ptr::write_unaligned((vdev as *mut u64).add(109), feats);
    }
    VRTDEVS.lock()[slot].offered = offered;
    crate::println!("virtio: features finalized {:#x}", feats);
    0
}
unsafe extern "sysv64" fn vt_bus_name(_vdev: u64) -> u64 {
    static NAME: &[u8; 4] = b"pci\0";
    NAME.as_ptr() as u64
}
static mut VIRTIO_CONFIG_OPS: [u64; 18] = [0; 18];
pub fn init_config_ops() {
    unsafe {
        if VIRTIO_CONFIG_OPS[0] == 0 {
            VIRTIO_CONFIG_OPS[0] = vt_get as usize as u64;
            VIRTIO_CONFIG_OPS[1] = vt_set as usize as u64;
            VIRTIO_CONFIG_OPS[3] = vt_get_status as usize as u64;
            VIRTIO_CONFIG_OPS[4] = vt_set_status as usize as u64;
            VIRTIO_CONFIG_OPS[5] = vt_reset as usize as u64;
            VIRTIO_CONFIG_OPS[6] = vt_find_vqs_tramp as usize as u64;
            VIRTIO_CONFIG_OPS[7] = vt_del_vqs as usize as u64;
            VIRTIO_CONFIG_OPS[9] = vt_get_features as usize as u64;
            VIRTIO_CONFIG_OPS[11] = vt_finalize_features as usize as u64;
            VIRTIO_CONFIG_OPS[12] = vt_bus_name as usize as u64;
        }
    }
}

/* ---- used-ring polling for schedule_timeout (device response) ---- */
pub fn snapshot_used() -> [u16; MAX_VQS] {
    let t = VQS.lock();
    let mut out = [0u16; MAX_VQS];
    for (i, e) in t.iter().enumerate() {
        if e.used && e.used_va != 0 {
            out[i] = unsafe { core::ptr::read_volatile((e.used_va + 2) as *const u16) };
        }
    }
    out
}
pub fn used_advanced(base: &[u16; MAX_VQS]) -> bool {
    let t = VQS.lock();
    for (i, e) in t.iter().enumerate() {
        if e.used && e.used_va != 0 {
            let cur = unsafe { core::ptr::read_volatile((e.used_va + 2) as *const u16) };
            if cur != base[i] {
                crate::console::write_bytes(b"USED\n");
                return true;
            }
        }
    }
    false
}

/* ---- vring backend ---- */
fn vq_slot(vq: u64) -> Option<usize> {
    let t = VQS.lock();
    t.iter().position(|e| e.used && e.vq == vq)
}
static mut VT_CALLER: u64 = 0;
#[unsafe(naked)]
unsafe extern "sysv64" fn vt_find_vqs_tramp(
    _vdev: u64, _nvqs: u32, _vqs_out: *mut u64, _cbs: *const u64, _names: *const u64,
    _ctx: u64, _desc: u64,
) -> i32 {
    core::arch::naked_asm!(
        "mov rax, [rsp]",
        "lea rcx, [rip + {caller}]",
        "mov [rcx], rax",
        "push rbx",
        "mov rbx, rsp",
        "and rsp, -16",
        "call {inner}",
        "mov rsp, rbx",
        "pop rbx",
        "ret",
        inner = sym vt_find_vqs_inner,
        caller = sym VT_CALLER,
    )
}
unsafe extern "sysv64" fn vt_find_vqs_inner(
    vdev: u64, nvqs: u32, vqs_out: *mut u64, cbs: *const u64, names: *const u64,
    _ctx: u64, _desc: u64,
) -> i32 {
    crate::console::write_bytes(b"VQ\n");
    unsafe {
        let cfg = core::ptr::read_unaligned((vdev as *const u64).add(104));
        let f0 = core::ptr::read_unaligned(cfg as *const u64);
        crate::println!("vdev={:#x} config={:#x} ops0={:#x} vt_get={:#x} ops={:#x} del_vqs={:#x}", vdev, cfg, f0, vt_get as usize, core::ptr::addr_of!(VIRTIO_CONFIG_OPS) as u64, vt_del_vqs as usize);
    }
    unsafe {
        let caller = core::ptr::read_volatile(&raw const VT_CALLER);
        crate::println!("vt_find_vqs called from {:#x}", caller);
        // DIAG-TMP: dump caller bytes (call site + what follows in init).
        let mut buf = [0u8; 128];
        for i in 0..128 {
            buf[i] = core::ptr::read_volatile((caller.wrapping_sub(10).wrapping_add(i as u64)) as *const u8);
        }
        crate::println!("caller bytes: {:02x?}", buf);
    }
    let slot = match vdev_slot(vdev) { Some(s) => s, None => return -22 };
    if nvqs == 0 || nvqs > 8 || vqs_out.is_null() { return -22; }
    for i in 0..nvqs as usize {
        write_common16(slot, 22, i as u16); // queue_select
        let max = read_common16(slot, 24); // queue_num_max
        if max == 0 {
            crate::println!("virtio: queue {} has size 0", i);
            return -19;
        }
        let size = (max as usize).min(MAX_QSIZE);
        // Layout: desc[16*size] + avail[6+2*size] + used[8+8*size], used 16-aligned.
        let desc_sz = (16 * size) as u64;
        let avail_sz = (6 + 2 * size) as u64;
        let used_off = (desc_sz + avail_sz + 15) & !15;
        let total = (used_off + 8 + 8 * size as u64) as usize;
        let (va, pa) = match crate::dma::alloc_coherent(total) {
            Some(x) => x,
            None => {
                crate::println!("virtio: vring alloc fail q={} max={} total={}", i, max, total);
                return -12;
            }
        };
        unsafe { core::ptr::write_bytes(va as *mut u8, 0, total) };
        let desc_va = va;
        let avail_va = va + desc_sz;
        let used_va = va + used_off;
        // Program queue addresses + enable.
        write_common64(slot, 32, pa); // queue_desc
        write_common64(slot, 40, pa.wrapping_add(avail_va).wrapping_sub(va as u64)); // queue_driver
        write_common64(slot, 48, pa.wrapping_add(used_va).wrapping_sub(va as u64)); // queue_device
        crate::println!("virtio: q{} desc_pa={:#x} avail_pa={:#x} used_pa={:#x} size={}", i, pa, pa.wrapping_add(avail_va).wrapping_sub(va as u64), pa.wrapping_add(used_va).wrapping_sub(va as u64), size);
        let notify_off = read_common16(slot, 30) as u64;
        let mult = VRTDEVS.lock()[slot].notify_mult as u64;
        let notify = VRTDEVS.lock()[slot].notify_va + notify_off * mult;
        crate::println!("virtio: q{} notify_va={:#x} off={} mult={} -> {:#x}", i, VRTDEVS.lock()[slot].notify_va, notify_off, mult, notify);
        write_common16(slot, 28, 1); // queue_enable
        // Verify MMIO stuck (detects wrong BAR mapping).
        let rb_desc = read_common64(slot, 32);
        let rb_en = read_common16(slot, 28);
        crate::println!("virtio: q{} verify desc={:#x} en={}", i, rb_desc, rb_en);
        // Opaque driver handle + Slop VQ entry.
        let h = crate::kheap::kzalloc(64);
        if h.is_null() {
            crate::dma::free_coherent(0, pa, total);
            return -12;
        }
        unsafe { set_linux_num_free(h as u64, size as u16); }
        let cb = if cbs.is_null() { 0 } else { unsafe { core::ptr::read_unaligned((cbs as *const u64).add(i)) } };
        let nm = if names.is_null() { 0 } else { unsafe { core::ptr::read_unaligned((names as *const u64).add(i)) } };
        {
            let mut t = VQS.lock();
            match t.iter_mut().find(|e| !e.used) {
                Some(e) => {
                    *e = Vq {
                        used: true, vq: h as u64, vdev_slot: slot as u8,
                        index: i as u16, size: size as u16, desc_va, desc_pa: pa,
                        avail_va, used_va, region_va: va, region_pa: pa,
                        region_size: total,
                        free_head: 0, nfree: size as u16, last_used: 0,
                        cb, notify, cb_enabled: true, tokens: [0; MAX_QSIZE],
                    };
                    // Free-list chain through descriptor .next.
                    for d in 0..size {
                        unsafe {
                            core::ptr::write_unaligned(
                                (desc_va as *mut u16).add(d * 8 + 1),
                                if d + 1 < size { (d + 1) as u16 } else { 0xffff },
                            );
                        }
                    }
                }
                None => {
                    crate::kheap::kfree(h);
                    crate::dma::free_coherent(0, pa, total);
                    return -12;
                }
            }
        }
        unsafe { core::ptr::write_unaligned((vqs_out as *mut u64).add(i), h as u64) };
        if nm != 0 {
            crate::println!("virtio: vq{} ready size={}", i, size);
        }
    }
    // Single shared legacy vector (INTx-proven); ISR read clears.
    let have = {
        let t = VRTDEVS.lock();
        t[slot].irq_vec
    };
    if have == 0 {
        // Allocate INTx via fabricated PciDev (512B, bdf@64).
        let mem = crate::kheap::kzalloc(512);
        if mem.is_null() { return -12; }
        let bdf = bdf_of(slot);
        unsafe {
            core::ptr::write_unaligned(
                mem.add(64) as *mut u32,
                ((bdf.bus as u32) << 16) | ((bdf.device as u32) << 8) | (bdf.function as u32),
            );
        }
        let pd = mem as *mut crate::linux_compat::PciDev;
        let r = unsafe {
            crate::linux_compat::pci_enable_device(pd);
            crate::linux_compat::pci_alloc_irq_vectors(pd, 1, 1, 1) // LEGACY
        };
        if r < 0 {
            crate::kheap::kfree(mem);
            crate::println!("virtio: no IRQ vector ({})", r);
            return r;
        }
        crate::println!("virtio: find_vqs OK nvqs={}", nvqs);
        let v = unsafe { crate::linux_compat::pci_irq_vector(pd, 0) } as u8;
        let nm = b"virtio-slop\0";
        let rc = unsafe {
            crate::linux_compat::request_irq(
                v as u32, vring_interrupt as usize as u64, 0x80,
                nm.as_ptr(), slot as u64,
            )
        };
        if rc != 0 {
            crate::kheap::kfree(mem);
            return rc;
        }
        VRTDEVS.lock()[slot].irq_vec = v;
        VRTDEVS.lock()[slot].pdev = mem as u64;
    }
    // DIAG-TMP: dump vgdev[0..64] to see vgdev+8 (used by init post-find_vqs).
    unsafe {
        let vg = core::ptr::read_volatile(&raw const VGDEV_DBG);
        if vg != 0 {
            let mut buf = [0u64; 8];
            for i in 0..8 {
                buf[i] = core::ptr::read_volatile((vg as *const u64).add(i));
            }
            crate::println!("vgdev {:#x}: {:#x?}", vg, buf);
        }
    }
    0
}
unsafe extern "sysv64" fn vt_del_vqs(vdev: u64) {
    let slot = match vdev_slot(vdev) { Some(s) => s, None => return };
    let mut t = VQS.lock();
    for e in t.iter_mut() {
        if e.used && e.vdev_slot as usize == slot {
            crate::dma::free_coherent(0, e.region_pa, e.region_size);
            crate::kheap::kfree(e.vq as *mut u8);
            *e = NO_VQ;
        }
    }
}
pub unsafe extern "sysv64" fn vring_interrupt(_irq: i32, dev_id: u64) -> i32 {
    crate::console::write_bytes(b"VIRQ\n");
    let slot = dev_id as usize;
    if slot >= MAX_VRTDEVS { return 0; }
    let (isr_va, used) = {
        let t = VRTDEVS.lock();
        if !t[slot].used { return 0; }
        (t[slot].isr_va, true)
    };
    if !used { return 0; }
    // ISR read clears the INTx source (QEMU deasserts on ISR read).
    let _isr = unsafe { core::ptr::read_volatile(isr_va as *const u8) };
    let mut handled = false;
    // Snapshot VQ list to avoid holding the lock across driver callbacks.
    let mut work = [(0u64, 0u64); MAX_VQS];
    let mut n = 0usize;
    {
        let t = VQS.lock();
        for e in t.iter() {
            if e.used && e.vdev_slot as usize == slot && e.cb_enabled {
                let used_idx =
                    unsafe { core::ptr::read_volatile((e.used_va + 2) as *const u16) };
                if used_idx != e.last_used && n < MAX_VQS {
                    work[n] = (e.vq, e.cb);
                    n += 1;
                }
            }
        }
    }
    for k in 0..n {
        let (vq, cb) = work[k];
        if cb != 0 {
            handled = true;
            let f: unsafe extern "sysv64" fn(u64) =
                unsafe { core::mem::transmute(cb as usize) };
            unsafe { f(vq) };
        }
    }
    if handled { 1 } else { 0 }
}

/* ---- virtqueue ops (driver-opaque handles, Slop-side tables) ---- */
fn desc_alloc(e: &mut Vq, n: usize) -> Option<u16> {
    if (e.nfree as usize) < n { return None; }
    let head = e.free_head;
    let mut cur = head;
    for _ in 1..n {
        cur = unsafe { core::ptr::read_unaligned((e.desc_va as *const u16).add(cur as usize * 8 + 1)) };
    }
    e.free_head = unsafe { core::ptr::read_unaligned((e.desc_va as *const u16).add(cur as usize * 8 + 1)) };
    e.nfree -= n as u16;
    Some(head)
}
fn desc_free(e: &mut Vq, mut head: u16) -> u16 {
    // Walk NEXT chain; count entries; push whole chain back.
    let mut n = 0u16;
    let mut cur = head;
    loop {
        n += 1;
        let flags =
            unsafe { core::ptr::read_unaligned((e.desc_va as *const u16).add(cur as usize * 8 + 6)) };
        let next =
            unsafe { core::ptr::read_unaligned((e.desc_va as *const u16).add(cur as usize * 8 + 1)) };
        if flags & 1 == 0 { break; }
        cur = next;
        if n > e.size { break; } // corrupt chain guard
    }
    unsafe {
        core::ptr::write_unaligned(
            (e.desc_va as *mut u16).add(cur as usize * 8 + 1),
            e.free_head,
        );
    }
    e.free_head = head;
    e.nfree += n;
    n
}
fn sg_dma_addr(sg: u64) -> (u64, u32) {
    // struct scatterlist (BTF): dma_address@16, dma_length@24.
    unsafe {
        (
            core::ptr::read_unaligned((sg as *const u64).add(2)),
            core::ptr::read_unaligned((sg as *const u32).add(6)),
        )
    }
}
pub unsafe extern "sysv64" fn virtqueue_add_sgs(
    vq: u64, sgs: *const u64, out_num: u32, in_num: u32, data: u64, _gfp: u32,
) -> i32 {
    crate::console::write_bytes(b"ADDSGS\n");
    let total = (out_num + in_num) as usize;
    if vq == 0 || sgs.is_null() || total == 0 || total > 64 { return -22; }
    let i = match vq_slot(vq) { Some(i) => i, None => return -19 };
    let mut t = VQS.lock();
    let e = &mut t[i];
    let head = match desc_alloc(e, total) { Some(h) => h, None => return -28 };
    let mut cur = head;
    for k in 0..total {
        let sg = unsafe { core::ptr::read_unaligned((sgs as *const u64).add(k)) };
        if sg == 0 {
            desc_free(e, head);
            return -22;
        }
        // virtqueue_add_sgs receives ordinary scatterlists; Linux maps each
        // list as it builds the descriptor chain. This current backend's
        // one-entry-per-list path maps that segment before reading its DMA
        // fields (the x86 DMA mapper is identity/coherent).
        let dir = if k < out_num as usize { 1 } else { 2 }; // TO_DEVICE / FROM_DEVICE
        if unsafe { crate::linux_compat::dma_map_sg(0, sg, 1, dir) } != 1 {
            desc_free(e, head);
            return -22;
        }
        let (addr, len) = sg_dma_addr(sg);
        if addr == 0 || len == 0 {
            desc_free(e, head);
            return -22;
        }
        let is_out = k < out_num as usize;
        unsafe {
            let d = (e.desc_va as *mut u64).add(cur as usize * 2);
            core::ptr::write_unaligned(d, addr); // addr
            core::ptr::write_unaligned(
                (e.desc_va as *mut u32).add(cur as usize * 4 + 2),
                len,
            ); // len
            let mut flags: u16 = if is_out { 0 } else { 2 }; // WRITE for in
            let next = core::ptr::read_unaligned(
                (e.desc_va as *const u16).add(cur as usize * 8 + 1),
            );
            if k + 1 < total {
                flags |= 1; // NEXT
            }
            core::ptr::write_unaligned(
                (e.desc_va as *mut u16).add(cur as usize * 8 + 3),
                flags,
            );
            if k + 1 < total {
                // Advance along the pre-chained free list.
                cur = next;
            }
        }
    }
    // Publish to avail ring.
    unsafe {
        let avail_idx = core::ptr::read_volatile((e.avail_va + 2) as *const u16);
        core::ptr::write(
            (e.avail_va as *mut u16).add(2 + (avail_idx as usize % e.size as usize)),
            head,
        );
        core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
        core::ptr::write_volatile((e.avail_va + 2) as *mut u16, avail_idx.wrapping_add(1));
    }
    if (head as usize) < MAX_QSIZE {
        e.tokens[head as usize] = data;
    }
    unsafe { set_linux_num_free(e.vq, e.nfree); }
    0
}
pub unsafe extern "sysv64" fn virtqueue_add_inbuf(
    vq: u64, sg: u64, num: u32, data: u64, gfp: u32,
) -> i32 {
    if sg == 0 || num != 1 {
        // Multi-sg callers must use add_sgs; single-sg fast path only.
        if num != 1 { return -22; }
        return -22;
    }
    let arr = [sg];
    unsafe { virtqueue_add_sgs(vq, arr.as_ptr() as *const u64, 0, 1, data, gfp) }
}
pub unsafe extern "sysv64" fn virtqueue_add_outbuf(
    vq: u64, sg: u64, num: u32, data: u64, gfp: u32,
) -> i32 {
    if sg == 0 || num != 1 { return -22; }
    let arr = [sg];
    unsafe { virtqueue_add_sgs(vq, arr.as_ptr() as *const u64, 1, 0, data, gfp) }
}
pub unsafe extern "sysv64" fn virtqueue_kick_prepare(vq: u64) -> bool {
    // Needs-kick if avail advanced past what the device consumed. Without
    // used_event negotiation we approximate: kick when descriptors are
    // outstanding. Cheap, correct (extra kicks are harmless).
    match vq_slot(vq) {
        Some(i) => {
            let t = VQS.lock();
            t[i].nfree != t[i].size
        }
        None => false,
    }
}
pub unsafe extern "sysv64" fn virtqueue_notify(vq: u64) -> bool {
    crate::console::write_bytes(b"KICK\n");
    match vq_slot(vq) {
        Some(i) => {
            let t = VQS.lock();
            let (notify, index) = (t[i].notify, t[i].index);
            if notify == 0 { return false; }
            unsafe { core::ptr::write_volatile(notify as *mut u16, index) };
            true
        }
        None => false,
    }
}
pub unsafe extern "sysv64" fn virtqueue_kick(vq: u64) -> bool {
    unsafe { virtqueue_notify(vq) }
}
pub unsafe extern "sysv64" fn virtqueue_get_buf(vq: u64, len: *mut u32) -> u64 {
    let i = match vq_slot(vq) { Some(i) => i, None => return 0 };
    let mut t = VQS.lock();
    let e = &mut t[i];
    let used_idx = unsafe { core::ptr::read_volatile((e.used_va + 2) as *const u16) };
    if used_idx == e.last_used {
        return 0;
    }
    let slot = (e.last_used as usize) % (e.size as usize);
    let (id, elen) = unsafe {
        (
            core::ptr::read_volatile((e.used_va as *const u32).add(2 + slot * 2)),
            core::ptr::read_volatile((e.used_va as *const u32).add(3 + slot * 2)),
        )
    };
    e.last_used = e.last_used.wrapping_add(1);
    if !len.is_null() {
        unsafe { core::ptr::write_unaligned(len, elen) };
    }
    let id = (id & 0xffff) as u16;
    if (id as usize) >= e.size as usize {
        crate::println!("virtio: corrupt used id {}", id);
        return 0;
    }
    let _ = desc_free(e, id);
    unsafe { set_linux_num_free(e.vq, e.nfree); }
    if (id as usize) < MAX_QSIZE {
        let tok = e.tokens[id as usize];
        e.tokens[id as usize] = 0;
        tok
    } else {
        0
    }
}
pub unsafe extern "sysv64" fn virtqueue_detach_unused_buf(vq: u64) -> u64 {
    // Drop all outstanding descriptors, returning the first token found
    // (matches "detach one unused buffer" for drivers that drain one by
    // one; full drain is the caller's loop).
    let i = match vq_slot(vq) { Some(i) => i, None => return 0 };
    let mut t = VQS.lock();
    let e = &mut t[i];
    // Rebuild free list fully; harvest one token.
    for d in 0..e.size as usize {
        unsafe {
            core::ptr::write_unaligned(
                (e.desc_va as *mut u16).add(d * 8 + 1),
                if d + 1 < e.size as usize { (d + 1) as u16 } else { 0xffff },
            );
        }
    }
    e.free_head = 0;
    e.nfree = e.size;
    unsafe { set_linux_num_free(e.vq, e.nfree); }
    let mut tok = 0;
    for k in 0..MAX_QSIZE {
        if e.tokens[k] != 0 {
            tok = e.tokens[k];
            e.tokens[k] = 0;
            break;
        }
    }
    // Reset avail to consumed state (device never saw these).
    unsafe {
        let used = core::ptr::read_volatile((e.used_va + 2) as *const u16);
        core::ptr::write_volatile((e.avail_va + 2) as *mut u16, used);
    }
    tok
}
pub unsafe extern "sysv64" fn virtqueue_get_vring_size(vq: u64) -> u32 {
    let r = match vq_slot(vq) {
        Some(i) => VQS.lock()[i].size as u32,
        None => 0,
    };
    crate::println!("get_vring_size vq={:#x} -> {}", vq, r);
    r
}
pub unsafe extern "sysv64" fn virtqueue_enable_cb(vq: u64) -> bool {
    match vq_slot(vq) {
        Some(i) => {
            VQS.lock()[i].cb_enabled = true;
            false
        }
        None => false,
    }
}
pub unsafe extern "sysv64" fn virtqueue_disable_cb(vq: u64) {
    if let Some(i) = vq_slot(vq) {
        VQS.lock()[i].cb_enabled = false;
    }
}
/* ---- bus binding ---- */
pub fn register_driver_binding(driver: u64) -> i32 {
    crate::console::write_bytes(b"RB\n");
    if driver == 0 { return -22; }
    let (id_table, probe) = unsafe {
        (
            core::ptr::read_unaligned((driver as *const u64).add(19)),
            core::ptr::read_unaligned((driver as *const u64).add(25)),
        )
    };
    if id_table == 0 || probe == 0 { return -22; }
    // Collect this driver's virtio IDs.
    let mut ids = [(0u16, 0u16); 8];
    let mut nids = 0usize;
    for k in 0..32 {
        let d = unsafe { core::ptr::read_unaligned((id_table as *const u32).add(k * 2)) };
        let v = unsafe { core::ptr::read_unaligned((id_table as *const u32).add(k * 2 + 1)) };
        if d == 0 && v == 0 { break; }
        if nids < 8 {
            ids[nids] = (d as u16, v as u16);
            nids += 1;
        }
    }
    if nids == 0 { return -22; }
    // Scan PCI bus 0 for modern virtio devices.
    let acc = Cam;
    let mut bound = 0;
    for dev in 0..32u8 {
        for func in 0..8u8 {
            let bdf = Bdf { segment: 0, bus: 0, device: dev, function: func };
            let id = acc.read32(bdf, 0);
            if id == 0xffff_ffff { continue; }
            let vendor = (id & 0xffff) as u16;
            let device = ((id >> 16) & 0xffff) as u16;
            if vendor != VENDOR_REDHAT { continue; }
            // Modern ID = 0x1040 + virtio_id.
            if device < MODERN_BASE { continue; }
            let vid = device - MODERN_BASE;
            let mut matched = false;
            for k in 0..nids {
                if ids[k].0 == vid && (ids[k].1 == 0 || ids[k].1 == 0xffff || ids[k].1 == vendor) {
                    matched = true;
                    break;
                }
            }
            if !matched { continue; }
            // Skip already-bound (bdf, driver).
            {
                let t = VRTDEVS.lock();
                if t.iter().any(|e| {
                    e.used && e.bus == 0 && e.dev == dev && e.func == func && e.driver == driver
                }) {
                    continue;
                }
            }
            match bind_device(bdf, vid, driver) {
                Ok(_) => bound += 1,
                Err(e) => {
                    crate::println!("virtio: bind {:02x}.{} failed: {}", dev, func, e);
                }
            }
        }
    }
    if bound > 0 { 0 } else { -19 }
}

fn bind_device(bdf: Bdf, dev_id: u16, driver: u64) -> Result<(), &'static str> {
    crate::linux_compat::rsp_mark(b"SPb");
    crate::console::write_bytes(b"B0\n");
    // DIAG-TMP: print function addresses to compute ASLR slide for fault mapping.
    crate::println!("addrs printk={:#x} find_vqs={:#x} bind={:#x} hcp={:#x} virq={:#x}",
        crate::linux_compat::printk as usize, vt_find_vqs_tramp as usize, bind_device as usize,
        crate::task::has_current_process as usize, vring_interrupt as usize);
    let caps = find_caps(bdf).ok_or("no modern caps")?;
    crate::console::write_bytes(b"B1\n");
    let common_va = map_bar_base(bdf, caps.common_bar);
    let notify_va = if caps.notify_bar == caps.common_bar {
        common_va
    } else {
        map_bar_base(bdf, caps.notify_bar)
    };
    let isr_va = if caps.isr_bar == caps.common_bar {
        common_va
    } else if caps.isr_bar == caps.notify_bar {
        notify_va
    } else {
        map_bar_base(bdf, caps.isr_bar)
    };
    let device_va = if caps.device_bar == caps.common_bar {
        common_va
    } else if caps.device_bar == caps.notify_bar {
        notify_va
    } else if caps.device_bar == caps.isr_bar {
        isr_va
    } else {
        map_bar_base(bdf, caps.device_bar)
    };
    if common_va == 0 || notify_va == 0 || isr_va == 0 || device_va == 0 {
        return Err("bar map failed");
    }
    let common_va = common_va + caps.common_off as u64;
    let notify_va = notify_va + caps.notify_off as u64;
    let isr_va = isr_va + caps.isr_off as u64;
    let device_va = device_va + caps.device_off as u64;
    // Enable bus mastering + MMIO.
    let cur = Cam.read32(bdf, 4) as u16;
    Cam.write32(bdf, 4, (cur | 0x6) as u32);
    crate::console::write_bytes(b"B2\n");
    crate::println!("virtio: bars common={} notify={} isr={} dev={} cmn_va={:#x} ntf_va={:#x}", caps.common_bar, caps.notify_bar, caps.isr_bar, caps.device_bar, common_va, notify_va);
    let (vdev, _) = fabricate_vdev(bdf, dev_id, driver).ok_or("vdev alloc")?;
    crate::console::write_bytes(b"B3\n");
    let slot = {
        let mut t = VRTDEVS.lock();
        match t.iter_mut().position(|e| !e.used) {
            Some(i) => {
                t[i].used = true;
                t[i].bus = bdf.bus;
                t[i].dev = bdf.device;
                t[i].func = bdf.function;
                t[i].common_va = common_va;
                t[i].notify_va = notify_va;
                t[i].notify_mult = caps.notify_mult;
                t[i].isr_va = isr_va;
                t[i].device_va = device_va;
                t[i].vdev = vdev;
                t[i].driver = driver;
                i
            }
            None => return Err("no device slots"),
        }
    };
    // Upstream core populates vdev->features before probe (driver reads it
    // directly). Offer real HW features so VERSION_1 etc. are visible.
    unsafe {
        let hw = get_features_hw(slot);
        core::ptr::write_unaligned((vdev as *mut u64).add(109), hw);
        // DIAG-TMP: read device config (num_scanouts@8) to verify QEMU setup.
        let nscan = core::ptr::read_volatile((device_va + 8) as *const u32);
        crate::println!("virtio: device config num_scanouts={}", nscan);
    }
    // Reset + ACK + DRIVER.
    set_status(slot, 0);
    set_status(slot, ST_ACK | ST_DRIVER);
    // Negotiate features (upstream core finalizes before probe): intersect
    // HW offered with driver table (+VERSION_1), write back, set FEATURES_OK.
    // Without this QEMU never processes queues (no capsets responses).
    {
        let frc = unsafe { vt_finalize_features(vdev) };
        if frc != 0 {
            crate::println!("virtio: finalize dev={} rc={}", dev_id, frc);
            set_status(slot, 0x80);
            return Err("features rejected");
        }
        // vt_finalize_features negotiated (offered & driver mask) into both
        // the device regs and vdev->features for direct readers.
        // DIAG-TMP: set DRIVER_OK pre-probe to test if QEMU requires it
        // for queue processing (spec says after, but probe uses queues).
        set_status(slot, ST_ACK | ST_DRIVER | ST_FEATURES_OK | ST_DRIVER_OK);
        {
            let st = status_of(slot);
            crate::println!("virtio: status readback={:#x}", st);
        }
    }
    crate::console::write_bytes(b"B4\n");
    let probe = unsafe { core::ptr::read_unaligned((driver as *const u64).add(25)) };
    crate::println!("virtio: probe fn at {:#x}", probe);
    let f: unsafe extern "sysv64" fn(u64) -> i32 =
        unsafe { core::mem::transmute(probe as usize) };
    // DIAG-TMP: try normal call (trampolines now align all my callees).
    crate::linux_compat::rsp_mark(b"SPP");
    let rc: i32 = unsafe { f(vdev) };
    if rc != 0 {
        crate::println!("virtio: probe dev={} rc={}", dev_id, rc);
        set_status(slot, 0x80); // FAILED
        // Keep the binding (matches PCI sticky behavior); unload path
        // calls remove + frees. Probe failure is clean, not a crash.
    } else {
        crate::println!("virtio: probe dev={} OK", dev_id);
        // Driver operational: let QEMU start the queues.
        set_status(slot, ST_ACK | ST_DRIVER | ST_FEATURES_OK | ST_DRIVER_OK);
        VRTDEVS.lock()[slot].probed = true;
    }
    Ok(())
}

pub fn unregister_driver_binding(driver: u64) {
    if driver == 0 { return; }
    let rems: [(u64, bool); MAX_VRTDEVS] = {
        let t = VRTDEVS.lock();
        let mut out = [(0u64, false); MAX_VRTDEVS];
        for (i, e) in t.iter().enumerate() {
            if e.used && e.driver == driver {
                out[i] = (e.vdev, e.probed);
            }
        }
        out
    };
    let remove = unsafe { core::ptr::read_unaligned((driver as *const u64).add(27)) };
    for (vdev, probed) in rems.iter() {
        if *vdev == 0 { continue; }
        // remove() is only valid after a successful probe (it dereferences
        // driver-initialized state); always free the Slop-side binding.
        if *probed && remove != 0 {
            let f: unsafe extern "sysv64" fn(u64) =
                unsafe { core::mem::transmute(remove as usize) };
            unsafe { f(*vdev) };
        }
        free_binding(*vdev);
    }
}

fn free_binding(vdev: u64) {
    let slot = match vdev_slot(vdev) { Some(s) => s, None => return };
    // Best-effort teardown: del_vqs equivalent + free structs.
    {
        let mut t = VQS.lock();
        for e in t.iter_mut() {
            if e.used && e.vdev_slot as usize == slot {
                crate::dma::free_coherent(0, e.region_pa, e.region_size);
                crate::kheap::kfree(e.vq as *mut u8);
                *e = NO_VQ;
            }
        }
    }
    let (pdev, irq) = {
        let mut t = VRTDEVS.lock();
        let p = t[slot].pdev;
        let q = t[slot].irq_vec;
        let parent = unsafe { core::ptr::read_unaligned((t[slot].vdev as *const u64).add(10)) };
        // vdev+16 = embedded dev; dev.parent@64 -> parent struct.
        let par = unsafe { core::ptr::read_unaligned(((t[slot].vdev + 16) as *const u64).add(8)) };
        if par != 0 {
            crate::kheap::kfree(par as *mut u8);
        }
        let _ = parent;
        t[slot] = NO_VRTDEV;
        (p, q)
    };
    if pdev != 0 {
        unsafe {
            crate::linux_compat::free_irq(irq as u32, slot as u64);
            crate::kheap::kfree(pdev as *mut u8);
        }
    }
    crate::kheap::kfree(vdev as *mut u8);
}
