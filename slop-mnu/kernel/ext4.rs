//! Minimal ext4 filesystem on the first virtio-blk device.
//!
//! Shares the 0xEF53 superblock magic with ext2 but stores file data in
//! extent trees (`i_flags & EXTENTS`) instead of indirect block lists.
//! Supported writes use depth-0 and depth-1 extent trees without journaling.
//! Directories use the same `dir_entry_2` layout as ext2, and fast symlinks
//! keep their target inline in `i_block`.
use crate::{errno, vfs};
use crate::sync::SpinLock;
use core::sync::atomic::{AtomicBool, Ordering};
const EXT4_MAGIC: u16 = 0xEF53;
const INCOMPAT_FILETYPE:u32=0x0002;
const INCOMPAT_EXTENTS:u32=0x0040;
const INCOMPAT_OK:u32=INCOMPAT_FILETYPE|INCOMPAT_EXTENTS;
const COMPAT_OK:u32=0x0001|0x0004|0x0008|0x0010;
const RO_COMPAT_OK:u32=0x0001|0x0002|0x0020|0x0040;
fn supported_features(sb:&Super)->bool{
  sb.s_feature_incompat&INCOMPAT_EXTENTS!=0
   &&sb.s_feature_incompat&INCOMPAT_FILETYPE!=0
   &&sb.s_feature_incompat&!INCOMPAT_OK==0
  &&sb.s_feature_compat&!COMPAT_OK==0
  &&sb.s_feature_ro_compat&!RO_COMPAT_OK==0
  &&sb.s_log_block_size<=2
  &&sb.s_blocks_per_group!=0
  &&sb.s_inodes_per_group!=0
  &&sb.s_inode_size>=128&&sb.s_inode_size<=1024
}
/* Inode flags. */
const EXTENTS_FL: u32 = 0x0008_0000;
/* Extent tree magic. */
const EXT_MAGIC: u16 = 0xF30A;
/* vfs::Inode numbers for on-disk ext4 inodes (disjoint from ext2's 0x100000). */
pub const INO_BASE: u64 = 0x200000;
pub const INO_END: u64 = 0x300000;
pub fn is_ext4_ino(ino: u64) -> bool {
    ino >= INO_BASE && ino < INO_END
}
pub fn ready() -> bool {
    crate::driver::blk::ready()
}
fn read_bytes(off: u64, dst: &mut [u8]) -> Result<(), i64> {
    let cap = crate::driver::blk::capacity() * 512;
    if off as usize + dst.len() > cap as usize {
        return Err(errno::EINVAL);
    }
    let mut done = 0usize;
    while done < dst.len() {
        let cur = off + done as u64;
        let sec = (cur / 512) as u64;
        let soff = (cur % 512) as usize;
        /* Aligned runs go through the bulk path: one doorbell + one
           completion poll per up-to-64 KiB, not per sector. */
        if soff == 0 {
            let nsec = core::cmp::min((dst.len() - done) / 512, 128);
            if nsec > 0 {
                if crate::driver::blk::read_sectors(sec, &mut dst[done..done + nsec * 512]).is_err() {
                    return Err(errno::EIO);
                }
                done += nsec * 512;
                continue;
            }
        }
        let n = core::cmp::min(dst.len() - done, 512 - soff);
        let mut frame = [0u8; 512];
        if crate::driver::blk::read_sector(sec, &mut frame).is_err() {
            return Err(errno::EIO);
        }
        dst[done..done + n].copy_from_slice(&frame[soff..soff + n]);
        done += n;
    }
    Ok(())
}
fn read_block(block: u64, blksize: usize, buf: &mut [u8]) -> Result<(), i64> {
    if buf.len() < blksize {
        return Err(errno::EINVAL);
    }
    let off = block * blksize as u64;
    read_bytes(off, &mut buf[..blksize])
}
#[derive(Clone,Copy)]
#[repr(C)]
struct Super {
    s_inodes_count: u32,      // 0
    s_blocks_count_lo: u32,   // 4
    s_r_blocks_count_lo: u32, // 8
    s_free_blocks_count_lo: u32, // 12
    s_free_inodes_count: u32, // 16
    s_first_data_block: u32,  // 20
    s_log_block_size: u32,    // 24
    _r3: u32,                 // 28
    s_blocks_per_group: u32,  // 32
    _r4: u32,                 // 36
    s_inodes_per_group: u32,  // 40
    _r5: u32,                 // 44
    _r6: u32,                 // 48
    _mnt_count: u16,          // 52
    _max_mnt_count: u16,      // 54
    s_magic: u16,             // 56
    _r7: [u8; 30],            // 58..88
    s_inode_size: u16,        // 88
    _block_group_nr: u16,     // 90
    s_feature_compat: u32,    // 92
    s_feature_incompat: u32,  // 96
    s_feature_ro_compat: u32,
    s_uuid: [u8; 16],
    s_volume_name: [u8; 16],
    s_last_mounted: [u8; 64],
    s_algorithm_usage_bitmap: u32,
    s_prealloc_blocks: u8,
    s_prealloc_dir_blocks: u8,
    s_reserved_gdt_blocks: u16,
}
static SUPER_CACHE:SpinLock<Option<(u64,Super)>>=SpinLock::new(None);
pub fn superblock() -> Result<Super, i64> {
    let generation=crate::driver::blk::write_generation();
    if let Some((cached_generation,sb))=*SUPER_CACHE.lock(){
        if cached_generation==generation{return Ok(sb)}
    }
    let mut buf = [0u8; 1024];
    read_bytes(1024, &mut buf)?;
    let sb: Super = unsafe { core::ptr::read_unaligned(buf.as_ptr() as *const Super) };
    if sb.s_magic != EXT4_MAGIC || !supported_features(&sb) {
        return Err(errno::EINVAL);
    }
    validate_group_metadata(&sb)?;
    if crate::driver::blk::write_generation()==generation{*SUPER_CACHE.lock()=Some((generation,sb));}
    Ok(sb)
}
/// True when the attached image is an ext4 filesystem we can read:
/// same magic as ext2, extents present, 64bit absent.
pub fn probe() -> bool {
    if !ready() {
        return false;
    }
    superblock().is_ok()
}
fn block_size(sb: &Super) -> usize {
    1024usize << (sb.s_log_block_size as usize)
}
fn groups_count(sb: &Super) -> usize {
    (sb.s_blocks_count_lo as usize + sb.s_blocks_per_group as usize - 1)
        / sb.s_blocks_per_group as usize
}
fn group_desc_block(sb: &Super) -> u64 {
    if block_size(sb) == 1024 {
        2
    } else {
        1
    }
}
#[derive(Clone,Copy)]
#[repr(C)]
struct GroupDesc {
    bg_block_bitmap_lo: u32,
    bg_inode_bitmap_lo: u32,
    bg_inode_table_lo: u32,
    bg_free_blocks_count_lo: u16,
    bg_free_inodes_count_lo: u16,
    bg_used_dirs_count_lo: u16,
    bg_pad: u16,
    _r: [u8; 12],
}
fn read_group_desc(sb: &Super, g: usize) -> Result<GroupDesc, i64> {
    if g >= groups_count(sb) {
        return Err(errno::EINVAL);
    }
    let generation=crate::driver::blk::write_generation();
    let index=g%128;
    {
        let cache=GROUP_CACHE.lock();let e=cache[index];
        if e.valid&&e.generation==generation&&e.group==g{return Ok(e.desc)}
    }
    let bs = block_size(sb);
    let desc_per_block = bs / 32;
    if desc_per_block == 0 {
        return Err(errno::EINVAL);
    }
    let mut buf = [0u8; 4096];
    let desc_block = group_desc_block(sb) + (g / desc_per_block) as u64;
    read_block(desc_block, bs, &mut buf)?;
    let off = (g % desc_per_block) * 32;
    if off + core::mem::size_of::<GroupDesc>() > bs {
        return Err(errno::EINVAL);
    }
    let gd: GroupDesc = unsafe { core::ptr::read_unaligned(buf[off..].as_ptr() as *const GroupDesc) };
    if crate::driver::blk::write_generation()==generation{
        GROUP_CACHE.lock()[index]=GroupDescCache{valid:true,generation,group:g,desc:gd};
    }
    Ok(gd)
}
#[derive(Clone,Copy,PartialEq,Eq)]
#[repr(C)]
struct Inode {
    i_mode: u16,
    i_uid: u16,
    i_size_lo: u32,
    i_atime: u32,
    i_ctime: u32,
    i_mtime: u32,
    i_dtime: u32,
    i_gid: u16,
    i_links_count: u16,
    i_blocks_lo: u32,
    i_flags: u32,
    i_osd1: u32,
    i_block: [u32; 15],
    i_generation: u32,
    i_file_acl_lo: u32,
    i_size_high: u32,
    i_obso_faddr: u32,
    i_osd2: [u8; 12],
}
#[derive(Clone,Copy)]
struct GroupDescCache{valid:bool,generation:u64,group:usize,desc:GroupDesc}
const EMPTY_GROUP_DESC:GroupDesc=GroupDesc{bg_block_bitmap_lo:0,bg_inode_bitmap_lo:0,bg_inode_table_lo:0,bg_free_blocks_count_lo:0,bg_free_inodes_count_lo:0,bg_used_dirs_count_lo:0,bg_pad:0,_r:[0;12]};
const EMPTY_GROUP_CACHE:GroupDescCache=GroupDescCache{valid:false,generation:0,group:0,desc:EMPTY_GROUP_DESC};
static GROUP_CACHE:SpinLock<[GroupDescCache;128]>=SpinLock::new([EMPTY_GROUP_CACHE;128]);

#[derive(Clone,Copy)]
struct InodeCacheEntry{valid:bool,generation:u64,inum:u32,inode:Inode}
const EMPTY_INODE:Inode=Inode{i_mode:0,i_uid:0,i_size_lo:0,i_atime:0,i_ctime:0,i_mtime:0,i_dtime:0,i_gid:0,i_links_count:0,i_blocks_lo:0,i_flags:0,i_osd1:0,i_block:[0;15],i_generation:0,i_file_acl_lo:0,i_size_high:0,i_obso_faddr:0,i_osd2:[0;12]};
const EMPTY_INODE_CACHE:InodeCacheEntry=InodeCacheEntry{valid:false,generation:0,inum:0,inode:EMPTY_INODE};
static INODE_CACHE:SpinLock<[InodeCacheEntry;1024]>=SpinLock::new([EMPTY_INODE_CACHE;1024]);

fn read_inode(sb: &Super, inum: u32) -> Result<Inode, i64> {
    let generation=crate::driver::blk::write_generation();
    let index=(inum as usize)%1024;
    {
        let cache=INODE_CACHE.lock();let e=cache[index];
        if e.valid&&e.generation==generation&&e.inum==inum{return Ok(e.inode)}
    }
    let inode=read_inode_uncached(sb,inum)?;
    if crate::driver::blk::write_generation()==generation{
        INODE_CACHE.lock()[index]=InodeCacheEntry{valid:true,generation,inum,inode};
    }
    Ok(inode)
}

fn read_inode_uncached(sb: &Super, inum: u32) -> Result<Inode, i64> {
    if inum == 0 {
        return Err(errno::EINVAL);
    }
    let g = ((inum - 1) as usize) / sb.s_inodes_per_group as usize;
    let idx = (inum - 1) as usize % sb.s_inodes_per_group as usize;
    let gd = read_group_desc(sb, g)?;
    let bs = block_size(sb);
    let inode_size = sb.s_inode_size as usize;
    if inode_size < 128 || inode_size > 1024 {
        return Err(errno::EINVAL);
    }
    let table_block = gd.bg_inode_table_lo as u64;
    let byte_off = idx * inode_size;
    let block = table_block + (byte_off / bs) as u64;
    let off = byte_off % bs;
    let mut buf = [0u8; 4096];
    read_block(block, bs, &mut buf)?;
    if off + 128 > bs {
        return Err(errno::EINVAL);
    }
    let inode: Inode = unsafe { core::ptr::read_unaligned(buf[off..].as_ptr() as *const Inode) };
    Ok(inode)
}
fn inode_len(inode: &Inode) -> u64 {
    (inode.i_size_lo as u64) | ((inode.i_size_high as u64) << 32)
}
fn inode_uid(inode:&Inode)->u32{
 let hi=u16::from_le_bytes([inode.i_osd2[4],inode.i_osd2[5]]) as u32;
 (inode.i_uid as u32)|(hi<<16)
}
fn inode_gid(inode:&Inode)->u32{
 let hi=u16::from_le_bytes([inode.i_osd2[6],inode.i_osd2[7]]) as u32;
 (inode.i_gid as u32)|(hi<<16)
}
fn set_inode_owner(inode:&mut Inode,uid:Option<u32>,gid:Option<u32>){
 if let Some(v)=uid{
  inode.i_uid=v as u16;
  inode.i_osd2[4..6].copy_from_slice(&((v>>16)as u16).to_le_bytes());
 }
 if let Some(v)=gid{
  inode.i_gid=v as u16;
  inode.i_osd2[6..8].copy_from_slice(&((v>>16)as u16).to_le_bytes());
 }
}
pub fn allocated_blocks(inum:u32)->Option<u64>{
 let sb=superblock().ok()?;let inode=read_inode(&sb,inum).ok()?;
 let hi=u16::from_le_bytes([inode.i_osd2[0],inode.i_osd2[1]]) as u64;
 Some((inode.i_blocks_lo as u64)|(hi<<32))
}
pub fn chmod(inum:u32,mode:u32)->Result<(),i64>{let _mutation=MUTATION_LOCK.lock();chmod_locked(inum,mode)}
pub fn chmod_locked(inum:u32,mode:u32)->Result<(),i64>{
   if poisoned(){return Err(errno::EIO)}
   if !ready(){return Err(errno::ENODEV)}
  let sb=superblock()?;let mut inode=read_inode(&sb,inum)?;
  let ft=inode.i_mode&0o170000;
  if ft!=0o100000&&ft!=0o040000{return Err(errno::EINVAL)}
  inode.i_mode=ft|(mode&0o7777)as u16;
  inode.i_ctime=(crate::time::realtime_ns()/1_000_000_000)as u32;
  poison_after_mutation(write_inode(&sb,inum,&inode))
}
pub fn chown(inum:u32,uid:Option<u32>,gid:Option<u32>)->Result<(),i64>{let _mutation=MUTATION_LOCK.lock();chown_locked(inum,uid,gid)}
pub fn chown_locked(inum:u32,uid:Option<u32>,gid:Option<u32>)->Result<(),i64>{
   if poisoned(){return Err(errno::EIO)}
   if !ready(){return Err(errno::ENODEV)}
  if uid.is_none()&&gid.is_none(){return Ok(())}
  let sb=superblock()?;let mut inode=read_inode(&sb,inum)?;
  set_inode_owner(&mut inode,uid,gid);
  inode.i_ctime=(crate::time::realtime_ns()/1_000_000_000)as u32;
  poison_after_mutation(write_inode(&sb,inum,&inode))
}
fn is_extents(inode: &Inode) -> bool {
    (inode.i_flags & EXTENTS_FL) != 0
}
#[repr(C)]
#[derive(Clone, Copy)]
struct ExtentHeader {
    eh_magic: u16,
    eh_entries: u16,
    eh_max: u16,
    eh_depth: u16,
    eh_generation: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct ExtentIdx {
    ei_block: u32,
    ei_leaf_lo: u32,
    ei_leaf_hi: u16,
    ei_unused: u16,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Extent {
    ee_block: u32,
    ee_len: u16,
    ee_start_hi: u16,
    ee_start_lo: u32,
}
fn extent_actual_len(e: &Extent) -> Result<u32, i64> {
    match e.ee_len {
        0 => Err(errno::EINVAL),
        0x8000 => Ok(32768),
        0x8001..=0xffff => Ok(e.ee_len as u32 - 0x8000),
        _ => Ok(e.ee_len as u32),
    }
}
fn extent_is_unwritten(e: &Extent) -> bool {
    e.ee_len > 0x8000
}
fn extent_start(e: &Extent) -> u64 {
    ((e.ee_start_hi as u64) << 32) | e.ee_start_lo as u64
}
fn extent_logical_end(e: &Extent) -> Result<u64, i64> {
    let end=(e.ee_block as u64).checked_add(extent_actual_len(e)? as u64).ok_or(errno::EINVAL)?;
    if end>1u64<<32{return Err(errno::EINVAL)}
    Ok(end)
}
fn extent_idx_block(x: &ExtentIdx) -> u64 {
    ((x.ei_leaf_hi as u64) << 32) | x.ei_leaf_lo as u64
}
fn read_extent_header(bytes: &[u8]) -> Result<ExtentHeader, i64> {
    if bytes.len() < 12 {
        return Err(errno::EINVAL);
    }
    Ok(ExtentHeader {
        eh_magic: u16::from_le_bytes(bytes[0..2].try_into().unwrap()),
        eh_entries: u16::from_le_bytes(bytes[2..4].try_into().unwrap()),
        eh_max: u16::from_le_bytes(bytes[4..6].try_into().unwrap()),
        eh_depth: u16::from_le_bytes(bytes[6..8].try_into().unwrap()),
        eh_generation: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
    })
}
fn read_extent(bytes: &[u8]) -> Extent {
    Extent {
        ee_block: u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
        ee_len: u16::from_le_bytes(bytes[4..6].try_into().unwrap()),
        ee_start_hi: u16::from_le_bytes(bytes[6..8].try_into().unwrap()),
        ee_start_lo: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
    }
}
fn read_extent_idx(bytes: &[u8]) -> ExtentIdx {
    ExtentIdx {
        ei_block: u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
        ei_leaf_lo: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
        ei_leaf_hi: u16::from_le_bytes(bytes[8..10].try_into().unwrap()),
        ei_unused: u16::from_le_bytes(bytes[10..12].try_into().unwrap()),
    }
}
fn write_extent(bytes: &mut [u8], e: Extent) {
    bytes[0..4].copy_from_slice(&e.ee_block.to_le_bytes());
    bytes[4..6].copy_from_slice(&e.ee_len.to_le_bytes());
    bytes[6..8].copy_from_slice(&e.ee_start_hi.to_le_bytes());
    bytes[8..12].copy_from_slice(&e.ee_start_lo.to_le_bytes());
}
fn write_extent_idx(bytes: &mut [u8], x: ExtentIdx) {
    bytes[0..4].copy_from_slice(&x.ei_block.to_le_bytes());
    bytes[4..8].copy_from_slice(&x.ei_leaf_lo.to_le_bytes());
    bytes[8..10].copy_from_slice(&x.ei_leaf_hi.to_le_bytes());
    bytes[10..12].copy_from_slice(&x.ei_unused.to_le_bytes());
}
fn inode_extent_bytes(inode: &Inode) -> [u8; 60] {
    let mut bytes = [0u8; 60];
    for (i, word) in inode.i_block.iter().enumerate() {
        bytes[i * 4..i * 4 + 4].copy_from_slice(&word.to_ne_bytes());
    }
    bytes
}
fn set_inode_extent_bytes(inode: &mut Inode, bytes: &[u8; 60]) {
    for (i, word) in inode.i_block.iter_mut().enumerate() {
        *word = u32::from_ne_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
    }
}
fn validate_physical_block(sb: &Super, block: u64) -> Result<(), i64> {
    if block == 0 || block >= sb.s_blocks_count_lo as u64 {
        return Err(errno::EINVAL);
    }
    Ok(())
}
fn validate_physical_range(sb: &Super, start: u64, len: u32) -> Result<(), i64> {
    if len == 0 {
        return Err(errno::EINVAL);
    }
    validate_physical_block(sb, start)?;
    let end = start.checked_add(len as u64).ok_or(errno::EINVAL)?;
    if end > sb.s_blocks_count_lo as u64 {
        return Err(errno::EINVAL);
    }
    Ok(())
}
fn group_has_superblock(sb: &Super, group: usize) -> bool {
    if group == 0 {
        return true;
    }
    if sb.s_feature_ro_compat & 1 == 0 {
        return true;
    }
    group == 1 || group % 3 == 0 || group % 5 == 0 || group % 7 == 0
}
fn group_desc_blocks(sb: &Super) -> usize {
    let bs = block_size(sb);
    if bs < 32 {
        return 0;
    }
    groups_count(sb).div_ceil(bs / 32)
}
fn inode_table_blocks(sb: &Super) -> u64 {
    let bs = block_size(sb) as u64;
    if bs == 0 {
        return 0;
    }
    (sb.s_inodes_per_group as u64)
        .saturating_mul(sb.s_inode_size as u64)
        .div_ceil(bs)
}
fn validate_group_metadata(sb:&Super)->Result<(),i64>{
    let bs=block_size(sb);let desc_len=group_desc_blocks(sb)as u64;let table_len=inode_table_blocks(sb);
    let bpg=sb.s_blocks_per_group as u64;let total=sb.s_blocks_count_lo as u64;
    if bs==0||bpg==0||table_len==0||desc_len==0{return Err(errno::EINVAL)}
    validate_physical_range(sb,group_desc_block(sb),desc_len as u32)?;
    let overlaps=|block:u64,count:u64,start:u64,len:u64|count!=0&&block<start.saturating_add(len)&&start<block.saturating_add(count);
    for g in 0..groups_count(sb){
        let gd=read_group_desc(sb,g)?;let base=g as u64*bpg;
        validate_physical_range(sb,gd.bg_block_bitmap_lo as u64,1)?;
        validate_physical_range(sb,gd.bg_inode_bitmap_lo as u64,1)?;
        validate_physical_range(sb,gd.bg_inode_table_lo as u64,table_len as u32)?;
        let ranges=[(gd.bg_block_bitmap_lo as u64,1u64),(gd.bg_inode_bitmap_lo as u64,1),(gd.bg_inode_table_lo as u64,table_len)];
        for i in 0..ranges.len(){for j in i+1..ranges.len(){if overlaps(ranges[i].0,ranges[i].1,ranges[j].0,ranges[j].1){return Err(errno::EINVAL)}}}
        if group_has_superblock(sb,g){
            let (super_block,desc_start)=if bs==1024{(base+1,base+2)}else{(base,base+1)};
            let metadata_len=desc_len.checked_add(sb.s_reserved_gdt_blocks as u64).ok_or(errno::EINVAL)?;
            for (block,count) in ranges{if overlaps(block,count,super_block,1)||overlaps(block,count,desc_start,metadata_len){return Err(errno::EINVAL)}}
            if super_block>=total||desc_start.checked_add(metadata_len).map_or(true,|end|end>total){return Err(errno::EINVAL)}
        }
    }
    Ok(())
}
fn is_fs_metadata_block(sb: &Super, block: u64) -> Result<bool, i64> {
    match validate_data_range(sb,block,1){Ok(())=>Ok(false),Err(errno::EINVAL)=>Ok(true),Err(e)=>Err(e)}
}
fn validate_data_range(sb: &Super, start: u64, len: u32) -> Result<(), i64> {
    validate_physical_range(sb, start, len)?;
    let end = start + len as u64;
    if start == 0 {
        return Err(errno::EINVAL);
    }
    let blocks_per_group = sb.s_blocks_per_group as u64;
    if blocks_per_group == 0 {
        return Err(errno::EINVAL);
    }
    let first_group = (start / blocks_per_group) as usize;
    let last_group = ((end - 1) / blocks_per_group) as usize;
    let desc_len = group_desc_blocks(sb) as u64;
    let table_len = inode_table_blocks(sb);
    let overlaps = |block: u64, count: u64| count != 0 && block < end && start < block.saturating_add(count);
    for group in first_group..=last_group {
        if group_has_superblock(sb, group) {
            let group_start = group as u64 * blocks_per_group;
            let (super_block, desc_start) = if block_size(sb) == 1024 {
                (group_start + 1, group_start + 2)
            } else {
                (group_start, group_start + 1)
            };
            let metadata_len=desc_len.checked_add(sb.s_reserved_gdt_blocks as u64).ok_or(errno::EINVAL)?;
            if overlaps(super_block, 1) || overlaps(desc_start, metadata_len) {
                return Err(errno::EINVAL);
            }
        }
        let gd = read_group_desc(sb, group)?;
        if overlaps(gd.bg_block_bitmap_lo as u64, 1)
            || overlaps(gd.bg_inode_bitmap_lo as u64, 1)
            || overlaps(gd.bg_inode_table_lo as u64, table_len)
        {
            return Err(errno::EINVAL);
        }
    }
    Ok(())
}
fn validate_extent_node(
    sb: &Super,
    node: &[u8],
    expected_depth: u16,
    is_root: bool,
) -> Result<ExtentHeader, i64> {
    let _ = sb;
    if node.len() < 12 {
        return Err(errno::EINVAL);
    }
    let h = read_extent_header(node)?;
    if h.eh_magic != EXT_MAGIC || h.eh_depth != expected_depth {
        return Err(errno::EINVAL);
    }
    let capacity = (node.len() - 12) / 12;
    let max_capacity = if is_root { core::cmp::min(capacity, 4) } else { capacity };
    if is_root && h.eh_max != 4 {
        return Err(errno::EINVAL);
    }
    if h.eh_entries > h.eh_max || h.eh_max as usize > max_capacity || h.eh_max == 0 {
        return Err(errno::EINVAL);
    }
    let used = (h.eh_entries as usize)
        .checked_mul(12)
        .and_then(|n| n.checked_add(12))
        .ok_or(errno::EINVAL)?;
    if used > node.len() {
        return Err(errno::EINVAL);
    }
    Ok(h)
}
fn physical_range_contains(start: u64, len: u32, block: u64) -> bool {
    block >= start && block - start < len as u64
}
fn physical_ranges_overlap(a: u64, alen: u32, b: u64, blen: u32) -> bool {
    a < b + blen as u64 && b < a + alen as u64
}
fn validate_extent_entries(
    sb: &Super,
    node: &[u8],
    h: &ExtentHeader,
    reject_unwritten: bool,
) -> Result<Option<u64>, i64> {
    let mut previous_end = None;
    for i in 0..h.eh_entries as usize {
        let off = 12 + i * 12;
        let e = read_extent(&node[off..off + 12]);
        let len = extent_actual_len(&e)?;
        if reject_unwritten && extent_is_unwritten(&e) {
            return Err(errno::EOPNOTSUPP);
        }
        let start = extent_start(&e);
        validate_data_range(sb, start, len)?;
        let end = extent_logical_end(&e)?;
        if let Some(previous) = previous_end {
            if previous > e.ee_block as u64 {
                return Err(errno::EINVAL);
            }
        }
        for j in 0..i {
            let prior = read_extent(&node[12 + j * 12..24 + j * 12]);
            if physical_ranges_overlap(start, len, extent_start(&prior), extent_actual_len(&prior)?) {
                return Err(errno::EINVAL);
            }
        }
        previous_end = Some(end);
    }
    Ok(previous_end)
}
fn validate_depth1_tree(sb: &Super, inode: &Inode, reject_unwritten: bool) -> Result<(), i64> {
    let root = inode_extent_bytes(inode);
    let h = validate_extent_node(sb, &root, 1, true)?;
    if sb.s_log_block_size > 2 {
        return Err(errno::EINVAL);
    }
    let bs = block_size(sb);
    if bs < 12 || bs > 4096 {
        return Err(errno::EINVAL);
    }
    let mut previous_key = None;
    let mut previous_end = None;
    for i in 0..h.eh_entries as usize {
        let off = 12 + i * 12;
        let idx = read_extent_idx(&root[off..off + 12]);
        if let Some(previous) = previous_key {
            if previous >= idx.ei_block {
                return Err(errno::EINVAL);
            }
        }
        previous_key = Some(idx.ei_block);
        let leaf_block = extent_idx_block(&idx);
        validate_data_range(sb, leaf_block, 1)?;
        let mut leaf = [0u8; 4096];
        read_block(leaf_block, bs, &mut leaf)?;
        let leaf = &leaf[..bs];
        let lh = validate_extent_node(sb, leaf, 0, false)?;
        if reject_unwritten && lh.eh_entries == 0 {
            return Err(errno::EINVAL);
        }
        if lh.eh_entries > 0 {
            let first = read_extent(&leaf[12..24]);
            if first.ee_block != idx.ei_block {
                return Err(errno::EINVAL);
            }
            if let Some(previous) = previous_end {
                if previous > first.ee_block as u64 {
                    return Err(errno::EINVAL);
                }
            }
            previous_end = validate_extent_entries(sb, leaf, &lh, reject_unwritten)?;
            for j in 0..lh.eh_entries as usize {
                let e = read_extent(&leaf[12 + j * 12..24 + j * 12]);
                if physical_range_contains(extent_start(&e), extent_actual_len(&e)?, leaf_block) {
                    return Err(errno::EINVAL);
                }
            }
        }
    }
    for i in 0..h.eh_entries as usize {
        let idx = read_extent_idx(&root[12 + i * 12..24 + i * 12]);
        let leaf_block = extent_idx_block(&idx);
        let mut leaf = [0u8; 4096];
        read_block(leaf_block, bs, &mut leaf)?;
        let lh = validate_extent_node(sb, &leaf[..bs], 0, false)?;
        for prior in 0..i {
            let prior_idx = read_extent_idx(&root[12 + prior * 12..24 + prior * 12]);
            let prior_block = extent_idx_block(&prior_idx);
            if leaf_block == prior_block {
                return Err(errno::EINVAL);
            }
            let mut prior_leaf = [0u8; 4096];
            read_block(prior_block, bs, &mut prior_leaf)?;
            let prior_h = validate_extent_node(sb, &prior_leaf[..bs], 0, false)?;
            for j in 0..lh.eh_entries as usize {
                let e = read_extent(&leaf[12 + j * 12..24 + j * 12]);
                let start = extent_start(&e);
                let len = extent_actual_len(&e)?;
                if physical_range_contains(start, len, prior_block) {
                    return Err(errno::EINVAL);
                }
                for k in 0..prior_h.eh_entries as usize {
                    let p = read_extent(&prior_leaf[12 + k * 12..24 + k * 12]);
                    if physical_ranges_overlap(start, len, extent_start(&p), extent_actual_len(&p)?) {
                        return Err(errno::EINVAL);
                    }
                }
            }
            for k in 0..prior_h.eh_entries as usize {
                let p = read_extent(&prior_leaf[12 + k * 12..24 + k * 12]);
                if physical_range_contains(extent_start(&p), extent_actual_len(&p)?, leaf_block) {
                    return Err(errno::EINVAL);
                }
            }
        }
    }
    Ok(())
}
fn validate_tree(sb: &Super, inode: &Inode, reject_unwritten: bool) -> Result<ExtentHeader, i64> {
    let root = inode_extent_bytes(inode);
    let raw = read_extent_header(&root)?;
    let h = validate_extent_node(sb, &root, raw.eh_depth, true)?;
    match h.eh_depth {
        0 => {
            validate_extent_entries(sb, &root, &h, reject_unwritten)?;
        },
        1 => validate_depth1_tree(sb, inode, reject_unwritten)?,
        _ => return Err(errno::ENOSPC),
    }
    Ok(h)
}
fn validate_mutable_tree(sb: &Super, inode: &Inode) -> Result<ExtentHeader, i64> {
    validate_tree(sb, inode, true)
}
fn validate_allocated_block_disjoint(sb: &Super, inode: &Inode, block: u64) -> Result<(), i64> {
    validate_data_range(sb, block, 1)?;
    let root = inode_extent_bytes(inode);
    let raw = read_extent_header(&root)?;
    let h = validate_extent_node(sb, &root, raw.eh_depth, true)?;
    if h.eh_depth == 0 {
        for i in 0..h.eh_entries as usize {
            let e = read_extent(&root[12 + i * 12..24 + i * 12]);
            if physical_range_contains(extent_start(&e), extent_actual_len(&e)?, block) {
                return Err(errno::EINVAL);
            }
        }
    } else if h.eh_depth == 1 {
        let bs = block_size(sb);
        for i in 0..h.eh_entries as usize {
            let idx = read_extent_idx(&root[12 + i * 12..24 + i * 12]);
            let leaf_block = extent_idx_block(&idx);
            validate_data_range(sb, leaf_block, 1)?;
            if leaf_block == block {
                return Err(errno::EINVAL);
            }
            let mut leaf = [0u8; 4096];
            read_block(leaf_block, bs, &mut leaf)?;
            let lh = validate_extent_node(sb, &leaf[..bs], 0, false)?;
            for j in 0..lh.eh_entries as usize {
                let e = read_extent(&leaf[12 + j * 12..24 + j * 12]);
                if physical_range_contains(extent_start(&e), extent_actual_len(&e)?, block) {
                    return Err(errno::EINVAL);
                }
            }
        }
    } else {
        return Err(errno::ENOSPC);
    }
    Ok(())
}
/// Maps a file logical block to a filesystem physical block through the
/// extent tree rooted at `node` (the inode's `i_block` for depth 0, or a
/// full filesystem block for deeper levels). Returns 0 for holes.
fn extent_lookup(
    sb: &Super,
    node: &[u8],
    lb: u32,
    expected_depth: u16,
) -> Result<u64, i64> {
    if expected_depth > 8 {
        return Err(errno::EINVAL);
    }
    let h = validate_extent_node(sb, node, expected_depth, node.len() == 60)?;
    if h.eh_depth == 0 {
        for i in 0..h.eh_entries as usize {
            let off = 12 + i * 12;
            let e = read_extent(&node[off..off + 12]);
            let len = extent_actual_len(&e)?;
            validate_data_range(sb, extent_start(&e), len)?;
            let end = extent_logical_end(&e)?;
            if lb as u64 >= e.ee_block as u64 && (lb as u64) < end {
                if extent_is_unwritten(&e) {
                    return Ok(0);
                }
                return Ok(extent_start(&e) + (lb - e.ee_block) as u64);
            }
        }
        return Ok(0);
    }
    if sb.s_log_block_size > 2 {
        return Err(errno::EINVAL);
    }
    let bs = block_size(sb);
    let mut previous_key = None;
    for i in 0..h.eh_entries as usize {
        let off = 12 + i * 12;
        let x = read_extent_idx(&node[off..off + 12]);
        if let Some(previous) = previous_key {
            if previous >= x.ei_block {
                return Err(errno::EINVAL);
            }
        }
        previous_key = Some(x.ei_block);
        let next_is_last = i + 1 == h.eh_entries as usize;
        let next_key = if next_is_last {
            None
        } else {
            Some(read_extent_idx(&node[off + 12..off + 24]).ei_block)
        };
        if lb >= x.ei_block && next_key.is_none_or(|next| lb < next) {
            let leaf_block = extent_idx_block(&x);
            validate_data_range(sb, leaf_block, 1)?;
            let mut buf = [0u8; 4096];
            read_block(leaf_block, bs, &mut buf)?;
            return extent_lookup(sb, &buf[..bs], lb, expected_depth - 1);
        }
    }
    Ok(0)
}
fn read_file_block(sb: &Super, inode: &Inode, block_index: u32) -> Result<u64, i64> {
    if !is_extents(inode) {
        return Err(errno::EINVAL);
    }
    let root = inode_extent_bytes(inode);
    let h = read_extent_header(&root)?;
    extent_lookup(sb, &root, block_index, h.eh_depth)
}
fn make_vfs_inode_with_nlink(path: &str, inum: u32, inode: &Inode, sb: &Super, nlink:u32) -> vfs::Inode {
    let _ = sb;
    let mode = inode.i_mode as u32;
    let size = inode_len(inode);
    let mut name = [0u8; 127 + 1];
    let b = path.as_bytes();
    let nl = b.len().min(127);
    name[..nl].copy_from_slice(&b[..nl]);
    vfs::Inode {
        ino: (inum as u64) + INO_BASE,
        mode: if mode & 0o170000 == 0 {
            vfs::S_IFREG | (mode & 0o777)
        } else {
            mode
        },
        uid: inode_uid(inode),
        gid: inode_gid(inode),
        size,
        capacity: size,
        indirect: 0,
        dindirect: 0,
        data: core::ptr::null_mut(),
        rdev: inum as u64,
        pages: [0; 8],
        npages: 0,
        name,
        name_len: nl,
        atime_ns:(inode.i_atime as i64)*1_000_000_000,
        mtime_ns:(inode.i_mtime as i64)*1_000_000_000,
        ctime_ns:(inode.i_ctime as i64)*1_000_000_000,
        nlink,
    }
}
fn make_vfs_inode(path: &str, inum: u32, inode: &Inode, sb: &Super) -> vfs::Inode {
    make_vfs_inode_with_nlink(path,inum,inode,sb,inode.i_links_count as u32)
}
/* Resolve an already-open file by on-disk inode number (for page faults and
   other ino-keyed paths that cannot re-walk a pathname). The returned inode
   carries no name; callers must not rely on it. None on any error. */
pub fn stat_ino(inum: u32) -> Option<vfs::Inode> {
    if !ready() {
        return None;
    }
    let sb = superblock().ok()?;
    let inode = read_inode_uncached(&sb, inum).ok()?;
    Some(make_vfs_inode_with_nlink("", inum, &inode, &sb, inode.i_links_count as u32))
}
pub fn lookup(path: &str) -> Result<vfs::Inode, i64> {
    if !ready() {
        return Err(errno::ENODEV);
    }
    let sb = superblock()?;
    let mut inum = 2u32;
    let mut inode = read_inode(&sb, inum)?;
    let trimmed = path.trim_start_matches('/').trim_end_matches('/');
    if trimmed.is_empty() {
        return Ok(make_vfs_inode("/mnt", inum, &inode, &sb));
    }
    for comp in trimmed.split('/') {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            inum = 2;
            inode = read_inode(&sb, inum)?;
            continue;
        }
        let size = inode_len(&inode) as usize;
        let mut off = 0usize;
        let mut found = None;
        let bs = block_size(&sb);
        while off < size {
            let blk = read_file_block(&sb, &inode, (off / bs) as u32)?;
            if blk == 0 {
                break;
            }
            let mut block = [0u8; 4096];
            read_block(blk, bs, &mut block)?;
            let boff = off % bs;
            if boff+8>bs{return Err(errno::EINVAL)}
            let ino = u32::from_le_bytes(block[boff..boff + 4].try_into().unwrap());
            let rec_len =
                u16::from_le_bytes(block[boff + 4..boff + 6].try_into().unwrap()) as usize;
            let name_len = block[boff + 6] as usize;
            if rec_len < 8 || boff + rec_len > bs || boff+8+name_len>boff+rec_len || boff+8+name_len>bs {
                return Err(errno::EINVAL);
            }
            if ino != 0
                && name_len == comp.len()
                && &block[boff + 8..boff + 8 + name_len] == comp.as_bytes()
            {
                found = Some(ino);
                break;
            }
            off += rec_len;
        }
        let ino = found.ok_or(errno::ENOENT)?;
        inode = read_inode(&sb, ino)?;
        inum = ino;
    }
    let n = make_vfs_inode(path, inum, &inode, &sb);
    Ok(n)
}
pub fn read(inode_rdev: u32, off: u64, dst: &mut [u8]) -> Result<usize, i64> {
    let sb = superblock()?;
    let inode = read_inode(&sb, inode_rdev)?;
    if !is_extents(&inode) {
        return Err(errno::EINVAL);
    }
    let size = inode_len(&inode) as usize;
    if off as usize >= size {
        return Ok(0);
    }
    let bs = block_size(&sb);
    let mut done = 0usize;
    while done < dst.len() && off as usize + done < size {
        let poff = off as usize + done;
        let blk = read_file_block(&sb, &inode, (poff / bs) as u32)?;
        let po = poff % bs;
        let n = core::cmp::min(dst.len() - done, core::cmp::min(bs - po, size - poff));
        if n == 0 {
            break;
        }
        if blk == 0 {
            dst[done..done + n].fill(0);
            done += n;
            continue;
        }
        let mut block = [0u8; 4096];
        read_block(blk, bs, &mut block)?;
        dst[done..done + n].copy_from_slice(&block[po..po + n]);
        done += n;
    }
    Ok(done)
}
pub fn is_dir(path: &str) -> bool {
    if path == "/mnt" {
        return true;
    }
    if let Ok(inode) = lookup(path) {
        inode.mode & 0o040000 != 0
    } else {
        false
    }
}
pub fn readdir(path: &str, mut cb: impl FnMut(u64, u32, &str)) -> Result<usize, i64> {
    let (count,_) = readdir_from(path,0,|ino,mode,name,_next|{cb(ino,mode,name);true})?;
    Ok(count)
}

/// Reads a directory from an opaque byte-offset cookie. This allows
/// getdents64 to resume at the prior record instead of rescanning every
/// preceding directory entry on each read.
pub fn readdir_from(path:&str,start:u64,cb:impl FnMut(u64,u32,&str,u64)->bool)->Result<(usize,u64),i64>{
    let inum = if path == "/" || path.is_empty() {
        2
    } else {
        let t = path.trim_start_matches('/').trim_end_matches('/');
        if t.is_empty() {
            2
        } else {
            lookup(t)?.rdev as u32
        }
    };
    readdir_from_inum(inum,start,cb)
}
pub fn readdir_from_inum(inum:u32,start:u64,mut cb:impl FnMut(u64,u32,&str,u64)->bool)->Result<(usize,u64),i64>{
    let sb = superblock()?;
    let inode = read_inode(&sb, inum)?;
    let size = inode_len(&inode) as usize;
    let mut off = core::cmp::min(start as usize,size);
    let mut count = 0;
    let bs = block_size(&sb);
    while off < size {
        let blk = read_file_block(&sb, &inode, (off / bs) as u32)?;
        if blk == 0 {
            break;
        }
        let mut block = [0u8; 4096];
        read_block(blk, bs, &mut block)?;
        let mut boff = off % bs;
        while boff < bs && off < size {
            if boff+8>bs{return Err(errno::EINVAL)}
            let ino = u32::from_le_bytes(block[boff..boff + 4].try_into().unwrap());
            let rec_len =
                u16::from_le_bytes(block[boff + 4..boff + 6].try_into().unwrap()) as usize;
            let name_len = block[boff + 6] as usize;
            let ftype = block[boff + 7] as u32;
            if rec_len < 8 || boff + rec_len > bs || boff+8+name_len>boff+rec_len || boff+8+name_len>bs {
                return Err(errno::EINVAL);
            }
            let next=off.saturating_add(rec_len);
            if ino != 0 && name_len > 0 {
                if let Ok(name) =
                    core::str::from_utf8(&block[boff + 8..boff + 8 + name_len])
                {
                    if !cb(ino as u64, ftype, name,next as u64){return Ok((count,off as u64))}
                    count += 1;
                }
            }
            boff += rec_len;
            off = next;
        }
    }
    Ok((count,off as u64))
}
/// Reads a symlink target: fast symlinks store it inline in `i_block`,
/// longer ones in data blocks (extent-mapped, like regular files).
pub fn readlink_into(inum: u32, out: &mut [u8]) -> Result<usize, i64> {
    let sb = superblock()?;
    let inode = read_inode(&sb, inum)?;
    let size = inode_len(&inode) as usize;
    if size == 0 || size > out.len() {
        return Err(errno::EINVAL);
    }
    if !is_extents(&inode) && size < 60 {
        let raw: &[u8] = unsafe {
            core::slice::from_raw_parts(
                (&inode.i_block as *const [u32; 15]).cast::<u8>(),
                60,
            )
        };
        out[..size].copy_from_slice(&raw[..size]);
        return Ok(size);
    }
    let mut tmp = [0u8; 4096];
    let want = core::cmp::min(size, tmp.len());
    let n = read(inum, 0, &mut tmp[..want])?;
    if n < size {
        return Err(errno::EIO);
    }
    out[..size].copy_from_slice(&tmp[..size]);
    Ok(size)
}
pub fn file_size(inum: u32) -> Option<u64> {
    let sb = superblock().ok()?;
    let inode = read_inode(&sb, inum).ok()?;
    Some(inode_len(&inode))
}

pub fn nlink(inum: u32) -> u32 {
    let Ok(sb)=superblock()else{return 0};
    read_inode_uncached(&sb,inum).map(|inode|inode.i_links_count as u32).unwrap_or(0)
}

/* ---------- write path (overwrite within EOF; no allocation yet) ---------- */

static MUTATION_LOCK:SpinLock<()> = SpinLock::new(());
static POISONED:AtomicBool = AtomicBool::new(false);

pub fn mutation_guard()->crate::sync::Guard<'static,()>{MUTATION_LOCK.lock()}

pub fn poisoned() -> bool {
    POISONED.load(Ordering::Acquire)
}
fn poison_if_eio(e:i64){
    if e==errno::EIO{POISONED.store(true,Ordering::Release)}
}
fn poison_after_mutation<T>(result:Result<T,i64>)->Result<T,i64>{
    result.map_err(|_|{
        POISONED.store(true,Ordering::Release);
        errno::EIO
    })
}
fn free_block_or_poison(sb:&Super,block:u64)->Result<(),i64>{
    free_block(sb,block).map_err(|_|{
        POISONED.store(true,Ordering::Release);
        errno::EIO
    })
}
fn rollback_blocks(sb:&Super,blocks:&[u64])->Result<(),i64>{
    for block in blocks{
        free_block_or_poison(sb,*block)?;
    }
    Ok(())
}
fn free_precommitted_block(sb:&Super,block:u64,original:i64)->i64{
    match free_block_or_poison(sb,block){
        Ok(())=>original,
        Err(e)=>e,
    }
}
fn validate_allocated_data_block(sb:&Super,block:u64)->Result<(),i64>{
    validate_data_range(sb,block,1).map_err(|_|{
        POISONED.store(true,Ordering::Release);
        errno::EIO
    })
}
fn discard_new_inode(sb:&Super,inum:u32,is_dir:bool,original:i64)->i64{
    match free_inode(sb,inum,is_dir){
        Ok(())=>original,
        Err(_)=>{
            POISONED.store(true,Ordering::Release);
            errno::EIO
        },
    }
}

fn write_bytes_at(off: u64, src: &[u8]) -> Result<(), i64> {
    let cap = crate::driver::blk::capacity() * 512;
    if off as usize + src.len() > cap as usize {
        return Err(errno::EINVAL);
    }
    let mut done = 0usize;
    while done < src.len() {
        let cur = off + done as u64;
        let sec = (cur / 512) as u64;
        let soff = (cur % 512) as usize;
        if soff == 0 {
            let nsec = core::cmp::min((src.len() - done) / 512, 128);
            if nsec > 0 {
                if crate::driver::blk::write_sectors(sec, &src[done..done + nsec * 512]).is_err() {
                    return Err(crate::errno::EIO);
                }
                done += nsec * 512;
                continue;
            }
        }
        let n = core::cmp::min(src.len() - done, 512 - soff);
        let mut frame = [0u8; 512];
        if soff != 0 || n < 512 {
            if crate::driver::blk::read_sector(sec, &mut frame).is_err() {
                return Err(crate::errno::EIO);
            }
        }
        frame[soff..soff + n].copy_from_slice(&src[done..done + n]);
        if crate::driver::blk::write_sector(sec, &frame).is_err() {
            return Err(crate::errno::EIO);
        }
        done += n;
    }
    Ok(())
}

fn write_block(block: u64, blksize: usize, buf: &[u8]) -> Result<(), i64> {
    if buf.len() < blksize {
        return Err(errno::EINVAL);
    }
    write_bytes_at(block * blksize as u64, &buf[..blksize])
}

fn write_inode(sb: &Super, inum: u32, inode: &Inode) -> Result<(), i64> {
    if inum == 0 {
        return Err(errno::EINVAL);
    }
    let g = ((inum - 1) as usize) / sb.s_inodes_per_group as usize;
    let idx = (inum - 1) as usize % sb.s_inodes_per_group as usize;
    let gd = read_group_desc(sb, g)?;
    let bs = block_size(sb);
    let inode_size = sb.s_inode_size as usize;
    if inode_size < 128 || inode_size > 1024 {
        return Err(errno::EINVAL);
    }
    let table_block = gd.bg_inode_table_lo as u64;
    let byte_off = idx * inode_size;
    let block = table_block + (byte_off / bs) as u64;
    let off = byte_off % bs;
    if off + 128 > bs {
        return Err(errno::EINVAL);
    }
    let mut buf = [0u8; 4096];
    read_block(block, bs, &mut buf)?;
    let dst = &mut buf[off..off + core::mem::size_of::<Inode>()];
    let src = unsafe {
        core::slice::from_raw_parts(
            (inode as *const Inode) as *const u8,
            core::mem::size_of::<Inode>(),
        )
    };
    dst.copy_from_slice(src);
    write_block(block, bs, &buf)?;
    Ok(())
}

fn write_inode_verified(sb:&Super,inum:u32,updated:&Inode,_expected_root:&[u8;60])->Result<(),i64>{
    if write_inode(sb,inum,updated).is_ok(){return Ok(())}
    if let Ok(actual)=read_inode_uncached(sb,inum){
        if actual==*updated{return Ok(())}
    }
    POISONED.store(true,Ordering::Release);
    Err(errno::EIO)
}

fn finish_short_write(sb:&Super,inum:u32,size:u64,written_end:u64,done:usize)->Result<usize,i64>{
    if done==0{return Err(errno::ENOSPC)}
    let mut inode=read_inode(sb,inum)?;
    let expected=inode_extent_bytes(&inode);
    let updated=finish_write_inode(&mut inode,size,written_end);
    write_inode_verified(sb,inum,&updated,&expected)?;
    Ok(done)
}

pub fn write_file(inum: u32, off: u64, src: &[u8]) -> Result<usize, i64> {
    let _mutation = MUTATION_LOCK.lock();
    if poisoned(){return Err(errno::EIO)}
    if !ready() {
        return Err(errno::ENODEV);
    }
    if src.is_empty() {
        return Ok(0);
    }
    let sb = superblock()?;
    let mut inode = read_inode(&sb, inum)?;
    if inode.i_mode & 0o170000 == 0o040000 {
        return Err(errno::EISDIR);
    }
    if inode.i_mode & 0o170000 != 0o100000 {
        return Err(errno::EINVAL);
    }
    if !is_extents(&inode) {
        return Err(errno::EINVAL);
    }
    validate_mutable_tree(&sb, &inode)?;
    let size = inode_len(&inode);
    let end = off.checked_add(src.len() as u64).ok_or(errno::EINVAL)?;
    let bs = block_size(&sb);
    if bs < 12 || bs > 4096 || end > (1u64<<32)*bs as u64 {
        return Err(errno::EINVAL);
    }
    if end > size && size % bs as u64 != 0 {
        let last_lb = (size as usize) / bs;
        let blk = read_file_block(&sb, &inode, last_lb as u32)?;
        if blk != 0 {
            let mut block = [0u8; 4096];
            read_block(blk, bs, &mut block)?;
            let zoff = (size as usize) % bs;
            for b in block[zoff..bs].iter_mut() { *b = 0; }
            write_block(blk, bs, &block)?;
        }
    }
    let mut done = 0usize;
    let mut short=false;
    while done < src.len() {
        let poff = off.checked_add(done as u64).ok_or(errno::EINVAL)?;
        let lb = (poff / bs as u64) as u32;
        let po = (poff % bs as u64) as usize;
        let n = core::cmp::min(src.len() - done, bs - po);
        let blk = read_file_block(&sb, &inode, lb)?;
        if blk == 0 {
            let pblk=match alloc_block(&sb){
                Ok(block)=>block,
                Err(e)if e==errno::ENOSPC=>{short=true;break},
                Err(e)=>return Err(e),
            };
            validate_allocated_data_block(&sb,pblk)?;
            let mut block = [0u8; 4096];
            if po == 0 && n == bs {
                block[..n].copy_from_slice(&src[done..done + n]);
            } else {
                block[po..po + n].copy_from_slice(&src[done..done + n]);
            }
            if let Err(e) = write_block(pblk, bs, &block[..bs]) {
                return Err(free_precommitted_block(&sb,pblk,e));
            }
            let visible = core::cmp::max(size, poff + n as u64);
            if let Err(e) = extent_insert_block(&sb, inum, lb, pblk, visible) {
                if e==errno::ENOSPC{short=true;break}
                return Err(e)
            }
            inode = read_inode(&sb, inum)?;
        } else if n < bs || po != 0 {
            let mut block = [0u8; 4096];
            read_block(blk, bs, &mut block)?;
            block[po..po + n].copy_from_slice(&src[done..done + n]);
            write_block(blk, bs, &block)?;
        } else {
            write_block(blk, bs, &src[done..done + n])?;
        }
        done += n;
    }
    if short{return finish_short_write(&sb,inum,size,off+done as u64,done)}
    inode = read_inode(&sb, inum)?;
    let expected=inode_extent_bytes(&inode);
    let updated = finish_write_inode(&mut inode, size, end);
    write_inode_verified(&sb, inum, &updated, &expected)?;
    Ok(done)
}

fn finish_write_inode(inode: &mut Inode, size: u64, end: u64) -> Inode {
    let new_size = core::cmp::max(size, end);
    inode.i_size_lo = new_size as u32;
    inode.i_size_high = (new_size >> 32) as u32;
    let t = (crate::time::realtime_ns() / 1_000_000_000) as u32;
    inode.i_mtime = t;
    inode.i_ctime = t;
    *inode
}

/* ================= Stage B1: block allocation + extent growth ========== */
/* Synchronous, journal-less allocator (crash consistency is a later track;
   all metadata is written before returning so clean e2fsck passes). */
fn write_superblock(sb: &Super) -> Result<(), i64> {
    let mut buf = [0u8; 1024];
    read_bytes(1024, &mut buf)?;
    let src = unsafe {
        core::slice::from_raw_parts(
            (sb as *const Super) as *const u8,
            core::mem::size_of::<Super>(),
        )
    };
    buf[..src.len()].copy_from_slice(src);
    write_bytes_at(1024, &buf)?;
    Ok(())
}
fn write_group_desc(sb: &Super, g: usize, gd: &GroupDesc) -> Result<(), i64> {
    let bs = block_size(sb);
    let desc_per_block = bs / 32;
    if desc_per_block == 0 {
        return Err(errno::EINVAL);
    }
    let mut buf = [0u8; 4096];
    let desc_block = group_desc_block(sb) + (g / desc_per_block) as u64;
    read_block(desc_block, bs, &mut buf)?;
    let off = (g % desc_per_block) * 32;
    if off + core::mem::size_of::<GroupDesc>() > bs {
        return Err(errno::EINVAL);
    }
    let dst = &mut buf[off..off + core::mem::size_of::<GroupDesc>()];
    let src = unsafe {
        core::slice::from_raw_parts(
            (gd as *const GroupDesc) as *const u8,
            core::mem::size_of::<GroupDesc>(),
        )
    };
    dst.copy_from_slice(src);
    write_block(desc_block, bs, &buf)?;
    Ok(())
}
/* First-fit block allocator: scans groups for a free bit, sets it, and
   debits group + superblock free counts. Returns the filesystem block. */
fn alloc_block(sb: &Super) -> Result<u64, i64> {
    let bs = block_size(sb);
    let ngroups = groups_count(sb);
    let blocks_per_group = sb.s_blocks_per_group as u64;
    let total_blocks = sb.s_blocks_count_lo as u64;
    let mut sb_mut = superblock()?;
    for g in 0..ngroups {
        let mut gd = read_group_desc(&sb_mut, g)?;
        if gd.bg_free_blocks_count_lo == 0 {
            continue;
        }
        let bitmap_blk = gd.bg_block_bitmap_lo as u64;
        let mut bmp = [0u8; 4096];
        read_block(bitmap_blk, bs, &mut bmp)?;
        let base = g as u64 * blocks_per_group;
        /* Block 0 of group 0 is never allocatable (superblock); start after
           s_first_data_block on group 0. */
        let start_bit = if g == 0 { sb.s_first_data_block as usize } else { 0 };
        let max_bit = core::cmp::min(blocks_per_group as usize, (total_blocks - base) as usize);
        let map_len = core::cmp::min(bs, (max_bit + 7) / 8);
        for i in start_bit..max_bit {
            if is_fs_metadata_block(&sb_mut, base + i as u64)? {
                continue;
            }
            if bmp[i / 8] & (1 << (i % 8)) == 0 {
                bmp[i / 8] |= 1 << (i % 8);
                poison_after_mutation(write_block(bitmap_blk, bs, &bmp))?;
                gd.bg_free_blocks_count_lo -= 1;
                poison_after_mutation(write_group_desc(&sb_mut, g, &gd))?;
                sb_mut.s_free_blocks_count_lo -= 1;
                poison_after_mutation(write_superblock(&sb_mut))?;
                return Ok(base + i as u64);
            }
            if i / 8 >= map_len {
                break;
            }
        }
    }
    Err(errno::ENOSPC)
}
fn extent_node_insert(sb:&Super,node:&mut[u8],lb:u32,pblk:u64,max_entries:usize)->Result<(),i64>{
 if pblk>u32::MAX as u64{return Err(errno::ENOSPC)}
 validate_data_range(sb,pblk,1)?;
 let mut h=validate_extent_node(sb,node,0,node.len()==60)?;
 validate_extent_entries(sb,node,&h,true)?;
 let count=h.eh_entries as usize;let mut pos=count;
 for i in 0..count{
  let off=12+i*12;let e=read_extent(&node[off..off+12]);let len=extent_actual_len(&e)?;
  let end=extent_logical_end(&e)?;
  if physical_range_contains(extent_start(&e),len,pblk){return Err(errno::EINVAL)}
  if lb as u64>=e.ee_block as u64&&(lb as u64)<end{return Err(errno::EINVAL)}
  if lb<e.ee_block{pos=i;break}
 }
 if pos>0{
  let off=12+(pos-1)*12;let prev=read_extent(&node[off..off+12]);
  let plen=extent_actual_len(&prev)?;let pstart=extent_start(&prev);
  if !extent_is_unwritten(&prev)&&extent_logical_end(&prev)?==lb as u64&&pstart.checked_add(plen as u64)==Some(pblk){
   let next=if pos<count{let no=12+pos*12;Some(read_extent(&node[no..no+12]))}else{None};
   if let Some(n)=next{let nlen=extent_actual_len(&n)?;let nstart=extent_start(&n);
    if !extent_is_unwritten(&n)&&lb as u64+1==n.ee_block as u64&&pblk.checked_add(1)==Some(nstart)&&plen+1+nlen<=0x8000{
     let merged=plen+1+nlen;let mut updated=prev;updated.ee_len=merged as u16;write_extent(&mut node[off..off+12],updated);
     node.copy_within(12+(pos+1)*12..12+count*12,12+pos*12);
     h.eh_entries-=1;node[2..4].copy_from_slice(&h.eh_entries.to_le_bytes());return Ok(())
    }
   }
   if plen<0x8000{let mut updated=prev;updated.ee_len=(plen+1)as u16;write_extent(&mut node[off..off+12],updated);return Ok(())}
  }
 }
 if pos<count{
  let off=12+pos*12;let next=read_extent(&node[off..off+12]);
  let nlen=extent_actual_len(&next)?;let nstart=extent_start(&next);
  if !extent_is_unwritten(&next)&&lb as u64+1==next.ee_block as u64&&pblk.checked_add(1)==Some(nstart)&&nlen<0x8000{
   let mut updated=next;updated.ee_block=lb;updated.ee_start_hi=(pblk>>32)as u16;updated.ee_start_lo=pblk as u32;updated.ee_len=(nlen+1)as u16;
   write_extent(&mut node[off..off+12],updated);return Ok(())
  }
 }
 if count>=max_entries||count>=h.eh_max as usize{return Err(errno::ENOSPC)}
 node.copy_within(12+pos*12..12+count*12,12+(pos+1)*12);
 let off=12+pos*12;let e=Extent{ee_block:lb,ee_len:1,ee_start_hi:(pblk>>32)as u16,ee_start_lo:pblk as u32};write_extent(&mut node[off..off+12],e);
 h.eh_entries+=1;node[2..4].copy_from_slice(&h.eh_entries.to_le_bytes());Ok(())
}

#[derive(Clone,Copy,PartialEq,Eq)]
enum ExtentPhase{PreCommit,PreCommitUnsafe,InodeCommit,CommittedCleanup}
struct ExtentFailure{errno:i64,phase:ExtentPhase}
type ExtentResult<T>=Result<T,ExtentFailure>;
impl From<i64> for ExtentFailure{
 fn from(e:i64)->Self{Self{errno:e,phase:ExtentPhase::PreCommit}}
}
impl ExtentFailure{
 fn unsafe_precommit(e:i64)->Self{
  let _=e;
  POISONED.store(true,Ordering::Release);
  Self{errno:errno::EIO,phase:ExtentPhase::PreCommitUnsafe}
 }
 fn inode_commit(e:i64)->Self{Self{errno:e,phase:ExtentPhase::InodeCommit}}
 fn committed_cleanup()->Self{
  POISONED.store(true,Ordering::Release);
  Self{errno:errno::EIO,phase:ExtentPhase::CommittedCleanup}
 }
}
fn overlap_failure(e:i64)->ExtentFailure{
 if e==errno::EINVAL||e==errno::ENOSPC{ExtentFailure::unsafe_precommit(e)}else{e.into()}
}
fn stage_tree_block<const N:usize>(sb:&Super,inode:&Inode,block:u64,extra_blocks:&mut[u64;N],extra_count:&mut usize)->ExtentResult<()>{
 if *extra_count>=N{return Err(errno::ENOSPC.into())}
 if extra_blocks[..*extra_count].contains(&block){return Err(ExtentFailure::unsafe_precommit(errno::EINVAL))}
 extra_blocks[*extra_count]=block;*extra_count+=1;
 validate_allocated_block_disjoint(sb,inode,block).map_err(overlap_failure)
}
fn stage_extra_block(sb:&Super,inode:&Inode,pblk:u64,block:u64,extra_blocks:&mut[u64;3],extra_count:&mut usize)->ExtentResult<()>{
 if block==pblk{return Err(ExtentFailure::unsafe_precommit(errno::EINVAL))}
 stage_tree_block(sb,inode,block,extra_blocks,extra_count)
}
fn add_inode_blocks(inode:&Inode,extra:u64)->ExtentResult<u64>{
 inode_blocks(inode).checked_add(extra).ok_or(ExtentFailure::from(errno::EINVAL))
}
fn commit_extent_inode(sb:&Super,inum:u32,updated:&Inode,expected_root:&[u8;60])->ExtentResult<()>{
 write_inode_verified(sb,inum,updated,expected_root).map_err(ExtentFailure::inode_commit)
}
fn retire_old_leaf(sb:&Super,block:u64)->ExtentResult<()>{
 free_block_or_poison(sb,block).map_err(|_|ExtentFailure::committed_cleanup())
}
fn extent_insert_block(sb:&Super,inum:u32,lb:u32,pblk:u64,visible_size:u64)->Result<(),i64>{
 let mut extra_blocks=[0u64;3];let mut extra_count=0usize;
 let result=extent_insert_block_inner(sb,inum,lb,pblk,visible_size,&mut extra_blocks,&mut extra_count);
 match result{
  Ok(())=>Ok(()),
  Err(failure)=>{
   if failure.phase==ExtentPhase::PreCommit{
    if let Err(e)=rollback_blocks(sb,&extra_blocks[..extra_count]){return Err(e)}
    if let Err(e)=free_block_or_poison(sb,pblk){return Err(e)}
   }
   Err(failure.errno)
  }
 }
}
fn extent_insert_block_inner(sb:&Super,inum:u32,lb:u32,pblk:u64,visible_size:u64,extra_blocks:&mut[u64;3],extra_count:&mut usize)->ExtentResult<()>{
 if visible_size==0||lb as u64>=visible_size.div_ceil(block_size(sb) as u64){return Err(errno::EINVAL.into())}
 let mut inode=read_inode(sb,inum)?;
 if !is_extents(&inode){return Err(errno::EINVAL.into())}
 if visible_size<inode_len(&inode){return Err(errno::EINVAL.into())}
 if pblk>u32::MAX as u64{return Err(ExtentFailure::unsafe_precommit(errno::EINVAL))}
 validate_data_range(sb,pblk,1).map_err(overlap_failure)?;
 let h=validate_mutable_tree(&sb,&inode)?;
 validate_allocated_block_disjoint(&sb,&inode,pblk).map_err(overlap_failure)?;
 let bs=block_size(&sb);if bs<12||bs>4096{return Err(errno::EINVAL.into())}let capacity=(bs-12)/12;
 let block_sectors=(bs/512)as u64;
 if h.eh_depth==0{
  let root=inode_extent_bytes(&inode);let mut node=root;
  match extent_node_insert(sb,&mut node,lb,pblk,4){
   Ok(())=>{
    let blocks=add_inode_blocks(&inode,block_sectors)?;
    set_inode_extent_bytes(&mut inode,&node);set_inode_blocks(&mut inode,blocks);
    inode.i_size_lo=visible_size as u32;inode.i_size_high=(visible_size>>32)as u32;
    return commit_extent_inode(sb,inum,&inode,&node)
   },
   Err(e)if e==errno::ENOSPC=>{},
   Err(e)=>return Err(e.into())
  }
  return extent_grow_depth1(sb,inum,lb,pblk,visible_size,&inode,extra_blocks,extra_count);
 }
 let mut root=inode_extent_bytes(&inode);
 let count=h.eh_entries as usize;if count==0{return Err(errno::ENOSPC.into())}
 let mut selected=0usize;
 for i in 0..count{let off=12+i*12;let idx=read_extent_idx(&root[off..off+12]);if lb<idx.ei_block{break}selected=i;}
 let off=12+selected*12;let old_idx=read_extent_idx(&root[off..off+12]);let old_leaf=extent_idx_block(&old_idx);
 validate_data_range(sb,old_leaf,1)?;
 let mut leaf=[0u8;4096];read_block(old_leaf,bs,&mut leaf)?;
 let mut split=false;
 match extent_node_insert(sb,&mut leaf[..bs],lb,pblk,capacity){
  Ok(())=>{},
  Err(e)if e==errno::ENOSPC=>split=true,
  Err(e)=>return Err(e.into())
 }
  if split{
   let lh=validate_extent_node(sb,&leaf[..bs],0,false)?;let entries=lh.eh_entries as usize;
   if entries<2||count>=4{return Err(errno::ENOSPC.into())}let middle=entries/2;
   let left_block=alloc_block(sb)?;stage_extra_block(sb,&inode,pblk,left_block,extra_blocks,extra_count)?;
   let right_block=alloc_block(sb)?;stage_extra_block(sb,&inode,pblk,right_block,extra_blocks,extra_count)?;
   let mut left=[0u8;4096];left[0..2].copy_from_slice(&EXT_MAGIC.to_le_bytes());left[2..4].copy_from_slice(&(middle as u16).to_le_bytes());left[4..6].copy_from_slice(&(capacity as u16).to_le_bytes());left[8..12].copy_from_slice(&leaf[8..12]);
   for i in 0..middle{let src=12+i*12;left[src..src+12].copy_from_slice(&leaf[src..src+12])}
   let moved=entries-middle;let mut right=[0u8;4096];right[0..2].copy_from_slice(&EXT_MAGIC.to_le_bytes());right[2..4].copy_from_slice(&(moved as u16).to_le_bytes());right[4..6].copy_from_slice(&(capacity as u16).to_le_bytes());right[8..12].copy_from_slice(&leaf[8..12]);
   for i in 0..moved{let src=12+(middle+i)*12;let dst=12+i*12;right[dst..dst+12].copy_from_slice(&leaf[src..src+12])}
   let right_first=read_extent(&right[12..24]).ee_block as u64;
   if (lb as u64)<right_first{extent_node_insert(sb,&mut left[..bs],lb,pblk,capacity)?;}else{extent_node_insert(sb,&mut right[..bs],lb,pblk,capacity)?;}
   let left_h=validate_extent_node(sb,&left[..bs],0,false)?;let right_h=validate_extent_node(sb,&right[..bs],0,false)?;
   validate_extent_entries(sb,&left[..bs],&left_h,true)?;validate_extent_entries(sb,&right[..bs],&right_h,true)?;
   write_block(left_block,bs,&left[..bs])?;
   write_block(right_block,bs,&right[..bs])?;
   let left_idx=ExtentIdx{ei_block:read_extent(&left[12..24]).ee_block,ei_leaf_lo:left_block as u32,ei_leaf_hi:(left_block>>32)as u16,ei_unused:0};
   let right_idx=ExtentIdx{ei_block:read_extent(&right[12..24]).ee_block,ei_leaf_lo:right_block as u32,ei_leaf_hi:(right_block>>32)as u16,ei_unused:0};
   root.copy_within(12+(selected+1)*12..12+count*12,12+(selected+2)*12);write_extent_idx(&mut root[off..off+12],left_idx);write_extent_idx(&mut root[12+(selected+1)*12..12+(selected+2)*12],right_idx);root[2..4].copy_from_slice(&((count+1)as u16).to_le_bytes());
   let blocks=add_inode_blocks(&inode,block_sectors+block_sectors)?;
   set_inode_extent_bytes(&mut inode,&root);set_inode_blocks(&mut inode,blocks);
   inode.i_size_lo=visible_size as u32;inode.i_size_high=(visible_size>>32)as u32;
   commit_extent_inode(sb,inum,&inode,&root)?;
   return retire_old_leaf(sb,old_leaf)
  }
 let cow_block=alloc_block(sb)?;stage_extra_block(sb,&inode,pblk,cow_block,extra_blocks,extra_count)?;
 write_block(cow_block,bs,&leaf[..bs])?;
 let lh=validate_extent_node(sb,&leaf[..bs],0,false)?;let mut new_idx=old_idx;new_idx.ei_leaf_lo=cow_block as u32;new_idx.ei_leaf_hi=(cow_block>>32)as u16;
 if lh.eh_entries>0{new_idx.ei_block=read_extent(&leaf[12..24]).ee_block}
 write_extent_idx(&mut root[off..off+12],new_idx);let blocks=add_inode_blocks(&inode,block_sectors)?;
 set_inode_extent_bytes(&mut inode,&root);set_inode_blocks(&mut inode,blocks);
 inode.i_size_lo=visible_size as u32;inode.i_size_high=(visible_size>>32)as u32;
 commit_extent_inode(sb,inum,&inode,&root)?;
 retire_old_leaf(sb,old_leaf)
}
fn inode_blocks(inode:&Inode)->u64{
 let hi=u16::from_le_bytes([inode.i_osd2[0],inode.i_osd2[1]])as u64;
 (inode.i_blocks_lo as u64)|(hi<<32)
}
fn set_inode_blocks(inode:&mut Inode,blocks:u64){
 inode.i_blocks_lo=blocks as u32;inode.i_osd2[0..2].copy_from_slice(&((blocks>>32)as u16).to_le_bytes());
}
fn extent_grow_depth1(sb:&Super,inum:u32,lb:u32,pblk:u64,visible_size:u64,inode:&Inode,extra_blocks:&mut[u64;3],extra_count:&mut usize)->ExtentResult<()>{
 let bs=block_size(sb);if bs<12||bs>4096{return Err(errno::EINVAL.into())}
 let root=inode_extent_bytes(inode);let h=validate_extent_node(sb,&root,0,true)?;
 validate_extent_entries(sb,&root,&h,true)?;
 let count=h.eh_entries as usize;let capacity=(bs-12)/12;if count>4||count>capacity{return Err(errno::ENOSPC.into())}
 let block_sectors=(bs/512)as u64;
 let mut leaf=[0u8;4096];leaf[0..2].copy_from_slice(&EXT_MAGIC.to_le_bytes());leaf[2..4].copy_from_slice(&(count as u16).to_le_bytes());leaf[4..6].copy_from_slice(&(capacity as u16).to_le_bytes());leaf[8..12].copy_from_slice(&root[8..12]);
 for i in 0..count{let src=12+i*12;leaf[src..src+12].copy_from_slice(&root[src..src+12])}
 extent_node_insert(sb,&mut leaf[..bs],lb,pblk,capacity)?;
 let lh=validate_extent_node(sb,&leaf[..bs],0,false)?;validate_extent_entries(sb,&leaf[..bs],&lh,true)?;
 let leaf_block=alloc_block(sb)?;stage_extra_block(sb,inode,pblk,leaf_block,extra_blocks,extra_count)?;
 write_block(leaf_block,bs,&leaf[..bs])?;
 let mut new_root=[0u8;60];new_root[0..2].copy_from_slice(&EXT_MAGIC.to_le_bytes());new_root[2..4].copy_from_slice(&1u16.to_le_bytes());new_root[4..6].copy_from_slice(&4u16.to_le_bytes());new_root[6..8].copy_from_slice(&1u16.to_le_bytes());new_root[8..12].copy_from_slice(&root[8..12]);
 let idx=ExtentIdx{ei_block:read_extent(&leaf[12..24]).ee_block,ei_leaf_lo:leaf_block as u32,ei_leaf_hi:(leaf_block>>32)as u16,ei_unused:0};write_extent_idx(&mut new_root[12..24],idx);
 let mut updated=*inode;set_inode_extent_bytes(&mut updated,&new_root);set_inode_blocks(&mut updated,add_inode_blocks(inode,block_sectors+block_sectors)?);updated.i_size_lo=visible_size as u32;updated.i_size_high=(visible_size>>32)as u32;
 commit_extent_inode(sb,inum,&updated,&new_root)
}
fn extent_append(sb:&Super,inum:u32,lb:u32,pblk:u64,visible_size:u64)->Result<(),i64>{
 let inode=match read_inode(sb,inum){Ok(inode)=>inode,Err(e)=>{return Err(free_precommitted_block(sb,pblk,e))}};
 let size=inode_len(&inode);let bs=block_size(sb)as u64;
 if (size==0&&lb!=0)||(size!=0&&lb as u64!=size.div_ceil(bs)){return Err(free_precommitted_block(sb,pblk,errno::EINVAL))}
 let min_visible=core::cmp::max(size,lb as u64*bs+1);
 let max_visible=(lb as u64+1)*bs;
 if visible_size<min_visible||visible_size>max_visible{return Err(free_precommitted_block(sb,pblk,errno::EINVAL))}
 extent_insert_block(sb,inum,lb,pblk,visible_size)
}
/* ================= Stage B1b: create/unlink/mkdir/rename/truncate ====== */
/* Path helpers (parent dir + basename, ext4 lookup for inums). */
fn split_parent(path: &str) -> Result<(&str, &str), i64> {
    let t = path.trim_start_matches('/');
    if t.is_empty() || t.contains('\0') {
        return Err(errno::EINVAL);
    }
    match t.rfind('/') {
        Some(i) => {
            let (d, n) = (&t[..i], &t[i + 1..]);
            if n.is_empty() || n.len() > 255 || n.contains('/') {
                return Err(errno::EINVAL);
            }
            Ok((d, n))
        },
        None => {
            if t.len() > 255 {
                return Err(errno::EINVAL);
            }
            Ok(("", t))
        },
    }
}
fn lookup_inum(rel: &str) -> Result<u32, i64> {
    if rel.is_empty() {
        return Ok(2);
    }
    Ok(lookup(rel)?.rdev as u32)
}
fn ensure_absent(rel:&str)->Result<(),i64>{
 match lookup_inum(rel){Ok(_)=>Err(errno::EEXIST),Err(e)if e==errno::ENOENT=>Ok(()),Err(e)=>Err(e)}
}
/* Inode allocator: first free bit in an inode bitmap with room. */
fn alloc_inode(sb: &Super, is_dir: bool) -> Result<u32, i64> {
    let ngroups = groups_count(sb);
    let per = sb.s_inodes_per_group as usize;
    let bs = block_size(sb);
    let mut sb_mut = superblock()?;
    for g in 0..ngroups {
        let gd = read_group_desc(&sb_mut, g)?;
        if gd.bg_free_inodes_count_lo == 0 {
            continue;
        }
        let mut bmp = [0u8; 4096];
        read_block(gd.bg_inode_bitmap_lo as u64, bs, &mut bmp)?;
        let bits = core::cmp::min(per, bs * 8);
        for bit in 0..bits {
            if bmp[bit / 8] & (1 << (bit % 8)) != 0 {
                continue;
            }
            bmp[bit / 8] |= 1 << (bit % 8);
            poison_after_mutation(write_block(gd.bg_inode_bitmap_lo as u64, bs, &bmp))?;
            let mut gd2 = gd;
            gd2.bg_free_inodes_count_lo -= 1;
            if is_dir {
                gd2.bg_used_dirs_count_lo += 1;
            }
            poison_after_mutation(write_group_desc(&sb_mut, g, &gd2))?;
            sb_mut.s_free_inodes_count -= 1;
            poison_after_mutation(write_superblock(&sb_mut))?;
            return Ok(g as u32 * per as u32 + bit as u32 + 1);
        }
    }
    Err(errno::ENOSPC)
}
fn free_inode(sb: &Super, inum: u32, is_dir: bool) -> Result<(), i64> {
    if inum == 0 {
        return Err(errno::EINVAL);
    }
    let g = ((inum - 1) as usize) / sb.s_inodes_per_group as usize;
    let idx = ((inum - 1) as usize) % sb.s_inodes_per_group as usize;
    let gd = read_group_desc(sb, g)?;
    let bs = block_size(sb);
    let mut bmp = [0u8; 4096];
    read_block(gd.bg_inode_bitmap_lo as u64, bs, &mut bmp)?;
    if idx / 8 >= bs {
        return Err(errno::EINVAL);
    }
    if bmp[idx / 8] & (1 << (idx % 8)) == 0 {
        return Ok(());
    }
    bmp[idx / 8] &= !(1 << (idx % 8));
    write_block(gd.bg_inode_bitmap_lo as u64, bs, &bmp)?;
    let mut gd2 = gd;
    gd2.bg_free_inodes_count_lo += 1;
    if is_dir && gd2.bg_used_dirs_count_lo > 0 {
        gd2.bg_used_dirs_count_lo -= 1;
    }
    write_group_desc(sb, g, &gd2)?;
    let mut sb_mut = superblock()?;
    sb_mut.s_free_inodes_count += 1;
    write_superblock(&sb_mut)?;
    Ok(())
}
/* Directory entry length (8-byte header + aligned name). */
fn dir_entry_len(nlen: usize) -> usize {
    (8 + nlen + 3) & !3
}
fn inode_bitmap_allocated(sb:&Super,inum:u32)->Result<bool,i64>{
    if inum==0{return Err(errno::EINVAL)}
    let g=((inum-1)as usize)/sb.s_inodes_per_group as usize;
    let idx=((inum-1)as usize)%sb.s_inodes_per_group as usize;
    let gd=read_group_desc(sb,g)?;
    let bs=block_size(sb);
    let mut bmp=[0u8;4096];
    read_block(gd.bg_inode_bitmap_lo as u64,bs,&mut bmp)?;
    if idx/8>=bs{return Err(errno::EINVAL)}
    Ok(bmp[idx/8]&(1<<(idx%8))!=0)
}
fn validate_inode_allocated(sb:&Super,inum:u32)->Result<(),i64>{
    if inode_bitmap_allocated(sb,inum)?{Ok(())}else{Err(errno::EIO)}
}
fn validate_allocated_range(sb:&Super,start:u64,len:u32)->Result<(),i64>{
    validate_data_range(sb,start,len)?;
    let end=start.checked_add(len as u64).ok_or(errno::EINVAL)?;
    let bpg=sb.s_blocks_per_group as u64;
    if bpg==0{return Err(errno::EINVAL)}
    let bs=block_size(sb);
    for g in (start/bpg)as usize..=((end-1)/bpg)as usize{
        let gd=read_group_desc(sb,g)?;
        let mut bmp=[0u8;4096];
        read_block(gd.bg_block_bitmap_lo as u64,bs,&mut bmp)?;
        let base=g as u64*bpg;
        let lo=start.max(base)-base;
        let hi=end.min(base+bpg)-base;
        for bit in lo..hi{if bit/8>=bs as u64||bmp[bit as usize/8]&(1<<(bit%8))==0{return Err(errno::EIO)}}
    }
    Ok(())
}
fn validate_reclaimable_inode(sb:&Super,inum:u32,inode:&Inode)->Result<(),i64>{
    if inode.i_file_acl_lo!=0{return Err(errno::EOPNOTSUPP)}
    validate_inode_allocated(sb,inum)?;
    if is_extents(inode){
        let h=validate_tree(sb,inode,false)?;
        let root=inode_extent_bytes(inode);
        if h.eh_depth==0{
            for i in 0..h.eh_entries as usize{
                let e=read_extent(&root[12+i*12..24+i*12]);
                validate_allocated_range(sb,extent_start(&e),extent_actual_len(&e)?)?;
            }
        }else if h.eh_depth==1{
            let bs=block_size(sb);
            for i in 0..h.eh_entries as usize{
                let idx=read_extent_idx(&root[12+i*12..24+i*12]);
                let leaf_block=extent_idx_block(&idx);
                validate_allocated_range(sb,leaf_block,1)?;
                let mut leaf=[0u8;4096];
                read_block(leaf_block,bs,&mut leaf)?;
                let lh=validate_extent_node(sb,&leaf[..bs],0,false)?;
                for j in 0..lh.eh_entries as usize{
                    let e=read_extent(&leaf[12+j*12..24+j*12]);
                    validate_allocated_range(sb,extent_start(&e),extent_actual_len(&e)?)?;
                }
            }
        }
        return Ok(())
    }
    if inode_blocks(inode)==0{return Ok(())}
    Err(errno::EOPNOTSUPP)
}
fn free_all_blocks(sb: &Super, inum:u32, inode: &mut Inode) -> Result<(), i64> {
    if poisoned(){return Err(errno::EIO)}
    if inode.i_file_acl_lo != 0 {
        return Err(errno::EOPNOTSUPP);
    }
    if !is_extents(inode){
        if inode_blocks(inode)==0{return Ok(())}
        return Err(errno::EOPNOTSUPP)
    }
    let root = inode_extent_bytes(inode);
    let h = validate_tree(sb, inode, false)?;
    let bs = block_size(sb);
    let mut empty = [0u8; 60];
    empty[0..2].copy_from_slice(&EXT_MAGIC.to_le_bytes());
    empty[4..6].copy_from_slice(&4u16.to_le_bytes());
    let mut leaves = [[0u8; 4096]; 4];
    let mut leaf_blocks = [0u64; 4];
    if h.eh_depth == 1 {
        for i in 0..h.eh_entries as usize {
            let off = 12 + i * 12;
            let idx = read_extent_idx(&root[off..off + 12]);
            let leaf_block = extent_idx_block(&idx);
            validate_data_range(sb, leaf_block, 1)?;
            read_block(leaf_block, bs, &mut leaves[i])?;
            let lh = validate_extent_node(sb, &leaves[i][..bs], 0, false)?;
            validate_extent_entries(sb, &leaves[i][..bs], &lh, false)?;
            leaf_blocks[i] = leaf_block;
        }
    } else if h.eh_depth != 0 {
        return Err(errno::ENOSPC);
    }
    set_inode_extent_bytes(inode, &empty);
    set_inode_blocks(inode,0);
    write_inode_verified(sb,inum,inode,&empty)?;
    if h.eh_depth == 1 {
        for i in 0..h.eh_entries as usize {
            let lh = validate_extent_node(sb, &leaves[i][..bs], 0, false)?;
            for j in 0..lh.eh_entries as usize {
                let off = 12 + j * 12;
                let e = read_extent(&leaves[i][off..off + 12]);
                let len = extent_actual_len(&e)?;
                let start = extent_start(&e);
                for b in 0..len as u64 {
                    free_block_or_poison(sb, start + b)?;
                }
            }
            free_block_or_poison(sb, leaf_blocks[i])?;
        }
    } else {
        for i in 0..h.eh_entries as usize {
            let off = 12 + i * 12;
            let e = read_extent(&root[off..off + 12]);
            let len = extent_actual_len(&e)?;
            let start = extent_start(&e);
            for b in 0..len as u64 {
                free_block_or_poison(sb, start + b)?;
            }
        }
    }
    Ok(())
}
fn free_block(sb: &Super, blk: u64) -> Result<(), i64> {
    validate_physical_range(sb, blk, 1)?;
    let bs = block_size(sb);
    let ngroups = groups_count(sb);
    let blocks_per_group = sb.s_blocks_per_group as u64;
    for g in 0..ngroups {
        let base = g as u64 * blocks_per_group;
        if blk < base || blk >= base + blocks_per_group {
            continue;
        }
        let bit = (blk - base) as usize;
        if bit / 8 >= bs {
            return Err(errno::EINVAL);
        }
        let gd = read_group_desc(sb, g)?;
        let mut bmp = [0u8; 4096];
        read_block(gd.bg_block_bitmap_lo as u64, bs, &mut bmp)?;
        if bmp[bit / 8] & (1 << (bit % 8)) == 0 {
            return Err(errno::EIO);
        }
        bmp[bit / 8] &= !(1 << (bit % 8));
        write_block(gd.bg_block_bitmap_lo as u64, bs, &bmp)?;
        let mut gd2 = gd;
        gd2.bg_free_blocks_count_lo += 1;
        write_group_desc(sb, g, &gd2)?;
        let mut sb_mut = superblock()?;
        sb_mut.s_free_blocks_count_lo += 1;
        write_superblock(&sb_mut)?;
        return Ok(());
    }
    Err(errno::EINVAL)
}
/* Inserts a directory entry (slack reuse, else appends a new dir block). */
fn dir_insert(dir_inum: u32, name: &[u8], child: u32, ftype: u8) -> Result<(), i64> {
    if poisoned(){return Err(errno::EIO)}
    if name.is_empty() || name.len() > 255 || name.contains(&b'/') {
        return Err(errno::EINVAL);
    }
    let sb = superblock()?;
    let bs = block_size(&sb);
    let need = dir_entry_len(name.len());
    let mut dir = read_inode(&sb, dir_inum)?;
    if dir.i_mode & 0o170000 != 0o040000 {
        return Err(errno::ENOTDIR);
    }
    if !is_extents(&dir){return Err(errno::EINVAL)}
    validate_mutable_tree(&sb,&dir)?;
    let size = inode_len(&dir) as usize;
    let nblocks = (size + bs - 1) / bs;
    for bi in 0..nblocks {
        let blk = read_file_block(&sb, &dir, bi as u32)?;
        if blk == 0 {
            continue;
        }
        let mut block = [0u8; 4096];
        read_block(blk, bs, &mut block)?;
        let mut off = 0usize;
        while off + 8 <= bs {
            let ino = u32::from_le_bytes(block[off..off + 4].try_into().unwrap());
            let rec = u16::from_le_bytes(block[off + 4..off + 6].try_into().unwrap()) as usize;
            let nl = block[off + 6] as usize;
            if rec < 8 || off + rec > bs || off + 8 + nl > off + rec || off + 8 + nl > bs {
                return Err(errno::EINVAL);
            }
            if ino != 0 && nl == name.len() && &block[off + 8..off + 8 + nl] == name {
                return Err(errno::EEXIST);
            }
            let actual = if ino == 0 { 8 } else { dir_entry_len(nl) };
            if rec >= actual && rec - actual >= need {
                let no = if ino == 0 { off } else { off + actual };
                let nrec = if ino == 0 { rec } else { rec - actual };
                if ino != 0 {
                    block[off + 4..off + 6].copy_from_slice(&(actual as u16).to_ne_bytes());
                }
                block[no..no + 4].copy_from_slice(&child.to_le_bytes());
                block[no + 4..no + 6].copy_from_slice(&(nrec as u16).to_ne_bytes());
                block[no + 6] = name.len() as u8;
                block[no + 7] = ftype;
                block[no + 8..no + 8 + name.len()].copy_from_slice(name);
                if let Err(e)=write_block(blk, bs, &block){poison_if_eio(e);return Err(e)}
                let t=(crate::time::realtime_ns()/1_000_000_000) as u32;
                dir.i_mtime=t;dir.i_ctime=t;
                if let Err(e)=poison_after_mutation(write_inode(&sb,dir_inum,&dir)){return Err(e)}
                return Ok(());
            }
            if rec == 0 {
                break;
            }
            off += rec;
        }
    }
    /* Append a new directory block (single spanning entry). */
    let pblk=match alloc_block(&sb){
        Ok(block)=>block,
        Err(e)=>{poison_if_eio(e);return Err(e)}
    };
    validate_allocated_data_block(&sb,pblk)?;
    let mut block = [0u8; 4096];
    block[0..4].copy_from_slice(&child.to_le_bytes());
    block[4..6].copy_from_slice(&(bs as u16).to_ne_bytes());
    block[6] = name.len() as u8;
    block[7] = ftype;
    block[8..8 + name.len()].copy_from_slice(name);
    if let Err(e) = write_block(pblk, bs, &block) {
        return Err(free_precommitted_block(&sb,pblk,e));
    }
    let lb = nblocks as u32;
    let new_size = ((nblocks + 1) * bs) as u64;
    extent_append(&sb, dir_inum, lb, pblk, new_size)?;
    dir=poison_after_mutation(read_inode(&sb,dir_inum))?;
    let t = (crate::time::realtime_ns() / 1_000_000_000) as u32;
    dir.i_mtime = t;
    dir.i_ctime = t;
    if let Err(e)=poison_after_mutation(write_inode(&sb,dir_inum,&dir)){return Err(e)}
    Ok(())
}
fn dir_upsert(dir_inum: u32, name: &[u8], child: u32, ftype: u8) -> Result<Option<u32>, i64> {
    if poisoned(){return Err(errno::EIO)}
    let sb = superblock()?;
    let bs = block_size(&sb);
    let mut dir = read_inode(&sb, dir_inum)?;
    if dir.i_mode & 0o170000 != 0o040000 {
        return Err(errno::ENOTDIR);
    }
    if !is_extents(&dir){return Err(errno::EINVAL)}
    validate_mutable_tree(&sb,&dir)?;
    let size = inode_len(&dir) as usize;
    let nblocks = (size + bs - 1) / bs;
    for bi in 0..nblocks {
        let blk = read_file_block(&sb, &dir, bi as u32)?;
        if blk == 0 { continue; }
        let mut block = [0u8; 4096];
        read_block(blk, bs, &mut block)?;
        let mut off = 0usize;
        while off + 8 <= bs {
            let ino = u32::from_le_bytes(block[off..off + 4].try_into().unwrap());
            let rec = u16::from_le_bytes(block[off + 4..off + 6].try_into().unwrap()) as usize;
            let nl = block[off + 6] as usize;
            if rec < 8 || off + rec > bs || off + 8 + nl > off + rec || off + 8 + nl > bs { return Err(errno::EINVAL); }
            if ino != 0 && nl == name.len() && &block[off + 8..off + 8 + nl] == name {
                block[off..off + 4].copy_from_slice(&child.to_le_bytes());
                block[off + 7] = ftype;
                if let Err(e)=write_block(blk, bs, &block){poison_if_eio(e);return Err(e)}
                let t=(crate::time::realtime_ns()/1_000_000_000) as u32;
                dir.i_mtime=t;dir.i_ctime=t;
                if let Err(e)=poison_after_mutation(write_inode(&sb,dir_inum,&dir)){return Err(e)}
                return Ok(Some(ino));
            }
            off += rec;
        }
    }
    dir_insert(dir_inum, name, child, ftype)?;
    Ok(None)
}
/* Removes a directory entry (marks ino=0; slack reused by future inserts). */
fn dir_remove(dir_inum: u32, name: &[u8]) -> Result<u32, i64> {
    if poisoned(){return Err(errno::EIO)}
    let sb = superblock()?;
    let bs = block_size(&sb);
    let mut dir = read_inode(&sb, dir_inum)?;
    if dir.i_mode & 0o170000 != 0o040000 {
        return Err(errno::ENOTDIR);
    }
    if !is_extents(&dir){return Err(errno::EINVAL)}
    validate_mutable_tree(&sb,&dir)?;
    let size = inode_len(&dir) as usize;
    let nblocks = (size + bs - 1) / bs;
    for bi in 0..nblocks {
        let blk = read_file_block(&sb, &dir, bi as u32)?;
        if blk == 0 {
            continue;
        }
        let mut block = [0u8; 4096];
        read_block(blk, bs, &mut block)?;
        let mut off = 0usize;
        while off + 8 <= bs {
            let ino = u32::from_le_bytes(block[off..off + 4].try_into().unwrap());
            let rec = u16::from_le_bytes(block[off + 4..off + 6].try_into().unwrap()) as usize;
            let nl = block[off + 6] as usize;
            if rec < 8 || off + rec > bs || off + 8 + nl > off + rec || off + 8 + nl > bs {
                return Err(errno::EINVAL);
            }
            if ino != 0 && nl == name.len() && &block[off + 8..off + 8 + nl] == name {
                block[off..off + 4].copy_from_slice(&0u32.to_le_bytes());
                if let Err(e)=write_block(blk, bs, &block){poison_if_eio(e);return Err(e)}
                let t=(crate::time::realtime_ns()/1_000_000_000) as u32;
                dir.i_mtime=t;dir.i_ctime=t;
                if let Err(e)=poison_after_mutation(write_inode(&sb,dir_inum,&dir)){return Err(e)}
                return Ok(ino);
            }
            off += rec;
        }
    }
    Err(errno::ENOENT)
}
fn cleanup_new_inode(sb:&Super,inum:u32,is_dir:bool){
    if poisoned(){return}
    let mut inode=match read_inode_uncached(sb,inum){
        Ok(inode)=>inode,
        Err(_)=>{POISONED.store(true,Ordering::Release);return}
    };
    if is_extents(&inode)&&free_all_blocks(sb,inum,&mut inode).is_err(){
        POISONED.store(true,Ordering::Release);
        return
    }
    if write_inode(sb,inum,&inode).is_err()||free_inode(sb,inum,is_dir).is_err(){
        POISONED.store(true,Ordering::Release);
    }
}

/* Creates a regular file: alloc inode, init empty extent tree, link. */
pub fn create_file(path: &str, mode: u32) -> Result<crate::vfs::Inode, i64> {
    let (uid,gid)=crate::task::with_current_process(|p|(p.fsuid,p.fsgid)).unwrap_or((0,0));
    let _mutation=MUTATION_LOCK.lock();
    create_file_locked_owned(path,mode,uid,gid)
}
pub fn create_file_locked_owned(path: &str, mode: u32,uid:u32,gid:u32) -> Result<crate::vfs::Inode, i64> {
    if poisoned(){return Err(errno::EIO)}
    if !ready() {
        return Err(errno::ENODEV);
    }
    let (dir_rel, name) = split_parent(path)?;
    let dir_inum = lookup_inum(dir_rel)?;
    ensure_absent(path)?;
    let sb = superblock()?;
    let inum = alloc_inode(&sb, false)?;
    let t = (crate::time::realtime_ns() / 1_000_000_000) as u32;
    let mut inode = read_inode(&sb, inum)?;
    inode.i_mode = 0o100000 | (mode & 0o7777) as u16;
    inode.i_uid = 0;
    inode.i_gid = 0;
    set_inode_owner(&mut inode,Some(uid),Some(gid));
    inode.i_size_lo = 0;
    inode.i_size_high = 0;
    inode.i_atime = t;
    inode.i_ctime = t;
    inode.i_mtime = t;
    inode.i_dtime = 0;
    inode.i_links_count = 1;
    set_inode_blocks(&mut inode,0);
    inode.i_flags = 0x80000; /* EXTENTS_FL */
    for w in inode.i_block.iter_mut() {
        *w = 0;
    }
    /* Empty extent header (magic, max 4 inline). */
    let mut empty = [0u8; 60];
    empty[0..2].copy_from_slice(&EXT_MAGIC.to_le_bytes());
    empty[4..6].copy_from_slice(&4u16.to_le_bytes());
    set_inode_extent_bytes(&mut inode, &empty);
    if let Err(e)=write_inode(&sb, inum, &inode){
        return Err(discard_new_inode(&sb,inum,false,e))
    }
    if let Err(e) = dir_insert(dir_inum, name.as_bytes(), inum, 1) {
        cleanup_new_inode(&sb,inum,false);
        return Err(e);
    }
    Ok(make_vfs_inode(path, inum, &inode, &sb))
}
/* Creates a symlink: fast targets (<=60 bytes) live inline in i_block
   with no extent flag (Linux fast-symlink layout); longer targets use the
   extent-mapped body like regular files. */
pub fn symlink_path(path:&str,target:&str)->Result<crate::vfs::Inode,i64>{
  let (uid,gid)=crate::task::with_current_process(|p|(p.fsuid,p.fsgid)).unwrap_or((0,0));
  let _mutation=MUTATION_LOCK.lock();
  if poisoned(){return Err(errno::EIO)}
  if !ready(){return Err(errno::ENODEV)}
    let t=target.as_bytes();
    if t.is_empty(){return Err(errno::ENOENT)}
    if t.len()>4095{return Err(errno::ENAMETOOLONG)}
    let (dir_rel,name)=split_parent(path)?;
    let dir_inum=lookup_inum(dir_rel)?;
    ensure_absent(path)?;
 let sb=superblock()?;
 let inum=alloc_inode(&sb,false)?;
 let tm=(crate::time::realtime_ns()/1_000_000_000)as u32;
  let mut inode=read_inode(&sb,inum)?;
   inode.i_mode=0o120000|0o777;
   inode.i_uid=0;inode.i_gid=0;
  set_inode_owner(&mut inode,Some(uid),Some(gid));
 inode.i_size_lo=0;inode.i_size_high=0;
 inode.i_atime=tm;inode.i_ctime=tm;inode.i_mtime=tm;inode.i_dtime=0;
    inode.i_links_count=1;set_inode_blocks(&mut inode,0);inode.i_flags=0;
 for w in inode.i_block.iter_mut(){*w=0;}
 if t.len()<60{
  let raw=unsafe{core::slice::from_raw_parts_mut(inode.i_block.as_mut_ptr() as *mut u8,60)};
  raw[..t.len()].copy_from_slice(t);
  inode.i_size_lo=t.len() as u32;
  if let Err(e)=write_inode(&sb,inum,&inode){return Err(discard_new_inode(&sb,inum,false,e))}
 }else{
   inode.i_flags=0x80000;
   let mut empty=[0u8;60];empty[0..2].copy_from_slice(&EXT_MAGIC.to_le_bytes());empty[4..6].copy_from_slice(&4u16.to_le_bytes());
   set_inode_extent_bytes(&mut inode,&empty);
  if let Err(e)=write_inode(&sb,inum,&inode){return Err(discard_new_inode(&sb,inum,false,e))}
  let bs=block_size(&sb);
  let mut done=0usize;
  let mut lb=0u32;
  let mut fail:Option<i64>=None;
  while done<t.len(){
   if lb as usize>=t.len().div_ceil(bs){fail=Some(errno::EINVAL);break}
    let pblk=match alloc_block(&sb){Ok(b)=>b,Err(e)=>{fail=Some(e);break}};
    if let Err(e)=validate_allocated_data_block(&sb,pblk){fail=Some(e);break}
    let n=core::cmp::min(t.len()-done,bs);
    let mut block=[0u8;4096];
    block[..n].copy_from_slice(&t[done..done+n]);
    if let Err(e)=write_block(pblk,bs,&block[..bs]){fail=Some(free_precommitted_block(&sb,pblk,e));break}
   let visible=(done+n)as u64;
   if let Err(e)=extent_append(&sb,inum,lb,pblk,visible){fail=Some(e);break}
   inode=match read_inode(&sb,inum){Ok(inode)=>inode,Err(e)=>{fail=Some(e);break}};
   done+=n;lb+=1;
  }
  if let Some(e)=fail{cleanup_new_inode(&sb,inum,false);return Err(e)}
  inode.i_size_lo=t.len() as u32;inode.i_size_high=0;
  let expected=inode_extent_bytes(&inode);
  if let Err(e)=write_inode_verified(&sb,inum,&inode,&expected){return Err(e)}
 }
 if let Err(e)=dir_insert(dir_inum,name.as_bytes(),inum,7){
  cleanup_new_inode(&sb,inum,false);
  return Err(e);
 }
 Ok(make_vfs_inode(path,inum,&inode,&sb))
}
/* Adds another directory name for an existing non-directory inode. */
pub fn link_path(old:&str,new:&str)->Result<crate::vfs::Inode,i64>{
    let _mutation=MUTATION_LOCK.lock();
    if poisoned(){return Err(errno::EIO)}
    if !ready(){return Err(errno::ENODEV)}
    let inum=lookup_inum(old)?;
    let (dir_rel,name)=split_parent(new)?;
    let dir_inum=lookup_inum(dir_rel)?;
    ensure_absent(new)?;
    let sb=superblock()?;
    let mut inode=read_inode(&sb,inum)?;
    if inode.i_mode&0o170000==0o040000{return Err(errno::EPERM)}
    if inode.i_links_count==0{return Err(errno::ENOENT)}
    if inode.i_links_count==u16::MAX{return Err(errno::EMLINK)}
    let ftype=match inode.i_mode&0o170000{0o040000=>2,0o100000=>1,0o120000=>7,_=>0};
    dir_insert(dir_inum,name.as_bytes(),inum,ftype)?;
    inode.i_links_count+=1;
    inode.i_ctime=(crate::time::realtime_ns()/1_000_000_000)as u32;
    poison_after_mutation(write_inode(&sb,inum,&inode))?;
    Ok(make_vfs_inode(new,inum,&inode,&sb))
}
pub fn set_times(inum:u32,atime:Option<i64>,mtime:Option<i64>)->Result<(),i64>{let _mutation=MUTATION_LOCK.lock();set_times_locked(inum,atime,mtime)}
pub fn set_times_locked(inum:u32,atime:Option<i64>,mtime:Option<i64>)->Result<(),i64>{
     if poisoned(){return Err(errno::EIO)}
     if !ready(){return Err(errno::ENODEV)}
    if atime.is_none()&&mtime.is_none(){return Ok(())}
    let sb=superblock()?;let mut inode=read_inode(&sb,inum)?;
    let to_sec=|ns:i64|->Result<u32,i64>{let sec=ns.div_euclid(1_000_000_000);if sec<0||sec>u32::MAX as i64{return Err(errno::EOVERFLOW)}Ok(sec as u32)};
    if let Some(ns)=atime{inode.i_atime=to_sec(ns)?;}
    if let Some(ns)=mtime{inode.i_mtime=to_sec(ns)?;}
    inode.i_ctime=(crate::time::realtime_ns()/1_000_000_000)as u32;
    poison_after_mutation(write_inode(&sb,inum,&inode))
}
fn inode_file_type(inode:&Inode)->u8{match inode.i_mode&0o170000{0o040000=>2,0o100000=>1,0o120000=>7,_=>0}}
fn mark_inode_deleted(inode:&mut Inode,clear_size:bool){
 let t=(crate::time::realtime_ns()/1_000_000_000)as u32;
 inode.i_links_count=0;inode.i_dtime=t;inode.i_ctime=t;inode.i_mtime=t;inode.i_atime=t;
 if clear_size{inode.i_size_lo=0;inode.i_size_high=0;}
}
fn drop_inode_link(sb:&Super,inum:u32)->Result<(),i64>{
  if poisoned(){return Err(errno::EIO)}
   let mut inode=read_inode(sb,inum)?;
   if inode.i_mode&0o170000==0o040000{return Err(errno::EISDIR)}
   if inode.i_links_count<=1{validate_reclaimable_inode(sb,inum,&inode)?;}
   if inode.i_links_count>0{inode.i_links_count-=1;}
 let t=(crate::time::realtime_ns()/1_000_000_000)as u32;
 inode.i_ctime=t;
   if inode.i_links_count==0{
    inode.i_dtime=t;
    let vfs_ino=(inum as u64)+INO_BASE;
    if crate::fd::any_open_ino(vfs_ino){return poison_after_mutation(write_inode(sb,inum,&inode))}
    inode.i_size_lo=0;inode.i_size_high=0;
    if is_extents(&inode){free_all_blocks(sb,inum,&mut inode)?;}
  poison_after_mutation(write_inode(sb,inum,&inode))?;
  poison_after_mutation(free_inode(sb,inum,false))
 }else{poison_after_mutation(write_inode(sb,inum,&inode))}
}
/* Unlinks a regular file: remove dir entry, free blocks + inode. */
pub fn unlink_path(path: &str) -> Result<(), i64> {
    let _mutation=MUTATION_LOCK.lock();
    if poisoned(){return Err(errno::EIO)}
    if !ready() {
        return Err(errno::ENODEV);
    }
    let (dir_rel, name) = split_parent(path)?;
    let dir_inum = lookup_inum(dir_rel)?;
    let sb = superblock()?;
    let inum = lookup_inum(path)?;
    let inode = read_inode(&sb, inum)?;
    if inode.i_mode & 0o170000 == 0o040000 {
        return Err(errno::EISDIR);
    }
    if inode.i_links_count<=1{validate_reclaimable_inode(&sb,inum,&inode)?;}
    let removed = dir_remove(dir_inum, name.as_bytes())?;
    if removed != inum {
        POISONED.store(true,Ordering::Release);
        return Err(errno::EIO);
    }
    poison_after_mutation(drop_inode_link(&sb,inum))
}
/* Reclaims an orphan inode (nlink==0) on its last close. Called when the
   final open description for an ext4 inode is dropped; unlinked-but-open
   files stay readable/writable until then. No-op if still linked. */
  pub fn free_orphan_if_unlinked(inum:u32,excluding:u32){
   let _mutation=MUTATION_LOCK.lock();
   if poisoned(){return}
   if !ready(){return}
   let sb=match superblock(){Ok(v)=>v,Err(_)=>return};
   let mut inode=match read_inode_uncached(&sb,inum){Ok(v)=>v,Err(_)=>return};
    if inode.i_links_count!=0{return}
    if inode.i_mode==0{return}
     if crate::fd::any_other_open_ino((inum as u64)+INO_BASE,excluding){return}
    if !inode_bitmap_allocated(&sb,inum).unwrap_or(false){return}
    if let Err(e)=validate_reclaimable_inode(&sb,inum,&inode){if e==errno::EIO{POISONED.store(true,Ordering::Release);}return}
    let is_dir=inode.i_mode&0o170000==0o040000;
  mark_inode_deleted(&mut inode,true);
   if is_extents(&inode)&&free_all_blocks(&sb,inum,&mut inode).is_err(){
   POISONED.store(true,Ordering::Release);
   return
  }
  if write_inode(&sb,inum,&inode).is_err()||free_inode(&sb,inum,is_dir).is_err(){
   POISONED.store(true,Ordering::Release);
  }
 }
/* Makes a directory with . and .. entries. */
pub fn mkdir_path(path: &str, mode: u32) -> Result<crate::vfs::Inode, i64> {
    let (uid,gid)=crate::task::with_current_process(|p|(p.fsuid,p.fsgid)).unwrap_or((0,0));
    let _mutation=MUTATION_LOCK.lock();
    if poisoned(){return Err(errno::EIO)}
    if !ready() {
        return Err(errno::ENODEV);
    }
    let (dir_rel, name) = split_parent(path)?;
    let dir_inum = lookup_inum(dir_rel)?;
    ensure_absent(path)?;
    let sb = superblock()?;
    let bs = block_size(&sb);
    let inum = alloc_inode(&sb, true)?;
    let t = (crate::time::realtime_ns() / 1_000_000_000) as u32;
    let mut inode = read_inode(&sb, inum)?;
    inode.i_mode = 0o040000 | (mode & 0o7777) as u16;
    inode.i_uid = 0;
    inode.i_gid = 0;
    set_inode_owner(&mut inode,Some(uid),Some(gid));
    inode.i_size_lo = 0;
    inode.i_size_high = 0;
    inode.i_atime = t;
    inode.i_ctime = t;
    inode.i_mtime = t;
    inode.i_dtime = 0;
    inode.i_links_count = 2;
    set_inode_blocks(&mut inode,0);
    inode.i_flags = 0x80000;
    for w in inode.i_block.iter_mut() {
        *w = 0;
    }
    let mut empty = [0u8; 60];
    empty[0..2].copy_from_slice(&EXT_MAGIC.to_le_bytes());
    empty[4..6].copy_from_slice(&4u16.to_le_bytes());
    set_inode_extent_bytes(&mut inode, &empty);
    if let Err(e)=write_inode(&sb,inum,&inode){
        return Err(discard_new_inode(&sb,inum,true,e))
    }
    /* Allocate the first directory block (. and ..). */
    let pblk = match alloc_block(&sb) {
        Ok(b) => b,
        Err(e) => {
            return Err(discard_new_inode(&sb,inum,true,e));
        },
    };
    validate_allocated_data_block(&sb,pblk)?;
    let mut block = [0u8; 4096];
    /* "." entry (rec_len sized to leave room for ".."). */
    let dot_len = dir_entry_len(1);
    block[0..4].copy_from_slice(&inum.to_le_bytes());
    block[4..6].copy_from_slice(&(dot_len as u16).to_ne_bytes());
    block[6] = 1;
    block[7] = 2;
    block[8] = b'.';
    /* ".." entry (spans rest of block). */
    let off2 = dot_len;
    block[off2..off2 + 4].copy_from_slice(&dir_inum.to_le_bytes());
    block[off2 + 4..off2 + 6].copy_from_slice(&((bs - off2) as u16).to_ne_bytes());
    block[off2 + 6] = 2;
    block[off2 + 7] = 2;
    block[off2 + 8..off2 + 10].copy_from_slice(b"..");
    if let Err(e) = write_block(pblk, bs, &block) {
        let e = free_precommitted_block(&sb,pblk,e);
        if poisoned(){return Err(e)}
        return Err(discard_new_inode(&sb,inum,true,e));
    }
    if let Err(e) = extent_append(&sb, inum, 0, pblk, bs as u64) {
        cleanup_new_inode(&sb,inum,true);
        return Err(e)
    }
    inode=match read_inode(&sb,inum){
        Ok(inode)=>inode,
        Err(e)=>{cleanup_new_inode(&sb,inum,true);return Err(e)}
    };
    if let Err(e) = dir_insert(dir_inum, name.as_bytes(), inum, 2) {
        cleanup_new_inode(&sb,inum,true);
        return Err(e);
    }
    poison_after_mutation(adjust_dir_link(&sb,dir_inum,1))?;
    Ok(make_vfs_inode(path, inum, &inode, &sb))
}
/* Removes an empty directory (only . and .. allowed). */
pub fn rmdir_path(path: &str) -> Result<(), i64> {
    let _mutation=MUTATION_LOCK.lock();
    if poisoned(){return Err(errno::EIO)}
    if !ready() {
        return Err(errno::ENODEV);
    }
    let (dir_rel, name) = split_parent(path)?;
    let dir_inum = lookup_inum(dir_rel)?;
    let sb = superblock()?;
    /* Verify empty (only . and ..). */
    let inum = {
        let blk0 = {
            let dir = read_inode(&sb, dir_inum)?;
            let size = inode_len(&dir) as usize;
            let bs = block_size(&sb);
            let nblocks = (size + bs - 1) / bs;
            let mut found = None;
            for bi in 0..nblocks {
                let blk = read_file_block(&sb, &dir, bi as u32)?;
                if blk == 0 {
                    continue;
                }
                let mut block = [0u8; 4096];
                read_block(blk, bs, &mut block)?;
                let mut off = 0usize;
                while off + 8 <= bs {
                    let ino = u32::from_le_bytes(block[off..off + 4].try_into().unwrap());
                    let rec = u16::from_le_bytes(block[off + 4..off + 6].try_into().unwrap()) as usize;
                    let nl = block[off + 6] as usize;
                    if rec < 8 || off + rec > bs || off+8+nl>off+rec || off+8+nl>bs {
                        return Err(errno::EINVAL);
                    }
                    if ino != 0 && nl == name.len() && &block[off + 8..off + 8 + nl] == name.as_bytes() {
                        found = Some(ino);
                        break;
                    }
                    off += rec;
                }
                if found.is_some() {
                    break;
                }
            }
            found.ok_or(errno::ENOENT)?
        };
        blk0
    };
    let mut inode = read_inode(&sb, inum)?;
    if inode.i_mode & 0o170000 != 0o040000 {
        return Err(errno::ENOTDIR);
    }
    validate_reclaimable_inode(&sb,inum,&inode)?;
    /* Count entries; fail if beyond . and ... */
    let size = inode_len(&inode) as usize;
    let bs = block_size(&sb);
    let nblocks = (size + bs - 1) / bs;
    let mut entries = 0u32;
    for bi in 0..nblocks {
        let blk = read_file_block(&sb, &inode, bi as u32)?;
        if blk == 0 {
            continue;
        }
        let mut block = [0u8; 4096];
        read_block(blk, bs, &mut block)?;
        let mut off = 0usize;
        while off + 8 <= bs {
            let ino = u32::from_le_bytes(block[off..off + 4].try_into().unwrap());
            let rec = u16::from_le_bytes(block[off + 4..off + 6].try_into().unwrap()) as usize;
            let nl = block[off + 6] as usize;
            if rec < 8 || off + rec > bs || off + 8 + nl > off + rec || off + 8 + nl > bs {
                return Err(errno::EINVAL);
            }
            if ino != 0 {
                let dot = nl == 1 && block[off + 8] == b'.';
                let dotdot = nl == 2 && &block[off + 8..off + 10] == b"..";
                if !dot && !dotdot {
                    return Err(errno::ENOTEMPTY);
                }
                entries += 1;
            }
            off += rec;
        }
    }
    if entries > 2 {
        return Err(errno::ENOTEMPTY);
    }
    dir_remove(dir_inum, name.as_bytes())?;
    let is_open = crate::fd::any_open_ino((inum as u64)+INO_BASE);
    mark_inode_deleted(&mut inode,!is_open);
    if !is_open {
        poison_after_mutation(free_all_blocks(&sb,inum, &mut inode))?;
    }
    poison_after_mutation(write_inode(&sb, inum, &inode))?;
    if !is_open {
        poison_after_mutation(free_inode(&sb, inum, true))?;
    }
    poison_after_mutation(adjust_dir_link(&sb,dir_inum,-1))?;
    Ok(())
}
fn dir_is_empty(inum:u32)->Result<bool,i64>{
 let sb=superblock()?;let inode=read_inode(&sb,inum)?;
 if inode.i_mode&0o170000!=0o040000{return Err(errno::ENOTDIR)}
 let size=inode_len(&inode)as usize;let bs=block_size(&sb);let nblocks=(size+bs-1)/bs;let mut entries=0u32;
 for bi in 0..nblocks{
  let blk=read_file_block(&sb,&inode,bi as u32)?;if blk==0{continue}
  let mut block=[0u8;4096];read_block(blk,bs,&mut block)?;let mut off=0usize;
   while off+8<=bs{
    let ino=u32::from_le_bytes(block[off..off+4].try_into().unwrap());
    let rec=u16::from_le_bytes(block[off+4..off+6].try_into().unwrap())as usize;
    let nl=block[off+6]as usize;
    if rec<8||off+rec>bs||off+8+nl>off+rec||off+8+nl>bs{return Err(errno::EINVAL)}
    if ino!=0{
     let dot=nl==1&&block[off+8]==b'.';
     let dotdot=nl==2&&&block[off+8..off+10]==b"..";
     if !dot&&!dotdot{return Ok(false)}
     entries+=1;
    }
    off+=rec;
   }
 }
 Ok(entries<=2)
}
fn delete_directory_inode(sb:&Super,inum:u32)->Result<(),i64>{
  if poisoned(){return Err(errno::EIO)}
  let mut inode=read_inode(sb,inum)?;
  if inode.i_mode&0o170000!=0o040000{return Err(errno::ENOTDIR)}
  validate_reclaimable_inode(sb,inum,&inode)?;
  let is_open=crate::fd::any_open_ino((inum as u64)+INO_BASE);
  mark_inode_deleted(&mut inode,!is_open);
  if is_open{
  return poison_after_mutation(write_inode(sb,inum,&inode))
 }
  poison_after_mutation(free_all_blocks(sb,inum,&mut inode))?;
 poison_after_mutation(write_inode(sb,inum,&inode))?;
 poison_after_mutation(free_inode(sb,inum,true))
}
fn adjust_dir_link(sb:&Super,inum:u32,delta:i32)->Result<(),i64>{
  if poisoned(){return Err(errno::EIO)}
  let mut inode=read_inode(sb,inum)?;
 if inode.i_mode&0o170000!=0o040000{return Err(errno::ENOTDIR)}
 if delta<0{if inode.i_links_count>0{inode.i_links_count-=1}}else{inode.i_links_count=inode.i_links_count.saturating_add(1)}
 inode.i_ctime=(crate::time::realtime_ns()/1_000_000_000)as u32;write_inode(sb,inum,&inode)
}
fn restore_rename_target(ndir:u32,nname:&[u8],previous:Option<u32>,previous_ftype:Option<u8>)->Result<(),i64>{
 if poisoned(){return Err(errno::EIO)}
 match (previous,previous_ftype){
  (Some(dest),Some(dest_type))=>dir_upsert(ndir,nname,dest,dest_type).map(|_|()),
  (None,_)=>dir_remove(ndir,nname).map(|_|()),
  _=>Err(errno::EINVAL),
 }
}
fn rename_rollback_error(original:i64,rollback:Result<(),i64>)->i64{
 match rollback{
  Ok(())=>original,
  Err(_)=>{
   POISONED.store(true,Ordering::Release);
   errno::EIO
  },
 }
}
pub fn rename_path(old: &str, new: &str) -> Result<(), i64> {
     let _mutation=MUTATION_LOCK.lock();
     if poisoned(){return Err(errno::EIO)}
     if !ready() {
        return Err(errno::ENODEV);
    }
    if old==new{lookup_inum(old)?;return Ok(())}
    let (odir_rel, oname) = split_parent(old)?;
    let (ndir_rel, nname) = split_parent(new)?;
    let odir = lookup_inum(odir_rel)?;
    let ndir = lookup_inum(ndir_rel)?;
    let sb = superblock()?;
    let odir_inode=read_inode(&sb,odir)?;
    let ndir_inode=read_inode(&sb,ndir)?;
    if odir_inode.i_mode&0o170000!=0o040000{return Err(errno::ENOTDIR)}
    if ndir_inode.i_mode&0o170000!=0o040000{return Err(errno::ENOTDIR)}
    let inum=lookup_inum(old)?;
    let inode=read_inode(&sb,inum)?;
     let source_is_dir=inode.i_mode&0o170000==0o040000;
     if source_is_dir{
      validate_mutable_tree(&sb,&inode)?;
      let old_bytes=old.as_bytes();let new_bytes=new.as_bytes();
     if new_bytes.starts_with(old_bytes)&&new_bytes.get(old_bytes.len())==Some(&b'/')||old_bytes.starts_with(new_bytes)&&old_bytes.get(new_bytes.len())==Some(&b'/'){return Err(errno::EINVAL)}
    }
    let target=match lookup_inum(new){Ok(v)=>Some(v),Err(e)if e==errno::ENOENT=>None,Err(e)=>return Err(e)};
    if target==Some(inum){return Ok(())}
    let ftype=inode_file_type(&inode);
    let mut previous_ftype=None;
    if let Some(dest)=target{
     let dest_inode=read_inode(&sb,dest)?;
     let dest_is_dir=dest_inode.i_mode&0o170000==0o040000;
      if source_is_dir!=dest_is_dir{return Err(if source_is_dir{errno::ENOTDIR}else{errno::EISDIR})}
       if dest_is_dir||dest_inode.i_links_count<=1{validate_reclaimable_inode(&sb,dest,&dest_inode)?;}
       if dest_is_dir&&!dir_is_empty(dest)?{return Err(errno::ENOTEMPTY)}
     previous_ftype=Some(inode_file_type(&dest_inode));
    }
    let previous=dir_upsert(ndir,nname.as_bytes(),inum,ftype)?;
    if source_is_dir{
     if let Err(e)=dir_upsert(inum,b"..",ndir,2){
      if poisoned(){return Err(errno::EIO)}
      return Err(rename_rollback_error(e,restore_rename_target(ndir,nname.as_bytes(),previous,previous_ftype)))
     }
    }
    if let Err(e)=dir_remove(odir,oname.as_bytes()){
     if poisoned(){return Err(errno::EIO)}
     if source_is_dir{
      if let Err(rollback)=dir_upsert(inum,b"..",odir,2){
       return Err(rename_rollback_error(e,Err(rollback)))
      }
     }
     return Err(rename_rollback_error(e,restore_rename_target(ndir,nname.as_bytes(),previous,previous_ftype)))
    }
    let t=(crate::time::realtime_ns()/1_000_000_000)as u32;
    let mut moved=inode;moved.i_ctime=t;poison_after_mutation(write_inode(&sb,inum,&moved))?;
    if source_is_dir&&odir!=ndir{
     poison_after_mutation(adjust_dir_link(&sb,odir,-1))?;
     poison_after_mutation(adjust_dir_link(&sb,ndir,1))?;
    }
    if let Some(dest)=previous{
     if source_is_dir{
      poison_after_mutation(delete_directory_inode(&sb,dest))?;
      poison_after_mutation(adjust_dir_link(&sb,ndir,-1))?;
     }else{
      poison_after_mutation(drop_inode_link(&sb,dest))?;
     }
    }
    Ok(())
}
fn extent_with_len(e:&Extent,len:u32)->Extent{
    let mut kept=*e;
    kept.ee_len=if extent_is_unwritten(e){0x8000|len as u16}else{len as u16};
    kept
}
fn extent_keep_len(e:&Extent,keep_lb:u64)->Result<u32,i64>{
    let len=extent_actual_len(e)?;
    let end=extent_logical_end(e)?;
    Ok(if end<=keep_lb{len}else if (e.ee_block as u64)<keep_lb{(keep_lb-e.ee_block as u64)as u32}else{0})
}
fn set_truncated_inode(inode:&mut Inode,root:&[u8;60],blocks:u64,size:u64){
    set_inode_extent_bytes(inode,root);
    set_inode_blocks(inode,blocks);
    inode.i_size_lo=size as u32;
    inode.i_size_high=(size>>32)as u32;
    let t=(crate::time::realtime_ns()/1_000_000_000)as u32;
    inode.i_mtime=t;
    inode.i_ctime=t;
}
fn zero_truncate_tail(sb:&Super,inode:&Inode,size:u64)->Result<(),i64>{
    let bs=block_size(sb);
    if size==0||size%bs as u64==0{return Ok(())}
    let lb=(size/bs as u64)as u32;
    let block=read_file_block(sb,inode,lb)?;
    if block==0{return Ok(())}
    let mut data=[0u8;4096];
    read_block(block,bs,&mut data)?;
    data[(size%bs as u64)as usize..bs].fill(0);
    write_block(block,bs,&data[..bs])
}
fn free_extent_tail(sb:&Super,e:&Extent,keep_lb:u64)->Result<(),i64>{
    let len=extent_actual_len(e)?;
    let keep=extent_keep_len(e,keep_lb)?;
    let start=extent_start(&e);
    for b in keep as u64..len as u64{
        free_block_or_poison(sb,start+b)?;
    }
    Ok(())
}
fn root_references_block(root:&[u8;60],block:u64)->bool{
    let Ok(h)=read_extent_header(root)else{return false};
    if h.eh_depth!=1{return false}
    for i in 0..h.eh_entries as usize{
        let off=12+i*12;
        if extent_idx_block(&read_extent_idx(&root[off..off+12]))==block{return true}
    }
    false
}
fn free_old_depth1_tree(sb:&Super,root:&[u8;60],leaves:&[[u8;4096];4],h:&ExtentHeader,keep_lb:u64,new_root:&[u8;60])->Result<(),i64>{
    let bs=block_size(sb);
    for i in 0..h.eh_entries as usize{
        let off=12+i*12;
        let idx=read_extent_idx(&root[off..off+12]);
        let leaf_block=extent_idx_block(&idx);
        let lh=poison_after_mutation(validate_extent_node(sb,&leaves[i][..bs],0,false))?;
        for j in 0..lh.eh_entries as usize{
            let off=12+j*12;
            let e=read_extent(&leaves[i][off..off+12]);
            poison_after_mutation(free_extent_tail(sb,&e,keep_lb))?;
        }
        if !root_references_block(new_root,leaf_block){free_block_or_poison(sb,leaf_block)?;}
    }
    Ok(())
}
fn free_old_depth0_tails(sb:&Super,root:&[u8;60],h:&ExtentHeader,keep_lb:u64)->Result<(),i64>{
    for i in 0..h.eh_entries as usize{
        let off=12+i*12;
        let e=read_extent(&root[off..off+12]);
        poison_after_mutation(free_extent_tail(sb,&e,keep_lb))?;
    }
    Ok(())
}
fn inode_extent_state_matches(inode:&Inode,root:&[u8;60],size:u64,blocks:u64)->bool{
 inode_extent_bytes(inode)==*root&&inode_len(inode)==size&&inode_blocks(inode)==blocks
}
fn restore_in_place_leaves(sb:&Super,blocks:&[u64;4],sources:&[usize;4],leaves:&[[u8;4096];4],count:usize)->Result<(),i64>{
 let bs=block_size(sb);let mut first=None;
 for i in 0..count{if write_block(blocks[i],bs,&leaves[sources[i]][..bs]).is_err()&&first.is_none(){first=Some(errno::EIO);}}
 first.map_or(Ok(()),Err)
}
fn truncate_shrink(sb:&Super,inum:u32,size:u64,inode:&Inode,h:&ExtentHeader)->Result<(),i64>{
    let mut extra_blocks=[0u64;4];
    let mut extra_count=0usize;
    let result=truncate_shrink_inner(sb,inum,size,inode,h,false,&mut extra_blocks,&mut extra_count);
    let result=if matches!(result,Err(ref f)if f.errno==errno::ENOSPC&&f.phase==ExtentPhase::PreCommit)&&h.eh_depth==1{
        if let Err(e)=rollback_blocks(sb,&extra_blocks[..extra_count]){return Err(e)}
        extra_count=0;
        truncate_shrink_inner(sb,inum,size,inode,h,true,&mut extra_blocks,&mut extra_count)
    }else{result};
    match result{
        Ok(())=>Ok(()),
        Err(failure)=>{
            if failure.phase==ExtentPhase::PreCommit{
                if let Err(e)=rollback_blocks(sb,&extra_blocks[..extra_count]){return Err(e)}
            }
            Err(failure.errno)
        }
    }
}
fn truncate_shrink_inner(sb:&Super,inum:u32,size:u64,inode:&Inode,h:&ExtentHeader,in_place:bool,extra_blocks:&mut[u64;4],extra_count:&mut usize)->ExtentResult<()>{
    let bs=block_size(sb);
    let keep_lb=size/bs as u64+u64::from(size%bs as u64!=0);
    let block_sectors=(bs/512)as u64;
    let old_root=inode_extent_bytes(inode);
    if h.eh_depth==0{
        let mut new_root=old_root;
        let mut new_entries=0usize;
        let mut kept_sectors=0u64;
        for i in 0..h.eh_entries as usize{
            let off=12+i*12;
            let e=read_extent(&old_root[off..off+12]);
            let keep=extent_keep_len(&e,keep_lb)?;
            if keep>0{
                let dst=12+new_entries*12;
                write_extent(&mut new_root[dst..dst+12],extent_with_len(&e,keep));
                kept_sectors=kept_sectors.checked_add(keep as u64*block_sectors).ok_or(ExtentFailure::from(errno::EINVAL))?;
                new_entries+=1;
            }
        }
        new_root[2..4].copy_from_slice(&(new_entries as u16).to_le_bytes());
        let mut updated=*inode;
        set_truncated_inode(&mut updated,&new_root,kept_sectors,size);
        commit_extent_inode(sb,inum,&updated,&new_root)?;
        zero_truncate_tail(sb,inode,size).map_err(|_|ExtentFailure::committed_cleanup())?;
        return free_old_depth0_tails(sb,&old_root,h,keep_lb).map_err(|_|ExtentFailure::committed_cleanup())
    }
    if h.eh_depth!=1{return Err(errno::ENOSPC.into())}
    let mut replacements=[[0u8;4096];4];
    let mut old_leaves=[[0u8;4096];4];
    let mut indexes=[ExtentIdx{ei_block:0,ei_leaf_lo:0,ei_leaf_hi:0,ei_unused:0};4];
    let mut old_leaf_blocks=[0u64;4];
    let mut old_leaf_sources=[0usize;4];
    let mut inline=[Extent{ee_block:0,ee_len:0,ee_start_hi:0,ee_start_lo:0};4];
    let mut total_entries=0usize;
    let mut new_leaf_count=0usize;
    let mut kept_sectors=0u64;
    for i in 0..h.eh_entries as usize{
        let off=12+i*12;
        let idx=read_extent_idx(&old_root[off..off+12]);
        let leaf_block=extent_idx_block(&idx);
        validate_data_range(sb,leaf_block,1)?;
        let mut leaf=[0u8;4096];
        read_block(leaf_block,bs,&mut leaf)?;
        old_leaves[i]=leaf;
        let lh=validate_extent_node(sb,&leaf[..bs],0,false)?;
        validate_extent_entries(sb,&leaf[..bs],&lh,false)?;
        let mut replacement=leaf;
        let mut new_entries=0usize;
        for j in 0..lh.eh_entries as usize{
            let off=12+j*12;
            let e=read_extent(&leaf[off..off+12]);
            let keep=extent_keep_len(&e,keep_lb)?;
            if keep>0{
                let kept=extent_with_len(&e,keep);
                let dst=12+new_entries*12;
                write_extent(&mut replacement[dst..dst+12],kept);
                if total_entries<4{inline[total_entries]=kept;}
                total_entries+=1;
                new_entries+=1;
                kept_sectors=kept_sectors.checked_add(keep as u64*block_sectors).ok_or(ExtentFailure::from(errno::EINVAL))?;
            }
        }
        replacement[2..4].copy_from_slice(&(new_entries as u16).to_le_bytes());
        if new_entries>0{
            replacements[new_leaf_count]=replacement;
            old_leaf_blocks[new_leaf_count]=leaf_block;
            old_leaf_sources[new_leaf_count]=i;
            indexes[new_leaf_count].ei_block=read_extent(&replacement[12..24]).ee_block;
            new_leaf_count+=1;
        }
    }
    let mut new_root=[0u8;60];
    let mut metadata_sectors=0u64;
    if total_entries<=4{
        new_root[0..2].copy_from_slice(&EXT_MAGIC.to_le_bytes());
        new_root[2..4].copy_from_slice(&(total_entries as u16).to_le_bytes());
        new_root[4..6].copy_from_slice(&4u16.to_le_bytes());
        new_root[8..12].copy_from_slice(&old_root[8..12]);
        for i in 0..total_entries{
            let off=12+i*12;
            write_extent(&mut new_root[off..off+12],inline[i]);
        }
    }else{
        if new_leaf_count>4{return Err(errno::ENOSPC.into())}
        new_root[0..2].copy_from_slice(&EXT_MAGIC.to_le_bytes());
        new_root[2..4].copy_from_slice(&(new_leaf_count as u16).to_le_bytes());
        new_root[4..6].copy_from_slice(&4u16.to_le_bytes());
        new_root[6..8].copy_from_slice(&1u16.to_le_bytes());
        new_root[8..12].copy_from_slice(&old_root[8..12]);
        for i in 0..new_leaf_count{
            let leaf_block=if in_place{old_leaf_blocks[i]}else{
                let block=alloc_block(sb)?;
                stage_tree_block(sb,inode,block,extra_blocks,extra_count)?;
                block
            };
            if in_place{
                if let Err(e)=write_block(leaf_block,bs,&replacements[i][..bs]){
                    if let Err(restore)=restore_in_place_leaves(sb,&old_leaf_blocks,&old_leaf_sources,&old_leaves,i+1){return Err(ExtentFailure::unsafe_precommit(restore));}
                    return Err(ExtentFailure::unsafe_precommit(e));
                }
            }else{write_block(leaf_block,bs,&replacements[i][..bs])?;}
            let idx=ExtentIdx{ei_block:indexes[i].ei_block,ei_leaf_lo:leaf_block as u32,ei_leaf_hi:(leaf_block>>32)as u16,ei_unused:0};
            let off=12+i*12;
            write_extent_idx(&mut new_root[off..off+12],idx);
        }
        metadata_sectors=new_leaf_count as u64*block_sectors;
    }
    let blocks=kept_sectors.checked_add(metadata_sectors).ok_or(ExtentFailure::from(errno::EINVAL))?;
    let mut updated=*inode;
    set_truncated_inode(&mut updated,&new_root,blocks,size);
    if let Err(failure)=commit_extent_inode(sb,inum,&updated,&new_root){
        if in_place&&failure.phase==ExtentPhase::InodeCommit{
            if let Ok(actual)=read_inode_uncached(sb,inum){
                if inode_extent_state_matches(&actual,&old_root,inode_len(inode),inode_blocks(inode)){
                    if in_place{if let Err(e)=restore_in_place_leaves(sb,&old_leaf_blocks,&old_leaf_sources,&old_leaves,new_leaf_count){return Err(ExtentFailure::unsafe_precommit(e));}}
                    else if let Err(e)=rollback_blocks(sb,&extra_blocks[..*extra_count]){return Err(ExtentFailure::unsafe_precommit(e));}
                    *extra_count=0;
                }
            }
        }
        return Err(failure);
    }
    zero_truncate_tail(sb,inode,size).map_err(|_|ExtentFailure::committed_cleanup())?;
    free_old_depth1_tree(sb,&old_root,&old_leaves,h,keep_lb,&new_root).map_err(|_|ExtentFailure::committed_cleanup())
}

/* Truncates (shrink frees tail blocks; grow sets size, holes read as zeros). */
pub fn truncate_file(inum: u32, size: u64) -> Result<(), i64> {
    let _mutation=MUTATION_LOCK.lock();
    truncate_file_locked(inum,size)
}
pub fn truncate_file_locked(inum: u32, size: u64) -> Result<(), i64> {
    if poisoned(){return Err(errno::EIO)}
    if !ready() {
        return Err(errno::ENODEV);
    }
    let sb = superblock()?;
    let mut inode = read_inode(&sb, inum)?;
    if inode.i_mode & 0o170000 == 0o040000 {
        return Err(errno::EISDIR);
    }
    if inode.i_mode & 0o170000 != 0o100000 {
        return Err(errno::EINVAL);
    }
    if !is_extents(&inode) {
        return Err(errno::EINVAL);
    }
    if inode.i_file_acl_lo != 0 {
        return Err(errno::EOPNOTSUPP);
    }
    let h = validate_tree(&sb, &inode, false)?;
    let bs = block_size(&sb);
    if bs < 12 || bs > 4096 || size > (1u64<<32)*bs as u64 {
        return Err(errno::EINVAL);
    }
    let cur = inode_len(&inode);
    if size == cur {
        return Ok(());
    }
    if size > cur {
        zero_truncate_tail(&sb,&inode,cur)?;
        let expected=inode_extent_bytes(&inode);
        inode.i_size_lo = size as u32;
        inode.i_size_high = (size >> 32) as u32;
        let t = (crate::time::realtime_ns() / 1_000_000_000) as u32;
        inode.i_mtime = t;
        inode.i_ctime = t;
        write_inode_verified(&sb,inum,&inode,&expected)?;
        return Ok(());
    }
    truncate_shrink(&sb,inum,size,&inode,&h)
}
