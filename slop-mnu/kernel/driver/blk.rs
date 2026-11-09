//! Block backend facade: virtio-blk first (legacy QEMU profile), then
//! native NVMe (generic PC profile), then AHCI/SATA (generic PC alt).
//! Callers (ext2/ext4/device) use 512B sectors and never name a backend;
//! the first ready device wins so the QEMU regression profile behaves
//! exactly as before.
//!
//! A 4 KiB sector-group read-through cache sits in front of the backends.
//! All writes stay write-through to the device, so a slot's contents always
//! match the device for the same (device, group): the kernel never holds
//! dirty data, fsync needs no extra plumbing, and blocks freed and reused
//! by the filesystem cannot resurrect stale bytes. This mirrors Linux's
//! page cache role for the read side without introducing reclaim or
//! writeback complexity.
use crate::errno;
use crate::sync::IrqSpinLock;
use core::sync::atomic::{AtomicU64,Ordering};

pub fn ready() -> bool {
    crate::driver::virtio_blk::ready() || crate::driver::nvme::ready() || crate::driver::ahci::ready()
}

pub fn capacity() -> u64 {
    if crate::driver::virtio_blk::ready() {
        return crate::driver::virtio_blk::capacity();
    }
    if crate::driver::nvme::ready() {
        return crate::driver::nvme::capacity();
    }
    crate::driver::ahci::capacity()
}

const GROUP_SECS: u64 = 8;            // 4 KiB groups, matching mke2fs -b 4096
const GROUP_BYTES: u64 = GROUP_SECS * 512;
const NSLOTS: usize = 1024;          // 4 MiB of cache

#[repr(align(4096))]
struct Slot {
    valid: bool,
    group: u64,
    data: [u8; GROUP_BYTES as usize],
}
impl Slot {
    const fn empty() -> Self {
        Slot { valid: false, group: 0, data: [0; GROUP_BYTES as usize] }
    }
}

static mut CACHE: [Slot; NSLOTS] = [const { Slot::empty() }; NSLOTS];
static CACHE_LOCK: IrqSpinLock<()> = IrqSpinLock::new(());
static WRITE_GENERATION:AtomicU64=AtomicU64::new(1);

/// Changes after any device write so filesystem metadata caches can reject
/// snapshots that may have become stale.
pub fn write_generation()->u64{WRITE_GENERATION.load(Ordering::Acquire)}

fn slot_index(group: u64) -> usize {
    (group as usize) % NSLOTS
}

fn cache_hit(group: u64) -> Option<usize> {
    slot_lookup(group)
}

/// Reads one full 4 KiB group from the real device into `out`, zero-filling
/// the tail past end of device. Returns Err only when no bytes are valid.
fn device_read_group(group: u64, out: &mut [u8; GROUP_BYTES as usize]) -> Result<(), i64> {
    let dev_bytes = capacity().saturating_mul(512);
    let group_base = group * GROUP_BYTES;
    if group_base >= dev_bytes {
        return Err(errno::EINVAL);
    }
    let valid = core::cmp::min(GROUP_BYTES, dev_bytes - group_base) as usize;
    out.fill(0);
    if crate::driver::virtio_blk::ready() {
        let nsec = (valid as u64 + 511) / 512;
        let mut tmp = [0u8; GROUP_BYTES as usize];
        crate::driver::virtio_blk::read_sectors(group * GROUP_SECS, &mut tmp[..(nsec * 512) as usize])?;
        out[..valid].copy_from_slice(&tmp[..valid]);
        return Ok(());
    }
    let mut done = 0usize;
    while done < valid {
        read_sector_raw(group * GROUP_SECS + (done / 512) as u64, &mut out[done..done + 512])?;
        done += 512;
    }
    Ok(())
}

/* Safety: CACHE is only ever touched while CACHE_LOCK is held (IrqSpinLock
   disables interrupts too), so no two CPUs race the slots. The caller
   accesses single slots; indices are masked to NSLOTS. */
fn slot_lookup(group: u64) -> Option<usize> {
    let i = slot_index(group);
    // SAFETY: see above; read of a single slot under the lock.
    let s = unsafe { &CACHE[i] };
    if s.valid && s.group == group { Some(i) } else { None }
}

fn slot_fill(group: u64, data: &[u8; GROUP_BYTES as usize]) {
    let i = slot_index(group);
    // SAFETY: see above; write of a single slot under the lock.
    unsafe {
        CACHE[i].data.copy_from_slice(data);
        CACHE[i].group = group;
        CACHE[i].valid = true;
    }
}

fn slot_update(group: u64, goff: usize, bytes: &[u8]) {
    if let Some(i) = slot_lookup(group) {
        // SAFETY: see above; write of a single slot under the lock.
        unsafe {
            for (k, b) in bytes.iter().enumerate() {
                CACHE[i].data[goff + k] = *b;
            }
        }
    }
}

pub fn read_sector(sector: u64, dst: &mut [u8]) -> Result<(), i64> {
    if dst.len() % 512 != 0 {
        return Err(errno::EINVAL);
    }
    read_sectors(sector, dst)
}

pub fn read_sectors(sector: u64, dst: &mut [u8]) -> Result<(), i64> {
    if dst.is_empty() || dst.len() % 512 != 0 {
        return Err(errno::EINVAL);
    }
    let mut done = 0usize;
    while done < dst.len() {
        let abs = sector.checked_mul(512).and_then(|b| b.checked_add(done as u64)).ok_or(errno::EINVAL)?;
        let group = abs / GROUP_BYTES;
        let goff = (abs % GROUP_BYTES) as usize;
        let n = core::cmp::min(dst.len() - done, GROUP_BYTES as usize - goff);
        let hit = {
            let _g = CACHE_LOCK.lock();
            match cache_hit(group) {
                Some(i) => {
                    // SAFETY: see above; read of a single slot under the lock.
                    unsafe {
                        dst[done..done + n].copy_from_slice(&CACHE[i].data[goff..goff + n]);
                    }
                    crate::slop_stats::cache_hit();
                    true
                }
                None => false,
            }
        };
        if !hit {
            loop {
                let generation=write_generation();
                let mut data = [0u8; GROUP_BYTES as usize];
                device_read_group(group, &mut data)?;
                if write_generation()!=generation{continue}
                let _g = CACHE_LOCK.lock();
                if write_generation()!=generation{continue}
                slot_fill(group, &data);
                crate::slop_stats::cache_miss();
                dst[done..done + n].copy_from_slice(&data[goff..goff + n]);
                break;
            }
        }
        done += n;
    }
    Ok(())
}

pub fn write_sector(sector: u64, src: &[u8]) -> Result<(), i64> {
    if src.len() % 512 != 0 {
        return Err(errno::EINVAL);
    }
    write_sectors(sector, src)
}

pub fn write_sectors(sector: u64, src: &[u8]) -> Result<(), i64> {
    if src.is_empty() || src.len() % 512 != 0 {
        return Err(errno::EINVAL);
    }
    let dev_bytes = capacity().saturating_mul(512);
    /* Device write first (write-through), then the cache is refreshed so
       a later read sees the new bytes without another round trip. */
    let r = write_sectors_raw(sector, src);
    if r.is_err() {
        /* A multi-sector backend can have completed a prefix before error;
           discard every cached group rather than risk serving stale bytes. */
        let _g=CACHE_LOCK.lock();
        unsafe{let slots=core::ptr::addr_of_mut!(CACHE) as *mut Slot;for i in 0..NSLOTS{(*slots.add(i)).valid=false;}}
        WRITE_GENERATION.fetch_add(1,Ordering::AcqRel);
        crate::vfs::invalidate_path_cache();
        return r;
    }
    WRITE_GENERATION.fetch_add(1,Ordering::AcqRel);
    let mut done = 0usize;
    while done < src.len() {
        let abs = sector.checked_mul(512).and_then(|b| b.checked_add(done as u64)).ok_or(errno::EINVAL)?;
        let group = abs / GROUP_BYTES;
        let goff = (abs % GROUP_BYTES) as usize;
        let n = core::cmp::min(src.len() - done, GROUP_BYTES as usize - goff);
        /* Only cache the new bytes once the device holds them. Groups
           partially before/after the device range are not cached. */
        if (group * GROUP_BYTES) < dev_bytes {
            let _g = CACHE_LOCK.lock();
            if slot_lookup(group).is_some() {
                slot_update(group, goff, &src[done..done + n]);
            } else {
                /* Read the freshly written group back is wasteful; instead
                   reconstruct it from the surrounding write. If this write
                   covers the whole group, seed it directly; otherwise leave
                   the cache cold (next read refills from the device). */
                if goff == 0 && n == GROUP_BYTES as usize {
                    let mut data = [0u8; GROUP_BYTES as usize];
                    data.copy_from_slice(&src[done..done + n]);
                    slot_fill(group, &data);
                }
            }
        }
        done += n;
    }
    crate::vfs::invalidate_path_cache();
    Ok(())
}

fn read_sector_raw(sector: u64, dst: &mut [u8]) -> Result<(), i64> {
    if crate::driver::nvme::ready() {
        return crate::driver::nvme::read_sector(sector, dst);
    }
    if crate::driver::ahci::ready() {
        return crate::driver::ahci::read_sector(sector, dst);
    }
    Err(errno::ENODEV)
}

fn write_sectors_raw(sector: u64, src: &[u8]) -> Result<(), i64> {
    if crate::driver::virtio_blk::ready() {
        return crate::driver::virtio_blk::write_sectors(sector, src);
    }
    let mut done = 0usize;
    while done < src.len() {
        write_sector_raw(sector + (done / 512) as u64, &src[done..done + 512])?;
        done += 512;
    }
    Ok(())
}

fn write_sector_raw(sector: u64, src: &[u8]) -> Result<(), i64> {
    if crate::driver::nvme::ready() {
        return crate::driver::nvme::write_sector(sector, src);
    }
    if crate::driver::ahci::ready() {
        return crate::driver::ahci::write_sector(sector, src);
    }
    Err(errno::ENODEV)
}

/* Volatile-cache flush for durability (fsync path). All writes in this
   kernel are synchronous through to the device; flush pushes device caches
   to stable storage. Returns EIO if the active backend reports failure. */
pub fn flush() -> Result<(), i64> {
    if crate::driver::virtio_blk::ready() {
        return crate::driver::virtio_blk::flush();
    }
    if crate::driver::nvme::ready() {
        return crate::driver::nvme::flush();
    }
    if crate::driver::ahci::ready() {
        return crate::driver::ahci::flush();
    }
    Err(errno::ENODEV)
}
