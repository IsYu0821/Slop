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
    // Runtime-fill tables whose entries need non-const fn addresses.
    lc::init_param_ops();
    // Exports resolve to the high-half alias so normal `-mcmodel=kernel`
    // relocs (R_32S sign extension, PC32 range) validate against them.
    let e = |n: &'static str, a: u64| Export { name: n, addr: aliased(a) };
    // Inferred-size literal: edit freely, no manual padding/counting.
    let list = [
        e("printk", lc::printk as usize as u64),
        e("_printk", lc::printk as usize as u64),
        e("kmalloc", lc::kmalloc as usize as u64),
        e("kzalloc", lc::kzalloc as usize as u64),
        e("kcalloc", lc::kcalloc as usize as u64),
        e("kmemdup", lc::kmemdup as usize as u64),
        e("kfree", lc::kfree as usize as u64),
        e("kvfree", lc::kvfree as usize as u64),
        e("ksize", lc::ksize as usize as u64),
        e("__kmalloc", lc::kmalloc as usize as u64),
        e("krealloc", lc::krealloc as usize as u64),
        e("msleep", lc::msleep as usize as u64),
        e("msleep_interruptible", lc::msleep as usize as u64),
        e("mdelay", lc::mdelay as usize as u64),
        e("udelay", lc::udelay as usize as u64),
        e("__const_udelay", lc::__const_udelay as usize as u64),
        e("__udelay", lc::__udelay as usize as u64),
        e("usleep_range", lc::usleep_range as usize as u64),
        e("jiffies", lc::jiffies_addr()),
        e("timer_init_key", lc::timer_init_key as usize as u64),
        e("mod_timer", lc::mod_timer as usize as u64),
        e("mod_timer_pending", lc::mod_timer_pending as usize as u64),
        e("timer_reduce", lc::timer_reduce as usize as u64),
        e("add_timer", lc::add_timer as usize as u64),
        e("add_timer_on", lc::add_timer_on as usize as u64),
        e("add_timer_local", lc::add_timer_local as usize as u64),
        e("add_timer_global", lc::add_timer_global as usize as u64),
        e("timer_delete", lc::timer_delete as usize as u64),
        e("timer_delete_sync", lc::timer_delete_sync as usize as u64),
        e("del_timer", lc::del_timer as usize as u64),
        e("del_timer_sync", lc::del_timer_sync as usize as u64),
        e("timer_shutdown", lc::timer_shutdown as usize as u64),
        e("timer_shutdown_sync", lc::timer_shutdown_sync as usize as u64),
        e("pci_register_driver", lc::pci_register_driver as usize as u64),
        e("__pci_register_driver", lc::pci_register_driver as usize as u64),
        e("__platform_driver_register", lc::__platform_driver_register as usize as u64),
        e("platform_driver_unregister", lc::platform_driver_unregister as usize as u64),
        e("gpio_to_desc", lc::gpio_to_desc as usize as u64),
        e("gpio_free", lc::gpio_free as usize as u64),
        e("gpiod_direction_input", lc::gpiod_direction_input as usize as u64),
        e("gpiod_direction_output_raw", lc::gpiod_direction_output_raw as usize as u64),
        e("gpiod_get_raw_value", lc::gpiod_get_raw_value as usize as u64),
        e("gpiod_set_raw_value", lc::gpiod_set_raw_value as usize as u64),
        e("gpiod_to_irq", lc::gpiod_to_irq as usize as u64),
        e("pci_unregister_driver", lc::pci_unregister_driver as usize as u64),
        e("pci_enable_device", lc::pci_enable_device as usize as u64),
        e("pci_disable_device", lc::pci_disable_device as usize as u64),
        e("pci_request_regions", lc::pci_request_regions as usize as u64),
        e("pci_release_regions", lc::pci_release_regions as usize as u64),
        e("pci_set_master", lc::pci_set_master as usize as u64),
        e("pci_clear_master", lc::pci_clear_master as usize as u64),
        e("pci_set_drvdata", lc::pci_set_drvdata as usize as u64),
        e("pci_get_drvdata", lc::pci_get_drvdata as usize as u64),
        e("pci_ioremap_bar", lc::pci_ioremap_bar as usize as u64),
        e("pci_iounmap", lc::pci_iounmap as usize as u64),
        e("ioremap", lc::ioremap as usize as u64),
        e("iounmap", lc::iounmap as usize as u64),
        e("ioread8", lc::ioread8 as usize as u64),
        e("ioread16", lc::ioread16 as usize as u64),
        e("ioread32", lc::ioread32 as usize as u64),
        e("iowrite8", lc::iowrite8 as usize as u64),
        e("iowrite16", lc::iowrite16 as usize as u64),
        e("iowrite32", lc::iowrite32 as usize as u64),
        e("request_irq", lc::request_irq as usize as u64),
        e("request_threaded_irq", lc::request_threaded_irq as usize as u64),
        e("free_irq", lc::free_irq as usize as u64),
        e("disable_irq_nosync", lc::disable_irq_nosync as usize as u64),
        e("enable_irq", lc::enable_irq as usize as u64),
        e("pci_alloc_irq_vectors", lc::pci_alloc_irq_vectors as usize as u64),
        e("pci_irq_vector", lc::pci_irq_vector as usize as u64),
        e("pci_free_irq_vectors", lc::pci_free_irq_vectors as usize as u64),
        e("capable", lc::capable as usize as u64),
        e("test_u64_arg", lc::test_u64_arg as usize as u64),
        e("test_store_addr", lc::test_store_addr as usize as u64),
        e("dma_alloc_coherent", lc::dma_alloc_coherent as usize as u64),
        e("dma_free_coherent", lc::dma_free_coherent as usize as u64),
        // Modern kernels route dma_alloc_coherent through _attrs (extra trailing
        // attrs arg, ignored by our 4-arg shim — SysV extra args are harmless).
        e("dma_alloc_attrs", lc::dma_alloc_coherent as usize as u64),
        e("dma_free_attrs", lc::dma_free_coherent as usize as u64),
        e("dma_map_single", lc::dma_map_single as usize as u64),
        e("dma_unmap_single", lc::dma_unmap_single as usize as u64),
        e("dma_map_single_attrs", lc::dma_map_single as usize as u64),
        e("dma_unmap_single_attrs", lc::dma_unmap_single as usize as u64),
        e("dma_sync_single_for_cpu", lc::dma_sync_single_for_cpu as usize as u64),
        e("dma_sync_single_for_device", lc::dma_sync_single_for_device as usize as u64),
        e("__dma_sync_single_for_cpu", lc::dma_sync_single_for_cpu as usize as u64),
        e("__dma_sync_single_for_device", lc::dma_sync_single_for_device as usize as u64),
        e("dma_map_sg", lc::dma_map_sg as usize as u64),
        e("dma_unmap_sg", lc::dma_unmap_sg as usize as u64),
        e("abi_probe_6", lc::abi_probe_6 as usize as u64),
        e("abi_verify", lc::abi_verify as usize as u64),
        e("pci_register_simple", lc::pci_register_simple as usize as u64),
        e("__fentry__", lc::ret_thunk_addr()),
        e("__x86_return_thunk", lc::ret_thunk_addr()),
        e("__stack_chk_fail", lc::stack_chk_fail as usize as u64),
        e("__ubsan_handle_out_of_bounds", lc::ubsan_trap as usize as u64),
        e("__ubsan_handle_type_mismatch_v1", lc::ubsan_trap as usize as u64),
        e("__ubsan_handle_add_overflow", lc::ubsan_trap as usize as u64),
        e("__ubsan_handle_sub_overflow", lc::ubsan_trap as usize as u64),
        e("__ubsan_handle_mul_overflow", lc::ubsan_trap as usize as u64),
        e("__ubsan_handle_negate_overflow", lc::ubsan_trap as usize as u64),
        e("__ubsan_handle_shift_out_of_bounds", lc::ubsan_trap as usize as u64),
        e("__ubsan_handle_load_invalid_value", lc::ubsan_trap as usize as u64),
        e("__ubsan_handle_nonnull_arg", lc::ubsan_trap as usize as u64),
        e("__ubsan_handle_null", lc::ubsan_trap as usize as u64),
        e("memset", lc::k_memset as usize as u64),
        e("memcpy", lc::k_memcpy as usize as u64),
        e("memmove", lc::k_memmove as usize as u64),
        e("strlen", lc::k_strlen as usize as u64),
        e("strcmp", lc::k_strcmp as usize as u64),
        e("strncmp", lc::k_strncmp as usize as u64),
        e("strncpy", lc::k_strncpy as usize as u64),
        e("sprintf", lc::k_sprintf as usize as u64),
        e("snprintf", lc::k_snprintf as usize as u64),
        e("vsnprintf", lc::k_vsnprintf as usize as u64),
        /* Distro .ko load set (virtio-rng verified; see linux_compat docs). */
        e("__ref_stack_chk_guard", core::ptr::addr_of!(lc::__ref_stack_chk_guard) as usize as u64),
        e("__stack_chk_guard", core::ptr::addr_of!(lc::__stack_chk_guard) as usize as u64),
        e("__x86_indirect_thunk_rax", lc::indirect_thunk_rax_addr()),
        e("__kmalloc_cache_noprof", lc::__kmalloc_cache_noprof as usize as u64),
        e("kmalloc_caches", core::ptr::addr_of!(lc::kmalloc_caches) as usize as u64),
        e("random_kmalloc_seed", lc::random_kmalloc_seed as usize as u64),
        e("sg_init_one", lc::sg_init_one as usize as u64),
        e("ida_alloc_range", lc::ida_alloc_range as usize as u64),
        e("ida_free", lc::ida_free as usize as u64),
        e("__init_swait_queue_head", lc::__init_swait_queue_head as usize as u64),
        e("complete", lc::complete as usize as u64),
        e("complete_all", lc::complete_all as usize as u64),
        e("completion_done", lc::completion_done as usize as u64),
        e("wait_for_completion_killable", lc::wait_for_completion_killable as usize as u64),
        e("hwrng_register", lc::hwrng_register as usize as u64),
        e("hwrng_unregister", lc::hwrng_unregister as usize as u64),
        e("__register_virtio_driver", lc::__register_virtio_driver as usize as u64),
        e("unregister_virtio_driver", lc::unregister_virtio_driver as usize as u64),
        e("virtio_reset_device", lc::virtio_reset_device as usize as u64),
        e("virtqueue_add_inbuf", vt::virtqueue_add_inbuf as usize as u64),
        e("virtqueue_get_buf", vt::virtqueue_get_buf as usize as u64),
        e("virtqueue_kick", vt::virtqueue_kick as usize as u64),
        e("__SCT__might_resched", lc::__SCT__might_resched as usize as u64),
        e("__SCT__cond_resched", lc::__SCT__cond_resched as usize as u64),
        e("__SCT__preempt_schedule", lc::__SCT__preempt_schedule as usize as u64),
        e("__kmalloc_noprof", lc::__kmalloc_noprof as usize as u64),
        e("__x86_indirect_thunk_r8", lc::indirect_thunk_r8_addr()),
        e("__x86_indirect_thunk_rdx", lc::indirect_thunk_rdx_addr()),
        e("_raw_spin_lock_irqsave", lc::_raw_spin_lock_irqsave as usize as u64),
        e("_raw_spin_unlock_irqrestore", lc::_raw_spin_unlock_irqrestore as usize as u64),
        e("input_alloc_absinfo", lc::input_alloc_absinfo as usize as u64),
        e("input_allocate_device", lc::input_allocate_device as usize as u64),
        e("input_event", lc::input_event as usize as u64),
        e("input_free_device", lc::input_free_device as usize as u64),
        e("input_mt_init_slots", lc::input_mt_init_slots as usize as u64),
        e("input_register_device", lc::input_register_device as usize as u64),
        e("input_set_abs_params", lc::input_set_abs_params as usize as u64),
        e("input_unregister_device", lc::input_unregister_device as usize as u64),
        e("virtqueue_add_inbuf_cache_clean", lc::virtqueue_add_inbuf_cache_clean as usize as u64),
        e("virtqueue_add_outbuf", vt::virtqueue_add_outbuf as usize as u64),
        e("virtqueue_detach_unused_buf", vt::virtqueue_detach_unused_buf as usize as u64),
        e("virtqueue_get_vring_size", vt::virtqueue_get_vring_size as usize as u64),
        e("virtqueue_add_sgs", vt::virtqueue_add_sgs as usize as u64),
        e("virtqueue_disable_cb", vt::virtqueue_disable_cb as usize as u64),
        e("virtqueue_enable_cb", vt::virtqueue_enable_cb as usize as u64),
        e("virtqueue_kick_prepare", vt::virtqueue_kick_prepare as usize as u64),
        e("virtqueue_notify", vt::virtqueue_notify as usize as u64),
        /* virtio-gpu batch 1: generic driver infrastructure (see linux_compat). */
        e("_raw_spin_lock", lc::_raw_spin_lock as usize as u64),
        e("_raw_spin_lock_irq", lc::_raw_spin_lock_irq as usize as u64),
        e("_raw_spin_unlock", lc::_raw_spin_unlock as usize as u64),
        e("_raw_spin_unlock_irq", lc::_raw_spin_unlock_irq as usize as u64),
        e("mutex_init_generic", lc::mutex_init_generic as usize as u64),
        e("mutex_lock", lc::mutex_lock as usize as u64),
        e("mutex_unlock", lc::mutex_unlock as usize as u64),
        e("down", lc::down as usize as u64),
        e("down_interruptible", lc::down_interruptible as usize as u64),
        e("down_trylock", lc::down_trylock as usize as u64),
        e("up", lc::up as usize as u64),
        e("down_read", lc::down_read as usize as u64),
        e("down_read_trylock", lc::down_read_trylock as usize as u64),
        e("up_read", lc::up_read as usize as u64),
        e("down_write", lc::down_write as usize as u64),
        e("down_write_trylock", lc::down_write_trylock as usize as u64),
        e("up_write", lc::up_write as usize as u64),
        e("ww_mutex_lock", lc::ww_mutex_lock as usize as u64),
        e("ww_mutex_lock_interruptible", lc::ww_mutex_lock_interruptible as usize as u64),
        e("ww_mutex_unlock", lc::ww_mutex_unlock as usize as u64),
        e("__init_waitqueue_head", lc::__init_waitqueue_head as usize as u64),
        e("init_wait_entry", lc::init_wait_entry as usize as u64),
        e("prepare_to_wait_event", lc::prepare_to_wait_event as usize as u64),
        e("finish_wait", lc::finish_wait as usize as u64),
        e("__wake_up", lc::__wake_up as usize as u64),
        e("schedule", lc::schedule as usize as u64),
        e("schedule_timeout", lc::schedule_timeout as usize as u64),
        e("_copy_from_user", lc::_copy_from_user as usize as u64),
        e("_copy_to_user", lc::_copy_to_user as usize as u64),
        e("strncpy_from_user", lc::strncpy_from_user as usize as u64),
        e("memdup_user", lc::memdup_user as usize as u64),
        e("vmemdup_user", lc::vmemdup_user as usize as u64),
        e("sized_strscpy", lc::sized_strscpy as usize as u64),
        e("strnlen", lc::strnlen as usize as u64),
        e("__check_object_size", lc::__check_object_size as usize as u64),
        e("__fortify_panic", lc::__fortify_panic as usize as u64),
        e("___ratelimit", lc::___ratelimit as usize as u64),
        e("__list_add_valid_or_report", lc::__list_add_valid_or_report as usize as u64),
        e("__list_del_entry_valid_or_report", lc::__list_del_entry_valid_or_report as usize as u64),
        e("__vma_start_write", lc::__vma_start_write as usize as u64),
        e("__dma_sync_sg_for_device", lc::__dma_sync_sg_for_device as usize as u64),
        e("__devm_request_region", lc::__devm_request_region as usize as u64),
        e("remap_pfn_range", lc::remap_pfn_range as usize as u64),
        e("vm_get_page_prot", lc::vm_get_page_prot as usize as u64),
        e("pgprot_writecombine", lc::pgprot_writecombine as usize as u64),
        e("cachemode2protval", lc::cachemode2protval as usize as u64),
        e("vmalloc_to_page", lc::vmalloc_to_page as usize as u64),
        e("dma_max_mapping_size", lc::dma_max_mapping_size as usize as u64),
        e("__SCT__WARN_trap", lc::__SCT__WARN_trap as usize as u64),
        e("__SCT__preempt_schedule_notrace", lc::__SCT__preempt_schedule_notrace as usize as u64),
        e("__SCT__tp_func_dma_fence_emit", lc::__SCT__tp_func_dma_fence_emit as usize as u64),
        e("video_firmware_drivers_only", lc::video_firmware_drivers_only as usize as u64),
        e("cc_mkdec", lc::cc_mkdec as usize as u64),
        e("is_vmalloc_addr", lc::is_vmalloc_addr as usize as u64),
        e("is_virtio_device", lc::is_virtio_device as usize as u64),
        e("pci_get_device", lc::pci_get_device as usize as u64),
        e("pci_dev_put", lc::pci_dev_put as usize as u64),
        e("vga_get", lc::vga_get as usize as u64),
        e("vga_put", lc::vga_put as usize as u64),
        e("aperture_remove_conflicting_pci_devices", lc::aperture_remove_conflicting_pci_devices as usize as u64),
        e("virtio_check_driver_offered_feature", lc::virtio_check_driver_offered_feature as usize as u64),
        e("__kmem_cache_create_args", lc::__kmem_cache_create_args as usize as u64),
        e("__kvmalloc_node_noprof", lc::__kvmalloc_node_noprof as usize as u64),
        e("kmem_cache_alloc_noprof", lc::kmem_cache_alloc_noprof as usize as u64),
        e("kmem_cache_destroy", lc::kmem_cache_destroy as usize as u64),
        e("kmem_cache_free", lc::kmem_cache_free as usize as u64),
        e("drmm_kmalloc", lc::drmm_kmalloc as usize as u64),
        e("drmm_kfree", lc::drmm_kfree as usize as u64),
        e("drmm_mode_config_init", lc::drmm_mode_config_init as usize as u64),
        e("fd_install", lc::fd_install as usize as u64),
        e("get_unused_fd_flags", lc::get_unused_fd_flags as usize as u64),
        e("put_unused_fd", lc::put_unused_fd as usize as u64),
        e("noop_llseek", lc::noop_llseek as usize as u64),
        e("fput", lc::fput as usize as u64),
        e("flush_work", lc::flush_work as usize as u64),
        e("queue_work_on", lc::queue_work_on as usize as u64),
        e("sg_alloc_table", lc::sg_alloc_table as usize as u64),
        e("sg_free_table", lc::sg_free_table as usize as u64),
        e("dma_map_resource", lc::dma_map_resource as usize as u64),
        e("dma_unmap_resource", lc::dma_unmap_resource as usize as u64),
        e("dma_buf_export", lc::dma_buf_export as usize as u64),
        /* virtio-gpu batch 2: dma-fence / dma-resv / dma-buf core. */
        e("dma_fence_context_alloc", lc::dma_fence_context_alloc as usize as u64),
        e("dma_fence_init", lc::dma_fence_init as usize as u64),
        e("dma_fence_match_context", lc::dma_fence_match_context as usize as u64),
        e("dma_fence_release", lc::dma_fence_release as usize as u64),
        e("dma_fence_signal_locked", lc::dma_fence_signal_locked as usize as u64),
        e("dma_fence_unwrap_first", lc::dma_fence_unwrap_first as usize as u64),
        e("dma_fence_unwrap_next", lc::dma_fence_unwrap_next as usize as u64),
        e("dma_fence_wait_timeout", lc::dma_fence_wait_timeout as usize as u64),
        e("dma_resv_reserve_fences", lc::dma_resv_reserve_fences as usize as u64),
        e("dma_resv_add_fence", lc::dma_resv_add_fence as usize as u64),
        e("dma_resv_test_signaled", lc::dma_resv_test_signaled as usize as u64),
        e("dma_resv_wait_timeout", lc::dma_resv_wait_timeout as usize as u64),
        e("dma_buf_dynamic_attach", lc::dma_buf_dynamic_attach as usize as u64),
        e("dma_buf_detach", lc::dma_buf_detach as usize as u64),
        e("dma_buf_map_attachment", lc::dma_buf_map_attachment as usize as u64),
        e("dma_buf_unmap_attachment", lc::dma_buf_unmap_attachment as usize as u64),
        e("dma_buf_pin", lc::dma_buf_pin as usize as u64),
        e("dma_buf_unpin", lc::dma_buf_unpin as usize as u64),
        e("dma_buf_put", lc::dma_buf_put as usize as u64),
        /* virtio-gpu batch 3: DRM link closure (device core real, rest clean stubs). */
        e("drm_dev_alloc", lc::drm_dev_alloc as usize as u64),
        e("drm_dev_get", lc::drm_dev_get as usize as u64),
        e("drm_dev_put", lc::drm_dev_put as usize as u64),
        e("drm_dev_register", lc::drm_dev_register as usize as u64),
        e("drm_dev_unplug", lc::drm_dev_unplug as usize as u64),
        e("drm_dev_enter", lc::drm_dev_enter as usize as u64),
        e("drm_dev_exit", lc::drm_dev_exit as usize as u64),
        e("drm_dev_printk", lc::drm_dev_printk as usize as u64),
        e("__drm_dev_dbg", lc::__drm_dev_dbg as usize as u64),
        e("__drm_err", lc::__drm_err as usize as u64),
        e("__drm_printfn_seq_file", lc::__drm_printfn_seq_file as usize as u64),
        e("__drm_puts_seq_file", lc::__drm_puts_seq_file as usize as u64),
        e("drm_gem_shmem_vm_ops", core::ptr::addr_of!(lc::drm_gem_shmem_vm_ops) as usize as u64),
        e("__drm_atomic_helper_plane_duplicate_state", lc::__drm_atomic_helper_plane_duplicate_state as usize as u64),
        e("drm_atomic_helper_connector_destroy_state", lc::drm_atomic_helper_connector_destroy_state as usize as u64),
        e("drm_atomic_helper_connector_reset", lc::drm_atomic_helper_connector_reset as usize as u64),
        e("drm_atomic_helper_crtc_destroy_state", lc::drm_atomic_helper_crtc_destroy_state as usize as u64),
        e("drm_atomic_helper_crtc_reset", lc::drm_atomic_helper_crtc_reset as usize as u64),
        e("drm_atomic_helper_plane_destroy_state", lc::drm_atomic_helper_plane_destroy_state as usize as u64),
        e("drm_atomic_helper_plane_reset", lc::drm_atomic_helper_plane_reset as usize as u64),
        e("drm_atomic_helper_shutdown", lc::drm_atomic_helper_shutdown as usize as u64),
        e("drm_client_setup", lc::drm_client_setup as usize as u64),
        e("drm_connector_attach_edid_property", lc::drm_connector_attach_edid_property as usize as u64),
        e("drm_connector_cleanup", lc::drm_connector_cleanup as usize as u64),
        e("drm_connector_unregister", lc::drm_connector_unregister as usize as u64),
        e("drm_crtc_arm_vblank_event", lc::drm_crtc_arm_vblank_event as usize as u64),
        e("drm_crtc_cleanup", lc::drm_crtc_cleanup as usize as u64),
        e("drm_crtc_send_vblank_event", lc::drm_crtc_send_vblank_event as usize as u64),
        e("drm_crtc_vblank_off", lc::drm_crtc_vblank_off as usize as u64),
        e("drm_crtc_vblank_on", lc::drm_crtc_vblank_on as usize as u64),
        e("drm_crtc_vblank_helper_disable_vblank_timer", lc::drm_crtc_vblank_helper_disable_vblank_timer as usize as u64),
        e("drm_debugfs_create_files", lc::drm_debugfs_create_files as usize as u64),
        e("drm_edid_free", lc::drm_edid_free as usize as u64),
        e("drm_gem_dmabuf_release", lc::drm_gem_dmabuf_release as usize as u64),
        e("drm_gem_dmabuf_vunmap", lc::drm_gem_dmabuf_vunmap as usize as u64),
        e("drm_gem_fb_destroy", lc::drm_gem_fb_destroy as usize as u64),
        e("drm_gem_free_mmap_offset", lc::drm_gem_free_mmap_offset as usize as u64),
        e("drm_gem_map_detach", lc::drm_gem_map_detach as usize as u64),
        e("drm_gem_object_free", lc::drm_gem_object_free as usize as u64),
        e("drm_gem_object_release", lc::drm_gem_object_release as usize as u64),
        e("drm_gem_private_object_init", lc::drm_gem_private_object_init as usize as u64),
        e("drm_gem_shmem_free", lc::drm_gem_shmem_free as usize as u64),
        e("drm_gem_shmem_print_info", lc::drm_gem_shmem_print_info as usize as u64),
        e("drm_gem_shmem_unpin_locked", lc::drm_gem_shmem_unpin_locked as usize as u64),
        e("drm_gem_shmem_vunmap_locked", lc::drm_gem_shmem_vunmap_locked as usize as u64),
        e("drm_gem_unlock_reservations", lc::drm_gem_unlock_reservations as usize as u64),
        e("drm_gem_unmap_dma_buf", lc::drm_gem_unmap_dma_buf as usize as u64),
        e("drm_gem_vm_close", lc::drm_gem_vm_close as usize as u64),
        e("drm_gem_vm_open", lc::drm_gem_vm_open as usize as u64),
        e("drm_helper_mode_fill_fb_struct", lc::drm_helper_mode_fill_fb_struct as usize as u64),
        e("drm_kms_helper_hotplug_event", lc::drm_kms_helper_hotplug_event as usize as u64),
        e("drm_mm_init", lc::drm_mm_init as usize as u64),
        e("drm_mm_print", lc::drm_mm_print as usize as u64),
        e("drm_mm_remove_node", lc::drm_mm_remove_node as usize as u64),
        e("drm_mm_takedown", lc::drm_mm_takedown as usize as u64),
        e("drm_mode_config_reset", lc::drm_mode_config_reset as usize as u64),
        e("drm_mode_probed_add", lc::drm_mode_probed_add as usize as u64),
        e("drm_plane_enable_fb_damage_clips", lc::drm_plane_enable_fb_damage_clips as usize as u64),
        e("drm_send_event", lc::drm_send_event as usize as u64),
        e("drm_set_preferred_mode", lc::drm_set_preferred_mode as usize as u64),
        e("drm_syncobj_add_point", lc::drm_syncobj_add_point as usize as u64),
        e("drm_syncobj_free", lc::drm_syncobj_free as usize as u64),
        e("drm_syncobj_replace_fence", lc::drm_syncobj_replace_fence as usize as u64),
        e("drm_add_modes_noedid", lc::drm_add_modes_noedid as usize as u64),
        e("drm_atomic_helper_check", lc::drm_atomic_helper_check as usize as u64),
        e("drm_atomic_helper_check_plane_state", lc::drm_atomic_helper_check_plane_state as usize as u64),
        e("drm_atomic_helper_commit", lc::drm_atomic_helper_commit as usize as u64),
        e("drm_atomic_helper_dirtyfb", lc::drm_atomic_helper_dirtyfb as usize as u64),
        e("drm_atomic_helper_disable_plane", lc::drm_atomic_helper_disable_plane as usize as u64),
        e("drm_atomic_helper_page_flip", lc::drm_atomic_helper_page_flip as usize as u64),
        e("drm_atomic_helper_set_config", lc::drm_atomic_helper_set_config as usize as u64),
        e("drm_atomic_helper_update_plane", lc::drm_atomic_helper_update_plane as usize as u64),
        e("drm_compat_ioctl", lc::drm_compat_ioctl as usize as u64),
        e("drm_connector_attach_encoder", lc::drm_connector_attach_encoder as usize as u64),
        e("drm_connector_init", lc::drm_connector_init as usize as u64),
        e("drm_connector_register", lc::drm_connector_register as usize as u64),
        e("drm_crtc_init_with_planes", lc::drm_crtc_init_with_planes as usize as u64),
        e("drm_crtc_vblank_get", lc::drm_crtc_vblank_get as usize as u64),
        e("drm_crtc_vblank_helper_enable_vblank_timer", lc::drm_crtc_vblank_helper_enable_vblank_timer as usize as u64),
        e("drm_edid_connector_add_modes", lc::drm_edid_connector_add_modes as usize as u64),
        e("drm_edid_connector_update", lc::drm_edid_connector_update as usize as u64),
        e("drm_event_reserve_init", lc::drm_event_reserve_init as usize as u64),
        e("drm_fbdev_shmem_driver_fbdev_probe", lc::drm_fbdev_shmem_driver_fbdev_probe as usize as u64),
        e("drm_framebuffer_init", lc::drm_framebuffer_init as usize as u64),
        e("drm_gem_create_mmap_offset", lc::drm_gem_create_mmap_offset as usize as u64),
        e("drm_gem_dmabuf_mmap", lc::drm_gem_dmabuf_mmap as usize as u64),
        e("drm_gem_dmabuf_vmap", lc::drm_gem_dmabuf_vmap as usize as u64),
        e("drm_gem_dumb_map_offset", lc::drm_gem_dumb_map_offset as usize as u64),
        e("drm_gem_fb_create_handle", lc::drm_gem_fb_create_handle as usize as u64),
        e("drm_gem_handle_create", lc::drm_gem_handle_create as usize as u64),
        e("drm_gem_lock_reservations", lc::drm_gem_lock_reservations as usize as u64),
        e("drm_gem_map_attach", lc::drm_gem_map_attach as usize as u64),
        e("drm_gem_mmap", lc::drm_gem_mmap as usize as u64),
        e("drm_gem_plane_helper_prepare_fb", lc::drm_gem_plane_helper_prepare_fb as usize as u64),
        e("drm_gem_shmem_mmap", lc::drm_gem_shmem_mmap as usize as u64),
        e("drm_gem_shmem_pin_locked", lc::drm_gem_shmem_pin_locked as usize as u64),
        e("drm_gem_shmem_vmap_locked", lc::drm_gem_shmem_vmap_locked as usize as u64),
        e("drm_helper_probe_single_connector_modes", lc::drm_helper_probe_single_connector_modes as usize as u64),
        e("drm_ioctl", lc::drm_ioctl as usize as u64),
        e("drm_mm_insert_node_in_range", lc::drm_mm_insert_node_in_range as usize as u64),
        e("drm_open", lc::drm_open as usize as u64),
        e("drm_read", lc::drm_read as usize as u64),
        e("drm_release", lc::drm_release as usize as u64),
        e("drm_simple_encoder_init", lc::drm_simple_encoder_init as usize as u64),
        e("drm_syncobj_find_fence", lc::drm_syncobj_find_fence as usize as u64),
        e("drm_vblank_init", lc::drm_vblank_init as usize as u64),
        e("__drmm_universal_plane_alloc", lc::__drmm_universal_plane_alloc as usize as u64),
        e("drm_atomic_get_crtc_state", lc::drm_atomic_get_crtc_state as usize as u64),
        e("drm_atomic_helper_connector_duplicate_state", lc::drm_atomic_helper_connector_duplicate_state as usize as u64),
        e("drm_atomic_helper_crtc_duplicate_state", lc::drm_atomic_helper_crtc_duplicate_state as usize as u64),
        e("drm_cvt_mode", lc::drm_cvt_mode as usize as u64),
        e("drm_edid_read_custom", lc::drm_edid_read_custom as usize as u64),
        e("drm_gem_get_unmapped_area", lc::drm_gem_get_unmapped_area as usize as u64),
        e("drm_gem_map_dma_buf", lc::drm_gem_map_dma_buf as usize as u64),
        e("drm_gem_object_lookup", lc::drm_gem_object_lookup as usize as u64),
        e("drm_gem_prime_import", lc::drm_gem_prime_import as usize as u64),
        e("drm_gem_shmem_create", lc::drm_gem_shmem_create as usize as u64),
        e("drm_gem_shmem_get_pages_sgt", lc::drm_gem_shmem_get_pages_sgt as usize as u64),
        e("drm_gem_shmem_get_sg_table", lc::drm_gem_shmem_get_sg_table as usize as u64),
        e("drm_syncobj_find", lc::drm_syncobj_find as usize as u64),
        e("drm_poll", lc::drm_poll as usize as u64),
        e("drm_atomic_helper_damage_merged", lc::drm_atomic_helper_damage_merged as usize as u64),
        e("drm_crtc_vblank_helper_get_vblank_timestamp_from_timer", lc::drm_crtc_vblank_helper_get_vblank_timestamp_from_timer as usize as u64),
        e("sync_file_create", lc::sync_file_create as usize as u64),
        e("sync_file_get_fence", lc::sync_file_get_fence as usize as u64),
        e("virtio_dma_buf_attach", lc::virtio_dma_buf_attach as usize as u64),
        e("virtio_dma_buf_export", lc::virtio_dma_buf_export as usize as u64),
        e("seq_write", lc::seq_write as usize as u64),
        e("seq_printf", lc::seq_printf as usize as u64),
        e("trace_event_buffer_reserve", lc::trace_event_buffer_reserve as usize as u64),
        e("trace_event_buffer_commit", lc::trace_event_buffer_commit as usize as u64),
        e("trace_event_printf", lc::trace_event_printf as usize as u64),
        e("trace_event_raw_init", lc::trace_event_raw_init as usize as u64),
        e("trace_event_reg", lc::trace_event_reg as usize as u64),
        e("trace_handle_return", lc::trace_handle_return as usize as u64),
        e("trace_raw_output_prep", lc::trace_raw_output_prep as usize as u64),
        e("__trace_trigger_soft_disabled", lc::__trace_trigger_soft_disabled as usize as u64),
        e("bpf_trace_run3", lc::bpf_trace_run3 as usize as u64),
        e("perf_trace_buf_alloc", lc::perf_trace_buf_alloc as usize as u64),
        e("perf_trace_run_bpf_submit", lc::perf_trace_run_bpf_submit as usize as u64),
        e("refcount_warn_saturate", lc::refcount_warn_saturate as usize as u64),
        e("__cpu_online_mask", core::ptr::addr_of!(lc::__cpu_online_mask) as usize as u64),
        e("cpu_number", core::ptr::addr_of!(lc::cpu_number) as usize as u64),
        e("this_cpu_off", core::ptr::addr_of!(lc::this_cpu_off) as usize as u64),
        e("__preempt_count", core::ptr::addr_of!(lc::__preempt_count) as usize as u64),
        e("const_current_task", core::ptr::addr_of!(lc::const_current_task) as usize as u64),
        e("vmemmap_base", core::ptr::addr_of!(lc::VMEMMAP_BASE_VAL) as usize as u64),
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
    None
}

/* ---- Loader ---- */
#[derive(Clone, Copy)]
struct LoadedSec { used: bool, va: u64, size: u64 }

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
    if shentsize < 64 || shnum == 0 || shnum > 128 { return Err("bad shdr table"); }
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
    let mut secs = [LoadedSec { used: false, va: 0, size: 0 }; 128];
    let mut total_pages: usize = 0;
    for i in 0..shnum {
        let sh = read_shdr(img, shoff, shentsize, i)?;
        if sh.stype == SHT_NULL || (sh.flags & SHF_ALLOC) == 0 { continue; }
        if i >= 128 { return Err("too many sections"); }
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
    let mut is_text = [false; 128];
    for i in 0..shnum {
        if !secs[i].used { continue; }
        let sh = read_shdr(img, shoff, shentsize, i)?;
        let rx = (sh.flags & SHF_EXECINSTR) != 0;
        if i < 128 { is_text[i] = rx; }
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
        if tgt >= 128 { return Err("bad rela target"); }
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
                if si >= 128 || !secs[si].used { return Err("bad rela sym"); }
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
        if si >= 128 || !secs[si].used { continue; }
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
            None => return Err("too many modules"),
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
    // DIAG: mask local APIC timer across init to rule out entry/exit clobber.
    unsafe {
        let lvt: u32 = crate::arch::x86_64::apic::read(0x320);
        crate::arch::x86_64::apic::write(0x320, lvt | 0x10000);
    }
    // DIAG-ABI infra (HW break + TF step) retained dormant; arm only when
    // chasing a call-ABI fault. The Win64/SysV mismatch is fixed (sysv64
    // exports), so normal loads run without tracing.
    let rc: i32 = if no_init {
        0
    } else {
        crate::console::write_bytes(b"IC\n");
        unsafe {
            let f: unsafe extern "C" fn() -> i32 = core::mem::transmute(init as usize);
            f()
        }
    };
    unsafe {
        let lvt: u32 = crate::arch::x86_64::apic::read(0x320);
        crate::arch::x86_64::apic::write(0x320, lvt & !0x10000);
    }
    if rc != 0 {
        // Unload: unmap + free frames, drop slot. Also drop any IRQ/PCI the
        // failed init registered (exit won't run, so no normal cleanup).
        crate::linux_compat::force_unregister_all_irqs();
        crate::linux_compat::force_unregister_all_pci();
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
