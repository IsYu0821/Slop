//! Minimal in-tree ivshmem-plain consumer (QEMU Inter-VM shared memory).
//! Matches PCI 1af4:1110, maps the largest MMIO BAR (the shared-memory
//! window; control regs are 256B), and exposes byte-offset read/write
//! through the block-device path as /dev/ivshmem0 (major 60).
//! No DMA/IRQ: plain polling/shared-memory only. Host↔guest sharing is
//! verified through the memdev backing file (host writes, guest reads
//! and vice versa), no second VM needed.
use crate::sync::SpinLock;
use crate::driver::pci::ConfigAccess;
struct State{used:bool,va:u64,size:u64}
static ST:SpinLock<State>=SpinLock::new(State{used:false,va:0,size:0});
pub const IVSHMEM_MAJOR:u32=60;
pub fn ready()->bool{ST.lock().used}
pub fn size()->u64{ST.lock().size}
fn probe(bdf:crate::driver::pci::Bdf,_v:u16,_d:u16,_o:u64)->i32{
 /* Find the largest MMIO BAR (shared window dwarfs the 256B regs). */
 let acc=crate::driver::pci::Cam;
 let mut best_nr=0xffu8;
 let mut best_sz=0u64;
 for nr in 0..6u8{
  let sz=crate::driver::pci::bar_size(&acc,bdf,nr);
  if sz>best_sz{
   // Skip I/O BARs (bit 0 set).
   let off=crate::driver::pci::CFG_BAR0+4*(nr as u16);
   let lo=acc.read32(bdf,off);
   if lo&1!=0{continue}
   best_sz=sz;best_nr=nr;
  }
 }
 if best_nr==0xff||best_sz==0{return -19} // -ENODEV
 if best_sz<4096{return -19}
 let va=crate::driver::pci::ioremap_bar(bdf,best_nr);
 if va==0{return -12} // -ENOMEM
 {
  let mut s=ST.lock();
  s.used=true;s.va=va;s.size=best_sz;
 }
 crate::println!("ivshmem: BAR{} mapped {} bytes at {:#x}",best_nr,best_sz,va);
 0
}
pub fn init()->Result<(),&'static str>{
 let mut name=[0u8;48];
 let n=b"ivshmem";
 for i in 0..n.len(){name[i]=n[i];}
 let rc=crate::driver::pci::register_slop_driver(&name,0x1af4,0x1110,probe,0);
 if rc!=0{return Err("register failed");}
 Ok(())
}
pub fn read_at(off:u64,dst:&mut[u8])->Result<usize,i64>{
 let (va,size)={let s=ST.lock();if !s.used{return Err(crate::errno::ENODEV)}(s.va,s.size)};
 if off>=size{return Ok(0)}
 let n=core::cmp::min(dst.len() as u64,size-off) as usize;
 if n==0{return Ok(0)}
 unsafe{
  let src=(va+off) as *const u8;
  for i in 0..n{dst[i]=core::ptr::read_volatile(src.add(i));}
 }
 Ok(n)
}
pub fn write_at(off:u64,src:&[u8])->Result<usize,i64>{
 let (va,size)={let s=ST.lock();if !s.used{return Err(crate::errno::ENODEV)}(s.va,s.size)};
 if off>=size{return Err(crate::errno::ENOSPC)}
 let n=core::cmp::min(src.len() as u64,size-off) as usize;
 if n==0{return Err(crate::errno::ENOSPC)}
 unsafe{
  let dst=(va+off) as *mut u8;
  for i in 0..n{core::ptr::write_volatile(dst.add(i),src[i]);}
 }
 // Make guest writes visible to the host mapping promptly.
 unsafe{core::arch::asm!("mfence",options(nostack,preserves_flags));}
 Ok(n)
}
