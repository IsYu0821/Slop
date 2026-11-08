//! Block backend facade: virtio-blk first (legacy QEMU profile), then
//! native NVMe (generic PC profile), then AHCI/SATA (generic PC alt).
//! Callers (ext2/ext4/device) use 512B sectors and never name a backend;
//! the first ready device wins so the QEMU regression profile behaves
//! exactly as before.
use crate::errno;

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

pub fn read_sector(sector: u64, dst: &mut [u8]) -> Result<(), i64> {
    if crate::driver::virtio_blk::ready() {
        return crate::driver::virtio_blk::read_sector(sector, dst);
    }
    if crate::driver::nvme::ready() {
        return crate::driver::nvme::read_sector(sector, dst);
    }
    if crate::driver::ahci::ready() {
        return crate::driver::ahci::read_sector(sector, dst);
    }
    Err(errno::ENODEV)
}

pub fn write_sector(sector: u64, src: &[u8]) -> Result<(), i64> {
    if crate::driver::virtio_blk::ready() {
        return crate::driver::virtio_blk::write_sector(sector, src);
    }
    if crate::driver::nvme::ready() {
        return crate::driver::nvme::write_sector(sector, src);
    }
    if crate::driver::ahci::ready() {
        return crate::driver::ahci::write_sector(sector, src);
    }
    Err(errno::ENODEV)
}

/* Bulk multi-sector I/O. virtio-blk serves these with one request; the
   NVMe/AHCI backends fall back to per-sector requests. */
pub fn read_sectors(sector: u64, dst: &mut [u8]) -> Result<(), i64> {
    if crate::driver::virtio_blk::ready() {
        return crate::driver::virtio_blk::read_sectors(sector, dst);
    }
    let mut done = 0usize;
    while done < dst.len() {
        read_sector(sector + (done / 512) as u64, &mut dst[done..done + 512])?;
        done += 512;
    }
    Ok(())
}
pub fn write_sectors(sector: u64, src: &[u8]) -> Result<(), i64> {
    if crate::driver::virtio_blk::ready() {
        return crate::driver::virtio_blk::write_sectors(sector, src);
    }
    let mut done = 0usize;
    while done < src.len() {
        write_sector(sector + (done / 512) as u64, &src[done..done + 512])?;
        done += 512;
    }
    Ok(())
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
