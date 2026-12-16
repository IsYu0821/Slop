//! Loadable Linux kernel modules (.ko): ET_REL loader, kernel symbol
//! resolution, PCI driver registry, and init/exit lifecycle.
//!
//! Design notes (why not the direct map): `-mcmodel=kernel` objects use
//! R_X86_64_PC32/PLT32 (±2 GiB). The direct map (PHYS_BASE) is ~16 TiB from
//! the kernel image, so PC32 overflows. Modules are therefore mapped in a
//! reserved high-half alias window (ALIAS_MBASE, 64 MiB, RX text and RW
//! data with W^X); kernel exports resolve through the aliased image
//! (ALIAS_KBASE), so PC32 stays in range and 32-bit absolute refs
//! sign-extend correctly. Unresolved symbols fail the load, except
//! `module_layout` (a version CRC meaningless here: we are deliberately not
//! the kernel the module was built for). vermagic must match the pinned
//! profile exactly; anything else is refused with the reason logged.
//!
//! Both `-mcmodel=large` (absolute 64-bit) and stock `-mcmodel=kernel`
//! modules load here. Kernel-model objects emit R_X86_64_32/32S absolute
//! data refs, which need sign-extended high addresses
//! (0xffffffff80000000+); Slop itself runs at 0xffff9000…, so modules load
//! into a high-half alias window (ALIAS_MBASE) and kernel exports resolve
//! to the aliased image (ALIAS_KBASE): PC32 stays in range *and* 32-bit
//! abs sign-extends correctly, exactly like real Linux. Overflow in any
//! 32-bit reloc refuses the load with the symbol logged; R_64, PC64 and
//! PC32 work in both models. Init-less library modules (exports only, e.g.
//! virtio_dma_buf) load without an init call, matching upstream finit.
use crate::arch::x86_64::paging::{PageTableRoot, PRESENT, WRITABLE, NX, ADDR};
use crate::arch::x86_64::phys::{Identity, KIMAGE_BASE};
use crate::memory::{alloc_frame, free_frame};
use crate::sync::IrqSpinLock;
use core::sync::atomic::{AtomicU64, Ordering};

/* ---- ELF ET_REL constants (Section Headers, not Program Headers) ---- */
// Pinned compatibility profile (docs/normal-ko-profile.md): only modules
// built for this exact Linux version string load. NOTE: the kernel
// VERMAGIC_STRING ends with a space; compare raw, no trimming.
const EXPECT_VERMAGIC: &str = "7.0.0-38-generic SMP preempt mod_unload modversions ";
const ET_REL: u16 = 1;
const EM_X86_64: u16 = 62;
const SHT_NULL: u32 = 0;
const SHT_NOBITS: u32 = 8;
const SHT_RELA: u32 = 4;
const SHF_ALLOC: u64 = 2;
const SHF_EXECINSTR: u64 = 4;
const STB_GLOBAL: u8 = 1;
const STB_WEAK: u8 = 2;
const STT_NOTYPE: u8 = 0;
const STT_OBJECT: u8 = 1;
const STT_FUNC: u8 = 2;
const SHN_UNDEF: u16 = 0;
const SHN_ABS: u16 = 0xfff1;
/* Rela types we apply. */
const R_NONE: u32 = 0;
const R_64: u32 = 1;
const R_PC32: u32 = 2;
const R_GOT32: u32 = 3;
const R_PLT32: u32 = 4;
const R_32: u32 = 10;
const R_32S: u32 = 11;
const R_GOTPCREL: u32 = 9;
// R_X86_64_PC64 (64-bit PC-relative, e.g. tracepoint site references):
// always in range by construction, applied with the same read-back check
// discipline as R_64.
const R_PC64: u32 = 24;

/* High-half alias for normal `-mcmodel=kernel` modules.
   R_32S absolute relocs sign-extend their stored low 32 bits, so module
   addresses and the kernel exports they reference must live in the
   negative 2 GiB (0xffffffff80000000..0xffffffffffffffff), exactly like
   real Linux (kernel 0xffffffff80000000+, modules 0xffffffffa0000000+).
   Slop itself runs at 0xffff9000...; the alias maps the same frames a
   second time: the kernel image at ALIAS_KBASE+offset, modules in the
   64 MiB ALIAS_MBASE window (+256 MiB above the kernel alias, mirroring
   the real layout). Same physical pages, same permission bits, so there
   is no cache-aliasing hazard; RX text stays RX and RW data stays RW+NX.
   PC32 between an alias module and an alias export stays well inside the
   +/-2 GiB range, and R_32S sign-extends back to the alias address.
   The kernel half of the alias is installed once (first module load)
   and never changes afterwards; module pages are unmapped from the
   alias on unload through the same path as before. Slop keeps calling
   into modules and resolving exports the same way; only the virtual
   addresses both sides use move into the alias. Stack traces therefore
   show alias VAs (subtract ALIAS_KBASE-KIMAGE_BASE to recover the link
   address shown in build/kernel.map). */
pub const ALIAS_KBASE: u64 = 0xffff_ffff_8000_0000;
pub const ALIAS_MBASE: u64 = 0xffff_ffff_9000_0000;
/* Module area: 256 MiB above the kernel alias, 64 MiB window. */
const MODULE_BASE: u64 = ALIAS_MBASE;
const MODULE_END: u64 = MODULE_BASE + 0x400_0000;
static MODULE_NEXT: AtomicU64 = AtomicU64::new(MODULE_BASE);
/// Translate a kernel-image VA to its high-half alias. Only valid for
/// addresses inside the loaded image; anything else is left alone (its
/// R_32S relocs will then honestly refuse to load).
fn aliased(va: u64) -> u64 {
    let size = crate::boot_image_size();
    if size > 0 && va >= KIMAGE_BASE && va < KIMAGE_BASE + size {
        va.wrapping_sub(KIMAGE_BASE).wrapping_add(ALIAS_KBASE)
    } else {
        va
    }
}
static ALIAS_DONE: AtomicU64 = AtomicU64::new(0);
/// Map the kernel image a second time at ALIAS_KBASE (same frames, same
/// permission bits). Idempotent; installed once before any module that
/// needs it loads.
fn ensure_kernel_alias() -> Result<(), &'static str> {
    if ALIAS_DONE.load(Ordering::SeqCst) != 0 {
        return Ok(());
    }
    let size = crate::boot_image_size();
    if size == 0 {
        return Err("no image size");
    }
    let root = PageTableRoot { pml4: cur_cr3() };
    let acc = Identity;
    let pages = (size + 4095) / 4096;
    let mut i = 0u64;
    while i < pages {
        let va = KIMAGE_BASE + i * 4096;
        let (pa, flags) = root.query(&acc, va).ok_or("alias query")?;
        let perm = flags & (WRITABLE | NX);
        root.map_page(&acc, ALIAS_KBASE + i * 4096, pa & !4095u64, PRESENT | perm)
            .map_err(|_| "alias map")?;
        i += 1;
    }
    ALIAS_DONE.store(1, Ordering::SeqCst);
    crate::println!("module: kernel high alias installed ({} pages)", pages);
    Ok(())
}

/// Install the shared kernel alias before any userspace address spaces are
/// cloned. Linux modules call kernel exports through this supervisor-only
/// mapping, so creating it on first `finit_module` would leave it absent from
/// the other tasks' page tables during a scheduling point in module code.
pub fn init_kernel_alias() -> Result<(), &'static str> {
    ensure_kernel_alias()
}

const MAX_MODS: usize = 32;
struct LoadedMod {
    used: bool,
    name: [u8; 64],
    namelen: usize,
    base: u64,
    pages: usize,
    init: u64,
    exit: u64,
}
const EMPTY_MOD: LoadedMod = LoadedMod { used: false, name: [0; 64], namelen: 0, base: 0, pages: 0, init: 0, exit: 0 };
static MODS: IrqSpinLock<[LoadedMod; MAX_MODS]> = IrqSpinLock::new([EMPTY_MOD; MAX_MODS]);

/* Kernel symbols EXPORT_SYMBOL'd by loaded modules. The kernel side table is
   static, but vendor stacks (nvidia/nvidia-modeset/nvidia-drm/nvidia-uvm)
   share symbols between modules through __ksymtab/__ksymtab_gpl. Entries are
   parsed from the relocated __ksymtab sections (PREL32 layout: three i32
   offsets from each field address) and removed when the owner unloads. */
const MAX_MOD_EXPORTS: usize = 512;
const MOD_EXPORT_NAME: usize = 128;
#[derive(Clone, Copy)]
struct ModExport {
    used: bool,
    owner: u64,
    addr: u64,
    namelen: usize,
    name: [u8; MOD_EXPORT_NAME],
}
const EMPTY_MOD_EXPORT: ModExport = ModExport {
    used: false, owner: 0, addr: 0, namelen: 0, name: [0; MOD_EXPORT_NAME],
};
static MOD_EXPORTS: IrqSpinLock<[ModExport; MAX_MOD_EXPORTS]> =
    IrqSpinLock::new([EMPTY_MOD_EXPORT; MAX_MOD_EXPORTS]);

fn remove_exports(owner: u64) {
    let mut ex = MOD_EXPORTS.lock();
    for e in ex.iter_mut() {
        if e.used && e.owner == owner { *e = EMPTY_MOD_EXPORT; }
    }
}

fn u16at(b: &[u8], o: usize) -> Result<u16, &'static str> {
    Ok(u16::from_le_bytes(b.get(o..o + 2).ok_or("trunc")?.try_into().map_err(|_| "trunc")?))
}
fn u32at(b: &[u8], o: usize) -> Result<u32, &'static str> {
    Ok(u32::from_le_bytes(b.get(o..o + 4).ok_or("trunc")?.try_into().map_err(|_| "trunc")?))
}
fn u64at(b: &[u8], o: usize) -> Result<u64, &'static str> {
    Ok(u64::from_le_bytes(b.get(o..o + 8).ok_or("trunc")?.try_into().map_err(|_| "trunc")?))
}
fn cur_cr3() -> u64 {
    let v: u64;
    unsafe { core::arch::asm!("mov {}, cr3", out(reg) v, options(nostack, preserves_flags)) };
    v
}
/* Translate a module VA to a direct-map pointer for the write path.
   Reads/writes go through the RW alias; execution uses the RX mapping,
   so fetch never observes a partially-written instruction stream. */
fn module_write_ptr(base: u64, frames: &[u64], va: u64) -> *mut u8 {
    let off = va.wrapping_sub(base);
    let pi = (off / 4096) as usize;
    let po = (off % 4096) as usize;
    let pa = frames[pi];
    (crate::arch::x86_64::phys::phys_to_virt(pa) + po as u64) as *mut u8
}
/* Frames are scattered physical pages: a single spanning copy from one
   page's direct-map address would overflow into unrelated physical memory
   (and leave later pages unwritten). All multi-byte accesses go through
   these page-by-page helpers. */
fn module_write_bytes(base: u64, frames: &[u64], mut va: u64, buf: &[u8]) {
    let mut o = 0usize;
    while o < buf.len() {
        let po = (va & 4095) as usize;
        let chunk = core::cmp::min(4096 - po, buf.len() - o);
        let dst = module_write_ptr(base, frames, va);
        unsafe { core::ptr::copy_nonoverlapping(buf.as_ptr().add(o), dst, chunk) };
        va += chunk as u64;
        o += chunk;
    }
}
fn module_zero(base: u64, frames: &[u64], mut va: u64, mut len: u64) {
    while len > 0 {
        let po = (va & 4095) as usize;
        let chunk = core::cmp::min(4096 - po, len as usize);
        let dst = module_write_ptr(base, frames, va);
        unsafe { core::ptr::write_bytes(dst, 0, chunk) };
        va += chunk as u64;
        len -= chunk as u64;
    }
}
fn module_read_u64(base: u64, frames: &[u64], va: u64) -> u64 {
    let mut b = [0u8; 8];
    let mut o = 0usize;
    let mut v = va;
    while o < 8 {
        let po = (v & 4095) as usize;
        let chunk = core::cmp::min(4096 - po, 8 - o);
        let src = module_write_ptr(base, frames, v) as *const u8;
        unsafe { core::ptr::copy_nonoverlapping(src.add(0), b.as_mut_ptr().add(o), chunk) };
        v += chunk as u64;
        o += chunk;
    }
    u64::from_le_bytes(b)
}

/* Roll back partially allocated module text/data on every parse or relocation
   error. The frame-index table is temporary; successful modules are later
   unloaded by walking their virtual range. */
struct PendingModulePages {
    root: u64,
    base: u64,
    frames: *mut u64,
    allocated: usize,
    mapped: usize,
    committed: bool,
}
impl Drop for PendingModulePages {
    fn drop(&mut self) {
        let root = PageTableRoot { pml4: self.root };
        let acc = Identity;
        if !self.committed {
            for i in 0..self.mapped {
                let va = self.base + (i * 4096) as u64;
                if let Ok(pa) = root.unmap_page(&acc, va) { let _ = free_frame(pa); }
            }
            for i in self.mapped..self.allocated {
                let pa = unsafe { core::ptr::read_unaligned(self.frames.add(i)) };
                let _ = free_frame(pa);
            }
        }
        if !self.frames.is_null() { crate::kheap::kfree(self.frames as *mut u8); }
    }
}

/* Read a section header field block. shoff/shentsize/shnum/shstrndx drive it. */
struct Shdr {
    name: u32,
    stype: u32,
    flags: u64,
    addr: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    addralign: u64,
    entsize: u64,
}
fn read_shdr(img: &[u8], shoff: u64, entsize: usize, idx: usize) -> Result<Shdr, &'static str> {
    let o = (shoff as usize).checked_add(idx.checked_mul(entsize).ok_or("shdr overflow")?).ok_or("shdr overflow")?;
    if o.checked_add(64).ok_or("shdr overflow")? > img.len() { return Err("shdr truncated"); }
    Ok(Shdr {
        name: u32at(img, o)?, stype: u32at(img, o + 4)?, flags: u64at(img, o + 8)?,
        addr: u64at(img, o + 16)?, offset: u64at(img, o + 24)?, size: u64at(img, o + 32)?,
        link: u32at(img, o + 40)?, info: u32at(img, o + 44)?,
        addralign: u64at(img, o + 48)?, entsize: u64at(img, o + 56)?,
    })
}
/* Fetch section `idx` bytes (file content; NOBITS has none). */
fn sec_bytes<'a>(img: &'a [u8], sh: &Shdr) -> Result<&'a [u8], &'static str> {
    if sh.stype == SHT_NOBITS { return Ok(&[]); }
    let o = sh.offset as usize;
    let e = o.checked_add(sh.size as usize).ok_or("section overflow")?;
    img.get(o..e).ok_or("section truncated")
}

/* C string from a strtab at `off`. */
fn cstr<'a>(tab: &'a [u8], off: usize) -> Result<&'a str, &'static str> {
    let mut e = off;
    while *tab.get(e).ok_or("strtab truncated")? != 0 { e += 1; }
    core::str::from_utf8(tab.get(off..e).ok_or("strtab truncated")?).map_err(|_| "strtab utf8")
}

/* ---- Kernel symbol exports for .ko undefined symbols ---- */
#[derive(Clone, Copy)]
struct Export { name: &'static str, addr: u64 }
const EXPORT_TABLE_SIZE: usize = 1024;
fn export_table() -> [Export; EXPORT_TABLE_SIZE] {
    use crate::linux_compat as lc;
    use crate::virtio_transport as vt;
    use crate::nvidia_compat as nc;
    // Runtime-fill tables whose entries need non-const fn addresses.
    lc::init_param_ops();
    nc::init();
    // Exports resolve to the high-half alias so normal `-mcmodel=kernel`
    // relocs (R_32S sign extension, PC32 range) validate against them.
    let e = |n: &'static str, a: u64| Export { name: n, addr: aliased(a) };
    // Inferred-size literal: edit freely, no manual padding/counting.
    let list = [
        e("printk", lc::printk as usize as u64),
        e("_printk", lc::printk as usize as u64),
        e("kmalloc", crate::export_align::w_0 as usize as u64),
        e("kzalloc", crate::export_align::w_1 as usize as u64),
        e("kcalloc", crate::export_align::w_2 as usize as u64),
        e("kmemdup", crate::export_align::w_3 as usize as u64),
        e("kfree", crate::export_align::w_4 as usize as u64),
        e("kvfree", crate::export_align::w_5 as usize as u64),
        e("ksize", crate::export_align::w_6 as usize as u64),
        e("__kmalloc", crate::export_align::w_0 as usize as u64),
        e("krealloc", crate::export_align::w_7 as usize as u64),
        e("msleep", lc::msleep as usize as u64),
        e("msleep_interruptible", lc::msleep as usize as u64),
        e("mdelay", crate::export_align::w_8 as usize as u64),
        e("udelay", crate::export_align::w_9 as usize as u64),
        e("__const_udelay", crate::export_align::w_10 as usize as u64),
        e("__udelay", crate::export_align::w_11 as usize as u64),
        e("usleep_range", crate::export_align::w_12 as usize as u64),
        e("jiffies", lc::jiffies_addr()),
        e("timer_init_key", crate::export_align::w_13 as usize as u64),
        e("mod_timer", crate::export_align::w_14 as usize as u64),
        e("mod_timer_pending", crate::export_align::w_15 as usize as u64),
        e("timer_reduce", crate::export_align::w_16 as usize as u64),
        e("add_timer", crate::export_align::w_17 as usize as u64),
        e("add_timer_on", crate::export_align::w_18 as usize as u64),
        e("add_timer_local", crate::export_align::w_19 as usize as u64),
        e("add_timer_global", crate::export_align::w_20 as usize as u64),
        e("timer_delete", crate::export_align::w_21 as usize as u64),
        e("timer_delete_sync", crate::export_align::w_22 as usize as u64),
        e("del_timer", crate::export_align::w_23 as usize as u64),
        e("del_timer_sync", crate::export_align::w_24 as usize as u64),
        e("timer_shutdown", crate::export_align::w_25 as usize as u64),
        e("timer_shutdown_sync", crate::export_align::w_26 as usize as u64),
        e("pci_register_driver", lc::pci_register_driver as usize as u64),
        e("__pci_register_driver", lc::pci_register_driver as usize as u64),
        e("__platform_driver_register", crate::export_align::w_27 as usize as u64),
        e("platform_driver_unregister", crate::export_align::w_28 as usize as u64),
        e("gpio_to_desc", crate::export_align::w_29 as usize as u64),
        e("gpio_free", crate::export_align::w_30 as usize as u64),
        e("gpiod_direction_input", crate::export_align::w_31 as usize as u64),
        e("gpiod_direction_output_raw", crate::export_align::w_32 as usize as u64),
        e("gpiod_get_raw_value", crate::export_align::w_33 as usize as u64),
        e("gpiod_set_raw_value", crate::export_align::w_34 as usize as u64),
        e("gpiod_to_irq", crate::export_align::w_35 as usize as u64),
        e("pci_unregister_driver", crate::export_align::w_36 as usize as u64),
        e("pci_enable_device", crate::export_align::w_37 as usize as u64),
        e("pci_disable_device", crate::export_align::w_38 as usize as u64),
        e("pci_request_regions", crate::export_align::w_39 as usize as u64),
        e("pci_release_regions", crate::export_align::w_40 as usize as u64),
        e("pci_set_master", crate::export_align::w_41 as usize as u64),
        e("pci_clear_master", crate::export_align::w_42 as usize as u64),
        e("pci_set_drvdata", crate::export_align::w_43 as usize as u64),
        e("pci_get_drvdata", crate::export_align::w_44 as usize as u64),
        e("pci_ioremap_bar", crate::export_align::w_45 as usize as u64),
        e("pci_iounmap", crate::export_align::w_46 as usize as u64),
        e("ioremap", crate::export_align::w_47 as usize as u64),
        e("iounmap", crate::export_align::w_48 as usize as u64),
        e("ioread8", crate::export_align::w_49 as usize as u64),
        e("ioread16", crate::export_align::w_50 as usize as u64),
        e("ioread32", crate::export_align::w_51 as usize as u64),
        e("iowrite8", crate::export_align::w_52 as usize as u64),
        e("iowrite16", crate::export_align::w_53 as usize as u64),
        e("iowrite32", crate::export_align::w_54 as usize as u64),
        e("request_irq", crate::export_align::w_55 as usize as u64),
        e("request_threaded_irq", crate::export_align::w_56 as usize as u64),
        e("free_irq", crate::export_align::w_57 as usize as u64),
        e("disable_irq_nosync", crate::export_align::w_58 as usize as u64),
        e("enable_irq", crate::export_align::w_59 as usize as u64),
        e("pci_alloc_irq_vectors", crate::export_align::w_60 as usize as u64),
        e("pci_irq_vector", crate::export_align::w_61 as usize as u64),
        e("pci_free_irq_vectors", crate::export_align::w_62 as usize as u64),
        e("capable", crate::export_align::w_63 as usize as u64),
        e("test_u64_arg", crate::export_align::w_64 as usize as u64),
        e("test_store_addr", crate::export_align::w_65 as usize as u64),
        e("dma_alloc_coherent", crate::export_align::w_66 as usize as u64),
        e("dma_free_coherent", crate::export_align::w_67 as usize as u64),
        // Modern kernels route dma_alloc_coherent through _attrs (extra trailing
        // attrs arg, ignored by our 4-arg shim — SysV extra args are harmless).
        e("dma_alloc_attrs", crate::export_align::w_66 as usize as u64),
        e("dma_free_attrs", crate::export_align::w_67 as usize as u64),
        e("dma_map_single", crate::export_align::w_68 as usize as u64),
        e("dma_unmap_single", crate::export_align::w_69 as usize as u64),
        e("dma_map_single_attrs", crate::export_align::w_68 as usize as u64),
        e("dma_unmap_single_attrs", crate::export_align::w_69 as usize as u64),
        e("dma_sync_single_for_cpu", crate::export_align::w_70 as usize as u64),
        e("dma_sync_single_for_device", crate::export_align::w_71 as usize as u64),
        e("__dma_sync_single_for_cpu", crate::export_align::w_70 as usize as u64),
        e("__dma_sync_single_for_device", crate::export_align::w_71 as usize as u64),
        e("dma_map_sg", crate::export_align::w_72 as usize as u64),
        e("dma_unmap_sg", crate::export_align::w_73 as usize as u64),
        e("abi_probe_6", crate::export_align::w_74 as usize as u64),
        e("abi_verify", crate::export_align::w_75 as usize as u64),
        e("pci_register_simple", crate::export_align::w_76 as usize as u64),
        e("__fentry__", lc::ret_thunk_addr()),
        e("__x86_return_thunk", lc::ret_thunk_addr()),
        e("__stack_chk_fail", crate::export_align::w_77 as usize as u64),
        e("__ubsan_handle_out_of_bounds", crate::export_align::w_78 as usize as u64),
        e("__ubsan_handle_type_mismatch_v1", crate::export_align::w_78 as usize as u64),
        e("__ubsan_handle_add_overflow", crate::export_align::w_78 as usize as u64),
        e("__ubsan_handle_sub_overflow", crate::export_align::w_78 as usize as u64),
        e("__ubsan_handle_mul_overflow", crate::export_align::w_78 as usize as u64),
        e("__ubsan_handle_negate_overflow", crate::export_align::w_78 as usize as u64),
        e("__ubsan_handle_shift_out_of_bounds", crate::export_align::w_78 as usize as u64),
        e("__ubsan_handle_load_invalid_value", crate::export_align::w_78 as usize as u64),
        e("__ubsan_handle_nonnull_arg", crate::export_align::w_78 as usize as u64),
        e("__ubsan_handle_null", crate::export_align::w_78 as usize as u64),
        e("memset", crate::export_align::w_79 as usize as u64),
        e("memcpy", crate::export_align::w_80 as usize as u64),
        e("memmove", crate::export_align::w_81 as usize as u64),
        e("strlen", crate::export_align::w_82 as usize as u64),
        e("strcmp", crate::export_align::w_83 as usize as u64),
        e("strncmp", crate::export_align::w_84 as usize as u64),
        e("strncpy", crate::export_align::w_85 as usize as u64),
        e("sprintf", crate::export_align::w_86 as usize as u64),
        e("snprintf", lc::k_snprintf as usize as u64),
        e("vsnprintf", crate::export_align::w_87 as usize as u64),
        /* Distro .ko load set (virtio-rng verified; see linux_compat docs). */
        e("__ref_stack_chk_guard", core::ptr::addr_of!(lc::__ref_stack_chk_guard) as usize as u64),
        e("__stack_chk_guard", core::ptr::addr_of!(lc::__stack_chk_guard) as usize as u64),
        e("__x86_indirect_thunk_rax", lc::indirect_thunk_rax_addr()),
        e("__kmalloc_cache_noprof", crate::export_align::w_88 as usize as u64),
        e("kmalloc_caches", core::ptr::addr_of!(lc::kmalloc_caches) as usize as u64),
        e("random_kmalloc_seed", lc::random_kmalloc_seed_addr()),
        e("sg_init_one", crate::export_align::w_90 as usize as u64),
        e("ida_alloc_range", crate::export_align::w_91 as usize as u64),
        e("ida_free", crate::export_align::w_92 as usize as u64),
        e("__init_swait_queue_head", crate::export_align::w_93 as usize as u64),
        e("complete", crate::export_align::w_94 as usize as u64),
        e("register_chrdev_region", crate::export_align::w_95 as usize as u64),
        e("alloc_chrdev_region", crate::export_align::w_96 as usize as u64),
        e("unregister_chrdev_region", crate::export_align::w_97 as usize as u64),
        e("cdev_init", crate::export_align::w_98 as usize as u64),
        e("cdev_add", crate::export_align::w_99 as usize as u64),
        e("cdev_del", crate::export_align::w_100 as usize as u64),
        e("class_create", crate::export_align::w_101 as usize as u64),
        e("class_destroy", crate::export_align::w_102 as usize as u64),
        e("device_create", lc::device_create as usize as u64),
        e("device_destroy", crate::export_align::w_103 as usize as u64),
        e("dev_set_name", crate::export_align::w_104 as usize as u64),
        e("dev_driver_string", crate::export_align::w_105 as usize as u64),
        e("device_register", crate::export_align::w_106 as usize as u64),
        e("device_unregister", crate::export_align::w_107 as usize as u64),
        e("device_property_read_u64_array", crate::export_align::w_108 as usize as u64),
        e("request_firmware", crate::export_align::w_109 as usize as u64),
        e("release_firmware", crate::export_align::w_110 as usize as u64),
        e("dmi_get_system_info", crate::export_align::w_111 as usize as u64),
        e("pxm_to_node", crate::export_align::w_112 as usize as u64),
        e("is_acpi_device_node", crate::export_align::w_113 as usize as u64),
        e("acpi_evaluate_integer", crate::export_align::w_114 as usize as u64),
        e("acpi_evaluate_object", crate::export_align::w_115 as usize as u64),
        e("acpi_get_handle", crate::export_align::w_116 as usize as u64),
        e("acpi_get_next_object", crate::export_align::w_117 as usize as u64),
        e("acpi_install_notify_handler", crate::export_align::w_118 as usize as u64),
        e("acpi_remove_notify_handler", crate::export_align::w_119 as usize as u64),
        e("acpi_walk_namespace", crate::export_align::w_120 as usize as u64),
        e("register_acpi_notifier", crate::export_align::w_121 as usize as u64),
        e("unregister_acpi_notifier", crate::export_align::w_122 as usize as u64),
        e("register_memory_notifier", crate::export_align::w_123 as usize as u64),
        e("unregister_memory_notifier", crate::export_align::w_124 as usize as u64),
        e("register_pm_notifier", crate::export_align::w_125 as usize as u64),
        e("unregister_pm_notifier", crate::export_align::w_126 as usize as u64),
        e("crypto_alloc_aead", crate::export_align::w_127 as usize as u64),
        e("crypto_alloc_shash", crate::export_align::w_128 as usize as u64),
        e("crypto_alloc_sig", crate::export_align::w_129 as usize as u64),
        e("crypto_destroy_tfm", crate::export_align::w_130 as usize as u64),
        e("crypto_req_done", crate::export_align::w_131 as usize as u64),
        e("crypto_aead_setkey", crate::export_align::w_132 as usize as u64),
        e("crypto_aead_encrypt", crate::export_align::w_133 as usize as u64),
        e("crypto_aead_decrypt", crate::export_align::w_134 as usize as u64),
        e("crypto_shash_setkey", crate::export_align::w_135 as usize as u64),
        e("crypto_shash_init", crate::export_align::w_136 as usize as u64),
        e("crypto_shash_finup", crate::export_align::w_137 as usize as u64),
        e("crypto_shash_export", crate::export_align::w_138 as usize as u64),
        e("crypto_shash_import", crate::export_align::w_139 as usize as u64),
        e("crypto_shash_tfm_digest", crate::export_align::w_140 as usize as u64),
        e("crypto_ecdh_shared_secret", crate::export_align::w_141 as usize as u64),
        e("ecc_get_curve", crate::export_align::w_142 as usize as u64),
        e("ecc_digits_from_bytes", crate::export_align::w_143 as usize as u64),
        e("ecc_gen_privkey", crate::export_align::w_144 as usize as u64),
        e("ecc_make_pub_key", crate::export_align::w_145 as usize as u64),
        e("ecc_is_pubkey_valid_full", crate::export_align::w_146 as usize as u64),
        e("public_key_verify_signature", crate::export_align::w_147 as usize as u64),
        e("mpi_alloc", crate::export_align::w_148 as usize as u64),
        e("mpi_free", crate::export_align::w_149 as usize as u64),
        e("mpi_read_raw_data", crate::export_align::w_150 as usize as u64),
        e("mpi_read_buffer", crate::export_align::w_151 as usize as u64),
        e("mpi_powm", crate::export_align::w_152 as usize as u64),
        e("proc_create_data", crate::export_align::w_153 as usize as u64),
        e("proc_mkdir_mode", crate::export_align::w_154 as usize as u64),
        e("proc_remove", crate::export_align::w_155 as usize as u64),
        e("remove_proc_entry", crate::export_align::w_156 as usize as u64),
        e("single_open", crate::export_align::w_157 as usize as u64),
        e("single_release", crate::export_align::w_158 as usize as u64),
        e("seq_lseek", crate::export_align::w_159 as usize as u64),
        e("seq_read", crate::export_align::w_160 as usize as u64),
        e("seq_read_iter", crate::export_align::w_161 as usize as u64),
        e("__seq_puts", crate::export_align::w_162 as usize as u64),
        e("shrinker_alloc", crate::export_align::w_163 as usize as u64),
        e("shrinker_register", crate::export_align::w_164 as usize as u64),
        e("shrinker_free", crate::export_align::w_165 as usize as u64),
        e("module_put", crate::export_align::w_166 as usize as u64),
        e("try_module_get", crate::export_align::w_167 as usize as u64),
        e("vga_set_legacy_decoding", crate::export_align::w_168 as usize as u64),
        e("iommu_sva_bind_device", crate::export_align::w_169 as usize as u64),
        e("iommu_sva_unbind_device", crate::export_align::w_170 as usize as u64),
        e("iommu_sva_get_pasid", crate::export_align::w_171 as usize as u64),
        e("console_lock", crate::export_align::w_172 as usize as u64),
        e("console_unlock", crate::export_align::w_173 as usize as u64),
        e("__trace_set_current_state", crate::export_align::w_174 as usize as u64),
        e("__mmap_lock_do_trace_start_locking", crate::export_align::w_175 as usize as u64),
        e("__mmap_lock_do_trace_acquire_returned", crate::export_align::w_176 as usize as u64),
        e("__mmap_lock_do_trace_released", crate::export_align::w_177 as usize as u64),
        e("dma_buf_attach", crate::export_align::w_178 as usize as u64),
        e("dma_buf_fd", crate::export_align::w_179 as usize as u64),
        e("dma_buf_get", crate::export_align::w_180 as usize as u64),
        e("sg_init_table", crate::export_align::w_181 as usize as u64),
        e("sg_alloc_table_from_pages_segment", crate::export_align::w_182 as usize as u64),
        e("sscanf", lc::sscanf as usize as u64),
        e("rb_insert_color", crate::export_align::w_183 as usize as u64),
        e("rb_erase", crate::export_align::w_184 as usize as u64),
        e("efi", core::ptr::addr_of_mut!(lc::efi) as usize as u64),
        e("__alloc_pages_noprof", crate::export_align::w_185 as usize as u64),
        e("get_free_pages_noprof", crate::export_align::w_186 as usize as u64),
        e("free_pages", crate::export_align::w_187 as usize as u64),
        e("__free_pages", crate::export_align::w_188 as usize as u64),
        e("__folio_put", crate::export_align::w_189 as usize as u64),
        e("__kmalloc_large_noprof", crate::export_align::w_190 as usize as u64),
        e("__vmalloc_noprof", crate::export_align::w_191 as usize as u64),
        e("vmalloc_noprof", crate::export_align::w_192 as usize as u64),
        e("vfree", crate::export_align::w_193 as usize as u64),
        e("vmap", crate::export_align::w_194 as usize as u64),
        e("vunmap", crate::export_align::w_195 as usize as u64),
        e("kfree_sensitive", crate::export_align::w_196 as usize as u64),
        e("__virt_addr_valid", crate::export_align::w_197 as usize as u64),
        e("devm_kmalloc", crate::export_align::w_198 as usize as u64),
        e("devm_ioremap", crate::export_align::w_199 as usize as u64),
        e("ioremap_cache", crate::export_align::w_200 as usize as u64),
        e("ioremap_wc", crate::export_align::w_201 as usize as u64),
        e("set_memory_decrypted", crate::export_align::w_202 as usize as u64),
        e("set_memory_encrypted", crate::export_align::w_203 as usize as u64),
        e("set_memory_wb", crate::export_align::w_204 as usize as u64),
        e("set_memory_uc", crate::export_align::w_205 as usize as u64),
        e("set_pages_array_wb", crate::export_align::w_206 as usize as u64),
        e("set_pages_array_uc", crate::export_align::w_207 as usize as u64),
        e("set_page_dirty_lock", crate::export_align::w_208 as usize as u64),
        e("__clear_pages_unrolled", lc::__clear_pages_unrolled as usize as u64),
        e("address_space_init_once", crate::export_align::w_as_init as usize as u64),
        e("unmap_mapping_range", crate::export_align::w_209 as usize as u64),
        e("find_vma_intersection", crate::export_align::w_210 as usize as u64),
        e("follow_pfnmap_start", crate::export_align::w_211 as usize as u64),
        e("follow_pfnmap_end", crate::export_align::w_212 as usize as u64),
        e("vm_insert_page", crate::export_align::w_213 as usize as u64),
        e("vmf_insert_pfn_prot", crate::export_align::w_214 as usize as u64),
        e("pin_user_pages", crate::export_align::w_215 as usize as u64),
        e("unpin_user_page", crate::export_align::w_216 as usize as u64),
        e("get_dev_pagemap", crate::export_align::w_217 as usize as u64),
        e("memory_block_size_bytes", crate::export_align::w_218 as usize as u64),
        e("memory_failure_queue", crate::export_align::w_219 as usize as u64),
        e("offline_and_remove_memory", crate::export_align::w_220 as usize as u64),
        e("add_memory_driver_managed", crate::export_align::w_221 as usize as u64),
        e("mod_node_page_state", crate::export_align::w_222 as usize as u64),
        e("dma_map_page_attrs", crate::export_align::w_223 as usize as u64),
        e("dma_unmap_page_attrs", crate::export_align::w_224 as usize as u64),
        e("dma_map_sg_attrs", crate::export_align::w_225 as usize as u64),
        e("dma_unmap_sg_attrs", crate::export_align::w_226 as usize as u64),
        e("dma_set_mask", crate::export_align::w_227 as usize as u64),
        e("dma_set_coherent_mask", crate::export_align::w_228 as usize as u64),
        e("__request_region", crate::export_align::w_229 as usize as u64),
        e("__release_region", crate::export_align::w_230 as usize as u64),
        e("full_name_hash", crate::export_align::w_231 as usize as u64),
        e("page_offset_base", core::ptr::addr_of_mut!(lc::page_offset_base) as usize as u64),
        e("phys_base", core::ptr::addr_of_mut!(lc::phys_base) as usize as u64),
        e("sme_me_mask", core::ptr::addr_of_mut!(lc::sme_me_mask) as usize as u64),
        e("__default_kernel_pte_mask", core::ptr::addr_of_mut!(lc::__default_kernel_pte_mask) as usize as u64),
        e("dma_ops", core::ptr::addr_of_mut!(lc::dma_ops) as usize as u64),
        e("pv_ops", core::ptr::addr_of_mut!(lc::pv_ops) as usize as u64),
        e("acpi_gbl_FADT", core::ptr::addr_of_mut!(lc::acpi_gbl_FADT) as usize as u64),
        e("sysfb_primary_display", core::ptr::addr_of_mut!(lc::sysfb_primary_display) as usize as u64),
        e("param_ops_charp", core::ptr::addr_of_mut!(lc::param_ops_charp) as usize as u64),
        e("key_type_asymmetric", core::ptr::addr_of_mut!(lc::key_type_asymmetric) as usize as u64),
        e("node_data", core::ptr::addr_of_mut!(lc::node_data) as usize as u64),
        e("node_states", core::ptr::addr_of_mut!(lc::node_states) as usize as u64),
        e("numa_node", lc::numa_node_addr()),
        e("hrtimer_setup", crate::export_align::w_232 as usize as u64),
        e("hrtimer_start_range_ns", crate::export_align::w_233 as usize as u64),
        e("hrtimer_cancel", crate::export_align::w_234 as usize as u64),
        e("delayed_work_timer_fn", crate::export_align::w_235 as usize as u64),
        e("queue_delayed_work_on", crate::export_align::w_236 as usize as u64),
        e("cancel_delayed_work_sync", crate::export_align::w_237 as usize as u64),
        e("wait_for_completion", crate::export_align::w_238 as usize as u64),
        e("wait_for_completion_interruptible", crate::export_align::w_239 as usize as u64),
        e("mutex_lock_interruptible", crate::export_align::w_240 as usize as u64),
        e("__init_rwsem", crate::export_align::w_241 as usize as u64),
        e("wake_up_process", crate::export_align::w_242 as usize as u64),
        e("get_task_pid", crate::export_align::w_243 as usize as u64),
        e("put_pid", crate::export_align::w_244 as usize as u64),
        e("pid_vnr", crate::export_align::w_245 as usize as u64),
        e("task_active_pid_ns", crate::export_align::w_246 as usize as u64),
        e("kthread_create_on_node", lc::kthread_create_on_node as usize as u64),
        e("kthread_should_stop", crate::export_align::w_247 as usize as u64),
        e("kthread_stop", crate::export_align::w_248 as usize as u64),
        e("close_fd", crate::export_align::w_249 as usize as u64),
        e("fget", crate::export_align::w_250 as usize as u64),
        e("filp_open", crate::export_align::w_251 as usize as u64),
        e("filp_close", crate::export_align::w_252 as usize as u64),
        e("kernel_read", crate::export_align::w_253 as usize as u64),
        e("kernel_write", crate::export_align::w_254 as usize as u64),
        e("iterate_fd", crate::export_align::w_255 as usize as u64),
        e("iov_iter_kvec", crate::export_align::w_256 as usize as u64),
        e("init_pid_ns", core::ptr::addr_of_mut!(lc::init_pid_ns) as usize as u64),
        e("pci_read_config_byte", crate::export_align::w_257 as usize as u64),
        e("pci_read_config_word", crate::export_align::w_258 as usize as u64),
        e("pci_read_config_dword", crate::export_align::w_259 as usize as u64),
        e("pci_write_config_byte", crate::export_align::w_260 as usize as u64),
        e("pci_write_config_word", crate::export_align::w_261 as usize as u64),
        e("pci_write_config_dword", crate::export_align::w_262 as usize as u64),
        e("pcie_capability_read_word", crate::export_align::w_263 as usize as u64),
        e("pci_find_capability", crate::export_align::w_264 as usize as u64),
        e("pci_save_state", crate::export_align::w_265 as usize as u64),
        e("pci_restore_state", crate::export_align::w_266 as usize as u64),
        e("pci_enable_msi", crate::export_align::w_267 as usize as u64),
        e("pci_disable_msi", crate::export_align::w_268 as usize as u64),
        e("pci_enable_msix_range", crate::export_align::w_269 as usize as u64),
        e("pci_disable_msix", crate::export_align::w_270 as usize as u64),
        e("pci_find_host_bridge", crate::export_align::w_271 as usize as u64),
        e("pci_get_class", crate::export_align::w_272 as usize as u64),
        e("pci_get_domain_bus_and_slot", crate::export_align::w_273 as usize as u64),
        e("pci_dev_present", crate::export_align::w_274 as usize as u64),
        e("pci_ats_supported", crate::export_align::w_275 as usize as u64),
        e("pci_enable_atomic_ops_to_root", crate::export_align::w_276 as usize as u64),
        e("pci_rebar_bytes_to_size", crate::export_align::w_277 as usize as u64),
        e("pci_rebar_get_possible_sizes", crate::export_align::w_278 as usize as u64),
        e("pci_release_resource", crate::export_align::w_279 as usize as u64),
        e("pci_resize_resource", crate::export_align::w_280 as usize as u64),
        e("pci_assign_unassigned_bus_resources", crate::export_align::w_281 as usize as u64),
        e("pci_stop_and_remove_bus_device", crate::export_align::w_282 as usize as u64),
        e("pci_iomap", crate::export_align::w_283 as usize as u64),
        e("pcibios_resource_to_bus", crate::export_align::w_284 as usize as u64),
        e("pcie_reset_flr", crate::export_align::w_285 as usize as u64),
        e("dev_pm_genpd_resume", crate::export_align::w_286 as usize as u64),
        e("dev_pm_genpd_suspend", crate::export_align::w_287 as usize as u64),
        e("dev_pm_domain_detach", crate::export_align::w_288 as usize as u64),
        e("dev_pm_domain_set", crate::export_align::w_289 as usize as u64),
        e("__pm_runtime_disable", crate::export_align::w_290 as usize as u64),
        e("__pm_runtime_use_autosuspend", crate::export_align::w_291 as usize as u64),
        e("pm_runtime_allow", crate::export_align::w_292 as usize as u64),
        e("pm_runtime_forbid", crate::export_align::w_293 as usize as u64),
        e("pm_vt_switch_required", crate::export_align::w_294 as usize as u64),
        e("pm_vt_switch_unregister", crate::export_align::w_295 as usize as u64),
        e("cpufreq_get", crate::export_align::w_296 as usize as u64),
        e("clk_prepare", crate::export_align::w_297 as usize as u64),
        e("clk_unprepare", crate::export_align::w_298 as usize as u64),
        e("clk_enable", crate::export_align::w_299 as usize as u64),
        e("clk_disable", crate::export_align::w_300 as usize as u64),
        e("clk_set_rate", crate::export_align::w_301 as usize as u64),
        e("clk_round_rate", crate::export_align::w_302 as usize as u64),
        e("clk_get_rate", crate::export_align::w_303 as usize as u64),
        e("__clk_get_name", crate::export_align::w_304 as usize as u64),
        e("devm_clk_get", crate::export_align::w_305 as usize as u64),
        e("devm_clk_bulk_get_all", crate::export_align::w_306 as usize as u64),
        e("devm_clk_put", crate::export_align::w_307 as usize as u64),
        e("devm_of_icc_get", crate::export_align::w_308 as usize as u64),
        e("icc_set_bw", crate::export_align::w_309 as usize as u64),
        e("dev_pm_opp_add_dynamic", crate::export_align::w_310 as usize as u64),
        e("dev_pm_opp_remove", crate::export_align::w_311 as usize as u64),
        e("devfreq_resume_device", crate::export_align::w_312 as usize as u64),
        e("devfreq_suspend_device", crate::export_align::w_313 as usize as u64),
        e("update_devfreq", crate::export_align::w_314 as usize as u64),
        e("devm_devfreq_add_device", crate::export_align::w_315 as usize as u64),
        e("devm_devfreq_remove_device", crate::export_align::w_316 as usize as u64),
        e("i2c_add_adapter", crate::export_align::w_317 as usize as u64),
        e("i2c_del_adapter", crate::export_align::w_318 as usize as u64),
        e("cc_platform_has", crate::export_align::w_319 as usize as u64),
        e("hv_get_isolation_type", crate::export_align::w_320 as usize as u64),
        e("BUG_func", crate::export_align::w_321 as usize as u64),
        e("dump_stack", crate::export_align::w_322 as usize as u64),
        e("panic", crate::export_align::w_323 as usize as u64),
        e("_dev_warn", crate::export_align::w_324 as usize as u64),
        e("__printk_ratelimit", crate::export_align::w_325 as usize as u64),
        e("__msecs_to_jiffies", crate::export_align::w_326 as usize as u64),
        e("__usecs_to_jiffies", crate::export_align::w_327 as usize as u64),
        e("__ndelay", crate::export_align::w_328 as usize as u64),
        e("jiffies_to_timespec64", crate::export_align::w_329 as usize as u64),
        e("ktime_get_raw_ts64", crate::export_align::w_330 as usize as u64),
        e("ktime_get_real_ts64", crate::export_align::w_331 as usize as u64),
        e("set_normalized_timespec64", crate::export_align::w_332 as usize as u64),
        e("get_random_bytes", crate::export_align::w_333 as usize as u64),
        e("wait_for_random_bytes", crate::export_align::w_334 as usize as u64),
        e("kvasprintf", crate::export_align::w_335 as usize as u64),
        e("vprintk", crate::export_align::w_336 as usize as u64),
        e("memcmp", crate::export_align::w_337 as usize as u64),
        e("strchr", crate::export_align::w_338 as usize as u64),
        e("strcpy", crate::export_align::w_339 as usize as u64),
        e("strlcat", crate::export_align::w_340 as usize as u64),
        e("strncat", crate::export_align::w_341 as usize as u64),
        e("strsep", crate::export_align::w_342 as usize as u64),
        e("strstr", crate::export_align::w_343 as usize as u64),
        e("strcasecmp", crate::export_align::w_344 as usize as u64),
        e("simple_strtoul", crate::export_align::w_345 as usize as u64),
        e("__bitmap_weight", crate::export_align::w_346 as usize as u64),
        e("_find_first_bit", crate::export_align::w_347 as usize as u64),
        e("_find_first_zero_bit", crate::export_align::w_348 as usize as u64),
        e("_find_next_bit", crate::export_align::w_349 as usize as u64),
        e("__rcu_read_lock", crate::export_align::w_350 as usize as u64),
        e("__rcu_read_unlock", crate::export_align::w_351 as usize as u64),
        e("__num_possible_cpus", lc::num_possible_cpus_addr()),
        e("on_each_cpu_cond_mask", crate::export_align::w_353 as usize as u64),
        e("_ctype", lc::ctype_addr()),
        e("nr_cpu_ids", core::ptr::addr_of_mut!(lc::nr_cpu_ids) as usize as u64),
        e("__per_cpu_offset", core::ptr::addr_of_mut!(lc::__per_cpu_offset) as usize as u64),
        e("__x86_indirect_thunk_r9", lc::indirect_thunk_r9_addr()),
        e("__x86_indirect_thunk_r10", lc::indirect_thunk_r10_addr()),
        e("__x86_indirect_thunk_r11", lc::indirect_thunk_r11_addr()),
        e("__x86_indirect_thunk_r12", lc::indirect_thunk_r12_addr()),
        e("__x86_indirect_thunk_r13", lc::indirect_thunk_r13_addr()),
        e("__x86_indirect_thunk_r14", lc::indirect_thunk_r14_addr()),
        e("__x86_indirect_thunk_r15", lc::indirect_thunk_r15_addr()),
        e("__x86_indirect_thunk_rbx", lc::indirect_thunk_rbx_addr()),
        e("__x86_indirect_thunk_rcx", lc::indirect_thunk_rcx_addr()),
        e("__x86_indirect_thunk_rsi", lc::indirect_thunk_rsi_addr()),
        e("complete_all", crate::export_align::w_354 as usize as u64),
        e("completion_done", crate::export_align::w_355 as usize as u64),
        e("wait_for_completion_killable", crate::export_align::w_356 as usize as u64),
        e("hwrng_register", crate::export_align::w_357 as usize as u64),
        e("hwrng_unregister", crate::export_align::w_358 as usize as u64),
        e("__register_virtio_driver", crate::export_align::w_359 as usize as u64),
        e("unregister_virtio_driver", crate::export_align::w_360 as usize as u64),
        e("virtio_reset_device", crate::export_align::w_361 as usize as u64),
        e("virtqueue_add_inbuf", crate::export_align::w_362 as usize as u64),
        e("virtqueue_get_buf", crate::export_align::w_363 as usize as u64),
        e("virtqueue_kick", crate::export_align::w_364 as usize as u64),
        e("__SCT__might_resched", lc::__SCT__might_resched as usize as u64),
        e("__SCT__cond_resched", lc::__SCT__cond_resched as usize as u64),
        e("__SCT__preempt_schedule", lc::__SCT__preempt_schedule as usize as u64),
        e("__kmalloc_noprof", crate::export_align::w_365 as usize as u64),
        e("__x86_indirect_thunk_r8", lc::indirect_thunk_r8_addr()),
        e("__x86_indirect_thunk_rdx", lc::indirect_thunk_rdx_addr()),
        e("_raw_spin_lock_irqsave", crate::export_align::w_366 as usize as u64),
        e("_raw_spin_unlock_irqrestore", crate::export_align::w_367 as usize as u64),
        e("input_alloc_absinfo", crate::export_align::w_368 as usize as u64),
        e("input_allocate_device", crate::export_align::w_369 as usize as u64),
        e("input_event", crate::export_align::w_370 as usize as u64),
        e("input_free_device", crate::export_align::w_371 as usize as u64),
        e("input_mt_init_slots", crate::export_align::w_372 as usize as u64),
        e("input_register_device", crate::export_align::w_373 as usize as u64),
        e("input_set_abs_params", crate::export_align::w_374 as usize as u64),
        e("input_unregister_device", crate::export_align::w_375 as usize as u64),
        e("virtqueue_add_inbuf_cache_clean", crate::export_align::w_376 as usize as u64),
        e("virtqueue_add_outbuf", crate::export_align::w_377 as usize as u64),
        e("virtqueue_detach_unused_buf", crate::export_align::w_378 as usize as u64),
        e("virtqueue_get_vring_size", crate::export_align::w_379 as usize as u64),
        e("virtqueue_add_sgs", crate::export_align::w_380 as usize as u64),
        e("virtqueue_disable_cb", crate::export_align::w_381 as usize as u64),
        e("virtqueue_enable_cb", crate::export_align::w_382 as usize as u64),
        e("virtqueue_kick_prepare", crate::export_align::w_383 as usize as u64),
        e("virtqueue_notify", crate::export_align::w_384 as usize as u64),
        /* virtio-gpu batch 1: generic driver infrastructure (see linux_compat). */
        e("_raw_spin_lock", crate::export_align::w_385 as usize as u64),
        e("_raw_spin_lock_irq", crate::export_align::w_386 as usize as u64),
        e("_raw_spin_unlock", crate::export_align::w_387 as usize as u64),
        e("_raw_spin_unlock_irq", crate::export_align::w_388 as usize as u64),
        e("mutex_init_generic", crate::export_align::w_389 as usize as u64),
        e("mutex_lock", crate::export_align::w_390 as usize as u64),
        e("mutex_unlock", crate::export_align::w_391 as usize as u64),
        e("down", crate::export_align::w_392 as usize as u64),
        e("down_interruptible", crate::export_align::w_393 as usize as u64),
        e("down_trylock", crate::export_align::w_394 as usize as u64),
        e("up", crate::export_align::w_395 as usize as u64),
        e("down_read", crate::export_align::w_396 as usize as u64),
        e("down_read_trylock", crate::export_align::w_397 as usize as u64),
        e("up_read", crate::export_align::w_398 as usize as u64),
        e("down_write", crate::export_align::w_399 as usize as u64),
        e("down_write_trylock", crate::export_align::w_400 as usize as u64),
        e("up_write", crate::export_align::w_401 as usize as u64),
        e("ww_mutex_lock", crate::export_align::w_402 as usize as u64),
        e("ww_mutex_lock_interruptible", crate::export_align::w_403 as usize as u64),
        e("ww_mutex_unlock", crate::export_align::w_404 as usize as u64),
        e("__init_waitqueue_head", crate::export_align::w_405 as usize as u64),
        e("init_wait_entry", crate::export_align::w_406 as usize as u64),
        e("prepare_to_wait_event", crate::export_align::w_407 as usize as u64),
        e("finish_wait", crate::export_align::w_408 as usize as u64),
        e("__wake_up", crate::export_align::w_409 as usize as u64),
        e("schedule", lc::schedule as usize as u64),
        e("schedule_timeout", lc::schedule_timeout as usize as u64),
        e("_copy_from_user", crate::export_align::w_410 as usize as u64),
        e("_copy_to_user", crate::export_align::w_411 as usize as u64),
        e("strncpy_from_user", crate::export_align::w_412 as usize as u64),
        e("memdup_user", crate::export_align::w_413 as usize as u64),
        e("vmemdup_user", crate::export_align::w_414 as usize as u64),
        e("sized_strscpy", crate::export_align::w_415 as usize as u64),
        e("strnlen", crate::export_align::w_416 as usize as u64),
        e("__check_object_size", crate::export_align::w_417 as usize as u64),
        e("__fortify_panic", crate::export_align::w_418 as usize as u64),
        e("___ratelimit", crate::export_align::w_419 as usize as u64),
        e("__list_add_valid_or_report", crate::export_align::w_420 as usize as u64),
        e("__list_del_entry_valid_or_report", crate::export_align::w_421 as usize as u64),
        e("__vma_start_write", crate::export_align::w_422 as usize as u64),
        e("__dma_sync_sg_for_device", crate::export_align::w_423 as usize as u64),
        e("__devm_request_region", crate::export_align::w_424 as usize as u64),
        e("remap_pfn_range", crate::export_align::w_425 as usize as u64),
        e("vm_get_page_prot", crate::export_align::w_426 as usize as u64),
        e("pgprot_writecombine", crate::export_align::w_427 as usize as u64),
        e("cachemode2protval", crate::export_align::w_428 as usize as u64),
        e("vmalloc_to_page", crate::export_align::w_429 as usize as u64),
        e("dma_max_mapping_size", crate::export_align::w_430 as usize as u64),
        e("__SCT__WARN_trap", crate::export_align::w_431 as usize as u64),
        e("__SCT__preempt_schedule_notrace", lc::__SCT__preempt_schedule_notrace as usize as u64),
        e("__SCT__tp_func_dma_fence_emit", crate::export_align::w_432 as usize as u64),
        e("video_firmware_drivers_only", crate::export_align::w_433 as usize as u64),
        e("cc_mkdec", crate::export_align::w_434 as usize as u64),
        e("is_vmalloc_addr", crate::export_align::w_435 as usize as u64),
        e("is_virtio_device", crate::export_align::w_436 as usize as u64),
        e("pci_get_device", crate::export_align::w_437 as usize as u64),
        e("pci_dev_put", crate::export_align::w_438 as usize as u64),
        e("vga_get", crate::export_align::w_439 as usize as u64),
        e("vga_put", crate::export_align::w_440 as usize as u64),
        e("aperture_remove_conflicting_pci_devices", crate::export_align::w_441 as usize as u64),
        e("virtio_check_driver_offered_feature", crate::export_align::w_442 as usize as u64),
        e("__kmem_cache_create_args", crate::export_align::w_443 as usize as u64),
        e("__kvmalloc_node_noprof", crate::export_align::w_444 as usize as u64),
        e("kmem_cache_alloc_noprof", crate::export_align::w_445 as usize as u64),
        e("kmem_cache_destroy", crate::export_align::w_446 as usize as u64),
        e("kmem_cache_free", crate::export_align::w_447 as usize as u64),
        e("drmm_kmalloc", crate::export_align::w_448 as usize as u64),
        e("drmm_kfree", crate::export_align::w_449 as usize as u64),
        e("drmm_mode_config_init", crate::export_align::w_450 as usize as u64),
        e("fd_install", crate::export_align::w_451 as usize as u64),
        e("get_unused_fd_flags", crate::export_align::w_452 as usize as u64),
        e("put_unused_fd", crate::export_align::w_453 as usize as u64),
        e("noop_llseek", crate::export_align::w_454 as usize as u64),
        e("fput", crate::export_align::w_455 as usize as u64),
        e("flush_work", crate::export_align::w_456 as usize as u64),
        e("queue_work_on", crate::export_align::w_457 as usize as u64),
        e("sg_alloc_table", crate::export_align::w_458 as usize as u64),
        e("sg_free_table", crate::export_align::w_459 as usize as u64),
        e("dma_map_resource", crate::export_align::w_460 as usize as u64),
        e("dma_unmap_resource", crate::export_align::w_461 as usize as u64),
        e("dma_buf_export", crate::export_align::w_462 as usize as u64),
        /* virtio-gpu batch 2: dma-fence / dma-resv / dma-buf core. */
        e("dma_fence_context_alloc", crate::export_align::w_463 as usize as u64),
        e("dma_fence_init", crate::export_align::w_464 as usize as u64),
        e("dma_fence_match_context", crate::export_align::w_465 as usize as u64),
        e("dma_fence_release", crate::export_align::w_466 as usize as u64),
        e("dma_fence_signal_locked", crate::export_align::w_467 as usize as u64),
        e("dma_fence_unwrap_first", crate::export_align::w_468 as usize as u64),
        e("dma_fence_unwrap_next", crate::export_align::w_469 as usize as u64),
        e("dma_fence_wait_timeout", lc::dma_fence_wait_timeout as usize as u64),
        e("dma_resv_reserve_fences", crate::export_align::w_470 as usize as u64),
        e("dma_resv_add_fence", crate::export_align::w_471 as usize as u64),
        e("dma_resv_test_signaled", lc::dma_resv_test_signaled as usize as u64),
        e("dma_resv_wait_timeout", lc::dma_resv_wait_timeout as usize as u64),
        e("dma_buf_dynamic_attach", crate::export_align::w_472 as usize as u64),
        e("dma_buf_detach", crate::export_align::w_473 as usize as u64),
        e("dma_buf_map_attachment", crate::export_align::w_474 as usize as u64),
        e("dma_buf_unmap_attachment", crate::export_align::w_475 as usize as u64),
        e("dma_buf_pin", crate::export_align::w_476 as usize as u64),
        e("dma_buf_unpin", crate::export_align::w_477 as usize as u64),
        e("dma_buf_put", crate::export_align::w_478 as usize as u64),
        /* virtio-gpu batch 3: DRM link closure (device core real, rest clean stubs). */
        e("drm_dev_alloc", crate::export_align::w_479 as usize as u64),
        e("drm_dev_get", crate::export_align::w_480 as usize as u64),
        e("drm_dev_put", crate::export_align::w_481 as usize as u64),
        e("drm_dev_register", crate::export_align::w_482 as usize as u64),
        e("drm_dev_unplug", crate::export_align::w_483 as usize as u64),
        e("drm_dev_enter", crate::export_align::w_484 as usize as u64),
        e("drm_dev_exit", crate::export_align::w_485 as usize as u64),
        e("drm_dev_printk", crate::export_align::w_486 as usize as u64),
        e("__drm_dev_dbg", crate::export_align::w_487 as usize as u64),
        e("__drm_err", lc::__drm_err as usize as u64),
        e("__drm_printfn_seq_file", crate::export_align::w_488 as usize as u64),
        e("__drm_puts_seq_file", crate::export_align::w_489 as usize as u64),
        e("drm_gem_shmem_vm_ops", core::ptr::addr_of!(lc::drm_gem_shmem_vm_ops) as usize as u64),
        e("__drm_atomic_helper_plane_duplicate_state", crate::export_align::w_490 as usize as u64),
        e("drm_atomic_helper_connector_destroy_state", crate::export_align::w_491 as usize as u64),
        e("drm_atomic_helper_connector_reset", crate::export_align::w_492 as usize as u64),
        e("drm_atomic_helper_crtc_destroy_state", crate::export_align::w_493 as usize as u64),
        e("drm_atomic_helper_crtc_reset", crate::export_align::w_494 as usize as u64),
        e("drm_atomic_helper_plane_destroy_state", crate::export_align::w_495 as usize as u64),
        e("drm_atomic_helper_plane_reset", crate::export_align::w_496 as usize as u64),
        e("drm_atomic_helper_shutdown", crate::export_align::w_497 as usize as u64),
        e("drm_client_setup", crate::export_align::w_498 as usize as u64),
        e("drm_connector_attach_edid_property", crate::export_align::w_499 as usize as u64),
        e("drm_connector_cleanup", crate::export_align::w_500 as usize as u64),
        e("drm_connector_unregister", crate::export_align::w_501 as usize as u64),
        e("drm_crtc_arm_vblank_event", crate::export_align::w_502 as usize as u64),
        e("drm_crtc_cleanup", crate::export_align::w_503 as usize as u64),
        e("drm_crtc_send_vblank_event", crate::export_align::w_504 as usize as u64),
        e("drm_crtc_vblank_off", crate::export_align::w_505 as usize as u64),
        e("drm_crtc_vblank_on", crate::export_align::w_506 as usize as u64),
        e("drm_crtc_vblank_helper_disable_vblank_timer", crate::export_align::w_507 as usize as u64),
        e("drm_debugfs_create_files", crate::export_align::w_508 as usize as u64),
        e("drm_edid_free", crate::export_align::w_509 as usize as u64),
        e("drm_gem_dmabuf_release", crate::export_align::w_510 as usize as u64),
        e("drm_gem_dmabuf_vunmap", crate::export_align::w_511 as usize as u64),
        e("drm_gem_fb_destroy", crate::export_align::w_512 as usize as u64),
        e("drm_gem_free_mmap_offset", crate::export_align::w_513 as usize as u64),
        e("drm_gem_map_detach", crate::export_align::w_514 as usize as u64),
        e("drm_gem_object_free", crate::export_align::w_515 as usize as u64),
        e("drm_gem_object_release", crate::export_align::w_516 as usize as u64),
        e("drm_gem_private_object_init", crate::export_align::w_517 as usize as u64),
        e("drm_gem_shmem_free", crate::export_align::w_518 as usize as u64),
        e("drm_gem_shmem_print_info", crate::export_align::w_519 as usize as u64),
        e("drm_gem_shmem_unpin_locked", crate::export_align::w_520 as usize as u64),
        e("drm_gem_shmem_vunmap_locked", crate::export_align::w_521 as usize as u64),
        e("drm_gem_unlock_reservations", crate::export_align::w_522 as usize as u64),
        e("drm_gem_unmap_dma_buf", crate::export_align::w_523 as usize as u64),
        e("drm_gem_vm_close", crate::export_align::w_524 as usize as u64),
        e("drm_gem_vm_open", crate::export_align::w_525 as usize as u64),
        e("drm_helper_mode_fill_fb_struct", crate::export_align::w_526 as usize as u64),
        e("drm_kms_helper_hotplug_event", crate::export_align::w_527 as usize as u64),
        e("drm_mm_init", crate::export_align::w_528 as usize as u64),
        e("drm_mm_print", crate::export_align::w_529 as usize as u64),
        e("drm_mm_remove_node", crate::export_align::w_530 as usize as u64),
        e("drm_mm_takedown", crate::export_align::w_531 as usize as u64),
        e("drm_mode_config_reset", crate::export_align::w_532 as usize as u64),
        e("drm_mode_probed_add", crate::export_align::w_533 as usize as u64),
        e("drm_plane_enable_fb_damage_clips", crate::export_align::w_534 as usize as u64),
        e("drm_send_event", crate::export_align::w_535 as usize as u64),
        e("drm_set_preferred_mode", crate::export_align::w_536 as usize as u64),
        e("drm_syncobj_add_point", crate::export_align::w_537 as usize as u64),
        e("drm_syncobj_free", crate::export_align::w_538 as usize as u64),
        e("drm_syncobj_replace_fence", crate::export_align::w_539 as usize as u64),
        e("drm_add_modes_noedid", crate::export_align::w_540 as usize as u64),
        e("drm_atomic_helper_check", crate::export_align::w_541 as usize as u64),
        e("drm_atomic_helper_check_plane_state", crate::export_align::w_542 as usize as u64),
        e("drm_atomic_helper_commit", crate::export_align::w_543 as usize as u64),
        e("drm_atomic_helper_dirtyfb", crate::export_align::w_544 as usize as u64),
        e("drm_atomic_helper_disable_plane", crate::export_align::w_545 as usize as u64),
        e("drm_atomic_helper_page_flip", crate::export_align::w_546 as usize as u64),
        e("drm_atomic_helper_set_config", crate::export_align::w_547 as usize as u64),
        e("drm_atomic_helper_update_plane", crate::export_align::w_548 as usize as u64),
        e("drm_compat_ioctl", crate::export_align::w_549 as usize as u64),
        e("drm_connector_attach_encoder", crate::export_align::w_550 as usize as u64),
        e("drm_connector_init", crate::export_align::w_551 as usize as u64),
        e("drm_connector_register", crate::export_align::w_552 as usize as u64),
        e("drm_crtc_init_with_planes", crate::export_align::w_553 as usize as u64),
        e("drm_crtc_vblank_get", crate::export_align::w_554 as usize as u64),
        e("drm_crtc_vblank_helper_enable_vblank_timer", crate::export_align::w_555 as usize as u64),
        e("drm_edid_connector_add_modes", crate::export_align::w_556 as usize as u64),
        e("drm_edid_connector_update", crate::export_align::w_557 as usize as u64),
        e("drm_event_reserve_init", crate::export_align::w_558 as usize as u64),
        e("drm_fbdev_shmem_driver_fbdev_probe", crate::export_align::w_559 as usize as u64),
        e("drm_framebuffer_init", crate::export_align::w_560 as usize as u64),
        e("drm_gem_create_mmap_offset", crate::export_align::w_561 as usize as u64),
        e("drm_gem_dmabuf_mmap", crate::export_align::w_562 as usize as u64),
        e("drm_gem_dmabuf_vmap", crate::export_align::w_563 as usize as u64),
        e("drm_gem_dumb_map_offset", crate::export_align::w_564 as usize as u64),
        e("drm_gem_fb_create_handle", crate::export_align::w_565 as usize as u64),
        e("drm_gem_handle_create", crate::export_align::w_566 as usize as u64),
        e("drm_gem_lock_reservations", crate::export_align::w_567 as usize as u64),
        e("drm_gem_map_attach", crate::export_align::w_568 as usize as u64),
        e("drm_gem_mmap", crate::export_align::w_569 as usize as u64),
        e("drm_gem_plane_helper_prepare_fb", crate::export_align::w_570 as usize as u64),
        e("drm_gem_shmem_mmap", crate::export_align::w_571 as usize as u64),
        e("drm_gem_shmem_pin_locked", crate::export_align::w_572 as usize as u64),
        e("drm_gem_shmem_vmap_locked", crate::export_align::w_573 as usize as u64),
        e("drm_helper_probe_single_connector_modes", crate::export_align::w_574 as usize as u64),
        e("drm_ioctl", crate::export_align::w_575 as usize as u64),
        e("drm_mm_insert_node_in_range", crate::export_align::w_576 as usize as u64),
        e("drm_open", crate::export_align::w_577 as usize as u64),
        e("drm_read", crate::export_align::w_578 as usize as u64),
        e("drm_release", crate::export_align::w_579 as usize as u64),
        e("drm_simple_encoder_init", crate::export_align::w_580 as usize as u64),
        e("drm_syncobj_find_fence", crate::export_align::w_581 as usize as u64),
        e("drm_vblank_init", crate::export_align::w_582 as usize as u64),
        e("__drmm_universal_plane_alloc", crate::export_align::w_583 as usize as u64),
        e("drm_atomic_get_crtc_state", crate::export_align::w_584 as usize as u64),
        e("drm_atomic_helper_connector_duplicate_state", crate::export_align::w_585 as usize as u64),
        e("drm_atomic_helper_crtc_duplicate_state", crate::export_align::w_586 as usize as u64),
        e("drm_cvt_mode", crate::export_align::w_587 as usize as u64),
        e("drm_edid_read_custom", crate::export_align::w_588 as usize as u64),
        e("drm_gem_get_unmapped_area", crate::export_align::w_589 as usize as u64),
        e("drm_gem_map_dma_buf", crate::export_align::w_590 as usize as u64),
        e("drm_gem_object_lookup", crate::export_align::w_591 as usize as u64),
        e("drm_gem_prime_import", crate::export_align::w_592 as usize as u64),
        e("drm_gem_shmem_create", crate::export_align::w_593 as usize as u64),
        e("drm_gem_shmem_get_pages_sgt", crate::export_align::w_594 as usize as u64),
        e("drm_gem_shmem_get_sg_table", crate::export_align::w_595 as usize as u64),
        e("drm_syncobj_find", crate::export_align::w_596 as usize as u64),
        e("drm_poll", crate::export_align::w_597 as usize as u64),
        e("drm_atomic_helper_damage_merged", crate::export_align::w_598 as usize as u64),
        e("drm_crtc_vblank_helper_get_vblank_timestamp_from_timer", crate::export_align::w_599 as usize as u64),
        e("sync_file_create", crate::export_align::w_600 as usize as u64),
        e("sync_file_get_fence", crate::export_align::w_601 as usize as u64),
        e("virtio_dma_buf_attach", crate::export_align::w_602 as usize as u64),
        e("virtio_dma_buf_export", crate::export_align::w_603 as usize as u64),
        e("seq_write", crate::export_align::w_604 as usize as u64),
        e("seq_printf", crate::export_align::w_605 as usize as u64),
        e("trace_event_buffer_reserve", crate::export_align::w_606 as usize as u64),
        e("trace_event_buffer_commit", crate::export_align::w_607 as usize as u64),
        e("trace_event_printf", crate::export_align::w_608 as usize as u64),
        e("trace_event_raw_init", crate::export_align::w_609 as usize as u64),
        e("trace_event_reg", crate::export_align::w_610 as usize as u64),
        e("trace_handle_return", crate::export_align::w_611 as usize as u64),
        e("trace_raw_output_prep", crate::export_align::w_612 as usize as u64),
        e("__trace_trigger_soft_disabled", crate::export_align::w_613 as usize as u64),
        e("bpf_trace_run3", crate::export_align::w_614 as usize as u64),
        e("perf_trace_buf_alloc", crate::export_align::w_615 as usize as u64),
        e("perf_trace_run_bpf_submit", crate::export_align::w_616 as usize as u64),
        e("refcount_warn_saturate", crate::export_align::w_617 as usize as u64),
        e("__cpu_online_mask", core::ptr::addr_of!(lc::__cpu_online_mask) as usize as u64),
        e("cpu_number", core::ptr::addr_of!(lc::cpu_number) as usize as u64),
        e("this_cpu_off", core::ptr::addr_of!(lc::this_cpu_off) as usize as u64),
        e("__preempt_count", core::ptr::addr_of!(lc::__preempt_count) as usize as u64),
        e("const_current_task", core::ptr::addr_of!(lc::const_current_task) as usize as u64),
        e("vmemmap_base", core::ptr::addr_of_mut!(lc::VMEMMAP_BASE_VAL) as usize as u64),
        e("boot_cpu_data", core::ptr::addr_of!(lc::boot_cpu_data) as usize as u64),
        e("iomem_resource", core::ptr::addr_of!(lc::iomem_resource) as usize as u64),
        e("pci_bus_type", core::ptr::addr_of!(lc::pci_bus_type) as usize as u64),
        e("validate_usercopy_range", core::ptr::addr_of!(lc::validate_usercopy_range) as usize as u64),
        e("tracepoint_srcu", core::ptr::addr_of!(lc::tracepoint_srcu) as usize as u64),
        e("__tracepoint_dma_fence_emit", core::ptr::addr_of!(lc::__tracepoint_dma_fence_emit) as usize as u64),
        e("__tracepoint_sched_set_state_tp", core::ptr::addr_of!(lc::__tracepoint_sched_set_state_tp) as usize as u64),
        e("__tracepoint_mmap_lock_acquire_returned", core::ptr::addr_of!(lc::__tracepoint_mmap_lock_acquire_returned) as usize as u64),
        e("__tracepoint_mmap_lock_released", core::ptr::addr_of!(lc::__tracepoint_mmap_lock_released) as usize as u64),
        e("__tracepoint_mmap_lock_start_locking", core::ptr::addr_of!(lc::__tracepoint_mmap_lock_start_locking) as usize as u64),
        e("__SCK__tp_func_dma_fence_emit", core::ptr::addr_of!(lc::__SCK__tp_func_dma_fence_emit) as usize as u64),
        e("hugetlb_optimize_vmemmap_key", core::ptr::addr_of!(lc::hugetlb_optimize_vmemmap_key) as usize as u64),
        e("system_percpu_wq", core::ptr::addr_of!(lc::system_percpu_wq) as usize as u64),
        e("param_ops_int", core::ptr::addr_of!(lc::param_ops_int) as usize as u64),
        e("param_ops_bool", core::ptr::addr_of_mut!(lc::param_ops_bool) as usize as u64),
        e("param_ops_uint", core::ptr::addr_of_mut!(lc::param_ops_uint) as usize as u64),
        e("freezer_active", core::ptr::addr_of_mut!(lc::freezer_active) as usize as u64),
        e("__acpi_video_get_backlight_type", crate::export_align::w_new_acpi_video_get_backlight_type as usize as u64),
        e("acpi_video_register_backlight", crate::export_align::w_new_acpi_video_register_backlight as usize as u64),
        e("backlight_device_register", crate::export_align::w_new_backlight_device_register as usize as u64),
        e("backlight_device_unregister", crate::export_align::w_new_backlight_device_unregister as usize as u64),
        e("freezing_slow_path", crate::export_align::w_new_freezing_slow_path as usize as u64),
        e("__refrigerator", crate::export_align::w_new_refrigerator as usize as u64),
        e("__x86_indirect_thunk_rbp", lc::indirect_thunk_rbp_addr()),
        e("__bitmap_and", crate::export_align::w___bitmap_and as usize as u64),
        e("__bitmap_andnot", crate::export_align::w___bitmap_andnot as usize as u64),
        e("__bitmap_clear", crate::export_align::w___bitmap_clear as usize as u64),
        e("__bitmap_complement", crate::export_align::w___bitmap_complement as usize as u64),
        e("__bitmap_equal", crate::export_align::w___bitmap_equal as usize as u64),
        e("__bitmap_intersects", crate::export_align::w___bitmap_intersects as usize as u64),
        e("__bitmap_or", crate::export_align::w___bitmap_or as usize as u64),
        e("__bitmap_set", crate::export_align::w___bitmap_set as usize as u64),
        e("__bitmap_shift_left", crate::export_align::w___bitmap_shift_left as usize as u64),
        e("__bitmap_shift_right", crate::export_align::w___bitmap_shift_right as usize as u64),
        e("__bitmap_subset", crate::export_align::w___bitmap_subset as usize as u64),
        e("__drm_atomic_helper_connector_destroy_state", crate::export_align::w___drm_atomic_helper_connector_destroy_state as usize as u64),
        e("__drm_atomic_helper_connector_duplicate_state", crate::export_align::w___drm_atomic_helper_connector_duplicate_state as usize as u64),
        e("__drm_atomic_helper_connector_reset", crate::export_align::w___drm_atomic_helper_connector_reset as usize as u64),
        e("__drm_atomic_helper_crtc_destroy_state", crate::export_align::w___drm_atomic_helper_crtc_destroy_state as usize as u64),
        e("__drm_atomic_helper_crtc_duplicate_state", crate::export_align::w___drm_atomic_helper_crtc_duplicate_state as usize as u64),
        e("__drm_atomic_helper_plane_destroy_state", crate::export_align::w___drm_atomic_helper_plane_destroy_state as usize as u64),
        e("__drm_atomic_state_free", crate::export_align::w___drm_atomic_state_free as usize as u64),
        e("__folio_lock", crate::export_align::w___folio_lock as usize as u64),
        e("__mmdrop", crate::export_align::w___mmdrop as usize as u64),
        e("__mmu_notifier_register", crate::export_align::w___mmu_notifier_register as usize as u64),
        e("__node_distance", crate::export_align::w___node_distance as usize as u64),
        e("__sg_page_iter_dma_next", crate::export_align::w___sg_page_iter_dma_next as usize as u64),
        e("__sg_page_iter_start", crate::export_align::w___sg_page_iter_start as usize as u64),
        e("__sw_hweight32", crate::export_align::w___sw_hweight32 as usize as u64),
        e("__sw_hweight64", crate::export_align::w___sw_hweight64 as usize as u64),
        e("__task_pid_nr_ns", crate::export_align::w___task_pid_nr_ns as usize as u64),
        e("_find_last_bit", crate::export_align::w__find_last_bit as usize as u64),
        e("_find_next_zero_bit", crate::export_align::w__find_next_zero_bit as usize as u64),
        e("_raw_read_lock", crate::export_align::w__raw_read_lock as usize as u64),
        e("_raw_read_unlock", crate::export_align::w__raw_read_unlock as usize as u64),
        e("alloc_pages_noprof", crate::export_align::w_alloc_pages_noprof as usize as u64),
        e("aperture_remove_conflicting_devices", crate::export_align::w_aperture_remove_conflicting_devices as usize as u64),
        e("bit_wait", crate::export_align::w_bit_wait as usize as u64),
        e("cancel_delayed_work", crate::export_align::w_cancel_delayed_work as usize as u64),
        e("devm_memunmap_pages", crate::export_align::w_devm_memunmap_pages as usize as u64),
        e("dma_fence_add_callback", crate::export_align::w_dma_fence_add_callback as usize as u64),
        e("dma_fence_default_wait", crate::export_align::w_dma_fence_default_wait as usize as u64),
        e("dma_fence_signal", crate::export_align::w_dma_fence_signal as usize as u64),
        e("downgrade_write", crate::export_align::w_downgrade_write as usize as u64),
        e("drm_atomic_add_affected_connectors", crate::export_align::w_drm_atomic_add_affected_connectors as usize as u64),
        e("drm_atomic_add_affected_planes", crate::export_align::w_drm_atomic_add_affected_planes as usize as u64),
        e("drm_atomic_commit", crate::export_align::w_drm_atomic_commit as usize as u64),
        e("drm_atomic_get_connector_state", crate::export_align::w_drm_atomic_get_connector_state as usize as u64),
        e("drm_atomic_get_plane_state", crate::export_align::w_drm_atomic_get_plane_state as usize as u64),
        e("drm_atomic_helper_prepare_planes", crate::export_align::w_drm_atomic_helper_prepare_planes as usize as u64),
        e("drm_atomic_helper_swap_state", crate::export_align::w_drm_atomic_helper_swap_state as usize as u64),
        e("drm_atomic_helper_update_legacy_modeset_state", crate::export_align::w_drm_atomic_helper_update_legacy_modeset_state as usize as u64),
        e("drm_atomic_set_crtc_for_connector", crate::export_align::w_drm_atomic_set_crtc_for_connector as usize as u64),
        e("drm_atomic_set_crtc_for_plane", crate::export_align::w_drm_atomic_set_crtc_for_plane as usize as u64),
        e("drm_atomic_set_fb_for_plane", crate::export_align::w_drm_atomic_set_fb_for_plane as usize as u64),
        e("drm_atomic_set_mode_prop_for_crtc", crate::export_align::w_drm_atomic_set_mode_prop_for_crtc as usize as u64),
        e("drm_atomic_state_alloc", crate::export_align::w_drm_atomic_state_alloc as usize as u64),
        e("drm_atomic_state_default_clear", crate::export_align::w_drm_atomic_state_default_clear as usize as u64),
        e("drm_atomic_state_default_release", crate::export_align::w_drm_atomic_state_default_release as usize as u64),
        e("drm_atomic_state_init", crate::export_align::w_drm_atomic_state_init as usize as u64),
        e("drm_connector_atomic_hdr_metadata_equal", crate::export_align::w_drm_connector_atomic_hdr_metadata_equal as usize as u64),
        e("drm_connector_attach_colorspace_property", crate::export_align::w_drm_connector_attach_colorspace_property as usize as u64),
        e("drm_connector_attach_hdr_output_metadata_property", crate::export_align::w_drm_connector_attach_hdr_output_metadata_property as usize as u64),
        e("drm_connector_attach_vrr_capable_property", crate::export_align::w_drm_connector_attach_vrr_capable_property as usize as u64),
        e("drm_connector_list_iter_begin", crate::export_align::w_drm_connector_list_iter_begin as usize as u64),
        e("drm_connector_list_iter_end", crate::export_align::w_drm_connector_list_iter_end as usize as u64),
        e("drm_connector_list_iter_next", crate::export_align::w_drm_connector_list_iter_next as usize as u64),
        e("drm_connector_set_vrr_capable_property", crate::export_align::w_drm_connector_set_vrr_capable_property as usize as u64),
        e("drm_connector_update_edid_property", crate::export_align::w_drm_connector_update_edid_property as usize as u64),
        e("drm_crtc_enable_color_mgmt", crate::export_align::w_drm_crtc_enable_color_mgmt as usize as u64),
        e("drm_dev_unregister", crate::export_align::w_drm_dev_unregister as usize as u64),
        e("drm_edid_override_connector_update", crate::export_align::w_drm_edid_override_connector_update as usize as u64),
        e("drm_encoder_cleanup", crate::export_align::w_drm_encoder_cleanup as usize as u64),
        e("drm_encoder_init", crate::export_align::w_drm_encoder_init as usize as u64),
        e("drm_fb_helper_set_suspend_unlocked", crate::export_align::w_drm_fb_helper_set_suspend_unlocked as usize as u64),
        e("drm_fbdev_ttm_driver_fbdev_probe", crate::export_align::w_drm_fbdev_ttm_driver_fbdev_probe as usize as u64),
        e("drm_file_get_master", crate::export_align::w_drm_file_get_master as usize as u64),
        e("drm_format_info", crate::export_align::w_drm_format_info as usize as u64),
        e("drm_framebuffer_cleanup", crate::export_align::w_drm_framebuffer_cleanup as usize as u64),
        e("drm_gem_mmap_obj", crate::export_align::w_drm_gem_mmap_obj as usize as u64),
        e("drm_gem_prime_export", crate::export_align::w_drm_gem_prime_export as usize as u64),
        e("drm_gem_prime_fd_to_handle", crate::export_align::w_drm_gem_prime_fd_to_handle as usize as u64),
        e("drm_gem_prime_handle_to_fd", crate::export_align::w_drm_gem_prime_handle_to_fd as usize as u64),
        e("drm_helper_hpd_irq_event", crate::export_align::w_drm_helper_hpd_irq_event as usize as u64),
        e("drm_kms_helper_poll_disable", crate::export_align::w_drm_kms_helper_poll_disable as usize as u64),
        e("drm_kms_helper_poll_enable", crate::export_align::w_drm_kms_helper_poll_enable as usize as u64),
        e("drm_kms_helper_poll_fini", crate::export_align::w_drm_kms_helper_poll_fini as usize as u64),
        e("drm_kms_helper_poll_init", crate::export_align::w_drm_kms_helper_poll_init as usize as u64),
        e("drm_master_put", crate::export_align::w_drm_master_put as usize as u64),
        e("drm_mode_config_cleanup", crate::export_align::w_drm_mode_config_cleanup as usize as u64),
        e("drm_mode_create", crate::export_align::w_drm_mode_create as usize as u64),
        e("drm_mode_create_dp_colorspace_property", crate::export_align::w_drm_mode_create_dp_colorspace_property as usize as u64),
        e("drm_mode_create_dvi_i_properties", crate::export_align::w_drm_mode_create_dvi_i_properties as usize as u64),
        e("drm_mode_create_hdmi_colorspace_property", crate::export_align::w_drm_mode_create_hdmi_colorspace_property as usize as u64),
        e("drm_mode_crtc_set_gamma_size", crate::export_align::w_drm_mode_crtc_set_gamma_size as usize as u64),
        e("drm_mode_object_find", crate::export_align::w_drm_mode_object_find as usize as u64),
        e("drm_mode_object_put", crate::export_align::w_drm_mode_object_put as usize as u64),
        e("drm_mode_set_name", crate::export_align::w_drm_mode_set_name as usize as u64),
        e("drm_mode_vrefresh", crate::export_align::w_drm_mode_vrefresh as usize as u64),
        e("drm_modeset_acquire_fini", crate::export_align::w_drm_modeset_acquire_fini as usize as u64),
        e("drm_modeset_acquire_init", crate::export_align::w_drm_modeset_acquire_init as usize as u64),
        e("drm_modeset_backoff", crate::export_align::w_drm_modeset_backoff as usize as u64),
        e("drm_modeset_drop_locks", crate::export_align::w_drm_modeset_drop_locks as usize as u64),
        e("drm_modeset_lock_all", crate::export_align::w_drm_modeset_lock_all as usize as u64),
        e("drm_modeset_lock_all_ctx", crate::export_align::w_drm_modeset_lock_all_ctx as usize as u64),
        e("drm_modeset_unlock_all", crate::export_align::w_drm_modeset_unlock_all as usize as u64),
        e("drm_object_attach_property", crate::export_align::w_drm_object_attach_property as usize as u64),
        e("drm_object_property_set_value", crate::export_align::w_drm_object_property_set_value as usize as u64),
        e("drm_plane_cleanup", crate::export_align::w_drm_plane_cleanup as usize as u64),
        e("drm_plane_create_alpha_property", crate::export_align::w_drm_plane_create_alpha_property as usize as u64),
        e("drm_plane_create_blend_mode_property", crate::export_align::w_drm_plane_create_blend_mode_property as usize as u64),
        e("drm_plane_create_color_properties", crate::export_align::w_drm_plane_create_color_properties as usize as u64),
        e("drm_plane_create_rotation_property", crate::export_align::w_drm_plane_create_rotation_property as usize as u64),
        e("drm_prime_gem_destroy", crate::export_align::w_drm_prime_gem_destroy as usize as u64),
        e("drm_prime_pages_to_sg", crate::export_align::w_drm_prime_pages_to_sg as usize as u64),
        e("drm_property_blob_get", crate::export_align::w_drm_property_blob_get as usize as u64),
        e("drm_property_blob_put", crate::export_align::w_drm_property_blob_put as usize as u64),
        e("drm_property_create", crate::export_align::w_drm_property_create as usize as u64),
        e("drm_property_create_enum", crate::export_align::w_drm_property_create_enum as usize as u64),
        e("drm_property_create_range", crate::export_align::w_drm_property_create_range as usize as u64),
        e("drm_property_lookup_blob", crate::export_align::w_drm_property_lookup_blob as usize as u64),
        e("drm_universal_plane_init", crate::export_align::w_drm_universal_plane_init as usize as u64),
        e("drm_vma_node_is_allowed", crate::export_align::w_drm_vma_node_is_allowed as usize as u64),
        e("drm_vma_offset_lookup_locked", crate::export_align::w_drm_vma_offset_lookup_locked as usize as u64),
        e("find_vma", crate::export_align::w_find_vma as usize as u64),
        e("get_mem_cgroup_from_mm", crate::export_align::w_get_mem_cgroup_from_mm as usize as u64),
        e("get_user_pages_remote", crate::export_align::w_get_user_pages_remote as usize as u64),
        e("handle_mm_fault", crate::export_align::w_handle_mm_fault as usize as u64),
        e("hmm_range_fault", crate::export_align::w_hmm_range_fault as usize as u64),
        e("idr_get_next", crate::export_align::w_idr_get_next as usize as u64),
        e("krealloc_node_align_noprof", crate::export_align::w_krealloc_node_align_noprof as usize as u64),
        e("make_device_exclusive", crate::export_align::w_make_device_exclusive as usize as u64),
        e("memremap_pages", crate::export_align::w_memremap_pages as usize as u64),
        e("memset_io", crate::export_align::w_memset_io as usize as u64),
        e("memunmap_pages", crate::export_align::w_memunmap_pages as usize as u64),
        e("migrate_device_finalize", crate::export_align::w_migrate_device_finalize as usize as u64),
        e("migrate_device_pages", crate::export_align::w_migrate_device_pages as usize as u64),
        e("migrate_device_range", crate::export_align::w_migrate_device_range as usize as u64),
        e("migrate_vma_finalize", crate::export_align::w_migrate_vma_finalize as usize as u64),
        e("migrate_vma_pages", crate::export_align::w_migrate_vma_pages as usize as u64),
        e("migrate_vma_setup", crate::export_align::w_migrate_vma_setup as usize as u64),
        e("mmput", crate::export_align::w_mmput as usize as u64),
        e("mmu_interval_notifier_insert", crate::export_align::w_mmu_interval_notifier_insert as usize as u64),
        e("mmu_interval_notifier_remove", crate::export_align::w_mmu_interval_notifier_remove as usize as u64),
        e("mmu_interval_read_begin", crate::export_align::w_mmu_interval_read_begin as usize as u64),
        e("mtree_load", crate::export_align::w_mtree_load as usize as u64),
        e("mutex_is_locked", crate::export_align::w_mutex_is_locked as usize as u64),
        e("mutex_trylock", crate::export_align::w_mutex_trylock as usize as u64),
        e("out_of_line_wait_on_bit_lock", crate::export_align::w_out_of_line_wait_on_bit_lock as usize as u64),
        e("pci_device_is_present", crate::export_align::w_pci_device_is_present as usize as u64),
        e("pci_p2pdma_add_resource", crate::export_align::w_pci_p2pdma_add_resource as usize as u64),
        e("pin_user_pages_remote", crate::export_align::w_pin_user_pages_remote as usize as u64),
        e("proc_symlink", crate::export_align::w_proc_symlink as usize as u64),
        e("radix_tree_delete", crate::export_align::w_radix_tree_delete as usize as u64),
        e("radix_tree_gang_lookup", crate::export_align::w_radix_tree_gang_lookup as usize as u64),
        e("radix_tree_insert", crate::export_align::w_radix_tree_insert as usize as u64),
        e("radix_tree_lookup", crate::export_align::w_radix_tree_lookup as usize as u64),
        e("radix_tree_next_chunk", crate::export_align::w_radix_tree_next_chunk as usize as u64),
        e("request_free_mem_region", crate::export_align::w_request_free_mem_region as usize as u64),
        e("set_cpus_allowed_ptr", crate::export_align::w_set_cpus_allowed_ptr as usize as u64),
        e("set_page_dirty", crate::export_align::w_set_page_dirty as usize as u64),
        e("sort", crate::export_align::w_sort as usize as u64),
        e("strrchr", crate::export_align::w_strrchr as usize as u64),
        e("unlock_page", crate::export_align::w_unlock_page as usize as u64),
        e("usleep_range_state", crate::export_align::w_usleep_range_state as usize as u64),
        e("vmf_insert_mixed", crate::export_align::w_vmf_insert_mixed as usize as u64),
        e("vmf_insert_pfn", crate::export_align::w_vmf_insert_pfn as usize as u64),
        e("vzalloc_noprof", crate::export_align::w_vzalloc_noprof as usize as u64),
        e("wake_up_bit", crate::export_align::w_wake_up_bit as usize as u64),
        e("zone_device_page_init", crate::export_align::w_zone_device_page_init as usize as u64),
        e("empty_zero_page", nc::empty_zero_page_addr()),
        e("node_to_cpumask_map", nc::node_to_cpumask_map_addr()),
        e("int_active_memcg", nc::int_active_memcg_addr()),
        e("param_ops_ulong", nc::param_ops_ulong_addr()),
    ];
    let mut t = [Export { name: "", addr: 0 }; EXPORT_TABLE_SIZE];
    let n = core::cmp::min(list.len(), EXPORT_TABLE_SIZE);
    t[..n].copy_from_slice(&list[..n]);
    t
}
fn export_lookup(name: &str) -> Option<u64> {
    if name == "module_layout" { return Some(0); } // version CRC: intentionally not enforced
    for e in export_table() {
        if !e.name.is_empty() && e.name == name { return Some(e.addr); }
    }
    let nb = name.as_bytes();
    let ex = MOD_EXPORTS.lock();
    for e in ex.iter() {
        if e.used && e.namelen == nb.len() && &e.name[..e.namelen] == nb {
            return Some(e.addr);
        }
    }
    None
}

/* ---- Loader ---- */
#[derive(Clone, Copy)]
struct LoadedSec { used: bool, va: u64, size: u64 }

/* Section tables can be large (nvidia-modeset.ko has ~1300 section headers). */
struct SecTable {
    ptr: *mut LoadedSec,
    len: usize,
}
impl SecTable {
    fn new(n: usize) -> Result<Self, &'static str> {
        let bytes = n.checked_mul(core::mem::size_of::<LoadedSec>()).ok_or("sec table overflow")?;
        let ptr = crate::kheap::kzalloc(bytes) as *mut LoadedSec;
        if ptr.is_null() { return Err("oom sec table"); }
        Ok(Self { ptr, len: n })
    }
    fn as_slice(&self) -> &[LoadedSec] {
        unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
    }
    fn as_mut_slice(&mut self) -> &mut [LoadedSec] {
        unsafe { core::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}
impl Drop for SecTable {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            crate::kheap::kfree(self.ptr as *mut u8);
        }
    }
}

fn register_exports_inner(
    base: u64,
    total_pages: usize,
    frames: &[u64],
    img: &[u8],
    shoff: u64,
    shentsize: usize,
    shnum: usize,
    shstrtab: &[u8],
    secs: &[LoadedSec],
    ex: &mut [ModExport],
) -> Result<(), &'static str> {
    let size = (total_pages as u64).checked_mul(4096).ok_or("module size overflow")?;
    let end = base.checked_add(size).ok_or("module range overflow")?;
    for i in 0..shnum {
        if !secs[i].used { continue; }
        let sh = read_shdr(img, shoff, shentsize, i)?;
        let secname = cstr(shstrtab, sh.name as usize)?;
        if secname != "__ksymtab" && secname != "__ksymtab_gpl"
            && secname != "__ksymtab_gpl_future" && secname != "__ksymtab_unused"
            && secname != "__ksymtab_unused_gpl"
        {
            continue;
        }
        if sh.size % 12 != 0 { return Err("bad ksymtab size"); }
        let entries = (sh.size / 12) as usize;
        for k in 0..entries {
            let eva = secs[i].va + (k * 12) as u64;
            let voff = module_read_u64(base, frames, eva) as u32 as i32;
            let noff = module_read_u64(base, frames, eva + 4) as u32 as i32;
            let addr = (eva as i64).wrapping_add(voff as i64) as u64;
            let nptr = (eva as i64).wrapping_add(4).wrapping_add(noff as i64) as u64;
            if addr < base || addr >= end || nptr < base || nptr >= end {
                crate::println!("module: bad ksymtab entry sec={} idx={}", secname, k);
                return Err("bad ksymtab entry");
            }
            let mut name = [0u8; MOD_EXPORT_NAME];
            let mut len = 0usize;
            loop {
                if len + 1 >= MOD_EXPORT_NAME { return Err("export name too long"); }
                let va = nptr + len as u64;
                if va >= end { return Err("export name truncated"); }
                let p = module_write_ptr(base, frames, va) as *const u8;
                let b = unsafe { core::ptr::read_volatile(p) };
                if b == 0 { break; }
                name[len] = b;
                len += 1;
            }
            if len == 0 { continue; }
            let slot = match ex.iter().position(|e| !e.used) {
                Some(s) => s,
                None => return Err("module export table full"),
            };
            ex[slot] = ModExport { used: true, owner: base, addr, namelen: len, name };
        }
    }
    Ok(())
}
fn register_exports(
    base: u64,
    total_pages: usize,
    frames: &[u64],
    img: &[u8],
    shoff: u64,
    shentsize: usize,
    shnum: usize,
    shstrtab: &[u8],
    secs: &[LoadedSec],
) -> Result<(), &'static str> {
    let mut ex = MOD_EXPORTS.lock();
    let r = register_exports_inner(
        base, total_pages, frames, img, shoff, shentsize, shnum, shstrtab, secs, &mut ex[..],
    );
    if r.is_err() {
        for e in ex.iter_mut() {
            if e.used && e.owner == base { *e = EMPTY_MOD_EXPORT; }
        }
    }
    r
}

pub fn load_ko(img: &[u8]) -> Result<(), &'static str> {
    if img.len() < 64 { return Err("too small"); }
    // Compressed distro modules (.ko.zst/.ko.xz/.ko.gz) have no in-kernel
    // decompressor; refuse explicitly instead of a cryptic bad-magic.
    if img.len() >= 4
        && (img[0..4] == *b"\x28\xb5\x2f\xfd"
            || img[0..4] == *b"\xfd7zX\x00"
            || (img[0] == 0x1f && img[1] == 0x8b))
    {
        crate::println!("module: compressed image refused (decompress first)");
        return Err("compressed module");
    }
    if img[0..4] != *b"\x7fELF" { return Err("bad magic"); }
    if img[4] != 2 || img[5] != 1 || img[6] != 1 { return Err("not ELF64 LE v1"); }
    if u16at(img, 16)? != ET_REL { return Err("not ET_REL"); }
    if u16at(img, 18)? != 62 { return Err("wrong machine"); }
    // Normal kernel-model modules reference kernel exports through the
    // high-half alias; install it before resolving anything.
    ensure_kernel_alias()?;
    let shoff = u64at(img, 40)?;
    let shentsize = u16at(img, 58)? as usize;
    let shnum = u16at(img, 60)? as usize;
    let shstrndx = u16at(img, 62)? as usize;
    if shentsize < 64 || shnum == 0 || shnum > 4096 { return Err("bad shdr table"); }
    if shstrndx >= shnum { return Err("bad shstrndx"); }
    // Section names.
    let shstr = read_shdr(img, shoff, shentsize, shstrndx)?;
    let shstrtab = sec_bytes(img, &shstr)?;
    let secname = |idx: usize| -> Result<&str, &'static str> {
        let sh = read_shdr(img, shoff, shentsize, idx)?;
        cstr(shstrtab, sh.name as usize)
    };
    // Locate key sections.
    let mut symtab: Option<usize> = None;
    let mut strtab: Option<usize> = None;
    let mut modinfo: Option<usize> = None;
    for i in 0..shnum {
        match secname(i)? {
            ".symtab" => symtab = Some(i),
            ".strtab" => strtab = Some(i),
            ".modinfo" => modinfo = Some(i),
            _ => {}
        }
    }
    let symtab = symtab.ok_or("no symtab")?;
    let strtab = strtab.ok_or("no strtab")?;
    let symsec = read_shdr(img, shoff, shentsize, symtab)?;
    let strsec = read_shdr(img, shoff, shentsize, strtab)?;
    let syms = sec_bytes(img, &symsec)?;
    let strs = sec_bytes(img, &strsec)?;
    let nsym = syms.len() / 24;
    // modinfo: name + vermagic + license + depends. The compatibility
    // profile is pinned (docs/normal-ko-profile.md): only an exact
    // vermagic match loads; anything else is refused with the reason
    // logged (never forced, never silently accepted).
    let mut modname = "unnamed";
    let mut vermagic_ok = false;
    if let Some(mi) = modinfo {
        let msec = read_shdr(img, shoff, shentsize, mi)?;
        let mbytes = sec_bytes(img, &msec)?;
        let mut p = 0;
        while p < mbytes.len() {
            let mut e = p;
            while e < mbytes.len() && mbytes[e] != 0 { e += 1; }
            if let Ok(s) = core::str::from_utf8(&mbytes[p..e]) {
                if let Some(n) = s.strip_prefix("name=") { modname = n; }
                if let Some(v) = s.strip_prefix("vermagic=") {
                    // Pinned compat profile: Ubuntu 7.0.0-38-generic kbuild.
                    if v == EXPECT_VERMAGIC {
                        vermagic_ok = true;
                    } else {
                        crate::println!("module: vermagic mismatch got='{}' want='{}'", v, EXPECT_VERMAGIC);
                        return Err("vermagic mismatch");
                    }
                }
                if let Some(l) = s.strip_prefix("license=") {
                    crate::println!("module: license={}", l);
                }
                if let Some(d) = s.strip_prefix("depends=") {
                    if !d.is_empty() {
                        // Upstream finit treats depends= as informational: load
                        // order is the caller's job, and missing symbols fail
                        // at resolution below. Refusing here would be stricter
                        // than Linux, so warn and resolve strictly instead.
                        // (Inter-module symbol sharing is phase-2 work; until
                        // then a dependency's symbols must also be kernel
                        // exports or load still fails loudly.)
                        crate::println!("module: depends='{}' (not auto-loaded; symbols must resolve)", d);
                    }
                }
            }
            p = e + 1;
        }
    }
    if !vermagic_ok {
        crate::println!("module: missing vermagic (refused)");
        return Err("missing vermagic");
    }
    // Module parameters (__param section): accepted and laid out like any
    // other SHF_ALLOC section. Only param_ops_int-style Slop-provided ops
    // are functional; unknown ops stay unresolved and fail load loudly.
    // Compiled-in defaults remain in effect (no insmod arg passing yet).
    for i in 0..shnum {
        if let Ok(nm) = secname(i) {
            if nm == "__param" {
                crate::println!("module: __param section accepted (defaults in effect)");
            }
        }
    }
    // Duplicate load?
    {
        let mods = MODS.lock();
        for m in mods.iter() {
            if m.used && m.namelen == modname.len() && &m.name[..m.namelen] == modname.as_bytes() {
                return Err("already loaded");
            }
        }
    }
    // Layout SHF_ALLOC sections (page-granular, in file order).
    let mut sec_table = SecTable::new(shnum)?;
    let secs = sec_table.as_mut_slice();
    let mut total_pages: usize = 0;
    for i in 0..shnum {
        let sh = read_shdr(img, shoff, shentsize, i)?;
        if sh.stype == SHT_NULL || (sh.flags & SHF_ALLOC) == 0 { continue; }
        let pages = ((sh.size as usize + 4095) / 4096).max(1);
        secs[i].used = true;
        secs[i].size = (pages * 4096) as u64;
        total_pages += pages;
    }
    if total_pages == 0 || total_pages > (MODULE_END - MODULE_BASE) as usize / 4096 {
        return Err("bad image size");
    }
    let base = MODULE_NEXT.fetch_add((total_pages * 4096) as u64, Ordering::SeqCst);
    if base + (total_pages * 4096) as u64 > MODULE_END { return Err("module area exhausted"); }
    let frame_bytes = total_pages.checked_mul(core::mem::size_of::<u64>()).ok_or("frame table overflow")?;
    let frame_map = crate::kheap::kzalloc(frame_bytes) as *mut u64;
    if frame_map.is_null() { return Err("oom frame table"); }
    let root = PageTableRoot { pml4: cur_cr3() };
    let mut pending = PendingModulePages {
        root: root.pml4, base, frames: frame_map, allocated: 0, mapped: 0, committed: false,
    };
    // Map with final perms immediately (RX text, RW data). All writes go
    // through the direct-map alias, never through the executable mapping,
    // so there is no self-modifying-code window for fetch staleness.
    let acc = Identity;
    let mut va = base;
    let frames_mut = unsafe { core::slice::from_raw_parts_mut(frame_map, total_pages) };
    for i in 0..shnum {
        if !secs[i].used { continue; }
        let sh = read_shdr(img, shoff, shentsize, i)?;
        let rx = (sh.flags & SHF_EXECINSTR) != 0;
        let pages = (secs[i].size / 4096) as usize;
        for _ in 0..pages {
            let pa = alloc_frame().ok_or("oom")?;
            frames_mut[pending.allocated] = pa;
            pending.allocated += 1;
            let flags = PRESENT | if rx { 0 } else { WRITABLE | NX };
            root.map_page(&acc, va, pa, flags).map_err(|_| "map failed")?;
            pending.mapped += 1;
            va += 4096;
        }
    }
    let frames = unsafe { core::slice::from_raw_parts(frame_map, total_pages) };
    // Assign VAs in order (recompute cleanly).

    let mut cur = base;
    for i in 0..shnum {
        if !secs[i].used { continue; }
        secs[i].va = cur;
        cur += secs[i].size;
        let sh = read_shdr(img, shoff, shentsize, i)?;
        // Copy content via direct map (NOBITS stays zeroed; frames may be dirty).
        // Page-by-page: frames are scattered, a spanning copy would corrupt
        // unrelated physical memory past the first page.
        module_zero(base, frames, secs[i].va, secs[i].size);
        let sh = read_shdr(img, shoff, shentsize, i)?;
        if sh.stype != SHT_NOBITS && sh.size > 0 {
            let src = sec_bytes(img, &sh)?;
            module_write_bytes(base, frames, secs[i].va, src);
        }
    }
    // Apply RELA sections. Relocations against non-allocated sections
    // (debug info etc.) are skipped: they never execute. Every applied
    // relocation is range-checked; overflow refuses the load with the
    // symbol and relocation logged instead of silently truncating.
    for i in 0..shnum {
        let sh = read_shdr(img, shoff, shentsize, i)?;
        if sh.stype != SHT_RELA { continue; }
        let tgt = sh.info as usize; // section index this rela applies to
        if tgt >= shnum { return Err("bad rela target"); }
        if !secs[tgt].used {
            continue; // debug/non-allocated target: nothing to relocate
        }
        let tgt_sh = read_shdr(img, shoff, shentsize, tgt)?;
        let rela = sec_bytes(img, &sh)?;
        if rela.len() % 24 != 0 { return Err("bad rela size"); }
        for r in 0..rela.len() / 24 {
            let o = r * 24;
            let offset = u64at(rela, o)?;
            let info = u64at(rela, o + 8)?;
            let addend = i64::from_le_bytes(rela[o + 16..o + 24].try_into().map_err(|_| "trunc")?);
            let sym = (info >> 32) as usize;
            let typ = (info & 0xffff_ffff) as u32;
            if typ == R_NONE { continue; }
            // Symbol value.
            let so = sym * 24;
            let sname = u32at(syms, so)?;
            let sbind = syms.get(so + 4).copied().unwrap_or(0) >> 4;
            let sshndx = u16at(syms, so + 6)?;
            let sval = u64at(syms, so + 8)?;
            let sva = if sshndx == SHN_UNDEF {
                let nm = cstr(strs, sname as usize)?;
                match export_lookup(nm) {
                    Some(0) => 0, // module_layout / ignored
                    Some(a) => a,
                    None if sbind == STB_WEAK => 0, // weak undef: resolve to zero
                    None => {
                        crate::println!("module: unresolved symbol '{}'", nm);
                        return Err("unresolved symbol");
                    }
                }
            } else if sshndx == SHN_ABS {
                sval
            } else {
                let si = sshndx as usize;
                if si >= shnum || !secs[si].used { return Err("bad rela sym"); }
                secs[si].va + sval
            };
            let loc = secs[tgt].va + offset;
            let p = loc;
            // Place must land inside the target section's file content.
            let width = match typ {
                R_64 | R_PC64 => 8,
                R_32 | R_32S | R_PC32 | R_PLT32 => 4,
                _ => {
                    let nm = cstr(strs, sname as usize).unwrap_or("?");
                    crate::println!("module: unsupported reloc {} sym='{}'", typ, nm);
                    return Err("unsupported reloc");
                }
            };
            if offset.checked_add(width).map(|e| e > tgt_sh.size).unwrap_or(true) {
                let nm = cstr(strs, sname as usize).unwrap_or("?");
                crate::println!("module: reloc out of section sym='{}' type={} off={:#x}", nm, typ, offset);
                return Err("reloc outside section");
            }
            match typ {
                R_64 => {
                    let v = sva.wrapping_add(addend as u64);
                    module_write_bytes(base, frames, loc, &v.to_le_bytes());
                    // Read-back verification: catches mapping/aliasing bugs
                    // where the write lands elsewhere than the fetch path.
                    let back = module_read_u64(base, frames, loc);
                    if back != v {
                        crate::println!("module: RELOC MISMATCH loc={:#x} wrote={:#x} read={:#x}", loc, v, back);
                        return Err("reloc verify failed");
                    }
                },
                R_32 => {
                    let v = sva.wrapping_add(addend as u64);
                    if v > 0xffff_ffff {
                        let nm = cstr(strs, sname as usize).unwrap_or("?");
                        crate::println!("module: R_32 overflow sym='{}' value={:#x} (needs high alias or large model)", nm, v);
                        return Err("reloc overflow");
                    }
                    module_write_bytes(base, frames, loc, &(v as u32).to_le_bytes());
                }
                R_32S => {
                    let v = (sva as i64).wrapping_add(addend);
                    if v < -0x8000_0000 || v > 0x7fff_ffff {
                        let nm = cstr(strs, sname as usize).unwrap_or("?");
                        crate::println!("module: R_32S overflow sym='{}' value={:#x} (needs high alias)", nm, v as u64);
                        return Err("reloc overflow");
                    }
                    module_write_bytes(base, frames, loc, &(v as u32).to_le_bytes());
                }
                R_PC32 | R_PLT32 => {
                    // Linux per-CPU (%gs) compat: distro .ko accesses per-cpu
                    // vars (canary, preempt_count, cpu_number) via GS. Slop's
                    // GS_BASE points at its own per-CPU, so resolve GS sites
                    // to Linux-compat fields inside Slop per-CPU (SMP-safe).
                    // Non-GS sites to the same symbol use the normal global.
                    let mut sva_eff = sva;
                    if let Ok(nm) = cstr(strs, sname as usize) {
                        let k: Option<usize> = match nm {
                            "__ref_stack_chk_guard" => Some(core::mem::offset_of!(crate::smp::PerCpuData, linux_canary)),
                            "__preempt_count" => Some(core::mem::offset_of!(crate::smp::PerCpuData, linux_preempt)),
                            "cpu_number" => Some(core::mem::offset_of!(crate::smp::PerCpuData, cpu_index)),
                            "numa_node" => Some(core::mem::offset_of!(crate::smp::PerCpuData, linux_numa_node)),
                            "const_current_task" => Some(core::mem::offset_of!(crate::smp::PerCpuData, linux_const_current_task)),
                            _ => None,
                        };
                        if let Some(ko) = k {
                            // Detect GS prefix: disp at loc, prefix 4 (8B insn)
                            // or 3 (7B insn) bytes before. Check REX+modrm.
                            let mut is_gs = false;
                            if offset >= 4 {
                                let w = module_read_u64(base, frames, loc.wrapping_sub(4));
                                let b0 = (w & 0xff) as u8;
                                let b1 = ((w >> 8) & 0xff) as u8;
                                let b3 = ((w >> 24) & 0xff) as u8;
                                // 8B: [65][REX][op][modrm=..101]; 7B: [..][65][op][modrm]
                                if (b0 == 0x65 && (b1 & 0xf0) == 0x40 && (b3 & 0xc7) == 0x05)
                                    || (b1 == 0x65 && (b3 & 0xc7) == 0x05) {
                                    is_gs = true;
                                }
                            }
                            if is_gs {
                                // Effective = GS_BASE + K. S_bias = K - A - 4.
                                sva_eff = (ko as i64).wrapping_sub(addend).wrapping_sub(4) as u64;
                            }
                        }
                    }
                    let v = (sva_eff as i64).wrapping_add(addend).wrapping_sub(p as i64);
                    if v < -0x8000_0000 || v > 0x7fff_ffff {
                        let nm = cstr(strs, sname as usize).unwrap_or("?");
                        crate::println!("module: PC32 overflow sym='{}' delta={:#x}", nm, v as u64);
                        return Err("reloc overflow");
                    }
                    module_write_bytes(base, frames, loc, &(v as u32).to_le_bytes());
                }
                R_PC64 => {
                    let v = (sva as i64).wrapping_add(addend).wrapping_sub(p as i64);
                    module_write_bytes(base, frames, loc, &v.to_le_bytes());
                    let back = module_read_u64(base, frames, loc);
                    if back != v as u64 {
                        crate::println!("module: RELOC MISMATCH loc={:#x} wrote={:#x} read={:#x}", loc, v as u64, back);
                        return Err("reloc verify failed");
                    }
                }
                _ => return Err("unsupported reloc"),
            }
        }
    }
    // Text was mapped RX from the start; writes went through the direct-map
    // alias, so no mprotect dance is needed (and fetch never observes tearing).
    // Find init_module / cleanup_module.
    let mut init = 0u64;
    let mut exit = 0u64;
    for s in 0..nsym {
        let o = s * 24;
        let nm = u32at(syms, o)?;
        let shndx = u16at(syms, o + 6)?;
        let val = u64at(syms, o + 8)?;
        if shndx == SHN_UNDEF || shndx == SHN_ABS { continue; }
        let si = shndx as usize;
        if si >= shnum || !secs[si].used { continue; }
        if let Ok(n) = cstr(strs, nm as usize) {
            if n == "init_module" { init = secs[si].va + val; }
            if n == "cleanup_module" { exit = secs[si].va + val; }
        }
    }
    // Library modules (e.g. virtio_dma_buf: exports only, no init) are
    // loadable upstream too; accept with a log and skip the init call.
    let no_init = init == 0;
    if no_init {
        crate::println!("module: {} has no init_module (library module)", modname);
    }
    // Publish this module's EXPORT_SYMBOL entries before init runs. Resolution
    // for other modules consults these after the built-in export table.
    register_exports(base, total_pages, frames, img, shoff, shentsize, shnum, shstrtab, secs)?;
    // Register before calling init (so init can use our registry consistently).
    let slot = {
        let mut mods = MODS.lock();
        match mods.iter().position(|m| !m.used) {
            Some(i) => {
                let mut m = &mut mods[i];
                m.used = true;
                let nb = modname.as_bytes();
                let n = core::cmp::min(nb.len(), 63);
                m.name[..n].copy_from_slice(&nb[..n]);
                m.namelen = n;
                m.base = base;
                m.pages = total_pages;
                m.init = init;
                m.exit = exit;
                i
            }
            None => { remove_exports(base); return Err("too many modules"); }
        }
    };
    // DIAG-ABI: dump .init.text bytes via direct map to verify loader wrote file content.
    for i in 0..shnum {
        if !secs[i].used { continue; }
        let sh = read_shdr(img, shoff, shentsize, i)?;
        if let Ok(nm) = cstr(shstrtab, sh.name as usize) {
            if nm == ".init.text" {
                let basep = module_write_ptr(base, frames, secs[i].va) as *const u8;
                let mut hb = [0u8; 32];
                for k in 0..32 {
                    hb[k] = unsafe { core::ptr::read_volatile(basep.add(k)) };
                }
                crate::println!("module: init.text+0 {:02x?}", &hb[..]);
                break;
            }
        }
    }
    // DIAG-ABI: dump .data first 16 bytes to verify copy.
    for i in 0..shnum {
        if !secs[i].used { continue; }
        let sh = read_shdr(img, shoff, shentsize, i)?;
        if let Ok(nm) = cstr(shstrtab, sh.name as usize) {
            if nm == ".data" {
                let basep = module_write_ptr(base, frames, secs[i].va) as *const u64;
                for k in 0..2usize {
                    let v = unsafe { core::ptr::read_unaligned(basep.add(k)) };
                    crate::println!("module: .data[{}]={:#x}", k, v);
                }
                break;
            }
        }
    }
    // DIAG-ABI: verify .data content via module VA (catch copy/mapping bugs).
    // Reads through the EXEC mapping (same path CPU fetches), not direct map.
    for i in 0..shnum {
        if !secs[i].used { continue; }
        let sh = read_shdr(img, shoff, shentsize, i)?;
        if let Ok(nm) = cstr(shstrtab, sh.name as usize) {
            if nm == ".data" {
                let v = unsafe { core::ptr::read_volatile(secs[i].va as *const u64) };
                let f = match sec_bytes(img, &sh) {
                    Ok(b) if b.len() >= 8 => u64::from_le_bytes(b[..8].try_into().unwrap_or([0u8; 8])),
                    _ => 0xffff_ffff_ffff_ffff,
                };
                if v != f {
                    crate::println!("module: .data MISMATCH va={:#x} mem={:#x} file={:#x}", secs[i].va, v, f);
                } else {
                    crate::println!("module: .data VA-OK {:#x}", v);
                }
                // Also compare direct-map read at same PA (alias coherence).
                let wptr = module_write_ptr(base, frames, secs[i].va);
                let w = unsafe { core::ptr::read_volatile(wptr as *const u64) };
                if w != v {
                    crate::println!("module: ALIAS MISMATCH va={:#x} vs direct={:#x}", v, w);
                }
            }
        }
    }
    // Call init: returns 0 on success, negative errno on failure.
    // DIAG-ABI infra (HW break + TF step) retained dormant; arm only when
    // chasing a call-ABI fault. The Win64/SysV mismatch is fixed (sysv64
    // exports), so normal loads run without tracing.
    let rc: i32 = if no_init {
        0
    } else {
        crate::console::write_bytes(b"IC\n");
        /* Linux module init runs in process context with interrupts enabled;
           Slop's SYSCALL path keeps IF=0, so temporarily enable IRQs for the
           init call (restoring the caller's flag state afterwards). */
        let saved_flags = crate::sync::irq_save();
        crate::linux_compat::set_linux_current_task_pid(crate::task::current_pid());
        crate::sync::irq_restore(saved_flags | (1 << 9));
        let rc = unsafe {
            let f: unsafe extern "C" fn() -> i32 = core::mem::transmute(init as usize);
            f()
        };
        let _ = crate::sync::irq_save();
        crate::sync::irq_restore(saved_flags);
        rc
    };
    if rc != 0 {
        // Unload: unmap + free frames, drop slot. Also drop any IRQ/PCI the
        // failed init registered (exit won't run, so no normal cleanup).
        crate::linux_compat::force_unregister_all_irqs();
        crate::linux_compat::force_unregister_all_pci();
        remove_exports(base);
        let mut mods = MODS.lock();
        mods[slot] = EMPTY_MOD;
        crate::println!("module: {} init failed rc={}", modname, rc);
        return Err("init failed");
    }
    pending.committed = true;
    crate::println!("module: {} loaded @ {:#x} ({} pages)", modname, base, total_pages);
    Ok(())
}

fn unload_pages(base: u64, pages: usize) {
    let root = PageTableRoot { pml4: cur_cr3() };
    let acc = Identity;
    for i in 0..pages {
        let va = base + (i * 4096) as u64;
        if let Ok(pa) = root.unmap_page(&acc, va) {
            let _ = free_frame(pa);
        }
    }
}

pub fn unload(name: &str) -> Result<(), i64> {
    let (base, pages, exit) = {
        let mut mods = MODS.lock();
        match mods.iter().position(|m| m.used && m.namelen == name.len() && &m.name[..m.namelen] == name.as_bytes()) {
            Some(i) => {
                let m = &mods[i];
                let t = (m.base, m.pages, m.exit);
                mods[i] = EMPTY_MOD;
                t
            }
            None => return Err(crate::errno::ENOENT),
        }
    };
    if exit != 0 {
        unsafe {
            let f: unsafe extern "C" fn() = core::mem::transmute(exit as usize);
            f();
        }
    }
    remove_exports(base);
    // Unload safety net: drop any Linux IRQ/PCI registrations the module left
    // behind (Slop core waits out in-flight handlers; no UAF). Slop-native
    // drivers are unaffected (separate paths). Report DMA leaks (don't
    // silently free in-use buffers; that would corrupt ongoing transfers).
    crate::linux_compat::force_unregister_all_irqs();
    crate::linux_compat::force_unregister_all_pci();
    crate::linux_compat::pci_unregister_for_module();
    let live = crate::dma::live_maps();
    if live != 0 {
        crate::println!("module: {} unload with {} live DMA mappings (leaked, not force-freed)", name, live);
    }
    unload_pages(base, pages);
    crate::println!("module: {} unloaded", name);
    Ok(())
}

/* ---- Syscall entry points (bytes from user) ---- */
/* Bounded, dynamically-grown staging for incoming .ko files. The pinned
   NVIDIA 595.91.07 nvidia.ko is about 20.1 MiB; cap at just under 32 MiB
   (the contiguous-kmalloc ceiling) while avoiding a permanent BSS tax. */
const STAGE_INITIAL: usize = 64 * 1024;
const STAGE_MAX: usize = 32 * 1024 * 1024 - crate::kheap::PAGE;
static STAGE_LOCK: IrqSpinLock<()> = IrqSpinLock::new(());

fn stage_load(mut read: impl FnMut(&mut [u8]) -> Result<usize, i64>) -> Result<usize, i64> {
    let _g = STAGE_LOCK.lock();
    let mut stage = crate::kheap::kmalloc(STAGE_INITIAL);
    if stage.is_null() { return Err(crate::errno::ENOMEM); }
    let mut capacity = STAGE_INITIAL;
    let mut total = 0usize;
    let staged = loop {
        if total == capacity {
            if capacity == STAGE_MAX {
                let mut extra = [0u8; 1];
                match read(&mut extra) {
                    Ok(0) => break Ok(total),
                    Ok(_) => break Err(crate::errno::EFBIG),
                    Err(e) if total == 0 => break Err(e),
                    Err(_) => break Ok(total),
                }
            }
            let next_capacity = capacity.saturating_mul(2).min(STAGE_MAX);
            let next = crate::kheap::kmalloc(next_capacity);
            if next.is_null() { break Err(crate::errno::ENOMEM); }
            unsafe { core::ptr::copy_nonoverlapping(stage, next, total); }
            crate::kheap::kfree(stage);
            stage = next;
            capacity = next_capacity;
        }
        let buf = unsafe {
            core::slice::from_raw_parts_mut(stage.add(total), capacity - total)
        };
        match read(buf) {
            Ok(0) => break Ok(total),
            Ok(n) if n <= capacity - total => total += n,
            Ok(_) => break Err(crate::errno::EIO),
            Err(e) => {
                if total == 0 { break Err(e); }
                break Ok(total);
            }
        }
    };
    let result = match staged {
        Ok(n) if n >= 64 => {
            let image = unsafe { core::slice::from_raw_parts(stage, n) };
            match load_ko(image) {
                Ok(()) => Ok(0),
                Err(e) => {
                    crate::println!("module: load failed: {}", e);
                    Err(crate::errno::ENOEXEC)
                }
            }
        }
        Ok(_) => Err(crate::errno::EINVAL),
        Err(e) => Err(e),
    };
    crate::kheap::kfree(stage);
    result
}

/* finit_module(fd, uargs, flags): read the .ko from fd, load it. */
pub fn sys_finit_module(fd: usize, _uargs: usize, _flags: u64) -> i64 {
    // Resolve fd -> OpenFile id once (brief PROCS use; the read loop below
    // holds no process-table lock, so blocking I/O cannot wedge the timer).
    let id = match crate::task::with_current_process(|p| p.fds.get(fd)) {
        Some(Some(v)) => v,
        _ => return crate::errno::neg(crate::errno::EBADF),
    };
    let r = stage_load(|buf| {
        let n = buf.len().min(8192);
        crate::fd::read(id, &mut buf[..n])
    });
    match r {
        Ok(_) => 0,
        Err(e) => crate::errno::neg(e),
    }
}

/* init_module(image, len): legacy; image is a user pointer. */
pub fn sys_init_module(image: usize, len: usize) -> i64 {
    if image == 0 || len == 0 {
        return crate::errno::neg(crate::errno::EINVAL);
    }
    if len > STAGE_MAX { return crate::errno::neg(crate::errno::EFBIG); }
    let mut done = 0usize;
    let r = stage_load(|buf| {
        let n = core::cmp::min(buf.len(), len - done);
        if n == 0 { return Ok(0); }
        crate::usercopy::copy_from_user(&mut buf[..n], image + done)?;
        done += n;
        Ok(n)
    });
    match r {
        Ok(_) => 0,
        Err(e) => crate::errno::neg(e),
    }
}

/* delete_module(name, flags). */
pub fn sys_delete_module(name_ptr: usize, _flags: u64) -> i64 {
    if name_ptr == 0 { return crate::errno::neg(crate::errno::EFAULT); }
    let mut buf = [0u8; 64];
    if crate::usercopy::copy_from_user(&mut buf, name_ptr).is_err() {
        return crate::errno::neg(crate::errno::EFAULT);
    }
    let e = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let name = match core::str::from_utf8(&buf[..e]) {
        Ok(s) => s,
        Err(_) => return crate::errno::neg(crate::errno::EINVAL),
    };
    // delete_module must not run while the module holds PROCS (same deadlock
    // class as the tcp_close fix: exit/teardown waits under the table lock).
    // Our unload path takes no scheduler locks across teardown (exit runs
    // first, then pages are unmapped), so this is safe by construction.
    match unload(name) {
        Ok(()) => 0,
        Err(e) => crate::errno::neg(-e),
    }
}

// DIAG-ABI: TF single-step tracer for module init (RDI fault isolation).
// Arms before the init call; the #DB handler logs RIP+RDI per step while
// RIP stays in [STEP_BASE, STEP_END) and steps remain. Distinguishes
// movabs-broken (RDI wrong right after movabs) from call-broken.
static mut STEP_ARMED: u64 = 0;
static mut STEP_BASE: u64 = 0;
static mut STEP_END: u64 = 0;
static mut STEP_LEFT: u64 = 0;
pub fn dbg_step_arm(base: u64, end: u64, n: u64) {
    unsafe { STEP_BASE = base; STEP_END = end; STEP_LEFT = n; STEP_ARMED = 0; }
}
/// Called from the HW-break handler at init entry: starts stepping.
/// Returns true (handler must SET TF in saved RFLAGS before IRET).
pub fn dbg_step_start() -> bool {
    unsafe {
        if STEP_BASE == 0 || STEP_LEFT == 0 { return false; }
        STEP_ARMED = 1;
        true
    }
}
pub fn dbg_step_disarm() {
    unsafe { STEP_ARMED = 0; STEP_BASE = 0; }
}
/// Called from the #DB handler. Returns true to keep TF set (continue
/// stepping), false to clear TF (done). Logs RIP + saved RDI per step.
/// Two-phase: ARMED=1 waits (RIP outside module, keep TF, no log);
/// ARMED=2 traces (RIP inside, log); leaving the module while tracing
/// disarms (the call into the kernel is the last traced step).
pub fn dbg_step_fire(frame: u64, rip: u64) -> bool {
    unsafe {
        if STEP_ARMED == 0 { return false; }
        if STEP_LEFT == 0 { STEP_ARMED = 0; return false; }
        let in_mod = rip >= STEP_BASE && rip < STEP_END;
        if !in_mod {
            if STEP_ARMED == 2 {
                // Trace into the kernel callee (find where RDI is lost).
                // Keep stepping until LEFT exhausts (no disarm here).
                let rdi = core::ptr::read_volatile(frame.wrapping_sub(320) as *const u64);
                let rax = core::ptr::read_volatile(frame.wrapping_sub(280) as *const u64);
                let left = STEP_LEFT;
                crate::println!("step OUT rip={:#x} rdi={:#x} rax={:#x} left={}", rip, rdi, rax, left);
                if STEP_LEFT == 0 { STEP_ARMED = 0; return false; }
                STEP_LEFT -= 1;
                return true;
            }
            STEP_LEFT -= 1;
            return true;
        }
        STEP_ARMED = 2;
        STEP_LEFT -= 1;
        let rdi = core::ptr::read_volatile(frame.wrapping_sub(320) as *const u64);
        let rax = core::ptr::read_volatile(frame.wrapping_sub(280) as *const u64);
        let left = STEP_LEFT;
        crate::println!("step rip={:#x} rdi={:#x} rax={:#x} left={}", rip, rdi, rax, left);
        if STEP_LEFT == 0 { STEP_ARMED = 0; return false; }
        true
    }
}

// DIAG-ABI: hardware breakpoint probe to verify post-movabs RDI.
static mut DBG_BP_HIT: u64 = 0;
static mut DBG_BP_RIP: u64 = 0;
static mut DBG_BP_RDI: u64 = 0;
static mut DBG_BP_ARMED: u64 = 0;

pub fn dbg_arm_hwbreak(va: u64) {
    unsafe {
        DBG_BP_HIT = 0;
        DBG_BP_ARMED = 1;
        core::arch::asm!("mov dr0, {0}", in(reg) va, options(nostack, preserves_flags));
        // DR7: L0=1 (local enable BP0), RW0=00 (exec), LEN0=00 (1 byte).
        core::arch::asm!("mov dr7, {0}", in(reg) 0x1u64, options(nostack, preserves_flags));
    }
}
pub fn dbg_disarm_hwbreak() {
    unsafe {
        DBG_BP_ARMED = 0;
        core::arch::asm!("mov dr7, {0}", in(reg) 0u64, options(nostack, preserves_flags));
    }
}
pub fn dbg_hwbreak_hit() -> (u64, u64) {
    unsafe { (DBG_BP_HIT, (DBG_BP_RIP, DBG_BP_RDI).0) }
}
#[allow(dead_code)]
pub fn dbg_hwbreak_vals() -> (u64, u64, u64) {
    unsafe { (DBG_BP_HIT, DBG_BP_RIP, DBG_BP_RDI) }
}
/// Called from the #DB handler when DR6.BS0 is set and a probe is armed.
/// `frame` is the IRET-frame base (RIP slot); saved RDI is 320 bytes below it.
/// If single-step tracing was armed (STEP_BASE set), starts it and returns
/// true so the handler sets TF (steps from init entry). Else false (clear TF).
pub fn dbg_hwbreak_fire(frame: u64) -> bool {
    unsafe {
        if DBG_BP_ARMED == 0 { return false; }
        // Read DR6 to confirm HW break (BS0). We clear it by rewriting.
        let dr6: u64;
        core::arch::asm!("mov {}, dr6", out(reg) dr6, options(nostack, preserves_flags));
        if dr6 & 1 == 0 { return false; }
        // Saved RDI lives 320 bytes below the RIP slot (entry pushes 15 GPRs).
        let rdi = core::ptr::read_volatile((frame.wrapping_sub(320)) as *const u64);
        let rip = core::ptr::read_volatile(frame as *const u64);
        DBG_BP_HIT = 1;
        DBG_BP_RIP = rip;
        DBG_BP_RDI = rdi;
        // Acknowledge + disarm so IRET re-executes once, cleanly.
        core::arch::asm!("mov dr6, {0}", in(reg) 0xffff0ff0u64, options(nostack, preserves_flags));
        core::arch::asm!("mov dr7, {0}", in(reg) 0u64, options(nostack, preserves_flags));
        DBG_BP_ARMED = 0;
        // Start single-step tracing from init entry (handler sets TF).
        dbg_step_start()
    }
}
