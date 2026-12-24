//! Allocation-free initramfs VFS with read/write support.
use crate::{arch::x86_64::{paging::PhysAccess,phys::{Identity,phys_to_virt}},errno,sync::SpinLock,vm::VmFlags};
use core::sync::atomic::{AtomicU64,Ordering};
/* Monotonic root-store inode numbers. The old scheme (len+2) reused numbers
   after unlink compacted the table, so two live files could share an ino
   and file I/O resolved to the wrong node (stale size/pages, EOF on live
   data). The base is disjoint from initramfs (small), ext2 (0x100000+),
   ext4 (0x200000+) and tmpfs (tagged high) numbers. */
pub const ROOT_INO_BASE:u64=0x4000_0000;
static NEXT_ROOT_INO:AtomicU64=AtomicU64::new(ROOT_INO_BASE);
fn alloc_root_ino()->u64{NEXT_ROOT_INO.fetch_add(1,Ordering::Relaxed)}
pub type Result<T>=core::result::Result<T,i64>;
pub const S_IFREG:u32=0o100000;pub const S_IFDIR:u32=0o040000;pub const S_IFBLK:u32=0o060000;pub const MAX_NODES:usize=4096;const NAME_MAX:usize=127;
/* File block layout: 8 direct pages, one single-indirect table (512
   page addresses) and one double-indirect table (512 tables of 512).
   Maximum file size is (8 + 512 + 512*512) pages, just over 1 GiB. */
pub const DIRECT_PAGES:usize=8;
const IND_ENTRIES:usize=512;
pub const MAX_FILE_PAGES:usize=8+512+512*512;
pub const MAX_FILE_SIZE:u64=(MAX_FILE_PAGES as u64)*4096;
#[derive(Clone,Copy)]pub struct Inode{pub ino:u64,pub mode:u32,pub uid:u32,pub gid:u32,pub size:u64,pub capacity:u64,pub data:*mut u8,pub rdev:u64,pub pages:[u64;8],pub indirect:u64,pub dindirect:u64,pub npages:u32,pub name:[u8;NAME_MAX+1],pub name_len:usize,pub atime_ns:i64,pub mtime_ns:i64,pub ctime_ns:i64,pub nlink:u32}
unsafe impl Send for Inode{} unsafe impl Sync for Inode{}
const EMPTY:Inode=Inode{ino:0,mode:0,uid:0,gid:0,size:0,capacity:0,data:core::ptr::null_mut(),rdev:0,pages:[0;8],indirect:0,dindirect:0,npages:0,name:[0;NAME_MAX+1],name_len:0,atime_ns:0,mtime_ns:0,ctime_ns:0,nlink:0};
struct Mount{nodes:[Inode;MAX_NODES],len:usize,mounted:bool}
static ROOT:SpinLock<Mount>=SpinLock::new(Mount{nodes:[EMPTY;MAX_NODES],len:0,mounted:false});
/* Byte range of the initramfs image inside the kernel image: files carried in
   it are read-only, like a real initramfs root. */
static INITRAMFS_SPAN:SpinLock<(u64,u64)>=SpinLock::new((0,0));
fn in_initramfs(addr:u64)->bool{let(a,b)=*INITRAMFS_SPAN.lock();a!=0&&addr>=a&&addr<b}
const MAX_MOUNTS:usize=16;
const TMPFS_INO_TAG:u64=0x1000_0000_0000_0000;
#[derive(Clone,Copy,PartialEq,Eq)]enum MountKind{Tmpfs,Ext2,Ext4}
#[derive(Clone,Copy)]struct MountEntry{used:bool,ns:u64,kind:MountKind,fs_id:usize,target:[u8;128],tlen:usize,ro:bool}
const EMPTY_MOUNT:MountEntry=MountEntry{used:false,ns:0,kind:MountKind::Tmpfs,fs_id:0,target:[0;128],tlen:0,ro:false};
/* Linux mount(2) flag: a read-only mount rejects every mutating operation
   with EROFS, decided per mount (not per filesystem type). */
pub const MS_RDONLY:u64=1;
#[derive(Clone,Copy)]struct TmpfsStore{used:bool,len:usize,nodes:[Inode;MAX_NODES],linked:[bool;MAX_NODES]}
const EMPTY_TMPFS:TmpfsStore=TmpfsStore{used:false,len:0,nodes:[EMPTY;MAX_NODES],linked:[false;MAX_NODES]};
struct MountRegistry{entries:[MountEntry;MAX_MOUNTS],tmpfs:[TmpfsStore;MAX_MOUNTS]}
static MOUNT_REGISTRY:SpinLock<MountRegistry>=SpinLock::new(MountRegistry{entries:[EMPTY_MOUNT;MAX_MOUNTS],tmpfs:[EMPTY_TMPFS;MAX_MOUNTS]});
static TOPOLOGY_LOCK:SpinLock<()>=SpinLock::new(());
pub fn topology_guard()->crate::sync::Guard<'static,()>{TOPOLOGY_LOCK.lock()}
#[derive(Clone,Copy)]struct PathRoute{kind:Option<MountKind>,fs_id:usize,target:[u8;128],tlen:usize,relative:[u8;128],rlen:usize,ro:bool}

/* Small positive dentry/path cache for mounted disk filesystems. Linux's
   dcache avoids walking the same directory chain for every stat/open pair;
   the fixed direct-mapped table gives Slop that common fast path without
   allocation. Any block write and mount topology change advances the epoch,
   so stale inode metadata can never survive a mutation. */
const PATH_CACHE_SLOTS:usize=512;
const PATH_CACHE_KEY_MAX:usize=128;
#[derive(Clone,Copy)]struct PathCacheEntry{valid:bool,generation:u64,ns:u64,len:usize,path:[u8;PATH_CACHE_KEY_MAX],inode:Inode}
const EMPTY_PATH_CACHE:PathCacheEntry=PathCacheEntry{valid:false,generation:0,ns:0,len:0,path:[0;PATH_CACHE_KEY_MAX],inode:EMPTY};
static PATH_CACHE:SpinLock<[PathCacheEntry;PATH_CACHE_SLOTS]>=SpinLock::new([EMPTY_PATH_CACHE;PATH_CACHE_SLOTS]);
static PATH_CACHE_GENERATION:AtomicU64=AtomicU64::new(1);

pub fn invalidate_path_cache(){PATH_CACHE_GENERATION.fetch_add(1,Ordering::AcqRel);}
fn path_cache_index(path:&str,ns:u64)->usize{
 let mut h=0xcbf2_9ce4_8422_2325u64^ns;
 for &b in path.as_bytes(){h^=b as u64;h=h.wrapping_mul(0x100_0000_01b3)}
 (h as usize)%PATH_CACHE_SLOTS
}
fn path_cache_get(path:&str,ns:u64,generation:u64)->Option<Inode>{
 if path.len()>PATH_CACHE_KEY_MAX{return None}
 let i=path_cache_index(path,ns);let c=PATH_CACHE.lock();let e=c[i];
 if e.valid&&e.generation==generation&&e.ns==ns&&e.len==path.len()&&(&e.path[..e.len]==path.as_bytes()){Some(e.inode)}else{None}
}
fn path_cache_put(path:&str,ns:u64,generation:u64,inode:Inode){
 if path.len()>PATH_CACHE_KEY_MAX||PATH_CACHE_GENERATION.load(Ordering::Acquire)!=generation{return}
 let i=path_cache_index(path,ns);let mut c=PATH_CACHE.lock();
 if PATH_CACHE_GENERATION.load(Ordering::Acquire)!=generation{return}
 let mut key=[0;PATH_CACHE_KEY_MAX];key[..path.len()].copy_from_slice(path.as_bytes());
 c[i]=PathCacheEntry{valid:true,generation,ns,len:path.len(),path:key,inode};
}

fn current_mount_ns()->u64{crate::task::with_current_process(|p|p.ns_mnt).unwrap_or(1)}
fn now_realtime_ns()->i64{crate::time::realtime_ns().min(i64::MAX as u64)as i64}
fn path_has_prefix(path:&str,prefix:&str)->bool{path==prefix||(path.starts_with(prefix)&&(prefix=="/"||path.as_bytes().get(prefix.len())==Some(&b'/')))}
/* Which filesystem (if any) lives on the legacy virtio-blk/NVMe disk.
   Probed once from the superblock magic and cached: QEMU disks do not
   change under a running guest. 0 = unknown, 1 = none, 2 = ext2, 3 = ext4.
   Device readiness alone is NOT enough (a blank disk must not capture
   /mnt and break tmpfs mounts). */
/* Cached legacy-disk filesystem kind + the capacity it was probed at.
   A probe that runs before the block backend is up (capacity 0) must not
   stick: the capacity tag forces a re-probe once the disk appears. */
static LEGACY_FS:AtomicU64=AtomicU64::new(0);
static LEGACY_FSCAP:AtomicU64=AtomicU64::new(u64::MAX);
fn legacy_fs_kind()->u64{
 let cap_now=crate::driver::blk::capacity();
 let v=LEGACY_FS.load(Ordering::Relaxed);
 if v!=0&&LEGACY_FSCAP.load(Ordering::Relaxed)==cap_now{return v}
  let k=if cap_now>2&&crate::ext4::probe(){3}else if cap_now>2&&crate::ext2::probe(){2}else{1};
 LEGACY_FS.store(k,Ordering::Relaxed);
 LEGACY_FSCAP.store(cap_now,Ordering::Relaxed);

 k
}
fn route_path(path:&str,ns:u64)->PathRoute{
 let mut route=PathRoute{kind:None,fs_id:0,target:[0;128],tlen:0,relative:[0;128],rlen:0,ro:false};
 let mut best:Option<MountEntry>=None;
 {
  let registry=MOUNT_REGISTRY.lock();
  for entry in registry.entries.iter().copied(){
   if !entry.used||entry.ns!=ns{continue}
   let target=core::str::from_utf8(&entry.target[..entry.tlen]).unwrap_or("");
   if path_has_prefix(path,target)&&best.map(|old|old.tlen<entry.tlen).unwrap_or(true){best=Some(entry);}
  }
 }
 if let Some(entry)=best{
  route.kind=Some(entry.kind);route.fs_id=entry.fs_id;route.tlen=entry.tlen;route.target=entry.target;route.ro=entry.ro;
  let suffix=&path[entry.tlen..];let relative=if suffix.is_empty(){"/"}else{suffix};
  route.rlen=relative.len().min(127);route.relative[..route.rlen].copy_from_slice(&relative.as_bytes()[..route.rlen]);
  return route
 }
 /* Keep the legacy virtio disk mount visible unless an explicit mount shadows it.
    The image can be ext2 or ext4 (same 0xEF53 magic); ext4 wins when the
    superblock carries the extents incompat flag. */
 if path_has_prefix(path,"/mnt"){
  // Claim /mnt only when the legacy disk actually holds a filesystem
  // (a blank disk must not capture the mount point and break tmpfs).
  let kind=match legacy_fs_kind(){3=>Some(MountKind::Ext4),2=>Some(MountKind::Ext2),_=>None};

  if let Some(kind)=kind{
  route.kind=Some(kind);route.target[..4].copy_from_slice(b"/mnt");route.tlen=4;
  /* The legacy disk mount carries no flags: ext4 stays read-only here
     (the read-only battery asserts EROFS on every mutation), while ext2
     keeps its tested writable behavior. Writable ext4 needs an explicit
     mount without MS_RDONLY. */
  route.ro=kind==MountKind::Ext4;
  let suffix=&path[4..];let relative=if suffix.is_empty(){"/"}else{suffix};
  route.rlen=relative.len().min(127);route.relative[..route.rlen].copy_from_slice(&relative.as_bytes()[..route.rlen]);
  return route
  }
 }
 route.rlen=path.len().min(127);route.relative[..route.rlen].copy_from_slice(&path.as_bytes()[..route.rlen]);
 route
}

pub fn mount_filesystem(source:&str,target:&str,fstype:&str,flags:u64,ns:u64)->Result<()>{
   let _=source;
 let ro=flags&MS_RDONLY!=0;
 if !target.starts_with('/')||target=="/"||target.as_bytes().contains(&0){return Err(errno::EINVAL)}
 if target.len()>127{return Err(errno::ENAMETOOLONG)}
 let kind=match fstype{"tmpfs"=>MountKind::Tmpfs,"ext2"=>MountKind::Ext2,"ext4"=>MountKind::Ext4,_=>return Err(errno::ENODEV)};
 let point=lookup_in_namespace(target,ns)?;
 if point.mode&0o170000!=S_IFDIR{return Err(errno::ENOTDIR)}
  if kind==MountKind::Ext2&&!crate::ext2::probe(){return Err(errno::ENODEV)}
  if kind==MountKind::Ext4&&!crate::ext4::probe(){return Err(errno::ENODEV)}
  let _topology=topology_guard();
  let mut registry=MOUNT_REGISTRY.lock();
 if registry.entries.iter().any(|e|e.used&&e.ns==ns&&core::str::from_utf8(&e.target[..e.tlen]).ok()==Some(target)){return Err(errno::EBUSY)}
 let entry_slot=registry.entries.iter().position(|e|!e.used).ok_or(errno::ENOMEM)?;
 let fs_id=if kind==MountKind::Tmpfs{
  let id=registry.tmpfs.iter().position(|s|!s.used).ok_or(errno::ENOSPC)?;
  registry.tmpfs[id]=TmpfsStore{used:true,..EMPTY_TMPFS};id
 }else{0};
  let mut name=[0u8;128];name[..target.len()].copy_from_slice(target.as_bytes());
  registry.entries[entry_slot]=MountEntry{used:true,ns,kind,fs_id,target:name,tlen:target.len(),ro};
  drop(registry);invalidate_path_cache();
  Ok(())
}
/* True when path resolves under a read-only mount (explicit MS_RDONLY or
   the legacy read-only ext4 disk mount). Callers deny mutating opens. */
pub fn path_readonly(path:&str)->bool{
 path_readonly_in_namespace(path,current_mount_ns())
}
pub fn path_readonly_in_namespace(path:&str,ns:u64)->bool{route_path(path,ns).ro}
pub fn unmount_filesystem(target:&str,flags:u64,ns:u64)->Result<()>{
   let _topology=topology_guard();
   let _=flags;let mut registry=MOUNT_REGISTRY.lock();
  let index=registry.entries.iter().position(|e|e.used&&e.ns==ns&&core::str::from_utf8(&e.target[..e.tlen]).ok()==Some(target)).ok_or(errno::EINVAL)?;
  if registry.entries.iter().any(|e|{if !e.used||e.ns!=ns||e.tlen<=target.len(){return false}let path=core::str::from_utf8(&e.target[..e.tlen]).unwrap_or("");path_has_prefix(path,target)}){return Err(errno::EBUSY)}
   registry.entries[index].used=false;drop(registry);invalidate_path_cache();Ok(())
}
pub fn mount_self_test()->bool{
 const NS_A:u64=0xffff_ffff_ffff_ff01;const NS_B:u64=0xffff_ffff_ffff_ff02;
 const TARGET:&str="/mnt";const PATH:&str="/mnt/.slop-tmpfs-check";
 match mount_filesystem("tmpfs",TARGET,"tmpfs",0,NS_A){Ok(())=>{},Err(e)=>{crate::println!("vfs: diag mount t0 err={}",e);return false}}
 let route=route_path(PATH,NS_A);let relative=match core::str::from_utf8(&route.relative[..route.rlen]){Ok(v)=>v,Err(_)=>return false};
 let result=(||->Result<bool>{
  let inode=tmpfs_add_node(route.fs_id,relative,PATH,S_IFREG|0o600,0,None).map_err(|e|{crate::println!("vfs: diag mount t1 {:?}", e as i64); e})?;
  write_off(inode,0,b"mount").map_err(|e|{crate::println!("vfs: diag mount t2 {:?}", e as i64); e})?;
  let mut bytes=[0u8;5];if read_off(inode,0,&mut bytes)?!=5||&bytes!=b"mount"{crate::println!("vfs: diag mount t3");return Ok(false)}
  if lookup_in_namespace(PATH,NS_B).is_ok(){crate::println!("vfs: diag mount t4");return Ok(false)}
  clone_mount_namespace(NS_A,NS_B).map_err(|e|{crate::println!("vfs: diag mount t5 {:?}", e as i64); e})?;
  let inherited=lookup_in_namespace(PATH,NS_B)?;
  if inherited.size!=5{return Ok(false)}
  tmpfs_unlink(route.fs_id,relative,PATH).map_err(|e|{crate::println!("vfs: diag mount t6 {:?}", e as i64); e})?;
  if lookup_in_namespace(PATH,NS_B).is_ok(){crate::println!("vfs: diag mount t7");return Ok(false)}
  unmount_filesystem(TARGET,0,NS_A).map_err(|e|{crate::println!("vfs: diag mount t8 {:?}", e as i64); e})?;
  if lookup_in_namespace(TARGET,NS_B).is_err(){crate::println!("vfs: diag mount t9");return Ok(false)}
  unmount_filesystem(TARGET,0,NS_B).map_err(|e|{crate::println!("vfs: diag mount t10 {:?}", e as i64); e})?;
  Ok(true)
 })();
 if result.is_err()||result==Ok(false){let _=tmpfs_unlink(route.fs_id,relative,PATH);let _=unmount_filesystem(TARGET,0,NS_A);let _=unmount_filesystem(TARGET,0,NS_B);return false}
 result.unwrap_or(false)
}
pub fn clone_mount_namespace(source_ns:u64,destination_ns:u64)->Result<()>{
  let _topology=topology_guard();
  let mut registry=MOUNT_REGISTRY.lock();
 let mut source=[EMPTY_MOUNT;MAX_MOUNTS];let mut count=0usize;
 for entry in registry.entries.iter().copied(){if entry.used&&entry.ns==source_ns{source[count]=entry;count+=1;}}
 let free=registry.entries.iter().filter(|e|!e.used).count();
 if free<count{return Err(errno::ENOMEM)}
 let mut next=0usize;
 for i in 0..MAX_MOUNTS{if registry.entries[i].used{continue}while next<count{let mut entry=source[next];next+=1;entry.ns=destination_ns;registry.entries[i]=entry;break}if next>=count{break}}
 Ok(())
}
fn tmpfs_ino(fs_id:usize,sequence:usize)->u64{TMPFS_INO_TAG|(((fs_id+1)as u64)<<32)|sequence as u64}
pub fn tmpfs_fs_id(ino:u64)->Option<usize>{if ino&0xf000_0000_0000_0000!=TMPFS_INO_TAG{return None}let id=((ino>>32)&0xff)as usize;if id==0{None}else{Some(id-1)}}
fn visible_inode(mut inode:Inode,path:&str)->Result<Inode>{if path.len()>NAME_MAX{return Err(errno::ENAMETOOLONG)}inode.name=[0;NAME_MAX+1];inode.name[..path.len()].copy_from_slice(path.as_bytes());inode.name_len=path.len();Ok(inode)}
fn tmpfs_root(fs_id:usize,path:&str)->Result<Inode>{
  let mut name=[0u8;NAME_MAX+1];if path.len()>NAME_MAX{return Err(errno::ENAMETOOLONG)}name[..path.len()].copy_from_slice(path.as_bytes());
  let now=now_realtime_ns();
   Ok(Inode{ino:tmpfs_ino(fs_id,0),mode:S_IFDIR|0o755,uid:0,gid:0,size:0,capacity:0,data:core::ptr::null_mut(),rdev:0,pages:[0;8],indirect:0,dindirect:0,npages:0,name,name_len:path.len(),atime_ns:now,mtime_ns:now,ctime_ns:now,nlink:2})
}
fn ind_read(table_virt:u64,idx:usize)->u64{
 if table_virt==0||idx>=IND_ENTRIES{return 0}
 unsafe{core::ptr::read_volatile(((table_virt as *const u64).add(idx)) as *const u64)}
}
fn ind_write(table_virt:u64,idx:usize,val:u64){
 if table_virt==0||idx>=IND_ENTRIES{return}
 unsafe{core::ptr::write_volatile(((table_virt as *mut u64).add(idx)) as *mut u64,val)};
}
/* Data page for a file-block index, or None for a hole. Reads never
   allocate; holes read back as zeros up to the file size. */
fn page_frame_of(node:&Inode,pi:usize)->Option<u64>{
 if pi<DIRECT_PAGES{
  let f=node.pages[pi];
  if f!=0{return Some(f)}
  return None;
 }
 let mut pi2=pi-DIRECT_PAGES;
 if pi2<IND_ENTRIES{
  if node.indirect==0{return None}
  let f=ind_read(node.indirect,pi2);
  if f!=0{return Some(f)}
  return None;
 }
 pi2-=IND_ENTRIES;
 if pi2<IND_ENTRIES*IND_ENTRIES{
  if node.dindirect==0{return None}
  let t1=ind_read(node.dindirect,pi2/IND_ENTRIES);
  if t1==0{return None}
  let f=ind_read(t1,pi2%IND_ENTRIES);
  if f!=0{return Some(f)}
  return None;
 }
 None
}
fn alloc_data_page()->Result<u64>{
 let frame=crate::memory::alloc_frame().ok_or(errno::ENOMEM)?;
 unsafe{crate::arch::x86_64::phys::Identity.table(frame).fill(0)}
 Ok(crate::arch::x86_64::phys::phys_to_virt(frame))
}
/* Data page for a file-block index, allocating the data frame and any
   missing indirect tables on the way. Fails with ENOSPC when the frame
   allocator is empty and EFBIG past the 1 GiB file maximum. */
fn ensure_page_of(node:&mut Inode,pi:usize)->Result<u64>{
 if pi>=MAX_FILE_PAGES{return Err(errno::EFBIG)}
 if let Some(f)=page_frame_of(node,pi){return Ok(f)}
 if pi<DIRECT_PAGES{
  let v=alloc_data_page()?;
  node.pages[pi]=v;node.npages+=1;node.capacity=node.npages as u64*4096;
  return Ok(v);
 }
 let mut pi2=pi-DIRECT_PAGES;
 if pi2<IND_ENTRIES{
  if node.indirect==0{
   let t=alloc_data_page()?;
   node.indirect=t;
  }
  let v=alloc_data_page()?;
  ind_write(node.indirect,pi2,v);
  node.npages+=1;node.capacity=node.npages as u64*4096;
  return Ok(v);
 }
 pi2-=IND_ENTRIES;
 let i1=pi2/IND_ENTRIES;let i2=pi2%IND_ENTRIES;
 if node.dindirect==0{
  let t=alloc_data_page()?;
  node.dindirect=t;
 }
 let mut t1=ind_read(node.dindirect,i1);
 if t1==0{
  t1=alloc_data_page()?;
  ind_write(node.dindirect,i1,t1);
 }
 let v=alloc_data_page()?;
 ind_write(t1,i2,v);
 node.npages+=1;node.capacity=node.npages as u64*4096;
 Ok(v)
}
/* True when a virtual address names a frame from the page allocator
   (direct-mapped low memory), as opposed to kernel image or static
   memory such as the initramfs span or PROC_BUF. */
fn is_frame_virt(va:u64)->bool{
 if va==0||va&4095!=0{return false}
 let pa=crate::arch::x86_64::phys::virt_to_phys(va);
 pa!=0&&pa&4095==0
}
/* Releases every data page and indirect table of an inode. Initramfs
   entries and static buffers own no frames and are left alone; shared
   pages drop one reference (hard links share them until the last
   description goes away). */
fn free_all_pages(node:&mut Inode){free_beyond(node,0)}
/* Frees every data page at file-block index >= keep, dropping indirect
   tables left empty. Allocation is always contiguous from block 0, so the
   remaining set stays contiguous and npages drops to keep. */
fn free_beyond(node:&mut Inode,keep:usize){
 use crate::memory::release_frame;
 use crate::arch::x86_64::phys::virt_to_phys;
 if node.data!=core::ptr::null_mut()&&in_initramfs(node.data as u64){return}
 if keep<DIRECT_PAGES{
  for j in keep..DIRECT_PAGES{
   let f=node.pages[j];
   if f!=0{
    if is_frame_virt(f){let _=release_frame(virt_to_phys(f));}
    node.pages[j]=0;
   }
  }
 }
 if node.indirect!=0{
  let mut kept=false;
  for j in 0..IND_ENTRIES{
   if DIRECT_PAGES+j<keep{kept=true;continue}
   let f=ind_read(node.indirect,j);
   if f!=0{
    if is_frame_virt(f){let _=release_frame(virt_to_phys(f));}
    ind_write(node.indirect,j,0);
   }
  }
  if !kept{
   if is_frame_virt(node.indirect){let _=release_frame(virt_to_phys(node.indirect));}
   node.indirect=0;
  }
 }
 if node.dindirect!=0{
  let mut kept_any=false;
  for i1 in 0..IND_ENTRIES{
   let base=DIRECT_PAGES+IND_ENTRIES+i1*IND_ENTRIES;
   if base>=keep{
    /* Whole second-level table is beyond keep: drop it entirely. */
    let t1=ind_read(node.dindirect,i1);
    if t1!=0{
     if is_frame_virt(t1){
      for j in 0..IND_ENTRIES{
       let f=ind_read(t1,j);
       if f!=0&&is_frame_virt(f){let _=release_frame(virt_to_phys(f));}
      }
      let _=release_frame(virt_to_phys(t1));
     }
     ind_write(node.dindirect,i1,0);
    }
    continue;
   }
   let t1=ind_read(node.dindirect,i1);
   if t1==0{continue}
   kept_any=true;
   for j in 0..IND_ENTRIES{
    if base+j<keep{continue}
    let f=ind_read(t1,j);
    if f!=0{
     if is_frame_virt(f){let _=release_frame(virt_to_phys(f));}
     ind_write(t1,j,0);
    }
   }
   /* A table left with no kept entries could go, but keeping a sparse
      second level is harmless; it is reclaimed on unlink. */
  }
  if !kept_any&&keep<=DIRECT_PAGES+IND_ENTRIES{
   if is_frame_virt(node.dindirect){let _=release_frame(virt_to_phys(node.dindirect));}
   node.dindirect=0;
  }
 }
 if (node.npages as usize)>keep{node.npages=keep as u32}
 node.capacity=node.npages as u64*4096;
 /* Keep the single-page data alias consistent: frames above are either
    still mapped or were just recycled. */
 if node.npages==0{node.data=core::ptr::null_mut()}else{node.data=node.pages[0] as *mut u8}
}
/* Bumps every frame owned by an inode (data pages and indirect tables)
   for a new hard link sharing them. */
fn incref_all_pages(node:&Inode){
 use crate::memory::refcount_inc;
 use crate::arch::x86_64::phys::virt_to_phys;
 for i in 0..DIRECT_PAGES{
  let f=node.pages[i];
  if f!=0&&is_frame_virt(f){refcount_inc(virt_to_phys(f));}
 }
 if node.indirect!=0&&is_frame_virt(node.indirect){
  refcount_inc(virt_to_phys(node.indirect));
  for i in 0..IND_ENTRIES{
   let f=ind_read(node.indirect,i);
   if f!=0&&is_frame_virt(f){refcount_inc(virt_to_phys(f));}
  }
 }
 if node.dindirect!=0&&is_frame_virt(node.dindirect){
  refcount_inc(virt_to_phys(node.dindirect));
  for i in 0..IND_ENTRIES{
   let t1=ind_read(node.dindirect,i);
   if t1!=0&&is_frame_virt(t1){
    refcount_inc(virt_to_phys(t1));
    for j in 0..IND_ENTRIES{
     let f=ind_read(t1,j);
     if f!=0&&is_frame_virt(f){refcount_inc(virt_to_phys(f));}
    }
   }
  }
 }
}
fn tmpfs_lookup(fs_id:usize,relative:&str,visible:&str)->Result<Inode>{
 if relative=="/"{return tmpfs_root(fs_id,visible)}
 let registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get(fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;
 let node=store.nodes[..store.len].iter().enumerate().find(|(i,n)|store.linked[*i]&&n.ino!=0&&&n.name[..n.name_len]==relative.as_bytes()).map(|(_,n)|*n).ok_or(errno::ENOENT)?;
 visible_inode(node,visible)
}
fn tmpfs_parent_exists(store:&TmpfsStore,path:&str)->bool{
 let slash=path.rfind('/').unwrap_or(0);let parent=if slash==0{"/"}else{&path[..slash]};
 if parent=="/"{return true}
 store.nodes[..store.len].iter().enumerate().any(|(i,n)|store.linked[i]&&n.ino!=0&&&n.name[..n.name_len]==parent.as_bytes()&&n.mode&0o170000==S_IFDIR)
}
fn current_fsids()->(u32,u32){crate::task::with_current_process(|p|(p.fsuid,p.fsgid)).unwrap_or((0,0))}
fn tmpfs_add_node(fs_id:usize,relative:&str,visible:&str,mode:u32,rdev:u64,data:Option<&[u8]>)->Result<Inode>{let(uid,gid)=current_fsids();tmpfs_add_node_owned(fs_id,relative,visible,mode,rdev,data,uid,gid)}
fn tmpfs_add_node_owned(fs_id:usize,relative:&str,visible:&str,mode:u32,rdev:u64,data:Option<&[u8]>,uid:u32,gid:u32)->Result<Inode>{
 if !relative.starts_with('/')||relative=="/"||relative.as_bytes().contains(&0){return Err(errno::EINVAL)}
 if relative.len()>NAME_MAX{return Err(errno::ENAMETOOLONG)}
 if let Some(bytes)=data{if bytes.len()>4095{return Err(errno::ENAMETOOLONG)}}
 let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;
 if store.nodes[..store.len].iter().enumerate().any(|(i,n)|store.linked[i]&&n.ino!=0&&&n.name[..n.name_len]==relative.as_bytes()){return Err(errno::EEXIST)}
 if !tmpfs_parent_exists(store,relative){return Err(errno::ENOENT)}
 if store.len==MAX_NODES{return Err(errno::ENOSPC)}
 let mut pages=[0u64;8];let mut npages=0u32;let mut capacity=0u64;let mut pointer=core::ptr::null_mut();let mut size=0u64;
 if mode&0o170000==S_IFREG||mode&0o170000==S_IFLNK{
  let frame=crate::memory::alloc_frame().ok_or(errno::ENOMEM)?;
  unsafe{Identity.table(frame).fill(0)}
  if let Some(bytes)=data{unsafe{core::slice::from_raw_parts_mut(phys_to_virt(frame)as*mut u8,bytes.len()).copy_from_slice(bytes)}size=bytes.len()as u64;}
  pages[0]=phys_to_virt(frame);npages=1;capacity=4096;pointer=phys_to_virt(frame)as*mut u8;
 }
  let idx=store.len;let mut name=[0u8;NAME_MAX+1];name[..relative.len()].copy_from_slice(relative.as_bytes());
   let now=now_realtime_ns();
   let node=Inode{ino:tmpfs_ino(fs_id,idx+1),mode,uid,gid,size,capacity,data:pointer,rdev,pages,indirect:0,dindirect:0,npages,name,name_len:relative.len(),atime_ns:now,mtime_ns:now,ctime_ns:now,nlink:if mode&0o170000==S_IFDIR{2}else{1}};
 store.nodes[idx]=node;store.linked[idx]=true;store.len+=1;
 drop(registry);crate::inotify::notify(visible,crate::inotify::IN_CREATE|if mode&0o170000==S_IFDIR{crate::inotify::IN_ISDIR}else{0});
 visible_inode(node,visible)
}
/* Directory link count: 2 (dot and dot-dot) plus one per immediate
   subdirectory, matching Linux tmpfs. Files report 1. */
pub fn tmpfs_nlink(fs_id:usize,ino:u64)->u32{
  let registry=MOUNT_REGISTRY.lock();let store=match registry.tmpfs.get(fs_id).filter(|s|s.used){Some(v)=>v,None=>return 1};
  let node=match store.nodes[..store.len].iter().find(|n|n.ino==ino){Some(v)=>v,None=>return 1};
  if node.mode&0o170000!=S_IFDIR{return 1}
  if !store.linked[store.nodes[..store.len].iter().position(|n|n.ino==ino).unwrap_or(0)]{return 0}
  let dirpath=match core::str::from_utf8(&node.name[..node.name_len]){Ok(v)=>v,Err(_)=>return 1};
  let dir=if dirpath.is_empty(){"/"}else{dirpath.trim_end_matches('/')};
  let dir=if dir.is_empty(){"/"}else{dir};
  let mut n=2u32;
  for i in 0..store.len{
   let c=store.nodes[i];if !store.linked[i]||c.ino==0||c.ino==ino{continue}
   if c.mode&0o170000!=S_IFDIR{continue}
   let name=match core::str::from_utf8(&c.name[..c.name_len]){Ok(v)=>v,Err(_)=>continue};
   let child=if dir=="/"{name.strip_prefix('/').unwrap_or("")}else{name.strip_prefix(dir).and_then(|r|r.strip_prefix('/')).unwrap_or("")};
   if child.is_empty()||child.contains('/') {continue}
   n=n.saturating_add(1);
  }
  n
}
fn tmpfs_readdir(fs_id:usize,relative:&str,mut cb:impl FnMut(u64,u32,&str))->Result<usize>{ let mut entries:[(u64,u32,[u8;NAME_MAX+1],usize);MAX_NODES]=[(0,0,[0;NAME_MAX+1],0);MAX_NODES];let mut count=0usize;
 {
  let registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get(fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;
  let dir=if relative.is_empty(){"/"}else{relative.trim_end_matches('/')};
  for i in 0..store.len{let node=store.nodes[i];if !store.linked[i]||node.ino==0{continue}
   let name=core::str::from_utf8(&node.name[..node.name_len]).map_err(|_|errno::EINVAL)?;
   let child=if dir=="/"{name.strip_prefix('/').unwrap_or("")}else{name.strip_prefix(dir).and_then(|r|r.strip_prefix('/')).unwrap_or("")};
   if child.is_empty()||child.contains('/')||count==MAX_NODES{continue}
   let mut b=[0u8;NAME_MAX+1];b[..child.len()].copy_from_slice(child.as_bytes());entries[count]=(node.ino,node.mode,b,child.len());count+=1;
  }
 }
 for(ino,mode,name,len)in entries[..count].iter(){let n=core::str::from_utf8(&name[..*len]).map_err(|_|errno::EINVAL)?;cb(*ino,*mode,n)}
 Ok(count)
}
fn tmpfs_unlink(fs_id:usize,relative:&str,visible:&str)->Result<()>{
 let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;
 let i=store.nodes[..store.len].iter().enumerate().position(|(i,n)|store.linked[i]&&n.ino!=0&&&n.name[..n.name_len]==relative.as_bytes()).ok_or(errno::ENOENT)?;
 if store.nodes[i].mode&0o170000==S_IFDIR{return Err(errno::EISDIR)}
 let ino=store.nodes[i].ino;
 store.linked[i]=false;
 /* Recycle backing frames unless an open description still uses them. */
 if !crate::fd::any_open_ino(ino){let mut n=store.nodes[i];free_all_pages(&mut n);store.nodes[i].capacity=n.capacity;store.nodes[i].npages=n.npages;store.nodes[i].pages=n.pages;store.nodes[i].indirect=n.indirect;store.nodes[i].dindirect=n.dindirect;}
 drop(registry);crate::inotify::notify(visible,crate::inotify::IN_DELETE);Ok(())
}
fn tmpfs_rmdir(fs_id:usize,relative:&str,visible:&str)->Result<()>{
 if relative=="/"{return Err(errno::EBUSY)}
 let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;
 let i=store.nodes[..store.len].iter().enumerate().position(|(i,n)|store.linked[i]&&n.ino!=0&&&n.name[..n.name_len]==relative.as_bytes()).ok_or(errno::ENOENT)?;
 if store.nodes[i].mode&0o170000!=S_IFDIR{return Err(errno::ENOTDIR)}
 let child=store.nodes[..store.len].iter().enumerate().any(|(j,n)|store.linked[j]&&n.ino!=0&&n.name_len>relative.len()&&n.name[..relative.len()]==*relative.as_bytes()&&n.name[relative.len()]==b'/');
 if child{return Err(errno::ENOTEMPTY)}store.linked[i]=false;drop(registry);crate::inotify::notify(visible,crate::inotify::IN_DELETE|crate::inotify::IN_ISDIR);Ok(())
}
fn tmpfs_write_inode(node:&mut Inode,off:u64,src:&[u8])->Result<usize>{
 let end=off.checked_add(src.len() as u64).ok_or(errno::EINVAL)?;
 if end>MAX_FILE_SIZE{return Err(errno::EFBIG)}
 let needed=((end as usize+4095)/4096).max(1);
 while (node.npages as usize)<needed{
  let pi=node.npages as usize;
  ensure_page_of(node,pi)?;
 }
 let mut done=0usize;
 while done<src.len(){
  let poff=off as usize+done;let pi=poff/4096;let po=poff%4096;
  let frame=match page_frame_of(node,pi){Some(f)=>f,None=>return Err(errno::ENOSPC)};
  let n=core::cmp::min(src.len()-done,4096-po);
  unsafe{core::slice::from_raw_parts_mut((frame as*mut u8).add(po),n).copy_from_slice(&src[done..done+n])};
  done+=n;
 }
  if end>node.size{node.size=end}
  if !src.is_empty(){let now=now_realtime_ns();node.mtime_ns=now;node.ctime_ns=now;}
 Ok(src.len())
}
fn u16le(b:&[u8],o:usize)->Result<u16>{let x=b.get(o..o+2).ok_or(errno::EINVAL)?;Ok(u16::from_le_bytes([x[0],x[1]]))}
fn u32le(b:&[u8],o:usize)->Result<u32>{let x=b.get(o..o+4).ok_or(errno::EINVAL)?;Ok(u32::from_le_bytes([x[0],x[1],x[2],x[3]]))}
fn align8(v:usize)->Result<usize>{v.checked_add(7).map(|x|x&!7).ok_or(errno::EINVAL)}
pub fn mount_initramfs(image:&'static [u8])->Result<usize>{if image.get(..8)!=Some(b"NSAR0001"){return Err(errno::EINVAL)}let count=u32le(image,8)? as usize;if count>MAX_NODES{return Err(errno::ENOMEM)}let mut m=ROOT.lock();m.len=0;let mut p=12usize;for i in 0..count{let nl=u16le(image,p)? as usize;let raw=u16le(image,p+2)? as u32;let size=u32le(image,p+4)? as usize;p+=8;let mode=if raw&0o170000!=0{raw}else{S_IFREG|raw&0o777};if nl==0||nl>NAME_MAX{return Err(errno::EINVAL)}let n=image.get(p..p+nl).ok_or(errno::EINVAL)?;if n[0]!=b'/'||n.contains(&0){return Err(errno::EINVAL)}let mut name=[0u8;NAME_MAX+1];name[..nl].copy_from_slice(n);p=align8(p+nl)?;let data=image.get(p..p+size).ok_or(errno::EINVAL)?;m.nodes[i]=Inode{ino:(i+2)as u64,mode,uid:0,gid:0,size:size as u64,capacity:size as u64,data:data.as_ptr()as*mut u8,rdev:0,pages:[data.as_ptr()as u64,0,0,0,0,0,0,0],indirect:0,dindirect:0,npages:1,name,name_len:nl,atime_ns:0,mtime_ns:0,ctime_ns:0,nlink:1};p=align8(p+size)?;}*INITRAMFS_SPAN.lock()=(image.as_ptr()as u64,image.as_ptr()as u64+image.len()as u64);m.len=count;m.mounted=true;Ok(count)}
pub fn read(inode:Inode,off:u64,dst:&mut[u8])->Result<usize>{
  read_off(inode,off,dst)
}

fn read_inode_data(inode:&Inode,off:u64,dst:&mut[u8])->Result<usize>{
 if off>=inode.size{return Ok(0)}
 /* A file whose data is one contiguous run (an initramfs image entry) is
    not limited to the first page: a short read would truncate the file. */
 if inode.npages==0||(inode.npages==1&&inode.pages[0]==inode.data as u64){
  let n=core::cmp::min(dst.len(),(inode.size-off)as usize);
  if n>0{if inode.data.is_null(){return Err(errno::EIO)}let src=unsafe{core::slice::from_raw_parts(inode.data.add(off as usize),n)};dst[..n].copy_from_slice(src)}
  return Ok(n)
 }
 let mut done=0usize;
 while done<dst.len()&&off as usize+done<inode.size as usize{
  let poff=off as usize+done;let pi=poff/4096;let po=poff%4096;
  let n=core::cmp::min(dst.len()-done,core::cmp::min(4096-po,inode.size as usize-poff));
  if n==0{break}
  match page_frame_of(inode,pi){
   Some(frame)=>{let src=unsafe{core::slice::from_raw_parts((frame as*const u8).add(po),n)};dst[done..done+n].copy_from_slice(src);},
   /* Holes inside the file size read as zeros, like Linux. */
   None=>{dst[done..done+n].fill(0);},
  }
  done+=n;
 }
 Ok(done)
}
/* Positional reads resolve the node by ino so a grown size is visible. */
pub fn write(inode:Inode,off:u64,src:&[u8])->Result<usize>{
  write_off(inode,off,src)
}
pub fn create(path:&str,mode:u32)->Result<Inode>{let(ns,uid,gid)=crate::task::with_current_process(|p|(p.ns_mnt,p.fsuid,p.fsgid)).unwrap_or((1,0,0));create_impl(path,mode,false,ns,uid,gid)}
pub fn create_locked_in_namespace(path:&str,mode:u32,ns:u64,uid:u32,gid:u32)->Result<Inode>{create_impl(path,mode,true,ns,uid,gid)}
fn create_impl(path:&str,mode:u32,ext4_locked:bool,ns:u64,uid:u32,gid:u32)->Result<Inode>{
   let route=route_path(path,ns);
   if route.ro{return Err(errno::EROFS)}
   match route.kind{Some(MountKind::Tmpfs)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return tmpfs_add_node_owned(route.fs_id,rel,path,S_IFREG|mode&0o777,0,None,uid,gid)},Some(MountKind::Ext2)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext2::create_file(rel,mode&0o7777)},Some(MountKind::Ext4)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return if ext4_locked{crate::ext4::create_file_locked_owned(rel,mode&0o7777,uid,gid)}else{crate::ext4::create_file(rel,mode&0o7777)}},None=>{}}
   /* The parent directory must exist, like on Linux. */
   if let Some(parent)=path.rfind('/').map(|i|&path[..i]).filter(|p|!p.is_empty()){
    if lookup_in_namespace(parent,ns).map(|n|n.mode&0o170000!=S_IFDIR).unwrap_or(true){return Err(errno::ENOENT)}
   }
   let mut m=ROOT.lock();
  if !path.starts_with('/')||path.as_bytes().contains(&0){return Err(errno::EINVAL)}
  if m.len>=MAX_NODES{return Err(errno::ENOSPC)}
  if m.nodes[..m.len].iter().any(|n|&n.name[..n.name_len]==path.as_bytes()){return Err(errno::EEXIST)}
  let name_len=path.len();
  if name_len>NAME_MAX{return Err(errno::ENAMETOOLONG)}
   let ino=alloc_root_ino();
   let mut name=[0u8;NAME_MAX+1];name[..name_len].copy_from_slice(path.as_bytes());
    let frame=match crate::memory::alloc_frame(){Some(f)=>f,None=>return Err(errno::ENOMEM)};
    unsafe{Identity.table(frame).fill(0)}
    let now=now_realtime_ns();
     let node=Inode{ino,mode:S_IFREG|mode&0o777,uid,gid,size:0,capacity:4096,data:phys_to_virt(frame)as*mut u8,rdev:0,pages:[phys_to_virt(frame),0,0,0,0,0,0,0],indirect:0,dindirect:0,npages:1,name,name_len,atime_ns:now,mtime_ns:now,ctime_ns:now,nlink:1};
   let idx=m.len; m.nodes[idx]=node;
   m.len+=1;
   crate::inotify::notify(path,crate::inotify::IN_CREATE);
   Ok(node)
 }
pub fn unlink(path:&str)->Result<()>{
   let ns=current_mount_ns();let _topology=topology_guard();
   let route=route_path(path,ns);
  if route.ro{return Err(errno::EROFS)}
  match route.kind{Some(MountKind::Tmpfs)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return tmpfs_unlink(route.fs_id,rel,path)},Some(MountKind::Ext2)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext2::unlink_path(rel)},Some(MountKind::Ext4)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext4::unlink_path(rel)},None=>{}}
  let mut m=ROOT.lock();
 let idx=m.nodes[..m.len].iter().position(|n|&n.name[..n.name_len]==path.as_bytes()).ok_or(errno::ENOENT)?;
 if m.nodes[idx].mode&S_IFDIR!=0{return Err(errno::EISDIR)}
 let ino=m.nodes[idx].ino;
 if !crate::fd::any_open_ino(ino){let mut n=m.nodes[idx];free_all_pages(&mut n);}
 for i in idx..m.len-1{m.nodes[i]=m.nodes[i+1];}
 m.len-=1;
 crate::inotify::notify(path,crate::inotify::IN_DELETE);
 Ok(())
}
pub fn mkdir(path:&str,mode:u32)->Result<Inode>{
   let (uid,gid)=current_fsids();
   let ns=current_mount_ns();let _topology=topology_guard();
   let route=route_path(path,ns);
  if route.ro{return Err(errno::EROFS)}
  match route.kind{Some(MountKind::Tmpfs)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return tmpfs_add_node_owned(route.fs_id,rel,path,S_IFDIR|mode&0o777,0,None,uid,gid)},Some(MountKind::Ext2)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext2::mkdir_path(rel,mode&0o7777)},Some(MountKind::Ext4)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext4::mkdir_path(rel,mode&0o7777)},None=>{}}
  let mut m=ROOT.lock();
 if !path.starts_with('/')||path.as_bytes().contains(&0){return Err(errno::EINVAL)}
 if m.len>=MAX_NODES{return Err(errno::ENOSPC)}
 if m.nodes[..m.len].iter().any(|n|&n.name[..n.name_len]==path.as_bytes()){return Err(errno::EEXIST)}
 let name_len=path.len();
 if name_len>NAME_MAX{return Err(errno::ENAMETOOLONG)}
 let ino=alloc_root_ino();
 let mut name=[0u8;NAME_MAX+1];name[..name_len].copy_from_slice(path.as_bytes());
  let now=now_realtime_ns();
   let node=Inode{ino,mode:S_IFDIR|mode&0o777,uid,gid,size:0,capacity:0,data:core::ptr::null_mut(),rdev:0,pages:[0;8],indirect:0,dindirect:0,npages:0,name,name_len,atime_ns:now,mtime_ns:now,ctime_ns:now,nlink:2};
 let idx=m.len; m.nodes[idx]=node;
 m.len+=1;
 crate::inotify::notify(path,crate::inotify::IN_CREATE|crate::inotify::IN_ISDIR);
 Ok(node)
}
/* Lists the entries directly under path, calling cb(ino, mode, name) for each.
   "." and ".." are included when the directory exists. */
pub fn readdir(path:&str,mut cb:impl FnMut(u64,u32,&str))->Result<usize>{
  let route=route_path(path,current_mount_ns());
  match route.kind{
   Some(MountKind::Tmpfs)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return tmpfs_readdir(route.fs_id,rel,cb)},
   Some(MountKind::Ext2)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext2::readdir(rel,cb)},
   Some(MountKind::Ext4)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext4::readdir(rel,cb)},
   None=>{}
  }
  if path=="/proc"{
  let mut count=1usize;
  cb(0x9001,S_IFDIR,"self");
  crate::task::live_pids(|pid|{let mut b=[0u8;12];let name=num_str(pid,&mut b);cb(0x9400+pid as u64,S_IFDIR,name);count+=1;});
  for name in ["uptime","meminfo","version","cpuinfo","loadavg","mounts"]{cb(0x90000+name.len()as u64,S_IFREG,name);count+=1;}
  return Ok(count)
 }
 if path=="/proc/self"{
  cb(0x9002,S_IFDIR,"fd"); cb(0x9010,S_IFDIR,"ns"); cb(0x9011,S_IFLNK,"exe"); cb(0x9012,S_IFLNK,"root"); cb(0x9013,S_IFLNK,"cwd"); cb(0x9003,S_IFREG,"cmdline"); cb(0x9004,S_IFREG,"environ"); cb(0x9005,S_IFREG,"status"); cb(0x9006,S_IFREG,"stat"); cb(0x900e,S_IFREG,"statm"); cb(0x9007,S_IFREG,"maps"); return Ok(11)
 }
 if path=="/proc/self/fd"{
  let mut count=0usize;
  crate::task::with_current_process(|p|{p.fds.open_fds(|fd|{let mut b=[0u8;12];let name=num_str(fd as u32,&mut b);cb(0x9100+fd as u64,S_IFLNK,name);count+=1;});});
  return Ok(count)
 }
 if let Some((subject,rest))=parse_proc(path){
  if rest.is_empty()&&subject!=ProcSubject::SelfProc{
   if !proc_exists(subject){return Err(errno::ENOENT)}
   cb(0x9003,S_IFREG,"cmdline"); cb(0x9004,S_IFREG,"environ"); cb(0x9005,S_IFREG,"status"); cb(0x9006,S_IFREG,"stat"); cb(0x900e,S_IFREG,"statm"); cb(0x9007,S_IFREG,"maps"); cb(0x9011,S_IFLNK,"exe"); cb(0x9012,S_IFLNK,"root"); cb(0x9013,S_IFLNK,"cwd"); return Ok(9)
  }
 }
 if path=="/proc/self/ns"{
  cb(0x9200,S_IFLNK,"uts"); cb(0x9201,S_IFLNK,"ipc"); cb(0x9202,S_IFLNK,"mnt"); cb(0x9203,S_IFLNK,"pid"); cb(0x9204,S_IFLNK,"net"); cb(0x9205,S_IFLNK,"user"); cb(0x9206,S_IFLNK,"cgroup"); cb(0x9207,S_IFLNK,"time"); return Ok(8)
 }
 if path=="/sys"{cb(0xa000,S_IFDIR,"class");cb(0xa001,S_IFDIR,"devices");cb(0xa002,S_IFDIR,"kernel");cb(0xa003,S_IFDIR,"fs");cb(0xa004,S_IFDIR,"block");return Ok(5)}
 if path=="/sys/class"{cb(0xa010,S_IFDIR,"net");cb(0xa011,S_IFDIR,"tty");cb(0xa012,S_IFDIR,"block");return Ok(3)}
 if path=="/sys/class/net"{cb(0xa030,S_IFDIR,"eth0");return Ok(1)}
 if path=="/sys/block"{cb(0xa040,S_IFDIR,"vda");return Ok(1)}
 if path=="/sys/class/net/eth0"{cb(0xa031,S_IFREG,"address");cb(0xa032,S_IFREG,"operstate");return Ok(2)}
 if path=="/sys/block/vda"{cb(0xa041,S_IFREG,"size");cb(0xa042,S_IFREG,"dev");return Ok(2)}
 if path=="/sys/class/net"{cb(0xa030,S_IFDIR,"eth0");return Ok(1)}
 if path=="/sys/block"{cb(0xa040,S_IFDIR,"vda");return Ok(1)}
 if path=="/sys/class"{cb(0xa010,S_IFDIR,"net");return Ok(1)}
 if path=="/sys/kernel"{cb(0xa020,S_IFREG,"hostname");cb(0xa021,S_IFREG,"osrelease");return Ok(2)}
 let m=ROOT.lock();
 if !path.starts_with('/')||path.as_bytes().contains(&0){return Err(errno::ENOENT)}
 if !m.mounted{return Err(errno::ENOENT)}
 let dir=path.trim_end_matches('/');
 let mut count=0usize;
 let prefix_len=if dir.is_empty(){0}else{dir.len()+1};
 for i in 0..m.len{
  let n=&m.nodes[i];
  let np=core::str::from_utf8(&n.name[..n.name_len]).map_err(|_|errno::EINVAL)?;
  let rest=&np[prefix_len.min(np.len())..];
  if dir.is_empty(){
   if np.matches('/').count()==1{cb(n.ino,n.mode,np.trim_start_matches('/'));count+=1}
  }else if !rest.is_empty()&&np.starts_with(dir)&&np.as_bytes().get(dir.len())==Some(&b'/'){
   if !rest.contains('/'){cb(n.ino,n.mode,rest);count+=1}
  }
 }
  Ok(count)
 }
/* Resumable directory walk used by getdents64. On ext2/ext4 cookies are
   byte offsets in the on-disk directory stream; in memory-backed and
   virtual directories they remain entry indices. */
pub fn readdir_from(path:&str,start:u64,mut cb:impl FnMut(u64,u32,&str,u64)->bool)->Result<(usize,u64)>{
 let route=route_path(path,current_mount_ns());
 match route.kind{
  Some(MountKind::Ext2)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext2::readdir_from(rel,start,cb)},
  Some(MountKind::Ext4)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext4::readdir_from(rel,start,cb)},
  _=>{}
 }
 let skip=core::cmp::min(start,usize::MAX as u64) as usize;
 let mut index=0usize;let mut emitted=0usize;let mut cursor=skip;let mut stopped=false;
 readdir(path,|ino,mode,name|{
  if stopped{return}
  if index<skip{index+=1;cursor=index;return}
  let next=index.saturating_add(1);
  if cb(ino,mode,name,next as u64){emitted+=1;index=next;cursor=next;}else{stopped=true;}
 })?;
 if !stopped{cursor=index;}
 Ok((emitted,cursor as u64))
 }
pub fn image(path:&str)->Result<&'static[u8]>{let n=lookup(path)?;Ok(unsafe{core::slice::from_raw_parts(n.data,n.size as usize)})}
/// True when `addr` points inside the immutable initramfs image span.
pub fn is_initramfs_addr(addr:u64)->bool{in_initramfs(addr)}

pub fn is_dir(path:&str)->bool{
  lookup(path).map(|n|n.mode&0o170000==S_IFDIR).unwrap_or(false)
}
pub fn rmdir(path:&str)->Result<()>{
  if path=="/"{return Err(errno::EINVAL)}
  let ns=current_mount_ns();let _topology=topology_guard();
  let route=route_path(path,ns);
  if route.ro{return Err(errno::EROFS)}
  match route.kind{Some(MountKind::Tmpfs)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return tmpfs_rmdir(route.fs_id,rel,path)},Some(MountKind::Ext2)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext2::rmdir_path(rel)},Some(MountKind::Ext4)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext4::rmdir_path(rel)},None=>{}}
  let mut m=ROOT.lock();
 let idx=m.nodes[..m.len].iter().position(|n|&n.name[..n.name_len]==path.as_bytes()).ok_or(errno::ENOENT)?;
 if m.nodes[idx].mode&S_IFDIR==0{return Err(errno::ENOTDIR)}
 let prefix=path.trim_end_matches('/');
 let has_child=m.nodes[..m.len].iter().any(|n|{
  let np=&n.name[..n.name_len];
  np.starts_with(prefix.as_bytes()) && np.len()>prefix.len() && np[prefix.len()]==b'/'
 });
 if has_child{return Err(errno::ENOTEMPTY)}
 for i in idx..m.len-1{m.nodes[i]=m.nodes[i+1];}
 m.len-=1;
 Ok(())
}
pub fn rename(old:&str,new:&str)->Result<()>{
  if old=="/"||new=="/"{return Err(errno::EINVAL)}
  let ns=current_mount_ns();let _topology=topology_guard();let old_route=route_path(old,ns);let new_route=route_path(new,ns);
  if old_route.ro||new_route.ro{return Err(errno::EROFS)}
  if old_route.kind!=new_route.kind||old_route.fs_id!=new_route.fs_id{return Err(errno::EXDEV)}
 if let Some(kind)=old_route.kind{match kind{
  MountKind::Ext2=>{let orel=core::str::from_utf8(&old_route.relative[..old_route.rlen]).map_err(|_|errno::EINVAL)?;let nrel=core::str::from_utf8(&new_route.relative[..new_route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext2::rename_path(orel,nrel)},MountKind::Ext4=>{let orel=core::str::from_utf8(&old_route.relative[..old_route.rlen]).map_err(|_|errno::EINVAL)?;let nrel=core::str::from_utf8(&new_route.relative[..new_route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext4::rename_path(orel,nrel)},
   MountKind::Tmpfs=>{
    let old_rel=core::str::from_utf8(&old_route.relative[..old_route.rlen]).map_err(|_|errno::EINVAL)?;
    let new_rel=core::str::from_utf8(&new_route.relative[..new_route.rlen]).map_err(|_|errno::EINVAL)?;
    let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(old_route.fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;
    let idx=store.nodes[..store.len].iter().enumerate().position(|(i,n)|store.linked[i]&&n.ino!=0&&&n.name[..n.name_len]==old_rel.as_bytes()).ok_or(errno::ENOENT)?;
    if old_rel==new_rel{drop(registry);return Ok(())}
    let old_is_dir=store.nodes[idx].mode&0o170000==S_IFDIR;
    /* Linux rename(2) atomically replaces a destination file; it is not
       EEXIST. Unlink a destination file first (directories still follow
       ENOTEMPTY/EISDIR rules below). */
    if let Some(d)=(0..store.len).find(|&i|store.linked[i]&&store.nodes[i].ino!=0&&&store.nodes[i].name[..store.nodes[i].name_len]==new_rel.as_bytes()){
     let dest_is_dir=store.nodes[d].mode&0o170000==S_IFDIR;
     if old_is_dir!=dest_is_dir{return Err(if old_is_dir{errno::ENOTDIR}else{errno::EISDIR})}
     if dest_is_dir{
      let npre=new_rel.as_bytes();
      let nonempty=store.nodes[..store.len].iter().enumerate().any(|(j,n)|j!=d&&store.linked[j]&&n.ino!=0&&n.name_len>npre.len()&&&n.name[..npre.len()]==npre&&n.name[npre.len()]==b'/');
      if nonempty{return Err(errno::ENOTEMPTY)}
     }
     store.linked[d]=false;
    }
    if !tmpfs_parent_exists(store,new_rel){return Err(errno::ENOENT)}
    let old_bytes=old_rel.as_bytes();let new_bytes=new_rel.as_bytes();
    for i in 0..store.len{if !store.linked[i]{continue}let name=&store.nodes[i].name[..store.nodes[i].name_len];let matches=i==idx||name.starts_with(old_bytes)&&name.len()>old_bytes.len()&&name[old_bytes.len()]==b'/';if !matches{continue}
     let suffix=if i==idx{&[][..]}else{&name[old_bytes.len()..]};let total=new_bytes.len()+suffix.len();if total>NAME_MAX{return Err(errno::ENAMETOOLONG)}
     let mut renamed=[0u8;NAME_MAX+1];renamed[..new_bytes.len()].copy_from_slice(new_bytes);renamed[new_bytes.len()..total].copy_from_slice(suffix);store.nodes[i].name=renamed;store.nodes[i].name_len=total;
    }
    drop(registry);crate::inotify::notify(old,crate::inotify::IN_MOVED_FROM);crate::inotify::notify(new,crate::inotify::IN_MOVED_TO);return Ok(())
   }
  }}
  let mut m=ROOT.lock();
 let idx0=m.nodes[..m.len].iter().position(|n|&n.name[..n.name_len]==old.as_bytes()).ok_or(errno::ENOENT)?;
 if old==new{return Ok(())}
 /* Linux rename(2) replaces a destination file instead of EEXIST. Unlink
    a destination file first (directories still follow ENOTEMPTY/EISDIR
    rules); then fall through to the rename below. */
 if let Some(d)=(0..m.len).find(|&i|&m.nodes[i].name[..m.nodes[i].name_len]==new.as_bytes()){
  let old_is_dir=m.nodes[idx0].mode&0o170000==S_IFDIR;
  let dest_is_dir=m.nodes[d].mode&0o170000==S_IFDIR;
  if old_is_dir!=dest_is_dir{return Err(if old_is_dir{errno::ENOTDIR}else{errno::EISDIR})}
  if dest_is_dir{
   let npre=new.as_bytes();
   let nonempty=(0..m.len).any(|j|j!=d&&m.nodes[j].name_len>npre.len()&&&m.nodes[j].name[..npre.len()]==npre&&m.nodes[j].name[npre.len()]==b'/');
   if nonempty{return Err(errno::ENOTEMPTY)}
  }
  /* Unlink destination with the same left-compaction as unlink(). */
  let ino=m.nodes[d].ino;
  if !crate::fd::any_open_ino(ino){let mut n=m.nodes[d];free_all_pages(&mut n);}
  for i in d..m.len-1{m.nodes[i]=m.nodes[i+1];}
  m.len-=1;
 }
 /* Re-resolve old after a possible dest unlink above. */
 let idx=m.nodes[..m.len].iter().position(|n|&n.name[..n.name_len]==old.as_bytes()).ok_or(errno::ENOENT)?;
 let nl=new.len();
  if nl>NAME_MAX{return Err(errno::ENAMETOOLONG)}
  let mut name=[0u8;NAME_MAX+1];name[..nl].copy_from_slice(new.as_bytes());
  m.nodes[idx].name=name;m.nodes[idx].name_len=nl;
 let oldb=old.as_bytes();let newb=new.as_bytes();
 for i in 0..m.len{
  if i==idx{continue}
  let nm=&m.nodes[i].name[..m.nodes[i].name_len];
  if nm.starts_with(oldb) && nm.len()>oldb.len() && nm[oldb.len()]==b'/'{
   let rest=&nm[oldb.len()..];
   let mut buf=[0u8;NAME_MAX+1];let total=newb.len()+rest.len();
   if total>NAME_MAX{continue}
   buf[..newb.len()].copy_from_slice(newb);buf[newb.len()..total].copy_from_slice(rest);
   m.nodes[i].name=buf;m.nodes[i].name_len=total;
  }
 }
 crate::inotify::notify(old,crate::inotify::IN_MOVED_FROM);
 crate::inotify::notify(new,crate::inotify::IN_MOVED_TO);
 Ok(())
}
pub fn inode_allocated_blocks(ino:u64,rdev:u64)->Option<u64>{
 if crate::ext4::is_ext4_ino(ino){return crate::ext4::allocated_blocks(rdev as u32)}
 None
}
pub fn inode_rdev(node:&Inode)->u64{
 if node.mode&0o170000==0o020000||node.mode&0o170000==S_IFBLK{node.rdev}else{0}
}
#[derive(Clone,Copy)]struct FileCreds{fsuid:u32,gid:u32,cap_eff:u64,groups:[u32;32],ngroups:usize}
fn current_file_creds()->FileCreds{crate::task::with_current_process(|p|FileCreds{fsuid:p.fsuid,gid:p.gid,cap_eff:p.cap_eff,groups:p.groups,ngroups:p.ngroups}).unwrap_or(FileCreds{fsuid:0,gid:0,cap_eff:0,groups:[0;32],ngroups:0})}
fn can_chmod(node:&Inode)->bool{let c=current_file_creds();can_chmod_with(node,&c)}
fn can_chmod_with(node:&Inode,c:&FileCreds)->bool{c.cap_eff&(1u64<<3)!=0||c.fsuid==node.uid}
fn can_chown(node:&Inode,uid:Option<u32>,gid:Option<u32>)->bool{let c=current_file_creds();can_chown_with(node,uid,gid,&c)}
fn can_chown_with(node:&Inode,uid:Option<u32>,gid:Option<u32>,c:&FileCreds)->bool{
 if c.cap_eff&1!=0{return true}
 c.fsuid==node.uid
  &&uid.map_or(true,|v|v==node.uid)
  &&gid.map_or(true,|v|v==node.gid||c.groups[..c.ngroups].contains(&v))
}
pub fn chmod_path(path:&str,mode:u32)->Result<()>{
 let creds=current_file_creds();let ns=current_mount_ns();let _topology=topology_guard();
 let route=route_path(path,ns);
 if route.ro{return Err(errno::EROFS)}
 if let Some(MountKind::Ext4)=route.kind{
  let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;
  let _mutation=crate::ext4::mutation_guard();let node=crate::ext4::lookup(rel)?;
  if !can_chmod_with(&node,&creds){return Err(errno::EPERM)}
  return crate::ext4::chmod_locked(node.rdev as u32,mode&0o7777)
 }
 let node=lookup_in_namespace(path,ns)?;
 if !can_chmod_with(&node,&creds){return Err(errno::EPERM)}
 match route.kind{Some(MountKind::Tmpfs)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(route.fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;let node=store.nodes[..store.len].iter_mut().enumerate().find(|(i,n)|store.linked[*i]&&n.ino!=0&&&n.name[..n.name_len]==rel.as_bytes()).map(|(_,n)|n).ok_or(errno::ENOENT)?;let ty=node.mode&0o170000;node.mode=ty|(mode&0o7777);node.ctime_ns=now_realtime_ns();return Ok(())},Some(MountKind::Ext2)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;let ino=crate::ext2::lookup(rel)?.rdev;return crate::ext2::chmod(ino as u32,mode&0o7777)},Some(MountKind::Ext4)=>unreachable!(),None=>{}}
  let mut m=ROOT.lock();
 let idx=m.nodes[..m.len].iter().position(|n|&n.name[..n.name_len]==path.as_bytes()).ok_or(errno::ENOENT)?;
 let ty=m.nodes[idx].mode&0o170000;
 m.nodes[idx].mode=ty|(mode&0o7777);
 m.nodes[idx].ctime_ns=now_realtime_ns();
 let updated=m.nodes[idx];sync_root_aliases(&mut m,updated.ino,updated);
 Ok(())
}
pub fn chmod_ino(ino:u64,mode:u32)->Result<()>{
 let node=inode_by_ino(ino).ok_or(errno::ENOENT)?;
 if !can_chmod(&node){return Err(errno::EPERM)}
 if crate::ext4::is_ext4_ino(ino){return crate::ext4::chmod((ino-crate::ext4::INO_BASE)as u32,mode&0o7777)}
 if is_ext2_ino(ino){return crate::ext2::chmod((ino-0x100000)as u32,mode&0o7777)}
  if let Some(fs_id)=tmpfs_fs_id(ino){let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;let node=store.nodes[..store.len].iter_mut().find(|n|n.ino==ino).ok_or(errno::ENOENT)?;let ty=node.mode&0o170000;node.mode=ty|(mode&0o7777);node.ctime_ns=now_realtime_ns();return Ok(())}
  let mut m=ROOT.lock();
 let idx=m.nodes[..m.len].iter().position(|n|n.ino==ino).ok_or(errno::ENOENT)?;
 let ty=m.nodes[idx].mode&0o170000;
 m.nodes[idx].mode=ty|(mode&0o7777);
 m.nodes[idx].ctime_ns=now_realtime_ns();
 let updated=m.nodes[idx];sync_root_aliases(&mut m,updated.ino,updated);
 Ok(())
}
pub fn chown_path(path:&str,uid:Option<u32>,gid:Option<u32>)->Result<()>{
 let creds=current_file_creds();let ns=current_mount_ns();let _topology=topology_guard();
 let route=route_path(path,ns);
 if route.ro{return Err(errno::EROFS)}
 if let Some(MountKind::Ext4)=route.kind{
  let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;
  let _mutation=crate::ext4::mutation_guard();let node=crate::ext4::lookup(rel)?;
  if !can_chown_with(&node,uid,gid,&creds){return Err(errno::EPERM)}
  return crate::ext4::chown_locked(node.rdev as u32,uid,gid)
 }
 let node=lookup_in_namespace(path,ns)?;
 if !can_chown_with(&node,uid,gid,&creds){return Err(errno::EPERM)}
 match route.kind{
  Some(MountKind::Tmpfs)=>{
   let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;
   let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(route.fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;
   let node=store.nodes[..store.len].iter_mut().enumerate().find(|(i,n)|store.linked[*i]&&n.ino!=0&&&n.name[..n.name_len]==rel.as_bytes()).map(|(_,n)|n).ok_or(errno::ENOENT)?;
   if let Some(v)=uid{node.uid=v}if let Some(v)=gid{node.gid=v}node.ctime_ns=now_realtime_ns();return Ok(())
  },
  Some(MountKind::Ext2)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;let ino=crate::ext2::lookup(rel)?.rdev;return crate::ext2::chown(ino as u32,uid,gid)},
   Some(MountKind::Ext4)=>unreachable!(),
  None=>{},
 }
 let mut m=ROOT.lock();
 let idx=m.nodes[..m.len].iter().position(|n|&n.name[..n.name_len]==path.as_bytes()).ok_or(errno::ENOENT)?;
 if let Some(v)=uid{m.nodes[idx].uid=v}if let Some(v)=gid{m.nodes[idx].gid=v}
 m.nodes[idx].ctime_ns=now_realtime_ns();let updated=m.nodes[idx];sync_root_aliases(&mut m,updated.ino,updated);Ok(())
}
pub fn chown_ino(ino:u64,uid:Option<u32>,gid:Option<u32>)->Result<()>{
 let node=inode_by_ino(ino).ok_or(errno::ENOENT)?;
 if !can_chown(&node,uid,gid){return Err(errno::EPERM)}
 if crate::ext4::is_ext4_ino(ino){return crate::ext4::chown((ino-crate::ext4::INO_BASE)as u32,uid,gid)}
 if is_ext2_ino(ino){return crate::ext2::chown((ino-0x100000)as u32,uid,gid)}
 if let Some(fs_id)=tmpfs_fs_id(ino){
  let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;
  let node=store.nodes[..store.len].iter_mut().find(|n|n.ino==ino).ok_or(errno::ENOENT)?;
  if let Some(v)=uid{node.uid=v}if let Some(v)=gid{node.gid=v}node.ctime_ns=now_realtime_ns();return Ok(())
 }
 let mut m=ROOT.lock();let idx=m.nodes[..m.len].iter().position(|n|n.ino==ino).ok_or(errno::ENOENT)?;
 if let Some(v)=uid{m.nodes[idx].uid=v}if let Some(v)=gid{m.nodes[idx].gid=v}
 m.nodes[idx].ctime_ns=now_realtime_ns();let updated=m.nodes[idx];sync_root_aliases(&mut m,updated.ino,updated);Ok(())
}
pub fn truncate_path(path:&str,size:u64)->Result<()>{
  let ns=current_mount_ns();let _topology=topology_guard();
  let route=route_path(path,ns);
  if route.ro{return Err(errno::EROFS)}
  if let Some(MountKind::Ext4)=route.kind{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;let _mutation=crate::ext4::mutation_guard();let ino=crate::ext4::lookup(rel)?.rdev;return crate::ext4::truncate_file_locked(ino as u32,size)}
  match route.kind{Some(MountKind::Tmpfs)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(route.fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;let node=store.nodes[..store.len].iter_mut().enumerate().find(|(i,n)|store.linked[*i]&&n.ino!=0&&&n.name[..n.name_len]==rel.as_bytes()).map(|(_,n)|n).ok_or(errno::ENOENT)?;return truncate_memory_inode(node,size)},Some(MountKind::Ext2)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;let ino=crate::ext2::lookup(rel)?.rdev;return crate::ext2::truncate(ino as u32,size)},Some(MountKind::Ext4)=>unreachable!(),None=>{}}
  let mut m=ROOT.lock();
 let idx=m.nodes[..m.len].iter().position(|n|&n.name[..n.name_len]==path.as_bytes()).ok_or(errno::ENOENT)?;
 let ino=m.nodes[idx].ino;let mut node=m.nodes[idx];truncate_memory_inode(&mut node,size)?;sync_root_aliases(&mut m,ino,node);Ok(())
}
/* ext2 on-disk inodes surface as 0x100000+inum, disjoint from the tmpfs
   tag range and the small ROOT ids. */
pub fn is_ext2_ino(ino:u64)->bool{ino>=0x100000&&ino<0x200000}
fn is_ext2_inode(n:&Inode)->bool{
 (n.mode&0o170000==S_IFREG||n.mode&0o170000==S_IFDIR)&&n.npages==0&&n.data.is_null()&&n.rdev!=0&&tmpfs_fs_id(n.ino).is_none()&&is_ext2_ino(n.ino)&&!crate::ext4::is_ext4_ino(n.ino)
}
pub fn truncate_ino(ino:u64,size:u64)->Result<()>{
 if crate::ext4::is_ext4_ino(ino){return crate::ext4::truncate_file((ino-crate::ext4::INO_BASE)as u32,size)}
 truncate_ino_locked(ino,size)
}
pub fn truncate_ino_locked(ino:u64,size:u64)->Result<()>{
 if is_proc_file_inode(ino){let _=size;return Ok(())}
 if crate::ext4::is_ext4_ino(ino){return crate::ext4::truncate_file_locked((ino-crate::ext4::INO_BASE)as u32,size)}
 if is_ext2_ino(ino){return crate::ext2::truncate((ino-0x100000) as u32,size)}
 if let Some(fs_id)=tmpfs_fs_id(ino){let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;let node=store.nodes[..store.len].iter_mut().find(|n|n.ino==ino).ok_or(errno::ENOENT)?;truncate_memory_inode(node,size)?;return Ok(())}
 let mut m=ROOT.lock();
 let idx=m.nodes[..m.len].iter().position(|n|n.ino==ino).ok_or(errno::ENOENT)?;
 let ino=m.nodes[idx].ino;let mut node=m.nodes[idx];truncate_memory_inode(&mut node,size)?;sync_root_aliases(&mut m,ino,node);Ok(())
}
fn truncate_memory_inode(node:&mut Inode,size:u64)->Result<()>{
 if node.mode&S_IFDIR!=0{return Err(errno::EISDIR)}
 if node.data!=core::ptr::null_mut()&&in_initramfs(node.data as u64){return Err(errno::EROFS)}
 if node.npages==0&&!node.data.is_null(){node.pages[0]=node.data as u64;node.npages=1;node.capacity=node.capacity.max(4096);}
 let old=node.size;
 if size<old{
  let keep=((size as usize+4095)/4096)as usize;
  let opened=crate::fd::any_open_ino(node.ino);
  let zero_end=if opened{old as usize}else{core::cmp::min(old as usize,keep.saturating_mul(4096))};
  zero_memory_range(node,size as usize,zero_end)?;
  if !opened{free_beyond(node,keep);}
 }
 node.size=size;let now=now_realtime_ns();node.mtime_ns=now;node.ctime_ns=now;Ok(())
}
fn zero_memory_range(node:&Inode,start:usize,end:usize)->Result<()>{
 let mut off=start;let end=core::cmp::min(end,node.size as usize);
 while off<end{let pi=off/4096;let po=off%4096;let n=core::cmp::min(end-off,4096-po);if let Some(frame)=page_frame_of(node,pi){unsafe{core::slice::from_raw_parts_mut((frame as*mut u8).add(po),n).fill(0);}}off+=n;}
 Ok(())
}
/* Grows backing capacity for fallocate without changing the size, using
   the same indirect-block allocator as the write path (up to ~1 GiB).
   Initramfs image entries cannot grow beyond their mapped span. */
pub fn reserve_ino(ino:u64,end:u64)->Result<()>{
 if let Some(fs_id)=tmpfs_fs_id(ino){
  let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;let node=store.nodes[..store.len].iter_mut().find(|n|n.ino==ino).ok_or(errno::ENOENT)?;
  if node.mode&0o170000==S_IFDIR{return Err(errno::EISDIR)}
  if node.mode&0o170000!=S_IFREG{return Err(errno::ENODEV)}
  if end as usize>MAX_FILE_SIZE as usize{return Err(errno::EFBIG)}
  let needed=((end as usize+4095)/4096).max(1);
  while (node.npages as usize)<needed{
   let pi=node.npages as usize;
   ensure_page_of(node,pi)?;
  }
  return Ok(())
 }
 let mut m=ROOT.lock();
 let idx=m.nodes[..m.len].iter().position(|n|n.ino==ino).ok_or(errno::ENOENT)?;
 if m.nodes[idx].mode&S_IFDIR!=0{return Err(errno::EISDIR)}
 if m.nodes[idx].mode&0o170000!=S_IFREG{return Err(errno::ENODEV)}
 if m.nodes[idx].npages==0&&!m.nodes[idx].data.is_null() { m.nodes[idx].pages[0]=m.nodes[idx].data as u64; m.nodes[idx].npages=1; m.nodes[idx].capacity=m.nodes[idx].capacity.max(4096); }
 if end as usize>MAX_FILE_SIZE as usize{return Err(errno::EFBIG)}
 let needed=((end as usize+4095)/4096).max(1);
 while (m.nodes[idx].npages as usize)<needed{
  let pi=m.nodes[idx].npages as usize;
  let mut node=m.nodes[idx];
  ensure_page_of(&mut node,pi)?;
  m.nodes[idx]=node;
 }
 Ok(())
}

pub const S_IFLNK:u32=0o120000;

const PROC_BUF_SIZE:usize=65536;
const PROC_BUF_SLOTS:usize=256;
static mut PROC_BUFS:[[u8;PROC_BUF_SIZE];PROC_BUF_SLOTS]=[[0;PROC_BUF_SIZE];PROC_BUF_SLOTS];
fn proc_buf_ptr()->*mut u8{let slot=crate::task::current_slot_index().min(PROC_BUF_SLOTS-1);unsafe{(&raw mut PROC_BUFS[slot]).cast::<u8>()}}

#[derive(Clone,Copy,PartialEq)]enum ProcSubject{SelfProc,Pid(u32)}
fn parse_proc(path:&str)->Option<(ProcSubject,&str)>{
 if let Some(rest)=path.strip_prefix("/proc/self"){if rest.is_empty()||rest.starts_with('/'){return Some((ProcSubject::SelfProc,rest))}}
 if let Some(rest)=path.strip_prefix("/proc/"){
  let digits=rest.split('/').next().unwrap_or("");
  if !digits.is_empty()&&digits.bytes().all(|b|b.is_ascii_digit()){
   if let Ok(pid)=digits.parse::<u32>(){return Some((ProcSubject::Pid(pid),&rest[digits.len()..]))}
  }
 }
 None
}
fn proc_with<R>(subject:ProcSubject,f:impl FnOnce(&crate::process::Process)->R)->Option<R>{
 match subject{ProcSubject::SelfProc=>crate::task::with_current_vm(|p|f(p)),ProcSubject::Pid(pid)=>crate::task::with_process_pid(pid,f)}
}
fn proc_exists(subject:ProcSubject)->bool{proc_with(subject,|_|()).is_some()}
fn subject_pid(subject:ProcSubject)->u32{match subject{ProcSubject::SelfProc=>crate::task::current_tgid(),ProcSubject::Pid(pid)=>pid}}
fn proc_file_name(name:&str)->bool{matches!(name,"cmdline"|"environ"|"status"|"stat"|"statm"|"maps")}
fn proc_sys_name(name:&str)->bool{matches!(name,"cpuinfo"|"meminfo"|"uptime"|"version"|"loadavg"|"mounts"|"slop-stats")}
fn num_str<'a>(v:u32,buf:&'a mut[u8;12])->&'a str{let mut i=buf.len();let mut x=v;loop{i-=1;buf[i]=b'0'+(x%10)as u8;x/=10;if x==0{break}}core::str::from_utf8(&buf[i..]).unwrap_or("0")}
fn proc_dir_inode(path:&str,ino:u64)->Inode{let mut name=[0u8;NAME_MAX+1];let b=path.as_bytes();let n=core::cmp::min(b.len(),NAME_MAX);name[..n].copy_from_slice(&b[..n]);Inode{ino,mode:S_IFDIR|0o555,uid:0,gid:0,name,name_len:n,indirect:0,dindirect:0,size:0,capacity:0,data:core::ptr::null_mut(),rdev:0,pages:[0;8],npages:0,atime_ns:0,mtime_ns:0,ctime_ns:0,nlink:1}}
fn put_bytes(out:&mut[u8],off:&mut usize,s:&[u8]){let n=core::cmp::min(s.len(),out.len().saturating_sub(*off));out[*off..*off+n].copy_from_slice(&s[..n]);*off+=n;}
fn comm_of(p:&crate::process::Process,out:&mut[u8;64])->usize{let path=&p.exe_path[..p.exe_len];let base=path.iter().rposition(|&b|b==b'/').map(|i|&path[i+1..]).unwrap_or(path);let n=core::cmp::min(base.len(),15);out[..n].copy_from_slice(&base[..n]);n}
fn fd_link_target(fd:usize)->Option<([u8;128],usize)>{
 let id=crate::task::with_current_process(|p|p.fds.get(fd))??;
 let mut out=[0u8;128];let mut off=0usize;
 match crate::fd::kind(id)?{
  crate::fd::OpenKind::Console=>put_bytes(&mut out,&mut off,b"/dev/console"),
  crate::fd::OpenKind::Inode(ino)=>put_bytes(&mut out,&mut off,&ino.name[..ino.name_len]),
  crate::fd::OpenKind::PipeRead(x)|crate::fd::OpenKind::PipeWrite(x)=>{put_bytes(&mut out,&mut off,b"pipe:[");append_num(&mut out,&mut off,x as u64);put_bytes(&mut out,&mut off,b"]")}
  crate::fd::OpenKind::Socket(x)=>{put_bytes(&mut out,&mut off,b"socket:[");append_num(&mut out,&mut off,x as u64);put_bytes(&mut out,&mut off,b"]")}
  crate::fd::OpenKind::EventFd(_,_)=>put_bytes(&mut out,&mut off,b"anon_inode:[eventfd]"),
  crate::fd::OpenKind::Epoll=>put_bytes(&mut out,&mut off,b"anon_inode:[eventpoll]"),
  crate::fd::OpenKind::TimerFd(_,_)=>put_bytes(&mut out,&mut off,b"anon_inode:[timerfd]"),
  crate::fd::OpenKind::CharDevice(_)=>put_bytes(&mut out,&mut off,b"/dev/console"),
  crate::fd::OpenKind::BlockDevice(_)=>put_bytes(&mut out,&mut off,b"/dev/vda"),
  crate::fd::OpenKind::Inotify=>put_bytes(&mut out,&mut off,b"anon_inode:inotify"),
  crate::fd::OpenKind::SignalFd(_)=>put_bytes(&mut out,&mut off,b"anon_inode:[signalfd]"),
  crate::fd::OpenKind::Drm(_)=>put_bytes(&mut out,&mut off,b"/dev/dri/card0"),
  crate::fd::OpenKind::DmaBuf(_)=>put_bytes(&mut out,&mut off,b"anon_inode:[dmabuf]"),
  crate::fd::OpenKind::SyncFile(_)=>put_bytes(&mut out,&mut off,b"anon_inode:sync_file"),
  crate::fd::OpenKind::PtyMaster(i)=>{put_bytes(&mut out,&mut off,b"/dev/ptmx[");append_num(&mut out,&mut off,i as u64);put_bytes(&mut out,&mut off,b"]")},
  crate::fd::OpenKind::PtySlave(i)=>{put_bytes(&mut out,&mut off,b"/dev/pts/");append_num(&mut out,&mut off,i as u64)},
  crate::fd::OpenKind::Netlink=>put_bytes(&mut out,&mut off,b"socket:[netlink]"),
  crate::fd::OpenKind::IoUring=>put_bytes(&mut out,&mut off,b"anon_inode:[io_uring]"),
  crate::fd::OpenKind::PidFd(p)=>{put_bytes(&mut out,&mut off,b"anon_inode:[pidfd:");append_num(&mut out,&mut off,p as u64);put_bytes(&mut out,&mut off,b"]")}
 }
 Some((out,off))
}
fn ns_link(path:&str,rest:&str)->Result<Inode>{
 let (uts,ipc,mnt,pid,net,user,cgroup,time)=crate::task::with_current_process(|pr|(pr.ns_uts,pr.ns_ipc,pr.ns_mnt,pr.ns_pid,pr.ns_net,pr.ns_user,pr.ns_cgroup,pr.ns_time)).unwrap_or((1,1,1,1,1,1,1,1));
 let id=match rest{"uts"=>uts,"ipc"=>ipc,"mnt"=>mnt,"pid"=>pid,"net"=>net,"user"=>user,"cgroup"=>cgroup,"time"=>time,_=>return Err(errno::ENOENT)};
 let prefix: &[u8]=match rest{"uts"=>b"uts:[", "ipc"=>b"ipc:[", "mnt"=>b"mnt:[", "pid"=>b"pid:[", "net"=>b"net:[", "user"=>b"user:[", "cgroup"=>b"cgroup:[", "time"=>b"time:[", _=>b"ns:["};
 let mut buf=[0u8;32]; let mut off=0usize; buf[off..off+prefix.len()].copy_from_slice(prefix); off+=prefix.len();
 let mut tmp=[0u8;20]; let mut i=0; let mut v=id;
 if v==0{tmp[0]=b'0';i=1}else{while v>0{tmp[i]=b'0'+(v%10)as u8;v/=10;i+=1}for j in 0..i/2{tmp.swap(j,i-1-j)}}
 buf[off..off+i].copy_from_slice(&tmp[..i]); off+=i; buf[off]=b']'; off+=1;
 proc_symlink(path,&buf[..off])
}
fn is_proc_file_inode(ino:u64)->bool{ (ino>>12)==0x90 }
fn is_sys_file_inode(ino:u64)->bool{ (ino>>12)==0xa }

fn append(buf:&mut [u8], off:&mut usize, data:&[u8]){
 let n=core::cmp::min(data.len(), buf.len().saturating_sub(*off));
 buf[*off..*off+n].copy_from_slice(&data[..n]);
 *off += n;
}
fn append_num(buf:&mut [u8], off:&mut usize, mut v:u64){
 let mut tmp=[0u8;20]; let mut i=0;
 if v==0{tmp[0]=b'0';i=1}
 else{while v>0{tmp[i]=b'0'+(v%10)as u8;v/=10;i+=1}}
 for j in 0..i/2{tmp.swap(j,i-1-j)}
 append(buf,off,&tmp[..i]);
}
fn append_hex(buf:&mut[u8],off:&mut usize,mut v:u64){
 let mut tmp=[0u8;16];let mut i=0;
 if v==0{tmp[0]=b'0';i=1}else{while v>0{let d=(v%16)as u8;tmp[i]=if d<10{b'0'+d}else{b'a'+d-10};v/=16;i+=1}}
 for j in 0..i/2{tmp.swap(j,i-1-j)}
 append(buf,off,&tmp[..i]);
}
fn seg_perms(flags:u32,out:&mut[u8;4]){out[0]=if flags&crate::elf::PF_R!=0{b'r'}else{b'-'};out[1]=if flags&crate::elf::PF_W!=0{b'w'}else{b'-'};out[2]=if flags&crate::elf::PF_X!=0{b'x'}else{b'-'};out[3]=b'p';}
fn vma_perms(flags:VmFlags,out:&mut[u8;4]){out[0]=if flags.contains(VmFlags::READ){b'r'}else{b'-'};out[1]=if flags.contains(VmFlags::WRITE){b'w'}else{b'-'};out[2]=if flags.contains(VmFlags::EXEC){b'x'}else{b'-'};out[3]=b'p';}
fn write_map_line(buf:&mut[u8],off:&mut usize,start:u64,end:u64,perm:&[u8;4],offset:u64,ino:u64,path:&[u8]){
 append_hex(buf,off,start);append(buf,off,b"-");append_hex(buf,off,end);append(buf,off,b" ");append(buf,off,perm);append(buf,off,b" ");append_hex(buf,off,offset);append(buf,off,b" 00:00 ");append_num(buf,off,ino);append(buf,off,b" ");append(buf,off,path);append(buf,off,b"\n");
}
fn proc_fill(subject:ProcSubject,file:&str)->usize{
 let pbuf=proc_buf_ptr();unsafe{core::ptr::write_bytes(pbuf,0,PROC_BUF_SIZE)}
 let mut off=0usize;
 let buf=unsafe{core::slice::from_raw_parts_mut(pbuf,PROC_BUF_SIZE)};
 match file{
  "sys/vm/mmap_min_addr"=>{append(buf,&mut off,b"65536\n");}
 "driver/nvidia/params"=>{append(buf,&mut off,b"ModifyDeviceFiles: 1\nDeviceFileUID: 0\nDeviceFileGID: 0\nDeviceFileMode: 438\nRestrictProfilingToAdminUsers: 0\nEnableUserNUMAManagement: 1\n");}
  "sysstat"=>{append(buf,&mut off,b"cpu  100 0 100 10000 0 0 0 0 0 0\ncpu0 25 0 25 2500 0 0 0 0 0 0\ncpu1 25 0 25 2500 0 0 0 0 0 0\ncpu2 25 0 25 2500 0 0 0 0 0 0\ncpu3 25 0 25 2500 0 0 0 0 0 0\nintr 0\nctxt 0\nbtime 0\nprocesses 1\nprocs_running 1\nprocs_blocked 0\nsoftirq 0\n");}
  "comm"=>{append(buf,&mut off,b"cuda-test\n");}
  "cmdline"=>{proc_with(subject,|p|append(buf,&mut off,&p.cmdline[..p.cmdline_len]));}
  "environ"=>{proc_with(subject,|p|append(buf,&mut off,&p.environ[..p.environ_len]));}
  "status"=>{
   let pid=subject_pid(subject);
   let (comm,n)=proc_with(subject,|p|{let mut b=[0u8;64];let n=comm_of(p,&mut b);(b,n)}).unwrap_or(([0u8;64],0));
   let (uid,euid,suid,fsuid)=proc_with(subject,|p|(p.uid,p.euid,p.suid,p.fsuid)).unwrap_or((0,0,0,0));
   let (gid,egid,sgid,fsgid)=proc_with(subject,|p|(p.gid,p.egid,p.sgid,p.fsgid)).unwrap_or((0,0,0,0));
   let (vsize,rss)=proc_with(subject,|p|(p.vma_bytes(),p.resident_pages())).unwrap_or((0,0));
   append(buf,&mut off,b"Name:\t");append(buf,&mut off,&comm[..n]);append(buf,&mut off,b"\nState:\tR (running)\nTgid:\t");append_num(buf,&mut off,pid as u64);append(buf,&mut off,b"\nPid:\t");append_num(buf,&mut off,pid as u64);append(buf,&mut off,b"\nPPid:\t");append_num(buf,&mut off,crate::task::ppid_of(pid) as u64);append(buf,&mut off,b"\n");
   for (label,vals) in [(b"Uid:\t".as_slice(),[uid,euid,suid,fsuid]),(b"Gid:\t".as_slice(),[gid,egid,sgid,fsgid])]{append(buf,&mut off,label);for v in vals{append_num(buf,&mut off,v as u64);append(buf,&mut off,b"\t")}if off>0{buf[off-1]=b'\n'}}
   append(buf,&mut off,b"Threads:\t");append_num(buf,&mut off,crate::task::thread_count(pid) as u64);append(buf,&mut off,b"\nMems_allowed:\t00000000,00000000,00000000,00000001\nMems_allowed_list:\t0\nVmSize:\t");append_num(buf,&mut off,(vsize/1024) as u64);append(buf,&mut off,b" kB\nVmRSS:\t");append_num(buf,&mut off,(rss*4) as u64);append(buf,&mut off,b" kB\n");
  }
  "stat"=>{
   let pid=subject_pid(subject);
   let (comm,n)=proc_with(subject,|p|{let mut b=[0u8;64];let n=comm_of(p,&mut b);(b,n)}).unwrap_or(([0u8;64],0));
   let (vsize,rss)=proc_with(subject,|p|(p.vma_bytes(),p.resident_pages())).unwrap_or((0,0));
   append_num(buf,&mut off,pid as u64);append(buf,&mut off,b" (");append(buf,&mut off,&comm[..n]);append(buf,&mut off,b") R ");append_num(buf,&mut off,crate::task::ppid_of(pid) as u64);append(buf,&mut off,b" ");append_num(buf,&mut off,pid as u64);append(buf,&mut off,b" ");let (ut,st,cut,cst)=proc_with(subject,|p|(p.utime_ns/10_000_000,p.stime_ns/10_000_000,p.cutime_ns/10_000_000,p.cstime_ns/10_000_000)).unwrap_or((0,0,0,0));
   append_num(buf,&mut off,pid as u64);append(buf,&mut off,b" 0 -1 0 0 0 0 0 ");append_num(buf,&mut off,ut);append(buf,&mut off,b" ");append_num(buf,&mut off,st);append(buf,&mut off,b" ");append_num(buf,&mut off,cut);append(buf,&mut off,b" ");append_num(buf,&mut off,cst);append(buf,&mut off,b" 20 0 ");append_num(buf,&mut off,crate::task::thread_count(pid) as u64);append(buf,&mut off,b" 0 0 ");append_num(buf,&mut off,vsize);append(buf,&mut off,b" ");append_num(buf,&mut off,rss);append(buf,&mut off,b" 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0\n");
  }
  "statm"=>{let (vsize,rss)=proc_with(subject,|p|(p.vma_bytes(),p.resident_pages())).unwrap_or((0,0));append_num(buf,&mut off,vsize/4096);append(buf,&mut off,b" ");append_num(buf,&mut off,rss);append(buf,&mut off,b" 0 0 0 0 0\n");}
  "maps"=>{
   proc_with(subject,|p|{
    for s in &p.segs[..p.nsegs]{let mut perm=[0u8;4];seg_perms(s.flags,&mut perm);write_map_line(buf,&mut off,s.start,s.end,&perm,0,0,b"");}
    for i in 0..p.vm.resource_stats().areas{
     if let Some(a)=p.vm.area(i){
      let mut perm=[0u8;4];vma_perms(a.flags,&mut perm);
      let mut nbuf=[0u8;128];let mut nlen=0usize;
      let (offset,ino):(u64,u64)=match a.kind{
       crate::vm::VmKind::File{ino,offset}=>{if let Some(inode)=inode_by_ino(ino){nlen=core::cmp::min(inode.name_len,nbuf.len());nbuf[..nlen].copy_from_slice(&inode.name[..nlen]);}(offset,ino)}
       crate::vm::VmKind::Brk=>{nbuf[..6].copy_from_slice(b"[heap]");nlen=6;(0,0)}
       _=>(0,0),
      };
      write_map_line(buf,&mut off,a.start as u64,a.end as u64,&perm,offset,ino,&nbuf[..nlen]);
     }
    }
    if p.stack_top>p.stack_base{let perm=[b'r',b'w',b'-',b'p'];write_map_line(buf,&mut off,p.stack_base,p.stack_top,&perm,0,0,b"[stack]");}
   });
  }
  "slop-stats"=>{
   let snap=crate::slop_stats::snapshot();
   for i in 0..snap.scalar_len {
    let (name,value)=snap.scalars[i];
    append(buf,&mut off,name);append(buf,&mut off,b" ");append_num(buf,&mut off,value);append(buf,&mut off,b"\n");
   }
   for n in 0..crate::slop_stats::MAX_SYSCALL_NR {
    let v=snap.syscall_hist[n];
    if v!=0 { append(buf,&mut off,b"syscall.");append_num(buf,&mut off,n as u64);append(buf,&mut off,b" ");append_num(buf,&mut off,v);append(buf,&mut off,b"\n"); }
   }
   for n in 0..crate::slop_stats::MAX_SYSCALL_NR{
    let samples=snap.syscall_sample_count[n];
    if samples!=0{append(buf,&mut off,b"scycle.");append_num(buf,&mut off,n as u64);append(buf,&mut off,b" ");append_num(buf,&mut off,snap.syscall_sample_cycles[n]);append(buf,&mut off,b" ");append_num(buf,&mut off,samples);append(buf,&mut off,b"\n");}
   }
   /* Live futex waiters and the scheduler state of each waiting task. */
   let (waiters,nw)=crate::futex::waiters_snapshot();
   for i in 0..nw{
    let (uaddr,pid,bitset)=waiters[i];
    let (st,pend,tick)=crate::task::task_debug(pid);
    append(buf,&mut off,b"futex_waiter uaddr=0x");append_hex(buf,&mut off,uaddr);
    append(buf,&mut off,b" pid=");append_num(buf,&mut off,pid as u64);
    append(buf,&mut off,b" bitset=0x");append_hex(buf,&mut off,bitset as u64);
    append(buf,&mut off,b" task_state=");append_num(buf,&mut off,st as u64);
    append(buf,&mut off,b" pending=");append_num(buf,&mut off,pend as u64);
    append(buf,&mut off,b" wake_tick=");append_num(buf,&mut off,tick);
    append(buf,&mut off,b"\n");
   }
  }
  "cpuinfo"=>{append(buf,&mut off,b"processor\t: 0\nvendor_id\t: GenuineIntel\ncpu family\t: 6\nmodel\t: 186\nmodel name\t: Intel(R) Core(TM) Virtual CPU\nstepping\t: 3\ncpu MHz\t: 2800.000\ncache size\t: 24576 KB\nphysical id\t: 0\nsiblings\t: 1\ncore id\t: 0\ncpu cores\t: 1\nfpu\t\t: yes\nfpu_exception\t: yes\ncpuid level\t: 32\nwp\t\t: yes\nflags\t\t: fpu vme de pse tsc msr pae mce cx8 apic sep mtrr pge mca cmov pat pse36 clflush mmx fxsr sse sse2 ss syscall nx pdpe1gb rdtscp lm constant_tsc rep_good nopl cpuid pni pclmulqdq ssse3 fma cx16 pcid sse4_1 sse4_2 x2apic movbe popcnt aes xsave avx f16c rdrand hypervisor lahf_lm abm 3dnowprefetch invpcid_single avx2 bmi1 bmi2 avx512f avx512dq avx512ifma avx512cd avx512bw avx512vl\nbogomips\t: 5600.00\nclflush size\t: 64\ncache_alignment\t: 64\naddress sizes\t: 39 bits physical, 48 bits virtual\n");}
  "meminfo"=>{let (total,free)=crate::memory::frame_stats();append(buf,&mut off,b"MemTotal:       ");append_num(buf,&mut off,total*4);append(buf,&mut off,b" kB\nMemFree:        ");append_num(buf,&mut off,free*4);append(buf,&mut off,b" kB\nMemAvailable:   ");append_num(buf,&mut off,free*4);append(buf,&mut off,b" kB\nBuffers:        0 kB\nCached:         0 kB\nSwapTotal:      0 kB\nSwapFree:       0 kB\n");}
  "uptime"=>{let ns=crate::time::monotonic_ns();let sec=ns/1_000_000_000;let cs=(ns%1_000_000_000)/10_000_000;append_num(buf,&mut off,sec);append(buf,&mut off,if cs<10{b".0"}else{b"."});append_num(buf,&mut off,cs);append(buf,&mut off,b" ");append_num(buf,&mut off,sec);append(buf,&mut off,if cs<10{b".0"}else{b"."});append_num(buf,&mut off,cs);append(buf,&mut off,b"\n");}
  "version"=>{append(buf,&mut off,b"Linux version 6.6.0-slop (slop@build) (rustc) #1 SMP\n");}
  "loadavg"=>{let mut count=0u64;crate::task::live_pids(|_|count+=1);append(buf,&mut off,b"0.00 0.00 0.00 ");append_num(buf,&mut off,count.max(1));append(buf,&mut off,b"/");append_num(buf,&mut off,count.max(1));append(buf,&mut off,b" ");append_num(buf,&mut off,crate::task::last_pid() as u64);append(buf,&mut off,b"\n");}
  "mounts"=>{
   append(buf,&mut off,b"rootfs / rootfs rw 0 0\n");
   let ns=current_mount_ns();let reg=MOUNT_REGISTRY.lock();
   for e in &reg.entries{if !e.used||e.ns!=ns{continue}let (src,fs)=match e.kind{MountKind::Ext2=>(b"vda".as_slice(),b"ext2".as_slice()),MountKind::Ext4=>(b"vda".as_slice(),b"ext4".as_slice()),_=>(b"tmpfs".as_slice(),b"tmpfs".as_slice())};let mode=if e.ro{b" ro 0 0\n".as_slice()}else{b" rw 0 0\n".as_slice()};append(buf,&mut off,src);append(buf,&mut off,b" ");append(buf,&mut off,&e.target[..e.tlen]);append(buf,&mut off,b" ");append(buf,&mut off,fs);append(buf,&mut off,mode);}
  }
  _=>{}
 }
 off
}
fn proc_lookup(path:&str)->Result<Inode>{
 if path=="/proc"{return Ok(proc_dir_inode(path,0x9000))}
 if path=="/proc/sys/vm/mmap_min_addr"{
  return proc_file_inode(path,ProcSubject::SelfProc,"sys/vm/mmap_min_addr")
 }
 if path=="/proc/driver/nvidia/params"{
  return proc_file_inode(path,ProcSubject::SelfProc,"driver/nvidia/params")
 }
 if path=="/proc/stat"{
  return proc_file_inode(path,ProcSubject::SelfProc,"sysstat")
 }
 if let Some(file)=path.strip_prefix("/proc/"){
  if !file.contains('/')&&proc_sys_name(file){return proc_file_inode(path,ProcSubject::SelfProc,file)}
 }
 if let Some((subject,rest))=parse_proc(path){
  if rest.is_empty(){if subject!=ProcSubject::SelfProc&&!proc_exists(subject){return Err(errno::ENOENT)}return Ok(proc_dir_inode(path,0x9001))}
  if !proc_exists(subject){return Err(errno::ENOENT)}
  if subject==ProcSubject::SelfProc{
   if rest=="/fd"{return Ok(proc_dir_inode(path,0x9002))}
   if rest=="/ns"{return Ok(proc_dir_inode(path,0x9003))}
   if let Some(ns)=rest.strip_prefix("/ns/"){return ns_link(path,ns)}
   if let Some(fd)=rest.strip_prefix("/fd/"){
    if let Ok(fd)=fd.parse::<usize>(){if let Some((t,tn))=fd_link_target(fd){return proc_symlink(path,&t[..tn])}}
    return Err(errno::ENOENT)
   }
  }
  if rest=="/comm"{return proc_file_inode(path,subject,"comm")}
  if rest.starts_with("/task/") && rest.ends_with("/comm"){return proc_file_inode(path,subject,"comm")}
  if rest=="/exe"{let exe=proc_with(subject,|p|(p.exe_path,p.exe_len)).unwrap_or(([0;64],0));if exe.1==0{return Err(errno::ENOENT)}return proc_symlink(path,&exe.0[..exe.1])}
  if rest=="/root"||rest=="/cwd"{
   let (arr,len)=if rest=="/root"{proc_with(subject,|p|(p.root,p.root_len)).unwrap_or(([b'/' ;128],1))}else{proc_with(subject,|p|(p.cwd,p.cwd_len)).unwrap_or(([b'/' ;128],1))};
   return proc_symlink(path,&arr[..len])
  }
  if let Some(file)=rest.strip_prefix('/'){if proc_file_name(file){return proc_file_inode(path,subject,file)}}
 }
 Err(errno::ENOENT)
}

pub fn symlink(target:&str,path:&str)->Result<Inode>{
  if !path.starts_with('/')||path.as_bytes().contains(&0){return Err(errno::EINVAL)}
  if target.len()>4095{return Err(errno::ENAMETOOLONG)}
  let (uid,gid)=current_fsids();
  let ns=current_mount_ns();let _topology=topology_guard();
  let route=route_path(path,ns);
  if route.ro{return Err(errno::EROFS)}
  match route.kind{Some(MountKind::Tmpfs)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return tmpfs_add_node_owned(route.fs_id,rel,path,S_IFLNK|0o777,0,Some(target.as_bytes()),uid,gid)},Some(MountKind::Ext2)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;crate::ext2::symlink_path(rel,target)?;return lookup(path)},Some(MountKind::Ext4)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return crate::ext4::symlink_path(rel,target)},None=>{}}
  let mut m=ROOT.lock();
 if m.len>=MAX_NODES{return Err(errno::ENOSPC)}
 if m.nodes[..m.len].iter().any(|n|&n.name[..n.name_len]==path.as_bytes()){return Err(errno::EEXIST)}
 let tb=target.as_bytes();
 let frame=match crate::memory::alloc_frame(){Some(f)=>f,None=>return Err(errno::ENOMEM)};
 unsafe{crate::arch::x86_64::phys::Identity.table(frame).fill(0)}
  unsafe{core::slice::from_raw_parts_mut(phys_to_virt(frame)as*mut u8,tb.len()).copy_from_slice(tb)}
 let ino=alloc_root_ino();
 let mut name=[0u8;NAME_MAX+1]; let nl=path.len(); name[..nl].copy_from_slice(path.as_bytes());
  let now=now_realtime_ns();
   let node=Inode{ino,mode:S_IFLNK|0o777,uid,gid,size:tb.len() as u64,capacity:tb.len() as u64,data:phys_to_virt(frame)as*mut u8,rdev:0,pages:[phys_to_virt(frame),0,0,0,0,0,0,0],indirect:0,dindirect:0,npages:1,name,name_len:nl,atime_ns:now,mtime_ns:now,ctime_ns:now,nlink:1};
 let idx=m.len; m.nodes[idx]=node; m.len+=1;
 Ok(node)
}
pub fn link(old:&str,new:&str)->Result<Inode>{
  if !old.starts_with('/')||!new.starts_with('/')||new.as_bytes().contains(&0){return Err(errno::EINVAL)}
  let ns=current_mount_ns();let _topology=topology_guard();let old_route=route_path(old,ns);let new_route=route_path(new,ns);
  if old_route.ro||new_route.ro{return Err(errno::EROFS)}
  if old_route.kind!=new_route.kind||old_route.fs_id!=new_route.fs_id{return Err(errno::EXDEV)}
   match old_route.kind{Some(MountKind::Tmpfs)=>return Err(errno::EOPNOTSUPP),Some(MountKind::Ext2)=>{let orel=core::str::from_utf8(&old_route.relative[..old_route.rlen]).map_err(|_|errno::EINVAL)?;let nrel=core::str::from_utf8(&new_route.relative[..new_route.rlen]).map_err(|_|errno::EINVAL)?;crate::ext2::link_path(orel,nrel)?;return lookup(new)},Some(MountKind::Ext4)=>{let orel=core::str::from_utf8(&old_route.relative[..old_route.rlen]).map_err(|_|errno::EINVAL)?;let nrel=core::str::from_utf8(&new_route.relative[..new_route.rlen]).map_err(|_|errno::EINVAL)?;crate::ext4::link_path(orel,nrel)?;return lookup(new)},None=>{}}
 /* Linux links the target of a symlink, so resolve first (before taking
    the root lock, which lookup also needs). */
 let mut rout=[0u8;128];
 let rn=resolve_follow(b"/",old,true,&mut rout)?;
 let oldp=core::str::from_utf8(&rout[..rn]).map_err(|_|errno::EINVAL)?;
 let mut m=ROOT.lock();
 let oldnode=m.nodes[..m.len].iter().copied().find(|n|&n.name[..n.name_len]==oldp.as_bytes()).ok_or(errno::ENOENT)?;
 if m.len>=MAX_NODES{return Err(errno::ENOSPC)}
 if m.nodes[..m.len].iter().any(|n|&n.name[..n.name_len]==new.as_bytes()){return Err(errno::EEXIST)}
 let mut name=[0u8;NAME_MAX+1]; let nl=new.len(); name[..nl].copy_from_slice(new.as_bytes());
  let mut node=oldnode; node.name=name; node.name_len=nl; /* hard links share one inode number and page set */ incref_all_pages(&node);
 let idx=m.len; m.nodes[idx]=node; m.len+=1;
 Ok(node)
}

pub fn resolve(cwd:&[u8],input:&str,out:&mut [u8;128])->Result<usize>{
 if input.as_bytes().contains(&0){return Err(errno::EINVAL)}
 let mut combined=[0u8;256];let mut clen=0usize;
 if !input.starts_with('/'){
  let bl=core::cmp::min(cwd.len(),120);
  combined[..bl].copy_from_slice(&cwd[..bl]);clen=bl;
  if clen>0 && combined[clen-1]!=b'/'{combined[clen]=b'/';clen+=1;}
 }
 let il=core::cmp::min(input.len(),120);
 combined[clen..clen+il].copy_from_slice(&input.as_bytes()[..il]);clen+=il;
 let mut starts=[0usize;32];let mut ends=[0usize;32];let mut ncomp=0usize;
 let mut i=0usize;let mut inseg=false;let mut st=0usize;
 while i<=clen{
  let c=if i<clen{combined[i]}else{b'/'};
  if c==b'/'{
   if inseg && ncomp<32{starts[ncomp]=st;ends[ncomp]=i;ncomp+=1;inseg=false;}
  } else if !inseg{st=i;inseg=true;}
  i+=1;
 }
 let mut res=[(0usize,0usize);32];let mut rdepth=0usize;
 for ci in 0..ncomp{
  let seg=&combined[starts[ci]..ends[ci]];
  if seg==b"."{continue;}
  if seg==b".." {if rdepth>0{rdepth-=1;}continue;}
  if rdepth<32{res[rdepth]=(starts[ci],ends[ci]);rdepth+=1;}
 }
 out[0]=b'/';let mut len=1usize;
 for ci in 0..rdepth{
  if len>1{out[len]=b'/';len+=1;}
  let (a,b)=res[ci];let slen=b-a;
  if len+slen>=127{return Err(errno::ENAMETOOLONG)}
  out[len..len+slen].copy_from_slice(&combined[a..b]);len+=slen;
 }
 if len==0{out[0]=b'/';len=1;}
 Ok(len)
}
pub fn resolve_nofollow(cwd:&[u8],input:&str,out:&mut [u8;128])->Result<usize>{
 resolve_follow(cwd,input,false,out)
}
pub fn resolve_follow(cwd:&[u8],input:&str,follow_last:bool,out:&mut [u8;128])->Result<usize>{
 resolve_inner(cwd,input,follow_last,out,0)
}
fn resolve_inner(cwd:&[u8],input:&str,follow_last:bool,out:&mut [u8;128],depth:usize)->Result<usize>{
 if depth>40{return Err(errno::ELOOP)}
 if input.as_bytes().contains(&0){return Err(errno::EINVAL)}
 let mut outlen= if input.starts_with('/'){
  out[0]=b'/';1usize
 } else {
  let mut l=0usize;
  while l<cwd.len() && l<127 {out[l]=cwd[l];l+=1;}
  if l==0{out[0]=b'/';l=1;}
  if l>1 && out[l-1]!=b'/' && l<127 {out[l]=b'/';l+=1;}
  if l==0 {out[0]=b'/';l=1;}
  l
 };
 let bytes=input.as_bytes();
 let mut comps=[(0usize,0usize);32];
 let mut ncomp=0usize;
 let mut i=0usize; let mut start=0usize; let mut inseg=false;
 while i<=bytes.len(){
  let c=if i<bytes.len(){bytes[i]}else{b'/'};
  if c==b'/'{
   if inseg && ncomp<32 {comps[ncomp]=(start,i);ncomp+=1;inseg=false;}
  } else if !inseg {start=i;inseg=true;}
  i+=1;
 }
 for ci in 0..ncomp{
  let (a,b)=comps[ci];
  let comp=&bytes[a..b];
  if comp==b"." {continue;}
  if comp==b".." {
   if outlen>1{
    if out[outlen-1]==b'/' {outlen-=1;}
    while outlen>1 && out[outlen-1]!=b'/' {outlen-=1;}
    if outlen==0 {out[0]=b'/';outlen=1;}
   }
   continue;
  }
  if outlen>1 && out[outlen-1]!=b'/' && outlen<127 {out[outlen]=b'/';outlen+=1;}
  if outlen==1 && out[0]==b'/' {
   if outlen+comp.len()>127 {return Err(errno::ENAMETOOLONG)}
   out[1..1+comp.len()].copy_from_slice(comp); outlen=1+comp.len();
  } else {
   if outlen>0 && out[outlen-1]!=b'/' && outlen<127 {out[outlen]=b'/';outlen+=1;}
   if outlen+comp.len()>127 {return Err(errno::ENAMETOOLONG)}
   out[outlen..outlen+comp.len()].copy_from_slice(comp); outlen+=comp.len();
  }
  let is_last=ci==ncomp-1;
  let should_follow=if is_last {follow_last} else {true};
  if should_follow{
   let pathstr=core::str::from_utf8(&out[..outlen]).map_err(|_|errno::EINVAL)?;
   if let Ok(inode)=lookup(pathstr){
   if inode.mode & 0o170000 == S_IFLNK {
    let mut target=[0u8;128];
    let tlen=match readlink_content(&inode,&mut target){Ok(v)=>v,Err(_)=>break};
     let tstr=core::str::from_utf8(&target[..tlen]).map_err(|_|errno::EINVAL)?;
     if tstr.starts_with('/'){
      /* An absolute link target is resolved from the root, not from the
         directory that holds the link. */
      let mut tmp=[0u8;128];
      let newlen=resolve_inner(b"/",tstr,true,&mut tmp,depth+1)?;
      out[..newlen].copy_from_slice(&tmp[..newlen]);
      outlen=newlen;
      continue;
     }
     if outlen>1{
      if out[outlen-1]==b'/' {outlen-=1;}
      while outlen>1 && out[outlen-1]!=b'/' {outlen-=1;}
      if outlen==0 {out[0]=b'/';outlen=1;}
     }
     if outlen==0 {out[0]=b'/';outlen=1;}
     let parent_len=outlen;
     let mut tmp=[0u8;128];
     let newlen=resolve_inner(&out[..parent_len],tstr,true,&mut tmp,depth+1)?;
     out[..newlen].copy_from_slice(&tmp[..newlen]);
     outlen=newlen;
    }
   }
  }
 }
 if outlen==0 {out[0]=b'/';outlen=1;}
 Ok(outlen)
}

pub fn lookup(path:&str)->Result<Inode>{lookup_in_namespace(path,current_mount_ns())}
pub fn is_ext4_path_in_namespace(path:&str,ns:u64)->bool{matches!(route_path(path,ns).kind,Some(MountKind::Ext4))}
pub fn readdir_from_ino(ino:u64,start:u64,cb:impl FnMut(u64,u32,&str,u64)->bool)->Result<(usize,u64)>{
 if crate::ext4::is_ext4_ino(ino){return crate::ext4::readdir_from_inum((ino-crate::ext4::INO_BASE)as u32,start,cb)}
 let node=inode_by_ino(ino).ok_or(errno::ENOENT)?;let path=core::str::from_utf8(&node.name[..node.name_len]).map_err(|_|errno::EINVAL)?;readdir_from(path,start,cb)
}
/* Reads a symlink body: ext2 inodes keep fast targets in the inode area
   and longer ones in data blocks, while memory inodes carry a pointer. */
pub fn readlink_content(node:&Inode,out:&mut[u8])->Result<usize>{
 if node.mode&0o170000!=S_IFLNK{return Err(errno::EINVAL)}
 let n=node.size as usize;
 if n>out.len(){return Err(errno::ENAMETOOLONG)}
 if n==0{return Ok(0)}
 if node.data.is_null()&&crate::ext2::ready()&&is_ext2_ino(node.ino)&&tmpfs_fs_id(node.ino).is_none(){
  return crate::ext2::readlink_into(node.rdev as u32,out);
 }
 if node.data.is_null()&&crate::ext4::probe()&&crate::ext4::is_ext4_ino(node.ino)&&tmpfs_fs_id(node.ino).is_none(){
  return crate::ext4::readlink_into(node.rdev as u32,out);
 }
 out[..n].copy_from_slice(unsafe{core::slice::from_raw_parts(node.data,n)});
 Ok(n)
}
pub fn lookup_in_namespace(path:&str,ns:u64)->Result<Inode>{
   if !path.starts_with('/')||path.as_bytes().contains(&0){return Err(errno::ENOENT)}
   let path_generation=PATH_CACHE_GENERATION.load(Ordering::Acquire);
   let route=route_path(path,ns);
   if matches!(route.kind,Some(MountKind::Ext2|MountKind::Ext4)){
    if let Some(node)=path_cache_get(path,ns,path_generation){crate::slop_stats::path_cache_hit();return Ok(node)}
   }
   match route.kind{
    Some(MountKind::Tmpfs)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return tmpfs_lookup(route.fs_id,rel,path)},
    Some(MountKind::Ext2)=>{crate::slop_stats::path_cache_miss();let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;let node=visible_inode(crate::ext2::lookup(rel)?,path)?;path_cache_put(path,ns,path_generation,node);return Ok(node)},
    Some(MountKind::Ext4)=>{crate::slop_stats::path_cache_miss();let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;let node=visible_inode(crate::ext4::lookup(rel)?,path)?;path_cache_put(path,ns,path_generation,node);return Ok(node)},
   None=>{}
  }
    if path=="/"{let mut name=[0u8;NAME_MAX+1];name[0]=b'/';return Ok(Inode{ino:1,mode:S_IFDIR|0o755,uid:0,gid:0,size:0,capacity:0,data:core::ptr::null_mut(),rdev:0,pages:[0;8],indirect:0,dindirect:0,npages:0,name,name_len:1,atime_ns:0,mtime_ns:0,ctime_ns:0,nlink:2})}
 if path=="/proc"||path.starts_with("/proc/"){
  return proc_lookup(path)
 }
 if path=="/sys"||path=="/sys/class"||path=="/sys/class/net"||path=="/sys/block"||path=="/sys/devices"||path.starts_with("/sys/devices/")||path=="/sys/kernel"||path=="/sys/fs"||is_sys_file(path){
  return sys_lookup(path)
 }
 if path=="/mnt"{
    let mut name=[0u8;NAME_MAX+1]; name[..4].copy_from_slice(b"/mnt"); return Ok(Inode{ino:0xb000,mode:S_IFDIR|0o755,uid:0,gid:0,size:0,capacity:0,data:core::ptr::null_mut(),rdev:0,pages:[0;8],indirect:0,dindirect:0,npages:0,name,name_len:4,atime_ns:0,mtime_ns:0,ctime_ns:0,nlink:2})
 }
  let m=ROOT.lock();
 if !m.mounted{return Err(errno::ENOENT)}
 m.nodes[..m.len].iter().copied().find(|n|&n.name[..n.name_len]==path.as_bytes()).ok_or(errno::ENOENT)
}
pub fn read_off(inode:Inode,off:u64,dst:&mut[u8])->Result<usize>{
 if is_proc_file_inode(inode.ino)||is_sys_file_inode(inode.ino){ if off>=inode.size{return Ok(0)}; let n=core::cmp::min(dst.len(),(inode.size-off)as usize); dst[..n].copy_from_slice(unsafe{core::slice::from_raw_parts(inode.data.add(off as usize),n)}); return Ok(n) }
 if inode.rdev>0 && inode.mode&0o020000==0 && inode.mode&0o060000==0 && inode.npages==0 {
  if crate::ext4::is_ext4_ino(inode.ino){return crate::ext4::read(inode.rdev as u32,off,dst)}
  return crate::ext2::read(inode.rdev as u32,off,dst)
 }
 if let Some(fs_id)=tmpfs_fs_id(inode.ino){let registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get(fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;let node=store.nodes[..store.len].iter().find(|n|n.ino==inode.ino).ok_or(errno::ENOENT)?;return read_inode_data(node,off,dst)}
 let m=ROOT.lock();
 let node=m.nodes[..m.len].iter().find(|n|n.ino==inode.ino).ok_or(errno::ENOENT)?;
 read_inode_data(node,off,dst)
}
/* Looks an inode up by number; the virtual-memory ledger stores numbers so
   that a process stays small. */
pub fn inode_by_ino(ino:u64)->Option<Inode>{
  if let Some(fs_id)=tmpfs_fs_id(ino){let registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get(fs_id).filter(|s|s.used)?;let node=store.nodes[..store.len].iter().find(|n|n.ino==ino)?;let mut node=*node;if !store.linked[store.nodes[..store.len].iter().position(|n|n.ino==ino)?]{node.nlink=0;}return Some(node)}
  /* On-disk files have no resident node: re-read the inode by number so that
     file-backed page faults (dlopen/mmap on ext2/ext4) see file contents. */
  if is_ext2_ino(ino){return crate::ext2::stat_ino((ino-0x100000) as u32);}
  if crate::ext4::is_ext4_ino(ino){return crate::ext4::stat_ino((ino-0x200000) as u32);}
  let m=ROOT.lock();
  let node=m.nodes[..m.len].iter().find(|n|n.ino==ino)?;
   Some(*node)
  }
pub fn inode_is_memfd_shared(ino:u64)->bool{
 let m=ROOT.lock();
 match m.nodes[..m.len].iter().find(|n|n.ino==ino){
  Some(n)=>n.name_len>7&&n.name[..7]==*b"/memfd:",
  None=>false,
 }
}
/* Memfd inode lifetime: one reference per open file description plus one
   per live VMA that maps the inode. The inode (and its pages) is removed only
   when the last reference is dropped, so closing a memfd while it is still
   mapped keeps its backing pages alive while munmapping the last VMA after
   the fd is closed releases it. */
#[derive(Clone,Copy)]
struct MemfdRef{used:bool,ino:u64,refs:u32,seals:u32}
const EMPTY_MEMFD_REF:MemfdRef=MemfdRef{used:false,ino:0,refs:0,seals:0};
const MAX_MEMFD_REFS:usize=1024;
static MEMFD_REFS:SpinLock<[MemfdRef;MAX_MEMFD_REFS]>=SpinLock::new([EMPTY_MEMFD_REF;MAX_MEMFD_REFS]);
pub fn memfd_is_tracked(ino:u64)->bool{
 let t=MEMFD_REFS.lock();
 t.iter().any(|e|e.used&&e.ino==ino)
}
pub fn memfd_ref_get(ino:u64){
 let mut t=MEMFD_REFS.lock();
 if let Some(e)=t.iter_mut().find(|e|e.used&&e.ino==ino){e.refs=e.refs.saturating_add(1);return;}
 if let Some(e)=t.iter_mut().find(|e|!e.used){*e=MemfdRef{used:true,ino,refs:1,seals:0};return;}
 crate::println!("memfd ref table full ino={:#x}",ino);
}
pub fn memfd_seals_get(ino:u64)->Option<u32>{
 let t=MEMFD_REFS.lock();t.iter().find(|e|e.used&&e.ino==ino).map(|e|e.seals)
}
pub fn memfd_seals_add(ino:u64,add:u32)->Result<()>{
 if add&!0x1f!=0{return Err(crate::errno::EINVAL)}
 let mut t=MEMFD_REFS.lock();
 let e=t.iter_mut().find(|e|e.used&&e.ino==ino).ok_or(crate::errno::EINVAL)?;
 if e.seals&1!=0{return Err(crate::errno::EPERM)}
 e.seals|=add;Ok(())
}
pub fn memfd_ref_put(ino:u64){
 let free={let mut t=MEMFD_REFS.lock();
  match t.iter().position(|e|e.used&&e.ino==ino){
   Some(i)=>{if t[i].refs>1{t[i].refs-=1;false}else{t[i]=EMPTY_MEMFD_REF;true}},
   None=>false,
  }
 };
 if free{let _=free_memfd_inode_now(ino);}
}
fn free_memfd_inode_now(ino:u64)->bool{
 let mut m=ROOT.lock();
 let idx=match m.nodes[..m.len].iter().position(|n|n.ino==ino){Some(i)=>i,None=>return false};
 if m.nodes[idx].name_len<=7||m.nodes[idx].name[..7]!=*b"/memfd:"{return false}
 let mut n=m.nodes[idx];
 free_all_pages(&mut n);
 for i in idx..m.len-1{m.nodes[i]=m.nodes[i+1];}
 m.len-=1;
 true
}
/* Legacy helper for callers that only know the inode; drops one reference. */
pub fn free_memfd_anonymous(ino:u64)->bool{memfd_ref_put(ino);true}
pub fn memfd_shared_frame(ino:u64,pi:usize)->Option<u64>{
 let mut m=ROOT.lock();
 let idx=m.nodes[..m.len].iter().position(|n|n.ino==ino)?;
 if m.nodes[idx].name_len<=7||m.nodes[idx].name[..7]!=*b"/memfd:"{return None}
 let mut node=m.nodes[idx];
 if (pi as u64)*4096>=node.size{return None}
 let virt=ensure_page_of(&mut node,pi).ok()?;
 m.nodes[idx]=node;
 let base=crate::arch::x86_64::phys::PHYS_BASE;
 let kimage=crate::arch::x86_64::phys::KIMAGE_BASE;
 if virt<base||virt>=kimage||virt&4095!=0{return None}
 let pa=virt-base;
 crate::memory::refcount_inc(pa);
 Some(pa)
}
pub fn root_nlink(ino:u64)->u32{let m=ROOT.lock();m.nodes[..m.len].iter().find(|n|n.ino==ino).map(|n|n.nlink).unwrap_or(1)}
fn sync_root_aliases(m:&mut Mount,ino:u64,updated:Inode){
 for n in &mut m.nodes[..m.len]{if n.ino==ino{let name=n.name;let name_len=n.name_len;*n=updated;n.name=name;n.name_len=name_len;}}
}

pub fn set_inode_times(ino:u64,atime:Option<i64>,mtime:Option<i64>)->Result<()>{
 if atime.is_none()&&mtime.is_none(){return Ok(())}
 if is_ext2_ino(ino){return crate::ext2::set_times((ino-0x100000)as u32,atime,mtime)}
 if crate::ext4::is_ext4_ino(ino){return crate::ext4::set_times((ino-0x200000)as u32,atime,mtime)}
 if let Some(fs_id)=tmpfs_fs_id(ino){
  let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;
   let now=now_realtime_ns();
  let mut found=false;
  for node in store.nodes[..store.len].iter_mut().filter(|n|n.ino==ino){if let Some(v)=atime{node.atime_ns=v}if let Some(v)=mtime{node.mtime_ns=v}node.ctime_ns=now;found=true;}
  return if found{Ok(())}else{Err(errno::ENOENT)}
 }
 let mut m=ROOT.lock();let node=m.nodes[..m.len].iter().find(|n|n.ino==ino).copied().ok_or(errno::ENOENT)?;
 if node.data!=core::ptr::null_mut()&&in_initramfs(node.data as u64){return Err(errno::EROFS)}
   let mut updated=node;if let Some(v)=atime{updated.atime_ns=v}if let Some(v)=mtime{updated.mtime_ns=v}updated.ctime_ns=now_realtime_ns();
 sync_root_aliases(&mut m,ino,updated);Ok(())
}

pub fn set_inode_times_from(inode:Inode,atime:Option<i64>,mtime:Option<i64>)->Result<()>{
 if inode.name_len>0{
  let path=core::str::from_utf8(&inode.name[..inode.name_len]).map_err(|_|errno::EINVAL)?;
  if route_path(path,current_mount_ns()).ro{return Err(errno::EROFS)}
 }
 set_inode_times(inode.ino,atime,mtime)
}
pub fn set_times_path(path:&str,atime:Option<i64>,mtime:Option<i64>)->Result<()>{
 let ns=current_mount_ns();let _topology=topology_guard();
 let route=route_path(path,ns);if route.ro{return Err(errno::EROFS)}
 if let Some(MountKind::Ext4)=route.kind{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;let _mutation=crate::ext4::mutation_guard();let ino=crate::ext4::lookup(rel)?.rdev;return crate::ext4::set_times_locked(ino as u32,atime,mtime)}
 let node=lookup_in_namespace(path,ns)?;set_inode_times(node.ino,atime,mtime)
}
/* Current live size for an inode; Inode values held by open files are
   snapshots whose size field goes stale after another description writes. */
pub fn inode_size(ino:u64)->Option<u64>{
 if is_ext2_ino(ino){return crate::ext2::file_size((ino-0x100000) as u32)}
 if crate::ext4::is_ext4_ino(ino){return crate::ext4::file_size((ino-0x200000) as u32)}
 if let Some(fs_id)=tmpfs_fs_id(ino){let registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get(fs_id).filter(|s|s.used)?;let node=store.nodes[..store.len].iter().find(|n|n.ino==ino)?;return Some(node.size)}
 let m=ROOT.lock();
 let node=m.nodes[..m.len].iter().find(|n|n.ino==ino)?;
 Some(node.size)
}
pub fn write_off(inode:Inode,off:u64,src:&[u8])->Result<usize>{
 if is_proc_file_inode(inode.ino){
  let nm=&inode.name[..inode.name_len];
  if nm.ends_with(b"/comm"){return Ok(src.len())}
  return Err(errno::EROFS)
 }
 if is_sys_file_inode(inode.ino){return Err(errno::EROFS)}
 if is_ext2_inode(&inode){return crate::ext2::write_file(inode.rdev as u32,off,src)}
  if crate::ext4::is_ext4_ino(inode.ino){return crate::ext4::write_file(inode.rdev as u32,off,src)}
 if let Some(fs_id)=tmpfs_fs_id(inode.ino){let mut registry=MOUNT_REGISTRY.lock();let store=registry.tmpfs.get_mut(fs_id).filter(|s|s.used).ok_or(errno::ENOENT)?;let node=store.nodes[..store.len].iter_mut().find(|n|n.ino==inode.ino).ok_or(errno::ENOENT)?;let wrote=tmpfs_write_inode(node,off,src)?;drop(registry);if wrote>0{if let Ok(path)=core::str::from_utf8(&inode.name[..inode.name_len]){crate::inotify::notify(path,crate::inotify::IN_MODIFY)}}return Ok(wrote)}
  let mut m=ROOT.lock();
  let idx=m.nodes[..m.len].iter().position(|&n|n.ino==inode.ino).ok_or(errno::ENOENT)?;
  let ino=m.nodes[idx].ino;
 let node=&mut m.nodes[idx];
 /* Files carried in the initramfs image live in the kernel image itself and
    stay read-only, exactly like a real initramfs root. */
 if node.data!=core::ptr::null_mut()&&in_initramfs(node.data as u64){return Err(errno::EROFS)}
  if node.npages==0&&!node.data.is_null() { node.pages[0]=node.data as u64; node.npages=1; node.capacity=node.capacity.max(4096); }
  let end=off.checked_add(src.len() as u64).ok_or(errno::EINVAL)?;
  if end>MAX_FILE_SIZE{return Err(errno::EFBIG)}
  let needed=((end as usize+4095)/4096).max(1);
  while (node.npages as usize) < needed {
   let pi=node.npages as usize;
   ensure_page_of(node,pi)?;
  }
  let mut done=0usize;
  while done<src.len(){
   let poff=off as usize+done;
   let pi=poff/4096; let po=poff%4096;
   let frame=match page_frame_of(node,pi){Some(f)=>f,None=>return Err(errno::ENOSPC)};
   let n=core::cmp::min(src.len()-done,4096-po);
   unsafe{core::slice::from_raw_parts_mut((frame as *mut u8).add(po),n).copy_from_slice(&src[done..done+n])};
   done+=n;
  }
    if end>node.size{node.size=end;}
    let now=now_realtime_ns();node.mtime_ns=now;node.ctime_ns=now;
    let updated=*node;
    let mut path=[0u8;128];let path_len=node.name_len;path[..path_len].copy_from_slice(&node.name[..path_len]);
    sync_root_aliases(&mut m,ino,updated);drop(m);
  if !src.is_empty(){if let Ok(path)=core::str::from_utf8(&path[..path_len]){crate::inotify::notify(path,crate::inotify::IN_MODIFY)}}
  Ok(src.len())
}

pub fn mknod(path:&str,mode:u32,rdev:u64)->Result<Inode>{
   if !path.starts_with('/')||path.as_bytes().contains(&0){return Err(errno::EINVAL)}
   let (uid,gid)=current_fsids();
   let ns=current_mount_ns();let _topology=topology_guard();
   let route=route_path(path,ns);
  if route.ro{return Err(errno::EROFS)}
  match route.kind{Some(MountKind::Tmpfs)=>{let rel=core::str::from_utf8(&route.relative[..route.rlen]).map_err(|_|errno::EINVAL)?;return tmpfs_add_node_owned(route.fs_id,rel,path,mode,rdev,None,uid,gid)},Some(MountKind::Ext2)=>return Err(errno::EROFS),Some(MountKind::Ext4)=>return Err(errno::EROFS),None=>{}}
  let mut m=ROOT.lock();
 if m.len>=MAX_NODES{return Err(errno::ENOSPC)}
 if m.nodes[..m.len].iter().any(|n|&n.name[..n.name_len]==path.as_bytes()){return Err(errno::EEXIST)}
 let nl=path.len();
 if nl>NAME_MAX{return Err(errno::ENAMETOOLONG)}
 let ino=alloc_root_ino();
 let mut name=[0u8;NAME_MAX+1];name[..nl].copy_from_slice(path.as_bytes());
   let now=now_realtime_ns();
   let node=Inode{ino,mode,uid,gid,size:0,capacity:0,data:core::ptr::null_mut(),rdev,pages:[0;8],indirect:0,dindirect:0,npages:0,name,name_len:nl,atime_ns:now,mtime_ns:now,ctime_ns:now,nlink:1};
 let idx=m.len; m.nodes[idx]=node; m.len+=1;
 Ok(node)
}

fn is_sys_file(path:&str)->bool{
 matches!(path,"/sys/kernel/hostname"|"/sys/kernel/osrelease"|"/sys/class/net/eth0/address"|"/sys/class/net/eth0/operstate"|"/sys/block/vda/size"|"/sys/block/vda/dev"|"/sys/devices/system/cpu/online"|"/sys/devices/system/cpu/possible"|"/sys/devices/system/cpu/present"|"/sys/devices/system/cpu/offline")
}
fn sys_fill(path:&str)->usize{
  let pbuf=proc_buf_ptr();unsafe{core::ptr::write_bytes(pbuf,0,PROC_BUF_SIZE)}
 let mut off=0usize;
 let buf=unsafe{core::slice::from_raw_parts_mut(pbuf,PROC_BUF_SIZE)};
 match path{
  "/sys/kernel/hostname"=>{append(buf,&mut off,b"slop\n");},
  "/sys/kernel/osrelease"=>{append(buf,&mut off,b"6.6.0-slop\n");},
  "/sys/class/net/eth0/address"=>{append(buf,&mut off,b"52:54:00:12:34:56\n");},
  "/sys/class/net/eth0/operstate"=>{append(buf,&mut off,b"up\n");},
  "/sys/block/vda/size"=>{append(buf,&mut off,b"2097152\n");},
  "/sys/block/vda/dev"=>{append(buf,&mut off,b"254:0\n");},
  "/sys/devices/system/cpu/online"=>{append(buf,&mut off,b"0\n");},
  "/sys/devices/system/cpu/possible"=>{append(buf,&mut off,b"0-63\n");},
  "/sys/devices/system/cpu/present"=>{append(buf,&mut off,b"0\n");},
  "/sys/devices/system/cpu/offline"=>{append(buf,&mut off,b"1-63\n");},
  _=>{},
 }
 off
}
fn sys_lookup(path:&str)->Result<Inode>{
 if path=="/sys"||path=="/sys/class"||path=="/sys/class/net"||path=="/sys/block"||path=="/sys/devices"||path=="/sys/devices/system"||path=="/sys/devices/system/cpu"||path=="/sys/kernel"||path=="/sys/fs"{
  let mut name=[0u8;NAME_MAX+1]; let b=path.as_bytes(); name[..b.len()].copy_from_slice(b);
    return Ok(Inode{ino:0xa000+path.len() as u64,mode:S_IFDIR|0o555,uid:0,gid:0,name,name_len:b.len(),indirect:0,dindirect:0,size:0,capacity:0,data:core::ptr::null_mut(),rdev:0,pages:[0;8],npages:0,atime_ns:0,mtime_ns:0,ctime_ns:0,nlink:1})
 }
 if path=="/sys/class/net/eth0"||path=="/sys/block/vda"{
  let mut name=[0u8;NAME_MAX+1]; let b=path.as_bytes(); name[..b.len()].copy_from_slice(b);
    return Ok(Inode{ino:0xa200+path.len() as u64,mode:S_IFDIR|0o555,uid:0,gid:0,name,name_len:b.len(),indirect:0,dindirect:0,size:0,capacity:0,data:core::ptr::null_mut(),rdev:0,pages:[0;8],npages:0,atime_ns:0,mtime_ns:0,ctime_ns:0,nlink:1})
 }
 if is_sys_file(path){
  let size=sys_fill(path);
  let mut name=[0u8;NAME_MAX+1]; let b=path.as_bytes(); name[..b.len()].copy_from_slice(b);
  let ino=0xa100+path.len() as u64;
    return Ok(Inode{ino,mode:S_IFREG|0o444,uid:0,gid:0,name,name_len:b.len(),indirect:0,dindirect:0,size:size as u64,capacity:PROC_BUF_SIZE as u64,data:proc_buf_ptr(),rdev:0,pages:[0;8],npages:0,atime_ns:0,mtime_ns:0,ctime_ns:0,nlink:1})
 }
 Err(errno::ENOENT)
}

fn proc_file_inode(path:&str,subject:ProcSubject,file:&str)->Result<Inode>{
 let size=proc_fill(subject,file);
 let mut name=[0u8;NAME_MAX+1]; let b=path.as_bytes(); let n=core::cmp::min(b.len(),NAME_MAX); name[..n].copy_from_slice(&b[..n]);
 let ino=0x90000 + ((path.len() as u64)&0xfff);
   Ok(Inode{ino,mode:S_IFREG|0o444,uid:0,gid:0,name,name_len:n,indirect:0,dindirect:0,size:size as u64,capacity:PROC_BUF_SIZE as u64,data:proc_buf_ptr(),rdev:0,pages:[0;8],npages:0,atime_ns:0,mtime_ns:0,ctime_ns:0,nlink:1})
}

fn proc_symlink(path:&str,target:&[u8])->Result<Inode>{
 let frame=match crate::memory::alloc_frame(){Some(f)=>f,None=>return Err(errno::ENOMEM)};
 unsafe{crate::arch::x86_64::phys::Identity.table(frame).fill(0)}
 if target.len()>4095{return Err(errno::ENAMETOOLONG)}
 unsafe{core::slice::from_raw_parts_mut(phys_to_virt(frame)as*mut u8,target.len()).copy_from_slice(target)}
 let mut name=[0u8;NAME_MAX+1]; let b=path.as_bytes(); name[..b.len()].copy_from_slice(b);
 let ino=0x93000 + path.len() as u64;
   Ok(Inode{ino,mode:S_IFLNK|0o777,uid:0,gid:0,name,name_len:b.len(),indirect:0,dindirect:0,size:target.len() as u64,capacity:target.len() as u64,data:phys_to_virt(frame)as*mut u8,rdev:0,pages:[phys_to_virt(frame),0,0,0,0,0,0,0],npages:1,atime_ns:0,mtime_ns:0,ctime_ns:0,nlink:1})
}
