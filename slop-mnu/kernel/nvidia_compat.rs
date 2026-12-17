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

stub_fn!(__drm_atomic_helper_connector_destroy_state, 0);
stub_fn!(__drm_atomic_helper_connector_duplicate_state, 0);
stub_fn!(__drm_atomic_helper_connector_reset, 0);
stub_fn!(__drm_atomic_helper_crtc_destroy_state, 0);
stub_fn!(__drm_atomic_helper_crtc_duplicate_state, 0);
stub_fn!(__drm_atomic_helper_plane_destroy_state, 0);
stub_fn!(__drm_atomic_state_free, 0);
stub_fn!(aperture_remove_conflicting_devices, 0);
stub_fn!(drm_atomic_add_affected_connectors, 0);
stub_fn!(drm_atomic_add_affected_planes, 0);
stub_fn!(drm_atomic_commit, 0);
stub_fn!(drm_atomic_get_connector_state, 0);
stub_fn!(drm_atomic_get_plane_state, 0);
stub_fn!(drm_atomic_helper_prepare_planes, 0);
stub_fn!(drm_atomic_helper_swap_state, 0);
stub_fn!(drm_atomic_helper_update_legacy_modeset_state, 0);
stub_fn!(drm_atomic_set_crtc_for_connector, 0);
stub_fn!(drm_atomic_set_crtc_for_plane, 0);
stub_fn!(drm_atomic_set_fb_for_plane, 0);
stub_fn!(drm_atomic_set_mode_prop_for_crtc, 0);
stub_fn!(drm_atomic_state_alloc, 0);
stub_fn!(drm_atomic_state_default_clear, 0);
stub_fn!(drm_atomic_state_default_release, 0);
stub_fn!(drm_atomic_state_init, 0);
stub_fn!(drm_connector_attach_colorspace_property, 0);
stub_fn!(drm_connector_attach_hdr_output_metadata_property, 0);
stub_fn!(drm_connector_attach_vrr_capable_property, 0);
stub_fn!(drm_connector_list_iter_begin, 0);
stub_fn!(drm_connector_list_iter_end, 0);
stub_fn!(drm_connector_list_iter_next, 0);
stub_fn!(drm_connector_set_vrr_capable_property, 0);
stub_fn!(drm_connector_update_edid_property, 0);
stub_fn!(drm_crtc_enable_color_mgmt, 0);
stub_fn!(drm_edid_override_connector_update, 0);
stub_fn!(drm_encoder_cleanup, 0);
stub_fn!(drm_encoder_init, 0);
stub_fn!(drm_fb_helper_set_suspend_unlocked, 0);
stub_fn!(drm_file_get_master, 0);
stub_fn!(drm_format_info, 0);
stub_fn!(drm_framebuffer_cleanup, 0);
stub_fn!(drm_gem_prime_export, 0);
stub_fn!(drm_helper_hpd_irq_event, 0);
stub_fn!(drm_kms_helper_poll_disable, 0);
stub_fn!(drm_kms_helper_poll_enable, 0);
stub_fn!(drm_kms_helper_poll_fini, 0);
stub_fn!(drm_kms_helper_poll_init, 0);
stub_fn!(drm_master_put, 0);
stub_fn!(drm_mode_config_cleanup, 0);
stub_fn!(drm_mode_create, 0);
stub_fn!(drm_mode_create_dp_colorspace_property, 0);
stub_fn!(drm_mode_create_dvi_i_properties, 0);
stub_fn!(drm_mode_create_hdmi_colorspace_property, 0);
stub_fn!(drm_mode_crtc_set_gamma_size, 0);
stub_fn!(drm_mode_object_find, 0);
stub_fn!(drm_mode_object_put, 0);
stub_fn!(drm_mode_set_name, 0);
stub_fn!(drm_mode_vrefresh, 0);
stub_fn!(drm_modeset_acquire_fini, 0);
stub_fn!(drm_modeset_acquire_init, 0);
stub_fn!(drm_modeset_backoff, 0);
stub_fn!(drm_modeset_drop_locks, 0);
stub_fn!(drm_modeset_lock_all, 0);
stub_fn!(drm_modeset_lock_all_ctx, 0);
stub_fn!(drm_modeset_unlock_all, 0);
stub_fn!(drm_object_attach_property, 0);
stub_fn!(drm_object_property_set_value, 0);
stub_fn!(drm_plane_cleanup, 0);
stub_fn!(drm_plane_create_alpha_property, 0);
stub_fn!(drm_plane_create_blend_mode_property, 0);
stub_fn!(drm_plane_create_color_properties, 0);
stub_fn!(drm_plane_create_rotation_property, 0);
stub_fn!(drm_prime_gem_destroy, 0);
stub_fn!(drm_prime_pages_to_sg, 0);
stub_fn!(drm_property_blob_put, 0);
stub_fn!(drm_property_create, 0);
stub_fn!(drm_property_create_enum, 0);
stub_fn!(drm_property_create_range, 0);
stub_fn!(drm_property_lookup_blob, 0);
stub_fn!(drm_universal_plane_init, 0);
stub_fn!(drm_vma_offset_lookup_locked, 0);
stub_fn!(idr_get_next, 0);
stub_fn!(vmf_insert_mixed, 0);
stub_fn!(vmf_insert_pfn, 0);
stub_fn!(drm_connector_atomic_hdr_metadata_equal, 1);
stub_fn!(drm_fbdev_ttm_driver_fbdev_probe, (-19i64) as u64);
stub_fn!(drm_gem_mmap_obj, (-19i64) as u64);
stub_fn!(drm_gem_prime_fd_to_handle, (-19i64) as u64);
stub_fn!(drm_gem_prime_handle_to_fd, (-19i64) as u64);
stub_fn!(drm_vma_node_is_allowed, 1);
stub_fn!(__folio_lock, 0);
stub_fn!(__mmdrop, 0);
stub_fn!(__sg_page_iter_dma_next, 0);
stub_fn!(__sg_page_iter_start, 0);
stub_fn!(bit_wait, 0);
stub_fn!(devm_memunmap_pages, 0);
stub_fn!(find_vma, 0);
stub_fn!(get_mem_cgroup_from_mm, 0);
stub_fn!(make_device_exclusive, 0);
pub unsafe extern "sysv64" fn downgrade_write(sem: u64) {
    unsafe { crate::linux_compat::downgrade_write(sem) }
}
stub_fn!(memremap_pages, (-38i64) as u64);
stub_fn!(memunmap_pages, 0);
stub_fn!(migrate_device_finalize, 0);
stub_fn!(migrate_device_pages, 0);
stub_fn!(migrate_vma_finalize, 0);
stub_fn!(migrate_vma_pages, 0);
stub_fn!(mmput, 0);
stub_fn!(mmu_interval_notifier_remove, 0);
stub_fn!(mmu_interval_read_begin, 0);
stub_fn!(mtree_load, 0);
stub_fn!(out_of_line_wait_on_bit_lock, 0);
stub_fn!(pci_device_is_present, 0);
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn proc_symlink(_name: *const u8, _parent: *mut u8, _target: *const u8) -> *mut u8 {
    crate::kheap::kzalloc(64)
}
stub_fn!(request_free_mem_region, (-38i64) as u64);
stub_fn!(set_cpus_allowed_ptr, 0);
stub_fn!(set_page_dirty, 0);
stub_fn!(unlock_page, 0);
stub_fn!(wake_up_bit, 0);
stub_fn!(zone_device_page_init, 0);
/* No real MMU-interval-notifier backend yet; UVM_INITIALIZE only needs
   registration to succeed. Pageable/HMM notifications remain unsupported. */
stub_fn!(__mmu_notifier_register, 0);
stub_fn!(get_user_pages_remote, (-95i64) as u64);
stub_fn!(handle_mm_fault, 2);
stub_fn!(hmm_range_fault, (-95i64) as u64);
stub_fn!(migrate_device_range, (-95i64) as u64);
stub_fn!(migrate_vma_setup, (-95i64) as u64);
stub_fn!(mmu_interval_notifier_insert, (-95i64) as u64);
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

