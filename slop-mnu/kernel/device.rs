//! Minimal character device registry and default /dev nodes.
use crate::errno;
pub const NULL_MAJOR:u32=1; pub const NULL_MINOR:u32=3;
pub const ZERO_MAJOR:u32=1; pub const ZERO_MINOR:u32=5;
pub const FULL_MAJOR:u32=1; pub const FULL_MINOR:u32=7;
pub const RANDOM_MAJOR:u32=1; pub const RANDOM_MINOR:u32=8;
pub const URANDOM_MAJOR:u32=1; pub const URANDOM_MINOR:u32=9;
pub const TTY_MAJOR:u32=5; pub const TTY_MINOR:u32=0;
pub const CONSOLE_MAJOR:u32=5; pub const CONSOLE_MINOR:u32=1;
pub const INPUT_MAJOR:u32=13; pub const INPUT_MINOR_BASE:u32=64;
pub const PTMX_MAJOR:u32=5; pub const PTMX_MINOR:u32=2;
pub const PTS_MAJOR:u32=136;
pub const MAX_PTYS:usize=16;

/* Poll readiness for character devices. evdev does on-demand acquisition
   (submit if idle + bounded wait) so poll/epoll wake promptly on input
   without a background thread; other devices keep existing behavior. */
pub fn poll_readable(major: u32, minor: u32) -> bool {
    match (major, minor) {
        (TTY_MAJOR, TTY_MINOR) => crate::pty::dev_tty_poll_readable(),
        (CONSOLE_MAJOR, CONSOLE_MINOR) => true,
        (INPUT_MAJOR, m) if m >= INPUT_MINOR_BASE && m < INPUT_MINOR_BASE + 16 => {
            crate::driver::xhci::evdev_poll_once((m - INPUT_MINOR_BASE) as usize)
        },
        _ => false,
    }
}

pub fn read(major:u32,minor:u32,dst:&mut[u8],nonblock:bool)->Result<usize,i64>{
 match (major,minor){
  (TTY_MAJOR,TTY_MINOR)=>crate::pty::dev_tty_read(dst,nonblock),
  (NULL_MAJOR,NULL_MINOR)=>Ok(0),
  (ZERO_MAJOR,ZERO_MINOR)=>{for b in dst.iter_mut(){*b=0;}Ok(dst.len())},
  (FULL_MAJOR,FULL_MINOR)=>Err(errno::ENOSPC),
  (RANDOM_MAJOR,RANDOM_MINOR)|(URANDOM_MAJOR,URANDOM_MINOR)=>{crate::time::fill_random(dst);Ok(dst.len())},
  (TTY_MAJOR,TTY_MINOR)|(CONSOLE_MAJOR,CONSOLE_MINOR)=>Ok(0),
  (INPUT_MAJOR,m) if m>=INPUT_MINOR_BASE&&m<INPUT_MINOR_BASE+16=>crate::driver::xhci::evdev_read((m-INPUT_MINOR_BASE) as usize,dst,nonblock),
  _=>Err(errno::ENODEV),
 }
}
pub fn write(major:u32,minor:u32,src:&[u8])->Result<usize,i64>{
 match (major,minor){
  (TTY_MAJOR,TTY_MINOR)=>crate::pty::dev_tty_write(src, false),
  (NULL_MAJOR,NULL_MINOR)=>Ok(src.len()),
  (ZERO_MAJOR,ZERO_MINOR)|(RANDOM_MAJOR,RANDOM_MINOR)|(URANDOM_MAJOR,URANDOM_MINOR)=>Ok(src.len()),
  (FULL_MAJOR,FULL_MINOR)=>Err(errno::ENOSPC),
  (TTY_MAJOR,TTY_MINOR)|(CONSOLE_MAJOR,CONSOLE_MINOR)=>{crate::console::write_bytes(src);Ok(src.len())},
  _=>Err(errno::ENODEV),
 }
}
pub fn ioctl(major:u32,minor:u32,cmd:u64,arg:u64)->i64{
 match (major,minor){
  (254,_)=>{
   match cmd{
    0x80081272=>{ // BLKGETSIZE64
     if arg==0{return errno::neg(errno::EFAULT)}
     let size=crate::driver::blk::capacity().saturating_mul(512);
     if let Err(e)=crate::usercopy::copy_to_user(arg as usize,&size.to_ne_bytes()){return errno::neg(e)}
     0
    }
    0x00001268|0x00001260=>{ // BLKSSZGET / BLKBSZGET
     if arg==0{return errno::neg(errno::EFAULT)}
     let v=512i32;
     if let Err(e)=crate::usercopy::copy_to_user(arg as usize,&v.to_ne_bytes()){return errno::neg(e)}
     0
    }
    _=>0,
   }
  }
  (TTY_MAJOR,TTY_MINOR)=>{
   return crate::pty::dev_tty_ioctl(cmd,arg);
  }
  (CONSOLE_MAJOR,_)=>{
   match cmd{
    0x5401=>{if arg!=0{let zeros=[0u8;36];let _=crate::usercopy::copy_to_user(arg as usize,&zeros);}0}
    0x5413=>{if arg!=0{let zeros=[0u8;8];let _=crate::usercopy::copy_to_user(arg as usize,&zeros);}0}
    _=>0,
   }
  }
  (INPUT_MAJOR,m) if m>=INPUT_MINOR_BASE&&m<INPUT_MINOR_BASE+16=>crate::driver::xhci::evdev_ioctl((m-INPUT_MINOR_BASE) as usize,cmd,arg),
  _=>0,
 }
}
pub fn init_devtmpfs(){
 let _=crate::vfs::mkdir("/dev",0o755);
 let _=crate::vfs::mkdir("/dev/input",0o755);
 let _=crate::vfs::mkdir("/dev/dri",0o755);
 let _=crate::vfs::mkdir("/dev/pts",0o755);
 let _=crate::vfs::mknod("/dev/dri/card0",0o020000|0o666,((crate::drm::DRM_MAJOR as u64)<<8)|0);
  let _=crate::vfs::mknod("/dev/ptmx",0o020000|0o666,((PTMX_MAJOR as u64)<<8)|(PTMX_MINOR as u64));
  for i in 0..MAX_PTYS as u64{
   let mut path=[0u8;16];
   let base=b"/dev/pts/";
   path[..base.len()].copy_from_slice(base);
   let mut len=base.len();
   if i>=10{path[len]=b'0'+((i/10) as u8);len+=1;}
   path[len]=b'0'+((i%10) as u8);len+=1;
   let dev=((PTS_MAJOR as u64)<<8)|i;
   if let Ok(p)=core::str::from_utf8(&path[..len]){let _=crate::vfs::mknod(p,0o020000|0o620,dev);}
  }
 let nodes=[
  ("/dev/null",0o20666,NULL_MAJOR,NULL_MINOR),
  ("/dev/zero",0o20666,ZERO_MAJOR,ZERO_MINOR),
  ("/dev/full",0o20666,FULL_MAJOR,FULL_MINOR),
  ("/dev/random",0o20666,RANDOM_MAJOR,RANDOM_MINOR),
  ("/dev/urandom",0o20666,URANDOM_MAJOR,URANDOM_MINOR),
  ("/dev/tty",0o20666,TTY_MAJOR,TTY_MINOR),
  ("/dev/console",0o20666,CONSOLE_MAJOR,CONSOLE_MINOR),
 ];
 for (p,mode,maj,min) in nodes{
  let dev=((maj as u64)<<8)|(min as u64);
  let _=crate::vfs::mknod(p,0o020000|mode,dev);
 }
 /* evdev nodes exist from boot; open yields ENODEV until a HID device
    claims the index (xHCI enumeration may run before or after devtmpfs). */
 for i in 0..4u64 {
  let mut path=[0u8;20];
  let base=b"/dev/input/event";
  path[..base.len()].copy_from_slice(base);
  path[base.len()]=b'0'+i as u8;
  let plen=base.len()+1;
  if let Ok(pstr)=core::str::from_utf8(&path[..plen]) {
   let dev=((INPUT_MAJOR as u64)<<8)|(INPUT_MINOR_BASE as u64+i);
   let _=crate::vfs::mknod(pstr,0o020000|0o666,dev);
  }
 }
 if crate::driver::virtio_blk::ready(){let _=crate::vfs::mknod("/dev/vda",0o060660,(254u64<<8)|0);}
 if crate::driver::nvme::ready(){let _=crate::vfs::mknod("/dev/nvme0n1",0o060660,(259u64<<8)|0);}
 if crate::driver::ahci::ready(){let _=crate::vfs::mknod("/dev/sda",0o060660,(8u64<<8)|0);}
 if crate::driver::ivshmem::ready(){let _=crate::vfs::mknod("/dev/ivshmem0",0o060660,(60u64<<8)|0);}
}

pub fn blk_read(major:u32,minor:u32,off:u64,dst:&mut[u8])->Result<usize,i64>{
 if major==crate::driver::ivshmem::IVSHMEM_MAJOR&&minor==0{
  return crate::driver::ivshmem::read_at(off,dst);
 }
 let _=(major,minor);
 if !crate::driver::blk::ready(){return Err(errno::ENODEV)}
 let cap=crate::driver::blk::capacity()*512;
 if off>=cap{return Ok(0)}
 let mut done=0usize;
 let mut sector=off/512;
 let mut pos=off%512;
 while done<dst.len() && off as usize+done < cap as usize{
  let mut buf=[0u8;512];
  let avail=512-pos as usize;
  let n=core::cmp::min(avail,dst.len()-done);
  dst[done..done+n].copy_from_slice(&buf[pos as usize..pos as usize+n]);
  done+=n; pos=0; sector+=1;
 }
 Ok(done)
}
pub fn blk_write(major:u32,minor:u32,off:u64,src:&[u8])->Result<usize,i64>{
 if major==crate::driver::ivshmem::IVSHMEM_MAJOR&&minor==0{
  return crate::driver::ivshmem::write_at(off,src);
 }
 let _=(major,minor);
 if !crate::driver::blk::ready(){return Err(errno::ENODEV)}
 let cap=crate::driver::blk::capacity()*512;
 if off as usize+src.len() > cap as usize{return Err(errno::ENOSPC)}
 let mut done=0usize;
 let mut sector=off/512;
 let mut pos=off%512;
 while done<src.len(){
  // read-modify-write if partial
  let mut buf=[0u8;512];
  if pos!=0 || src.len()-done <512 {
   if crate::driver::blk::read_sector(sector,&mut buf).is_err(){return if done==0{Err(errno::EIO)}else{Ok(done)}}
  }
  let n=core::cmp::min(512-pos as usize,src.len()-done);
  buf[pos as usize..pos as usize+n].copy_from_slice(&src[done..done+n]);
  if crate::driver::blk::write_sector(sector,&buf).is_err(){return if done==0{Err(errno::EIO)}else{Ok(done)}}
  done+=n; pos=0; sector+=1;
 }
 Ok(done)
}