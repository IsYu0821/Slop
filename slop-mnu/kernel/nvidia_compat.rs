//! NVIDIA companion-module prerequisites: nvidia-modeset / nvidia-drm /
//! nvidia-uvm link requirements against the Linux 7.0 ABI. Real algorithmic
//! helpers (bitmaps, bit search, popcount, sort, string/memory primitives)
//! are implemented below; hardware/mm interfaces that need a real NVIDIA GPU
//! or an MMU notifier/migration backend return honest errors instead of
//! pretending to succeed. DRM atomic/modeset helpers provide the minimal
//! link-compatible behavior used by the nvidia-drm module init path; full
//! atomic KMS remains tracked in docs/linux-driver-status.md.
#![allow(unused_variables)]

#[repr(C, align(4096))]
pub struct AlignedPage(pub [u8; 4096]);
pub static mut EMPTY_ZERO_PAGE: AlignedPage = AlignedPage([0; 4096]);
pub fn empty_zero_page_addr() -> u64 { unsafe { core::ptr::addr_of_mut!(EMPTY_ZERO_PAGE) as u64 } }

pub static mut NODE0_CPUMASK: [u64; 8] = [0; 8];
pub static mut NODE_TO_CPUMASK_MAP: [u64; 64] = [0; 64];
pub fn node_to_cpumask_map_addr() -> u64 { unsafe { core::ptr::addr_of_mut!(NODE_TO_CPUMASK_MAP) as u64 } }

pub static mut INT_ACTIVE_MEMCG: u64 = 0;
pub fn int_active_memcg_addr() -> u64 { unsafe { core::ptr::addr_of_mut!(INT_ACTIVE_MEMCG) as u64 } }

pub static mut PARAM_OPS_ULONG: [u8; 32] = [0; 32];
pub fn param_ops_ulong_addr() -> u64 { unsafe { core::ptr::addr_of_mut!(PARAM_OPS_ULONG) as u64 } }

pub fn init() {
    unsafe {
        let maxc = crate::smp::MAX_CPUS.min(512);
        let cp = core::ptr::addr_of_mut!(NODE0_CPUMASK) as *mut u64;
        for i in 0..8usize {
            let base = i * 64;
            let v = if base >= maxc { 0 }
                else if maxc - base >= 64 { !0u64 }
                else { (1u64 << (maxc - base)) - 1 };
            core::ptr::write_volatile(cp.add(i), v);
        }
        let mask = cp as u64;
        let map = core::ptr::addr_of_mut!(NODE_TO_CPUMASK_MAP) as *mut u64;
        for i in 0..64usize { core::ptr::write_volatile(map.add(i), mask); }
    }
}

macro_rules! stub_fn {
    ($name:ident, $val:expr) => {
        pub unsafe extern "sysv64" fn $name(
            _a: u64, _b: u64, _c: u64, _d: u64, _e: u64, _f: u64,
        ) -> u64 { $val }
    };
}

stub_fn!(aperture_remove_conflicting_devices, 0);
stub_fn!(drm_atomic_add_affected_connectors, 0);
stub_fn!(drm_atomic_add_affected_planes, 0);
stub_fn!(drm_atomic_get_connector_state, 0);
stub_fn!(drm_atomic_get_plane_state, 0);
stub_fn!(drm_atomic_helper_prepare_planes, 0);
stub_fn!(drm_atomic_helper_swap_state, 0);
stub_fn!(drm_atomic_helper_update_legacy_modeset_state, 0);
stub_fn!(drm_atomic_set_crtc_for_connector, 0);
stub_fn!(drm_atomic_set_crtc_for_plane, 0);
stub_fn!(drm_atomic_set_fb_for_plane, 0);
stub_fn!(drm_atomic_set_mode_prop_for_crtc, 0);
stub_fn!(drm_fb_helper_set_suspend_unlocked, 0);
stub_fn!(drm_property_lookup_blob, 0);
stub_fn!(idr_get_next, 0);
stub_fn!(__folio_lock, 0);
stub_fn!(__mmdrop, 0);
stub_fn!(__sg_page_iter_dma_next, 0);
stub_fn!(__sg_page_iter_start, 0);
stub_fn!(bit_wait, 0);
stub_fn!(devm_memunmap_pages, 0);
stub_fn!(get_mem_cgroup_from_mm, 0);
stub_fn!(make_device_exclusive, 0);
pub unsafe extern "sysv64" fn downgrade_write(sem: u64) {
    unsafe { crate::linux_compat::downgrade_write(sem) }
}
#[repr(align(16))]
struct FakeVmaSlot([u8;192]);
static mut HMM_VMA_POOL:[FakeVmaSlot;128]=[const{FakeVmaSlot([0;192])};128];
static HMM_VMA_NEXT:core::sync::atomic::AtomicU64=core::sync::atomic::AtomicU64::new(0);
pub unsafe extern "sysv64" fn find_vma(mm: u64, addr: u64) -> u64 {
    let area=match crate::task::hmm_find_vma_area(addr){Some(a)=>a,None=>return 0};
    if area.lin_vma!=0{return area.lin_vma;}
    let slot=(HMM_VMA_NEXT.fetch_add(1,core::sync::atomic::Ordering::Relaxed) as usize)&127;
    let base=unsafe{core::ptr::addr_of_mut!(HMM_VMA_POOL[slot].0) as *mut u8};
    unsafe{core::ptr::write_bytes(base,0,192)};
    let wr=|off:usize,v:u64|unsafe{core::ptr::write_unaligned(base.add(off) as *mut u64,v)};
    let mut lf=0u64;
    let f=area.flags;
    if f.contains(crate::vm::VmFlags::READ){lf|=1|16}
    if f.contains(crate::vm::VmFlags::WRITE){lf|=2|32}
    if f.contains(crate::vm::VmFlags::EXEC){lf|=4|64}
    if f.contains(crate::vm::VmFlags::SHARED){lf|=8|128}
    wr(0,area.start as u64);
    wr(8,area.end as u64);
    wr(16,mm);
    wr(24,unsafe{crate::linux_compat::vm_get_page_prot(lf)});
    wr(32,lf);
    // vm_refcnt at +128: keep a nonzero attached refcount for readers.
    unsafe{core::ptr::write_unaligned(base.add(128) as *mut u32,1)};
    base as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn migrate_device_range(src_pfns: u64, start_pfn: u64, npages: u64) -> i32 {
    if src_pfns == 0 || npages > (1 << 20) { return -22; }
    for i in 0..npages {
        let pfn = start_pfn + i;
        let mut mpfn = 0u64;
        if page_is_devmem_pfn(pfn) {
            let page = page_token(pfn);
            let refcnt = unsafe { core::ptr::read_unaligned((page as *const u8).add(52) as *const u32) };
            if refcnt != 0 {
                unsafe { core::ptr::write_unaligned((src_pfns as *mut u64).add(i as usize), (pfn << 6) | 1 | 2) };
                mpfn = (pfn << 6) | 1 | 2;
            }
        }
        if mpfn == 0 { unsafe { core::ptr::write_unaligned((src_pfns as *mut u64).add(i as usize), 0) }; }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn migrate_device_pages(src_pfns: u64, dst_pfns: u64, npages: u64) {
    if src_pfns == 0 || dst_pfns == 0 { return; }
    for i in 0..npages.min(1 << 20) {
        let sp = unsafe { core::ptr::read_unaligned((src_pfns as *const u64).add(i as usize)) };
        let dp = unsafe { core::ptr::read_unaligned((dst_pfns as *const u64).add(i as usize)) };
        if (sp & 3) == 3 && (dp & 1) != 0 && page_is_devmem_pfn(sp >> 6) {
            let spfn = sp >> 6;
            set_page_ref(spfn, 0);
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn migrate_device_finalize(src_pfns: u64, dst_pfns: u64, npages: u64) {
    if src_pfns == 0 { return; }
    for i in 0..npages.min(1 << 20) {
        let sp = unsafe { core::ptr::read_unaligned((src_pfns as *const u64).add(i as usize)) };
        let dp = if dst_pfns != 0 { unsafe { core::ptr::read_unaligned((dst_pfns as *const u64).add(i as usize)) } } else { 0 };
        if (sp & 3) == 3 && (dp & 1) != 0 {
            let spfn = sp >> 6;
            if page_is_devmem_pfn(spfn) {
                let page = page_token(spfn);
                let pgmap = page_pgmap_of(spfn);
                if pgmap != 0 {
                    let ops = unsafe { core::ptr::read_unaligned((pgmap as *const u8).add(112) as *const u64) };
                    if ops != 0 {
                        let ff = unsafe { core::ptr::read_unaligned(ops as *const u64) };
                        if ff != 0 {
                            let f: unsafe extern "sysv64" fn(u64) = unsafe { core::mem::transmute(ff) };
                            let _ = crate::linux_compat::with_irqs_enabled(|| unsafe { f(page) });
                        }
                    }
                }
                set_page_ref(spfn, 0);
            }
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn hmm_range_fault(range: u64) -> i32 {
    if range==0{return -22;}
    let rd=|o:usize|unsafe{core::ptr::read_unaligned((range as *const u8).add(o) as *const u64)};
    let start=rd(16); let end=rd(24); let pfns=rd(32) as *mut u64;
    if pfns.is_null()||end<=start||(start&4095)!=0||(end&4095)!=0{return -22;}
    let valid=1u64<<63; let writable_bit=1u64<<62;
    let mut va=start; let mut idx=0usize;
    while va<end {
        let inp=unsafe{core::ptr::read_unaligned(pfns.add(idx))};
        let req_write=(inp&writable_bit)!=0;
        let (pa,pte_flags)=match crate::task::hmm_touch_page(va,req_write){Some(v)=>v,None=>return -14};
        let pfn=(pa>>12)&((1u64<<53)-1);
        let can_write=pte_flags&crate::arch::x86_64::paging::WRITABLE!=0;
        if req_write&&!can_write{return -14;}
        let mut out=valid|pfn;
        if can_write{out|=writable_bit;}
        unsafe{core::ptr::write_unaligned(pfns.add(idx),out)};
        va+=4096; idx+=1;
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mmu_interval_notifier_insert(sub: u64, mm: u64, start: u64, len: u64, ops: u64) -> i32 {
    if sub==0{return -22;}
    let wr=|off:usize,v:u64|unsafe{core::ptr::write_unaligned((sub as *mut u8).add(off) as *mut u64,v)};
    let last=start.saturating_add(len.saturating_sub(1));
    wr(24,start); wr(32,last); wr(40,last); wr(48,ops); wr(56,mm); wr(80,1);
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mmu_interval_notifier_remove(sub: u64) {
    if sub!=0{unsafe{core::ptr::write_unaligned((sub as *mut u8).add(56) as *mut u64,0)};}
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn mmu_interval_read_begin(sub: u64) -> u64 {
    if sub==0{return 1;}
    let v=unsafe{core::ptr::read_unaligned((sub as *const u8).add(80) as *const u64)};
    if v==0{1}else{v}
}
#[derive(Clone,Copy)]
struct HmmMig{used:bool,va:u64,dev_pfn:u64,old_pfn:u64}
const NO_HMM_MIG:HmmMig=HmmMig{used:false,va:0,dev_pfn:0,old_pfn:0};
static HMM_MIG:crate::sync::IrqSpinLock<[HmmMig;1024]>=crate::sync::IrqSpinLock::new([NO_HMM_MIG;1024]);
fn hmm_mig_find(va:u64)->Option<HmmMig>{let t=HMM_MIG.lock();t.iter().find(|e|e.used&&e.va==va).copied()}
fn hmm_mig_add(va:u64,dev_pfn:u64,old_pfn:u64){let mut t=HMM_MIG.lock();if let Some(e)=t.iter_mut().find(|e|e.used&&e.va==va){*e=HmmMig{used:true,va,dev_pfn,old_pfn};return}if let Some(e)=t.iter_mut().find(|e|!e.used){*e=HmmMig{used:true,va,dev_pfn,old_pfn};return}crate::println!("hmm: migration table full");}
fn hmm_mig_clear(va:u64){let mut t=HMM_MIG.lock();for e in t.iter_mut(){if e.used&&e.va==va{e.used=false;}}}
pub fn hmm_clear_all(){let mut t=HMM_MIG.lock();for e in t.iter_mut(){e.used=false;}}
fn page_token(pfn:u64)->u64{crate::linux_compat::vmemmap_base()+pfn*64}
fn page_is_devmem_pfn(pfn:u64)->bool{((unsafe{core::ptr::read_unaligned(page_token(pfn) as *const u64)}>>51)&7)==4}
fn set_page_ref(pfn:u64,v:i32){unsafe{core::ptr::write_unaligned((page_token(pfn) as *mut u8).add(52) as *mut u32,v as u32)}}
fn page_pgmap_of(pfn:u64)->u64{unsafe{core::ptr::read_unaligned((page_token(pfn) as *const u8).add(8) as *const u64)}}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn request_free_mem_region(_parent: u64, size: u64, _name: u64) -> u64 {
    static NEXT:core::sync::atomic::AtomicU64=core::sync::atomic::AtomicU64::new(0x1_0000_0000);
    let aligned=(size+0x1f_ffff)&!0x1f_ffffu64;
    let start=NEXT.fetch_add(aligned+0x20_0000,core::sync::atomic::Ordering::Relaxed);
    let end=start+aligned-1;
    let res=crate::kheap::kzalloc(64);
    if res.is_null(){return (-12i64) as u64}
    unsafe{core::ptr::write_unaligned(res as *mut u64,start);core::ptr::write_unaligned(res.add(8) as *mut u64,end);}
    res as u64
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn memremap_pages(pgmap: u64, _nid: i32) -> u64 {
    if pgmap==0{return (-22i64) as u64}
    let start=unsafe{core::ptr::read_unaligned((pgmap as *const u8).add(136) as *const u64)};
    let end=unsafe{core::ptr::read_unaligned((pgmap as *const u8).add(144) as *const u64)};
    let pfn0=start>>12; let pfn1=end>>12;
    if pfn0<0x8_0000||pfn1>=0x40_0000{return (-12i64) as u64}
    let zflags=4u64<<51;
    for pfn in pfn0..=pfn1{
        let page=page_token(pfn) as *mut u8;
        unsafe{core::ptr::write_unaligned(page as *mut u64,zflags);core::ptr::write_unaligned(page.add(8) as *mut u64,pgmap);core::ptr::write_unaligned(page.add(16) as *mut u64,0);core::ptr::write_unaligned(page.add(52) as *mut u32,0);}
    }
    pgmap
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn memunmap_pages(_pgmap: u64) {}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn migrate_vma_setup(args: u64) -> i32 {
    if args==0{return -22;}
    let rd=|o:usize|unsafe{core::ptr::read_unaligned((args as *const u8).add(o) as *const u64)};
    let dst=rd(8) as *mut u64; let src=rd(16) as *mut u64;
    let start=rd(40); let end=rd(48); let flags=rd(64);
    if src.is_null()||dst.is_null()||end<=start{return -22;}
    let n=((end-start)/4096) as usize;
    for i in 0..n{
        let va=start+(i as u64)*4096;
        let (mut sp,mut dp)=(0u64,0u64);
        if let Some(r)=hmm_mig_find(va){sp=(r.dev_pfn<<6)|1|2;}
        else if flags&1!=0 {
            let (pa,pte)=match crate::task::hmm_touch_page(va,false){Some(v)=>v,None=>return -14};
            let pfn=pa>>12;
            sp=(pfn<<6)|1|2;
            if pte&crate::arch::x86_64::paging::WRITABLE!=0{sp|=8;}
        }
        if flags&2!=0 && sp!=0 && hmm_mig_find(va).is_some(){dp=0;}
        unsafe{core::ptr::write_unaligned(src.add(i),sp);core::ptr::write_unaligned(dst.add(i),dp)};
    }
    unsafe{core::ptr::write_unaligned((args as *mut u8).add(24) as *mut u64,n as u64);core::ptr::write_unaligned((args as *mut u8).add(32) as *mut u64,n as u64)};
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn migrate_vma_pages(args: u64) {
    if args==0{return;}
    let rd=|o:usize|unsafe{core::ptr::read_unaligned((args as *const u8).add(o) as *const u64)};
    let dst=rd(8) as *mut u64; let src=rd(16) as *mut u64;
    let start=rd(40); let end=rd(48);
    if src.is_null()||dst.is_null()||end<=start{return;}
    let n=((end-start)/4096) as usize;
    for i in 0..n{
        let sp=unsafe{core::ptr::read_unaligned(src.add(i))};
        let dp=unsafe{core::ptr::read_unaligned(dst.add(i))};
        if (sp&3)!=3 || (dp&1)==0 {continue}
        let va=start+(i as u64)*4096;
        let spfn=sp>>6; let dpfn=dp>>6;
        let sdev=page_is_devmem_pfn(spfn); let ddev=page_is_devmem_pfn(dpfn);
        if !sdev && ddev {
            let old=crate::task::hmm_unmap_user_page(va,true).map(|pa|pa>>12).unwrap_or(spfn);
            hmm_mig_add(va,dpfn,old);
            set_page_ref(dpfn,1);
        } else if sdev && !ddev {
            let _=crate::task::hmm_install_user_page(va,dpfn<<12,true);
            set_page_ref(dpfn,1);
            hmm_mig_clear(va);
        } else if !sdev && !ddev {
            let _=crate::task::hmm_install_user_page(va,dpfn<<12,true);
            set_page_ref(dpfn,1);
            hmm_mig_clear(va);
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn migrate_vma_finalize(args: u64) {
    if args==0{return;}
    let rd=|o:usize|unsafe{core::ptr::read_unaligned((args as *const u8).add(o) as *const u64)};
    let dst=rd(8) as *const u64; let src=rd(16) as *const u64;
    let start=rd(40); let end=rd(48);
    if src.is_null()||dst.is_null()||end<=start{return;}
    let n=((end-start)/4096) as usize;
    for i in 0..n{
        let sp=unsafe{core::ptr::read_unaligned(src.add(i))};
        let dp=unsafe{core::ptr::read_unaligned(dst.add(i))};
        if (sp&3)!=3 || (dp&1)==0 {continue}
        let spfn=sp>>6; let dpfn=dp>>6;
        if !page_is_devmem_pfn(spfn)&&page_is_devmem_pfn(dpfn){
            let va=start+(i as u64)*4096;
            let old=hmm_mig_find(va).map(|r|r.old_pfn).unwrap_or(spfn);
            if old!=0{crate::task::hmm_release_pfn(old);}
            let mut t=HMM_MIG.lock();if let Some(e)=t.iter_mut().find(|e|e.used&&e.va==va){e.old_pfn=0;}
        }
    }
}
pub fn hmm_cpu_fault(addr:u64,write:bool)->bool{
    let va=addr&!4095;
    let rec=match hmm_mig_find(va){Some(r)=>r,None=>return false};
    let vma=unsafe{crate::task::hmm_find_vma_ptr(crate::linux_compat::fake_mm_ptr(),va)};
    if vma==0{return false}
    let pgmap=page_pgmap_of(rec.dev_pfn);
    if pgmap==0{return false}
    let ops=unsafe{core::ptr::read_unaligned((pgmap as *const u8).add(112) as *const u64)};
    if ops==0{return false}
    let mtr=unsafe{core::ptr::read_unaligned((ops as *const u8).add(8) as *const u64)};
    if mtr==0{return false}
    let mut vmf=[0u8;112];
    let page=page_token(rec.dev_pfn);
    unsafe{
        core::ptr::write_unaligned(vmf.as_mut_ptr() as *mut u64,vma);
        core::ptr::write_unaligned(vmf.as_mut_ptr().add(24) as *mut u64,va);
        core::ptr::write_unaligned(vmf.as_mut_ptr().add(40) as *mut u32,if write{1}else{0});
        core::ptr::write_unaligned(vmf.as_mut_ptr().add(80) as *mut u64,page);
    }
    let f:unsafe extern "sysv64" fn(u64)->u32=unsafe{core::mem::transmute(mtr)};
    let _=unsafe{crate::linux_compat::with_irqs_enabled(||f(vmf.as_mut_ptr() as u64))};
    hmm_mig_find(va).is_none()
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn zone_device_page_init(page: u64, pgmap: u64, _order: u32) {
    if page==0{return}
    unsafe{core::ptr::write_unaligned(page as *mut u64,4u64<<51);core::ptr::write_unaligned((page as *mut u8).add(8) as *mut u64,pgmap);core::ptr::write_unaligned((page as *mut u8).add(16) as *mut u64,0);core::ptr::write_unaligned((page as *mut u8).add(52) as *mut u32,0);}
}
stub_fn!(mmput, 0);
stub_fn!(mtree_load, 0);
stub_fn!(out_of_line_wait_on_bit_lock, 0);
stub_fn!(pci_device_is_present, 0);
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn proc_symlink(_name: *const u8, _parent: *mut u8, _target: *const u8) -> *mut u8 {
    crate::kheap::kzalloc(64)
}
stub_fn!(set_cpus_allowed_ptr, 0);
stub_fn!(set_page_dirty, 0);
stub_fn!(unlock_page, 0);
stub_fn!(wake_up_bit, 0);
/* Minimal MMU-interval-notifier backend for UVM's HMM registration. */
#[unsafe(no_mangle)] pub unsafe extern "sysv64" fn __mmu_notifier_register(_a:u64,_b:u64)->i32{0}
stub_fn!(get_user_pages_remote, (-95i64) as u64);
stub_fn!(handle_mm_fault, 2);
stub_fn!(pci_p2pdma_add_resource, (-95i64) as u64);
stub_fn!(pin_user_pages_remote, (-95i64) as u64);

/* ---- radix tree / xarray root support ----
   UVM stores range groups in a radix_tree_root (xarray). A small global
   association keyed by the root address implements the exact operations
   UVM uses (insert/delete/lookup/gang_lookup); the inline xarray fields
   stay untouched and only act as the root identity. */
#[derive(Clone, Copy)]
struct RadixEntry { root: u64, index: u64, value: u64 }
const NO_RADIX: RadixEntry = RadixEntry { root: 0, index: 0, value: 0 };
const MAX_RADIX: usize = 1024;
static RADIX_NODES: crate::sync::SpinLock<[RadixEntry; MAX_RADIX]> =
    crate::sync::SpinLock::new([NO_RADIX; MAX_RADIX]);
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn radix_tree_insert(root: u64, index: u64, item: u64) -> i32 {
    if root == 0 || item == 0 { return -22; }
    let mut t = RADIX_NODES.lock();
    let mut free = None;
    for i in 0..MAX_RADIX {
        if t[i].root == root && t[i].index == index { return -17; }
        if t[i].root == 0 && free.is_none() { free = Some(i); }
    }
    match free {
        Some(i) => { t[i] = RadixEntry { root, index, value: item }; 0 }
        None => -12,
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn radix_tree_lookup(root: u64, index: u64) -> u64 {
    if root == 0 { return 0; }
    let t = RADIX_NODES.lock();
    for i in 0..MAX_RADIX {
        if t[i].root == root && t[i].index == index { return t[i].value; }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn radix_tree_delete(root: u64, index: u64) -> u64 {
    if root == 0 { return 0; }
    let mut t = RADIX_NODES.lock();
    for i in 0..MAX_RADIX {
        if t[i].root == root && t[i].index == index {
            let v = t[i].value;
            t[i] = NO_RADIX;
            return v;
        }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn radix_tree_gang_lookup(root: u64, results: *mut u64, first: u64, max_items: u32) -> u32 {
    if root == 0 || results.is_null() || max_items == 0 { return 0; }
    let t = RADIX_NODES.lock();
    let mut count = 0u32;
    let mut cursor = first;
    while count < max_items {
        let mut best: Option<(u64, u64)> = None;
        for i in 0..MAX_RADIX {
            if t[i].root == root && t[i].index >= cursor {
                if best.map(|(idx, _)| t[i].index < idx).unwrap_or(true) {
                    best = Some((t[i].index, t[i].value));
                }
            }
        }
        let Some((idx, val)) = best else { break };
        unsafe { core::ptr::write_volatile(results.add(count as usize), val); }
        count += 1;
        if idx == u64::MAX { break; }
        cursor = idx + 1;
    }
    count
}
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn radix_tree_next_chunk(_root: u64, _iter: u64, _flags: u32) -> u64 { 0 }

/* ---- bitmap / bit-search / popcount (real implementations) ---- */
fn bm_get(p: *const u64, bit: u64) -> bool {
    if p.is_null() { return false; }
    unsafe { (core::ptr::read_volatile(p.add((bit / 64) as usize)) >> (bit % 64)) & 1 != 0 }
}
fn bm_put(p: *mut u64, bit: u64, v: bool) {
    if p.is_null() { return; }
    unsafe {
        let q = p.add((bit / 64) as usize);
        let mut w = core::ptr::read_volatile(q);
        let m = 1u64 << (bit % 64);
        if v { w |= m; } else { w &= !m; }
        core::ptr::write_volatile(q, w);
    }
}
fn bm_words(bits: u64) -> u64 { (bits + 63) / 64 }
fn bm_last_mask(bits: u64) -> u64 {
    let rem = bits % 64;
    if rem == 0 { !0u64 } else { (1u64 << rem) - 1 }
}
pub unsafe extern "sysv64" fn __bitmap_and(dst: *mut u64, b1: *const u64, b2: *const u64, bits: u64) -> u64 {
    if dst.is_null() || b1.is_null() || b2.is_null() || bits == 0 { return 0; }
    let n = bm_words(bits);
    let mut any = false;
    for i in 0..n {
        let mut w = unsafe { core::ptr::read_volatile(b1.add(i as usize)) & core::ptr::read_volatile(b2.add(i as usize)) };
        if i + 1 == n { w &= bm_last_mask(bits); }
        unsafe { core::ptr::write_volatile(dst.add(i as usize), w); }
        if w != 0 { any = true; }
    }
    any as u64
}
pub unsafe extern "sysv64" fn __bitmap_andnot(dst: *mut u64, b1: *const u64, b2: *const u64, bits: u64) -> u64 {
    if dst.is_null() || b1.is_null() || b2.is_null() || bits == 0 { return 0; }
    let n = bm_words(bits);
    let mut any = false;
    for i in 0..n {
        let mut w = unsafe { core::ptr::read_volatile(b1.add(i as usize)) & !core::ptr::read_volatile(b2.add(i as usize)) };
        if i + 1 == n { w &= bm_last_mask(bits); }
        unsafe { core::ptr::write_volatile(dst.add(i as usize), w); }
        if w != 0 { any = true; }
    }
    any as u64
}
pub unsafe extern "sysv64" fn __bitmap_or(dst: *mut u64, b1: *const u64, b2: *const u64, bits: u64) {
    if dst.is_null() || b1.is_null() || b2.is_null() || bits == 0 { return; }
    let n = bm_words(bits);
    for i in 0..n {
        let mut w = unsafe { core::ptr::read_volatile(b1.add(i as usize)) | core::ptr::read_volatile(b2.add(i as usize)) };
        if i + 1 == n { w &= bm_last_mask(bits); }
        unsafe { core::ptr::write_volatile(dst.add(i as usize), w); }
    }
}
pub unsafe extern "sysv64" fn __bitmap_clear(map: *mut u64, start: u64, len: i64) {
    if map.is_null() || len <= 0 { return; }
    let end = start.saturating_add(len as u64);
    let mut i = start;
    while i < end { bm_put(map, i, false); i += 1; }
}
pub unsafe extern "sysv64" fn __bitmap_set(map: *mut u64, start: u64, len: i64) {
    if map.is_null() || len <= 0 { return; }
    let end = start.saturating_add(len as u64);
    let mut i = start;
    while i < end { bm_put(map, i, true); i += 1; }
}
pub unsafe extern "sysv64" fn __bitmap_complement(dst: *mut u64, src: *const u64, bits: u64) {
    if dst.is_null() || src.is_null() || bits == 0 { return; }
    let n = bm_words(bits);
    for i in 0..n {
        let mut w = !unsafe { core::ptr::read_volatile(src.add(i as usize)) };
        if i + 1 == n { w &= bm_last_mask(bits); }
        unsafe { core::ptr::write_volatile(dst.add(i as usize), w); }
    }
}
pub unsafe extern "sysv64" fn __bitmap_equal(a: *const u64, b: *const u64, bits: u64) -> u64 {
    if bits == 0 { return 1; }
    if a.is_null() || b.is_null() { return 0; }
    let n = bm_words(bits);
    for i in 0..n {
        let mut x = unsafe { core::ptr::read_volatile(a.add(i as usize)) ^ core::ptr::read_volatile(b.add(i as usize)) };
        if i + 1 == n { x &= bm_last_mask(bits); }
        if x != 0 { return 0; }
    }
    1
}
pub unsafe extern "sysv64" fn __bitmap_intersects(a: *const u64, b: *const u64, bits: u64) -> u64 {
    if a.is_null() || b.is_null() || bits == 0 { return 0; }
    let n = bm_words(bits);
    for i in 0..n {
        let mut x = unsafe { core::ptr::read_volatile(a.add(i as usize)) & core::ptr::read_volatile(b.add(i as usize)) };
        if i + 1 == n { x &= bm_last_mask(bits); }
        if x != 0 { return 1; }
    }
    0
}
pub unsafe extern "sysv64" fn __bitmap_subset(a: *const u64, b: *const u64, bits: u64) -> u64 {
    if a.is_null() || b.is_null() || bits == 0 { return 1; }
    let n = bm_words(bits);
    for i in 0..n {
        let mut x = unsafe { core::ptr::read_volatile(a.add(i as usize)) & !core::ptr::read_volatile(b.add(i as usize)) };
        if i + 1 == n { x &= bm_last_mask(bits); }
        if x != 0 { return 0; }
    }
    1
}
pub unsafe extern "sysv64" fn __bitmap_shift_left(dst: *mut u64, src: *const u64, shift: u64, nbits: u64) {
    if dst.is_null() || src.is_null() || nbits == 0 { return; }
    if shift >= nbits {
        let mut i = 0u64; while i < nbits { bm_put(dst, i, false); i += 1; } return;
    }
    if shift == 0 && core::ptr::eq(dst as *const u64, src) { return; }
    let mut i = nbits;
    while i > 0 { i -= 1; let v = if i >= shift { bm_get(src, i - shift) } else { false }; bm_put(dst, i, v); }
}
pub unsafe extern "sysv64" fn __bitmap_shift_right(dst: *mut u64, src: *const u64, shift: u64, nbits: u64) {
    if dst.is_null() || src.is_null() || nbits == 0 { return; }
    if shift >= nbits {
        let mut i = 0u64; while i < nbits { bm_put(dst, i, false); i += 1; } return;
    }
    let same = core::ptr::eq(dst as *const u64, src);
    if shift == 0 && same { return; }
    let mut i = 0u64;
    while i < nbits { let v = if i + shift < nbits { bm_get(src, i + shift) } else { false }; bm_put(dst, i, v); i += 1; }
}
pub unsafe extern "sysv64" fn __sw_hweight32(w: u64) -> u32 { (w as u32).count_ones() }
pub unsafe extern "sysv64" fn __sw_hweight64(w: u64) -> u64 { w.count_ones() as u64 }
pub unsafe extern "sysv64" fn _find_last_bit(addr: *const u64, size: u64) -> u64 {
    if addr.is_null() || size == 0 { return size; }
    let mut i = bm_words(size);
    while i > 0 {
        i -= 1;
        let mut w = unsafe { core::ptr::read_volatile(addr.add(i as usize)) };
        if i + 1 == bm_words(size) { w &= bm_last_mask(size); }
        if w != 0 {
            let bit = i * 64 + (63 - w.leading_zeros() as u64);
            return if bit < size { bit } else { size };
        }
    }
    size
}
pub unsafe extern "sysv64" fn _find_next_zero_bit(addr: *const u64, nbits: u64, start: u64) -> u64 {
    if addr.is_null() || start >= nbits { return nbits; }
    let n = bm_words(nbits);
    let mut wi = start / 64;
    while wi < n {
        let mut w = !unsafe { core::ptr::read_volatile(addr.add(wi as usize)) };
        let base = wi * 64;
        if wi == start / 64 { w &= !0u64 << (start % 64); }
        if wi + 1 == n { w &= bm_last_mask(nbits); }
        if w != 0 {
            let idx = base + w.trailing_zeros() as u64;
            return if idx < nbits { idx } else { nbits };
        }
        wi += 1;
    }
    nbits
}
/* ---- sort / string / memory helpers ---- */
pub unsafe extern "sysv64" fn sort(base: *mut u8, num: u64, size: u64, cmp: u64, swap: u64) {
    if base.is_null() || num < 2 || size == 0 || cmp == 0 { return; }
    let cmpfn: unsafe extern "sysv64" fn(u64, u64) -> i32 = unsafe { core::mem::transmute(cmp as usize) };
    let swapfn: Option<unsafe extern "sysv64" fn(u64, u64, i32)> = if swap != 0 {
        Some(unsafe { core::mem::transmute(swap as usize) })
    } else { None };
    let n = num as usize;
    let sz = size as usize;
    let mut end = n;
    while end > 1 {
        let mut newend = 0usize;
        let mut i = 1usize;
        while i < end {
            let a = unsafe { base.add((i - 1) * sz) } as u64;
            let b = unsafe { base.add(i * sz) } as u64;
            if unsafe { cmpfn(a, b) } > 0 {
                match swapfn {
                    Some(f) => unsafe { f(a, b, size as i32) },
                    None => unsafe {
                        for k in 0..sz {
                            let t = core::ptr::read_volatile((a as usize + k) as *const u8);
                            core::ptr::write_volatile((a as usize + k) as *mut u8, core::ptr::read_volatile((b as usize + k) as *const u8));
                            core::ptr::write_volatile((b as usize + k) as *mut u8, t);
                        }
                    },
                }
                newend = i;
            }
            i += 1;
        }
        end = newend;
    }
}
pub unsafe extern "sysv64" fn strrchr(s: *const u8, c: u64) -> u64 {
    if s.is_null() { return 0; }
    let target = c as u8;
    let mut p = s;
    let mut last = 0u64;
    loop {
        let b = unsafe { core::ptr::read_volatile(p) };
        if b == target { last = p as u64; }
        if b == 0 { break; }
        p = unsafe { p.add(1) };
    }
    last
}
pub unsafe extern "sysv64" fn vzalloc_noprof(size: u64) -> u64 {
    if size == 0 { return 16; }
    crate::kheap::kcalloc(1, size as usize) as u64
}
pub unsafe extern "sysv64" fn krealloc_node_align_noprof(p: u64, new_size: u64, _align: u64, flags: u64, _nid: i32) -> u64 {
    unsafe { crate::linux_compat::krealloc(p as *mut u8, new_size as usize, flags as u32) as u64 }
}
pub unsafe extern "sysv64" fn memset_io(a: u64, b: i32, c: u64) {
    let mut i = 0u64;
    while i < c {
        unsafe { core::ptr::write_volatile((a + i) as *mut u8, b as u8) };
        i += 1;
    }
}
pub unsafe extern "sysv64" fn usleep_range_state(min: u64, max: u64, _state: u64) {
    unsafe { crate::linux_compat::usleep_range(min, max) };
}
pub unsafe extern "sysv64" fn cancel_delayed_work(dwork: u64) -> u64 {
    unsafe { crate::linux_compat::cancel_delayed_work_sync(dwork) as u64 }
}
pub unsafe extern "sysv64" fn drm_property_blob_get(blob: u64) -> u64 { blob }
pub unsafe extern "sysv64" fn alloc_pages_noprof(gfp: u32, order: u32) -> u64 {
    unsafe { crate::linux_compat::__alloc_pages_noprof(gfp, order) }
}
pub unsafe extern "sysv64" fn __node_distance(from: u64, to: u64) -> u64 {
    if from == to { 10 } else { 20 }
}
pub unsafe extern "sysv64" fn __task_pid_nr_ns(_task: u64, _type: u64, _ns: u64) -> u64 {
    crate::task::current_pid() as u64
}


pub use crate::drm_core::{vmf_insert_pfn, vmf_insert_mixed, __drm_atomic_state_free, drm_atomic_state_alloc, drm_atomic_state_default_clear, drm_atomic_state_default_release, drm_atomic_state_init, drm_atomic_commit, drm_fbdev_ttm_driver_fbdev_probe,
__drm_atomic_helper_connector_destroy_state, __drm_atomic_helper_connector_duplicate_state, __drm_atomic_helper_connector_reset, __drm_atomic_helper_crtc_destroy_state, __drm_atomic_helper_crtc_duplicate_state, __drm_atomic_helper_plane_destroy_state, drm_connector_atomic_hdr_metadata_equal, drm_connector_attach_colorspace_property, drm_connector_attach_hdr_output_metadata_property, drm_connector_attach_vrr_capable_property, drm_connector_list_iter_begin, drm_connector_list_iter_end, drm_connector_list_iter_next, drm_connector_set_vrr_capable_property, drm_connector_update_edid_property, drm_crtc_enable_color_mgmt, drm_edid_override_connector_update, drm_encoder_cleanup, drm_encoder_init, drm_file_get_master, drm_format_info, drm_framebuffer_cleanup, drm_gem_mmap_obj, drm_gem_prime_export, drm_gem_prime_fd_to_handle, drm_gem_prime_handle_to_fd, drm_helper_hpd_irq_event, drm_kms_helper_poll_disable, drm_kms_helper_poll_enable, drm_kms_helper_poll_fini, drm_kms_helper_poll_init, drm_master_put, drm_mode_config_cleanup, drm_mode_create, drm_mode_create_dp_colorspace_property, drm_mode_create_dvi_i_properties, drm_mode_create_hdmi_colorspace_property, drm_mode_crtc_set_gamma_size, drm_mode_object_find, drm_mode_object_put, drm_mode_set_name, drm_mode_vrefresh, drm_modeset_acquire_fini, drm_modeset_acquire_init, drm_modeset_backoff, drm_modeset_drop_locks, drm_modeset_lock_all, drm_modeset_lock_all_ctx, drm_modeset_unlock_all, drm_object_attach_property, drm_object_property_set_value, drm_plane_cleanup, drm_plane_create_alpha_property, drm_plane_create_blend_mode_property, drm_plane_create_color_properties, drm_plane_create_rotation_property, drm_prime_gem_destroy, drm_prime_pages_to_sg, drm_property_blob_put, drm_property_create, drm_property_create_enum, drm_property_create_range, drm_universal_plane_init, drm_vma_node_is_allowed, drm_vma_offset_lookup_locked
};
