//! virtio-block driver.
//!
//! The driver speaks both virtio interfaces: the legacy port I/O device
//! (version 0.9.5) and the modern memory mapped device (virtio 1.0), so a
//! plain `virtio-blk-pci` device model works without a compatibility switch.
use crate::arch::x86_64::phys::virt_to_phys;
use crate::arch::x86_64::port;
use crate::driver::virtio::{self,Transport};
use crate::sync::{IrqSpinLock,SpinLock};
use core::sync::atomic::Ordering;

const VIRTIO_BLK_T_IN:u32=0;
const VIRTIO_BLK_T_OUT:u32=1;
const VIRTIO_BLK_T_FLUSH:u32=4;

struct Blk{ready:bool,transport:Transport,capacity:u64,qsize:usize}
static BLK:IrqSpinLock<Blk>=IrqSpinLock::new(Blk{ready:false,transport:Transport::legacy(0),capacity:0,qsize:0});

const MAX_Q:usize=256;
const RING_BYTES:usize=12288;
#[repr(C,align(4096))]struct Rings([u8;RING_BYTES]);
static mut RING:Rings=Rings([0;RING_BYTES]);
/* The offset of the used ring inside the ring buffer. The descriptor table
   and the available ring follow the split virtqueue layout, the used ring
   starts at the next page boundary. */
#[repr(align(16))]struct ReqBuf([u8;16]);
static mut REQ:ReqBuf=ReqBuf([0;16]);
#[repr(align(512))]struct StatusBuf([u8;1]);
static mut BLK_STATUS:StatusBuf=StatusBuf([0;1]);
/* The staging buffer for one request. 64 KiB so a full 128-sector block
   read/write costs one doorbell + one completion poll instead of 128
   round trips; the caller copies to/from its buffer afterwards. */
const DATA_MAX:usize=128*512;
#[repr(align(512))]struct DataBuf([u8;DATA_MAX]);
static mut DATA:DataBuf=DataBuf([0;DATA_MAX]);
/* Serializes the single shared virtqueue/buffer, but must not mask timer
   interrupts while polling completion: the scheduler and time accounting
   need to keep running during device latency. No IRQ handler submits block
   I/O, so an ordinary SMP spin lock is sufficient here. */
static REQ_LOCK:SpinLock<()>=SpinLock::new(());

fn ring()->*mut u8{unsafe{core::ptr::addr_of_mut!(RING.0)as*mut u8}}
/* The split virtqueue layout inside the ring buffer: the descriptor table
   comes first, the available ring follows it and the used ring starts at
   the next page boundary. */
fn avail_off(size:usize)->usize{16*size}
fn used_off(size:usize)->usize{((avail_off(size)+6+2*size)+4095)&!4095}
fn avail_idx(r:*mut u8,size:usize)->*mut u16{unsafe{r.add(avail_off(size)+2).cast()}}
fn avail_slot(r:*mut u8,size:usize,i:usize)->*mut u16{unsafe{r.add(avail_off(size)+4+2*(i%size)).cast()}}
fn used_idx(r:*mut u8,size:usize)->*mut u16{unsafe{r.add(used_off(size)+2).cast()}}
fn used_entry(r:*mut u8,size:usize,i:usize)->(u32,u32){unsafe{let p=r.add(used_off(size)+4+8*(i%size));((p as*const u32).read_volatile(),(p.add(4)as*const u32).read_volatile())}}
fn desc_set(r:*mut u8,size:usize,i:usize,addr:u64,len:u32,flags:u16,next:u16){
 unsafe{
  let p=r.add(16*(i%size));
  (p as*mut u64).write_volatile(addr);
  (p.add(8)as*mut u32).write_volatile(len);
  (p.add(12)as*mut u16).write_volatile(flags);
  (p.add(14)as*mut u16).write_volatile(next);
 }
}

/// Builds the queue description and installs it in the device.
fn setup_queue(t:&Transport,size:usize)->Result<(),&'static str>{
 let r=ring();
 let desc=r;
 let avail=unsafe{r.add(avail_off(size))};
 let used=unsafe{r.add(used_off(size))};
 let q=virtio::Queue{desc,avail,used,size};
 t.queue_setup(0,&q);
 Ok(())
}

/* Flush uses a 2-descriptor chain (header + status, no data) per spec. */
fn do_flush()->Result<(),i64>{
 do_request_data(VIRTIO_BLK_T_FLUSH, 0, false, 0)
}
fn do_request_data(typ:u32,sector:u64,has_data:bool,data_len:usize)->Result<(),i64>{
 let __t0=crate::time::monotonic_ns();

 let (t,size)={
  let blk=BLK.lock();
  if !blk.ready{return Err(crate::errno::ENODEV)}
  (blk.transport,blk.qsize)
 };
 let r=ring();
 unsafe{
  // The request header: type, reserved, sector.
  let hdr=core::ptr::addr_of_mut!(REQ.0)as*mut u8;
  (hdr as*mut u32).write_volatile(typ);
  (hdr.add(4)as*mut u32).write_volatile(0);
  (hdr.add(8)as*mut u64).write_volatile(sector);
  BLK_STATUS.0[0]=0xff;
  // The descriptor chain: header, [data,] status. Flush omits data.
  desc_set(r,size,0,virt_to_phys(core::ptr::addr_of!(REQ.0)as u64),16,1,1);
  if has_data {
   desc_set(r,size,1,virt_to_phys(core::ptr::addr_of!(DATA.0)as u64),data_len as u32,if typ==VIRTIO_BLK_T_IN{3}else{1},2);
   desc_set(r,size,2,virt_to_phys(core::ptr::addr_of!(BLK_STATUS.0)as u64),1,2,0);
  } else {
   desc_set(r,size,1,virt_to_phys(core::ptr::addr_of!(BLK_STATUS.0)as u64),1,2,0);
  }
  // Queue one attempt and wait for its completion. The device side runs
  // while the vCPU is outside the guest, so halt regularly to hand the CPU
  // back instead of spinning a fixed count that can expire first under TCG.
  // Sector reads and writes are idempotent, so a bounded re-ring on a
  // missed completion is safe.
  let mut attempt=0;
  loop{
   let ai=avail_idx(r,size).read_volatile();
   avail_slot(r,size,ai as usize).write_volatile(0);
   core::sync::atomic::compiler_fence(Ordering::SeqCst);
   avail_idx(r,size).write_volatile(ai.wrapping_add(1));
   /* The device must observe the descriptor/avail updates before the kick
      (virtio 1.0 §2.4: a memory barrier between the queue update and the
      notification). A compiler fence does not order WB queue writes against
      the UC MMIO notify; without a hardware fence the kick can overtake the
      updates and the device sees a stale ring (lost completion -> minutes-
      long poll expiry under load, then recovery on re-ring). */
   core::sync::atomic::fence(Ordering::SeqCst);
   t.notify(0);
  let start=used_idx(r,size).read_volatile();
  let mut used=start;
  let mut round=0u32;
  /* Bounded wait: completions usually land in microseconds (fast path, no
     halt). Under a loaded host the device can lag; halting yields the vCPU
     but each hlt sleeps until the next timer tick, so an unbounded cascade
     stretches one attempt into minutes. Cap the rounds so one attempt costs
     seconds at most; a missed completion is re-ringed (idempotent) and a
     truly dead device still surfaces EIO after 3 attempts. */
  /* A fast device answers within a few microseconds: spin for a while
     with interrupts enabled so the timer tick keeps running and the CPU
     stays schedulable. Only a slow device falls back to a single hlt
     per attempt instead of one hlt every few rounds. */
  while used==start&&round<2000{
   used=used_idx(r,size).read_volatile();
   if used!=start{break}
   round+=1;
   for _ in 0..3000{core::hint::spin_loop();}
  }
  crate::slop_stats::blk_poll_rounds(round as u64);
  if used==start{
   crate::slop_stats::blk_hlt();
   let flags:u64;unsafe{core::arch::asm!("pushfq","pop {}",out(reg)flags,options(nomem));}
   if flags&(1<<9)!=0{
    unsafe{core::arch::asm!("sti","hlt",options(nomem,nostack));}
    used=used_idx(r,size).read_volatile();
   }else{
    /* The caller already disabled interrupts (an IRQ-safe lock such as the
       task-process table is held across a page-in). Do not re-enable them
       here: a timer interrupt would re-enter that lock and deadlock. Poll
       the used ring instead; the device progresses independently. */
    let mut spins=0u32;
    while used==start&&spins<20_000_000{
     core::hint::spin_loop();
     spins+=1;
     if spins&0xff==0{used=used_idx(r,size).read_volatile();}
    }
    used=used_idx(r,size).read_volatile();
   }
  }
   if used!=start{break}
   attempt+=1;
   if attempt>=3{blk_record(typ,data_len,__t0);return Err(crate::errno::EIO)}
  }
  let _=used_entry(r,size,used_idx(r,size).read_volatile().wrapping_sub(1)as usize);
  let sb=unsafe{core::ptr::addr_of!(BLK_STATUS.0[0]).read_volatile()};
  if sb!=0{blk_record(typ,data_len,__t0);return Err(crate::errno::EIO)}
 }
 blk_record(typ,data_len,__t0);
 Ok(())
}
/* Records a completed request (or one that exhausted attempts) in the
   /proc/slop-stats telemetry. Wait time covers doorbell -> completion. */
fn blk_record(typ:u32,data_len:usize,t0:u64){
 let wait=crate::time::monotonic_ns().saturating_sub(t0);
 match typ{
  VIRTIO_BLK_T_IN=>crate::slop_stats::blk_read(data_len as u64,wait),
  VIRTIO_BLK_T_OUT=>crate::slop_stats::blk_write(data_len as u64,wait),
  VIRTIO_BLK_T_FLUSH=>crate::slop_stats::blk_flush(wait),
  _=>{}
 }
}

/// Brings up the block device and returns its capacity in sectors.
pub fn init()->Result<u64,&'static str>{
 let t=match virtio::probe(virtio::MODERN_BLK).or_else(||virtio::probe(virtio::LEGACY_BLK)){Some(t)=>t,None=>return Err("virtio-blk not found")};
 t.set_status(0);
 t.set_status(virtio::S_ACK);
 t.set_status(virtio::S_ACK|virtio::S_DRIVER);
 if t.modern{
  /* Request FLUSH (bit 9) in addition to VERSION_1; flush() implements it. */
  if !t.negotiate_modern_with(1<<9){return Err("virtio-blk feature negotiation failed")}
 }else{
  let offered=t.read_features(0);
  /* Legacy: request FLUSH if offered (bit 9). */
  t.set_features(0,(1<<9)&offered);
 }
 let size=t.queue_size(0,MAX_Q);
 if size<1{return Err("virtio-blk queue too small")}
 if size>MAX_Q{return Err("virtio-blk queue larger than the ring buffer")}
 setup_queue(&t,size)?;
 t.set_status(virtio::S_ACK|virtio::S_DRIVER|virtio::S_DRIVER_OK);
 let mut cap=t.device_config(0);
 if cap==0{
  // The legacy device reports the capacity in two words.
  unsafe{cap=port::inl(t.io+0x14)as u64|((port::inl(t.io+0x18)as u64)<<32);}
 }
 let mut blk=BLK.lock();
 blk.ready=true;blk.transport=t;blk.capacity=cap;blk.qsize=size;if cap==0{blk.capacity=1024;}
 Ok(blk.capacity)
}
pub fn ready()->bool{BLK.lock().ready}
pub fn capacity()->u64{BLK.lock().capacity}
/* One request for `buf.len()` bytes starting at `sector`. `buf` must be a
   multiple of 512 bytes and at most DATA_MAX. Serialized end to end so
   the shared staging buffer cannot be torn by a peer CPU. */
fn io(typ:u32,sector:u64,buf:&mut [u8])->Result<(),i64>{
 if buf.is_empty()||buf.len()%512!=0||buf.len()>DATA_MAX{return Err(crate::errno::EINVAL)}
 let _guard=REQ_LOCK.lock();
 do_request_data(typ, sector, true, buf.len())?;
 unsafe{let d=core::ptr::addr_of!(DATA.0); buf.copy_from_slice(core::slice::from_raw_parts(d.cast::<u8>(),buf.len()));}
 Ok(())
}
fn io_out(typ:u32,sector:u64,src:&[u8])->Result<(),i64>{
 if src.is_empty()||src.len()%512!=0||src.len()>DATA_MAX{return Err(crate::errno::EINVAL)}
 let _guard=REQ_LOCK.lock();
 unsafe{let d=core::ptr::addr_of_mut!(DATA.0); core::slice::from_raw_parts_mut(d.cast::<u8>(),src.len()).copy_from_slice(src);}
 do_request_data(typ, sector, true, src.len())
}
pub fn read_sector(sector:u64,dst:&mut [u8])->Result<(),i64>{
 if dst.len()!=512{return Err(crate::errno::EINVAL)}
 io(VIRTIO_BLK_T_IN,sector,dst)
}
pub fn write_sector(sector:u64,src:&[u8])->Result<(),i64>{
 if src.len()!=512{return Err(crate::errno::EINVAL)}
 io_out(VIRTIO_BLK_T_OUT,sector,src)
}
/* Bulk read/write (used by ext2/ext4 for multi-sector blocks). */
pub fn read_sectors(sector:u64,dst:&mut [u8])->Result<(),i64>{
 io(VIRTIO_BLK_T_IN,sector,dst)
}
pub fn write_sectors(sector:u64,src:&[u8])->Result<(),i64>{
 io_out(VIRTIO_BLK_T_OUT,sector,src)
}
pub fn flush()->Result<(),i64>{
 do_flush()
}
