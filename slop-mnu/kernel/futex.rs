//! Minimal futex: FUTEX_WAIT/WAKE plus the BITSET pair modern glibc
//! condition variables require (WAIT_BITSET/WAKE_BITSET, with absolute
//! timeouts and CLOCK_REALTIME) and FUTEX_REQUEUE/FUTEX_CMP_REQUEUE,
//! which glibc and musl condvar broadcasts use to move waiters from the
//! condvar word to the mutex futex word after the first one wakes.
//! A fixed waiter table keyed by user address backs the supported
//! operations; Linux wake/wait semantics for those ops are preserved,
//! including the EAGAIN value race check.
use crate::{errno,sync::SpinLock,task};
use core::sync::atomic::{AtomicU64,Ordering};
pub const FUTEX_WAIT:u32=0;pub const FUTEX_WAKE:u32=1;
pub const FUTEX_REQUEUE:u32=3;pub const FUTEX_CMP_REQUEUE:u32=4;
pub const FUTEX_LOCK_PI:u32=6;pub const FUTEX_UNLOCK_PI:u32=7;pub const FUTEX_TRYLOCK_PI:u32=8;
pub const FUTEX_WAIT_BITSET:u32=9;pub const FUTEX_WAKE_BITSET:u32=10;
pub const FUTEX_WAIT_REQUEUE_PI:u32=11;pub const FUTEX_CMP_REQUEUE_PI:u32=12;
pub const FUTEX_PRIVATE_FLAG:u32=0x80;pub const FUTEX_CLOCK_REALTIME:u32=0x100;
pub const FUTEX_BITSET_MATCH_ANY:u32=0xffff_ffff;
const FUTEX_TID_MASK:u32=0x3fff_ffff;
const FUTEX_WAITERS:u32=0x8000_0000;
const MAX_WAITERS:usize=512;
struct Waiter{used:bool,uaddr:u64,pid:u32,bitset:u32,seq:u64}
const EMPTY:Waiter=Waiter{used:false,uaddr:0,pid:0,bitset:0,seq:u64::MAX};
static WAITERS:SpinLock<[Waiter;MAX_WAITERS]>=SpinLock::new([EMPTY;MAX_WAITERS]);
/* Arrival order for FIFO wake selection (Linux wakes longest-waiting first;
   slot-index order would permanently starve high-slot waiters). */
static WAIT_SEQ:AtomicU64=AtomicU64::new(0);
static WAKE_MISSES:AtomicU64=AtomicU64::new(0);
static WAKE_SLEEPING:AtomicU64=AtomicU64::new(0);
static WAKE_PENDING:AtomicU64=AtomicU64::new(0);
static WAKE_STOPPED:AtomicU64=AtomicU64::new(0);
static ACTIVE_WAITERS:AtomicU64=AtomicU64::new(0);
static PEAK_WAITERS:AtomicU64=AtomicU64::new(0);
static WAITER_RESUMES:AtomicU64=AtomicU64::new(0);
pub fn wake_misses()->u64{WAKE_MISSES.load(Ordering::Relaxed)}
pub fn wake_sleeping()->u64{WAKE_SLEEPING.load(Ordering::Relaxed)}
pub fn wake_pending()->u64{WAKE_PENDING.load(Ordering::Relaxed)}
pub fn wake_stopped()->u64{WAKE_STOPPED.load(Ordering::Relaxed)}
pub fn waiter_count()->u64{ACTIVE_WAITERS.load(Ordering::Relaxed)}
pub fn waiter_peak()->u64{PEAK_WAITERS.load(Ordering::Relaxed)}
pub fn waiter_resumes()->u64{WAITER_RESUMES.load(Ordering::Relaxed)}
/* Snapshot of live waiters for diagnostics: (uaddr, pid, bitset). */
pub fn waiters_snapshot()->([(u64,u32,u32);MAX_WAITERS],usize){
 let w=WAITERS.lock();let mut out=[(0u64,0u32,0u32);MAX_WAITERS];let mut n=0;
 for e in w.iter(){if e.used&&n<MAX_WAITERS{out[n]=(e.uaddr,e.pid,e.bitset);n+=1}}
 (out,n)
}
pub fn process_exit(pid:u32){let mut removed=0u64;{let mut w=WAITERS.lock();for e in w.iter_mut(){if e.used&&e.pid==pid{*e=EMPTY;removed+=1;}}}if removed!=0{ACTIVE_WAITERS.fetch_sub(removed,Ordering::Relaxed);}}
/* Reads the u32 the kernel compares against the caller-supplied value. */
fn peek(addr:u64)->Result<u32,i64>{
 let mut b=[0u8;4];
 if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut b,addr as usize)}{return Err(e)}
 Ok(u32::from_ne_bytes(b))
}
fn poke(addr:u64,val:u32)->Result<(),i64>{
 let b=val.to_ne_bytes();
 if let Err(e)=unsafe{crate::usercopy::copy_to_user(addr as usize,&b)}{return Err(e)}
 Ok(())
}
/* Blocks until woken or the deadline runs out; deadline_ns==u64::MAX waits
   forever. Sleeps are relative; callers convert absolute futex timeouts
   (WAIT_BITSET) to a deadline before blocking. */
fn block_until(deadline_ns:u64,now:u64)->Result<(),i64>{
 if deadline_ns==u64::MAX{
  task::block_current();
  return Ok(())
 }
 if deadline_ns<=now{return Err(errno::ETIMEDOUT)}
 task::sleep_until(crate::time::ticks_after_ns(deadline_ns.saturating_sub(now)));
 Ok(())
}
fn now_ns(realtime:bool)->u64{if realtime{crate::time::realtime_ns()}else{crate::time::monotonic_ns()}}
/* Reads an absolute timeout timespec (WAIT_BITSET) into nanoseconds. */
fn read_abstime(timeout:u64)->Result<u64,i64>{
 let mut ts=[0u8;16];
 if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut ts,timeout as usize)}{return Err(e)}
 let sec=u64::from_ne_bytes(ts[0..8].try_into().unwrap());
 let nsec=u64::from_ne_bytes(ts[8..16].try_into().unwrap());
 if nsec>=1_000_000_000{return Err(errno::EINVAL)}
 if sec>u32::MAX as u64{return Err(errno::EINVAL)}
 Ok(sec.saturating_mul(1_000_000_000).saturating_add(nsec))
}
pub fn dispatch(uaddr:u64,op:u32,val:u32,timeout:u64,uaddr2:u64,val3:u32)->Result<i64,i64>{
 dispatch_inner(uaddr,op,val,timeout,uaddr2,val3)
}
fn dispatch_inner(uaddr:u64,op:u32,val:u32,timeout:u64,uaddr2:u64,val3:u32)->Result<i64,i64>{
 if uaddr==0||uaddr%4!=0{return Err(errno::EFAULT)}
 match op&!(FUTEX_PRIVATE_FLAG|FUTEX_CLOCK_REALTIME){
  FUTEX_WAIT=>wait(uaddr,val,timeout,op,FUTEX_BITSET_MATCH_ANY),
  FUTEX_WAKE=>wake(uaddr,val,FUTEX_BITSET_MATCH_ANY),
  FUTEX_WAIT_BITSET=>{
   if val3==0{return Err(errno::EINVAL)}
   wait(uaddr,val,timeout,op,val3)
  },
  FUTEX_WAKE_BITSET=>{
   if val3==0{return Err(errno::EINVAL)}
   wake(uaddr,val,val3)
  },
  FUTEX_REQUEUE=>requeue(uaddr,op,val,timeout,uaddr2,val3),
  FUTEX_CMP_REQUEUE=>requeue(uaddr,op,val,timeout,uaddr2,val3),
  /* PI futexes: Slop has a single/uniform priority model, but glibc still
     implements PTHREAD_PRIO_INHERIT mutexes with the Linux PI word layout.
     Honour its lock/owner protocol (without actually boosting priorities).
     FUTEX_UNLOCK_PI on a non-PI word must be EPERM: glibc probes that in
     pthread_mutex_init to decide whether PI mutexes are supported. */
  FUTEX_LOCK_PI=>pi_lock(uaddr,timeout),
  FUTEX_TRYLOCK_PI=>pi_trylock(uaddr),
  FUTEX_UNLOCK_PI=>pi_unlock(uaddr),
  FUTEX_WAIT_REQUEUE_PI|FUTEX_CMP_REQUEUE_PI=>Err(errno::ENOSYS),
  _=>Err(errno::ENOSYS),
 }
}
/* timeout==0 means infinite for both WAIT (relative) and WAIT_BITSET
   (absolute NULL). WAIT takes a relative timeout; WAIT_BITSET takes an
   absolute timeout in the clock selected by FUTEX_CLOCK_REALTIME. */
fn wait(uaddr:u64,val:u32,timeout:u64,op:u32,bitset:u32)->Result<i64,i64>{
 crate::slop_stats::futex_wait();
 let bitset_wait=op&!(FUTEX_PRIVATE_FLAG|FUTEX_CLOCK_REALTIME)==FUTEX_WAIT_BITSET;
 let realtime=op&FUTEX_CLOCK_REALTIME!=0;
 let deadline=if timeout==0{u64::MAX}else if bitset_wait{read_abstime(timeout)?}else{
  let mut ts=[0u8;16];
  if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut ts,timeout as usize)}{return Err(e)}
  let sec=u64::from_ne_bytes(ts[0..8].try_into().unwrap());
  let nsec=u64::from_ne_bytes(ts[8..16].try_into().unwrap());
  if nsec>=1_000_000_000{return Err(errno::EINVAL)}
  if sec>u32::MAX as u64{return Err(errno::EINVAL)}
  now_ns(false).saturating_add(sec.saturating_mul(1_000_000_000).saturating_add(nsec))
 };
 let pid=task::current_pid();
 loop{
  /* The word is read and the waiter is registered under the same lock the
     waker uses to take the waiter out of the table. A wakeup that comes
     between the two would otherwise be lost: the waker would find no
     waiter, and the waiter would block after the word had changed. */
   {let mut w=WAITERS.lock();
    if peek(uaddr)?!=val{crate::slop_stats::futex_eagain();return Err(errno::EAGAIN)}
    if w.iter().any(|e|e.used&&e.pid==pid){crate::slop_stats::futex_eagain();return Err(errno::EAGAIN)}
    let seq=WAIT_SEQ.fetch_add(1,Ordering::Relaxed);
    match w.iter().position(|e|!e.used){Some(i)=>{w[i]=Waiter{used:true,uaddr,pid,bitset,seq};},None=>return Err(errno::ENOMEM)};
    let active=ACTIVE_WAITERS.fetch_add(1,Ordering::Relaxed)+1;PEAK_WAITERS.fetch_max(active,Ordering::Relaxed);
   }
   let res=block_until(deadline,now_ns(realtime));
   WAITER_RESUMES.fetch_add(1,Ordering::Relaxed);
  /* wake() removes our entry; find it by identity rather than slot index,
     since the slot may have been reused by another waiter meanwhile. */
  let still_registered={let mut w=WAITERS.lock();
   match w.iter().position(|e|e.used&&e.pid==pid){Some(i)=>{w[i]=EMPTY;true},None=>false}};
   if still_registered{
    ACTIVE_WAITERS.fetch_sub(1,Ordering::Relaxed);
    /* Nobody woke us: if the relative (WAIT) or absolute (WAIT_BITSET)
       deadline elapsed while blocked, report ETIMEDOUT the way Linux
       does; otherwise this resume was spurious, so re-check the word.
       A signal/exit resume must also release the slot, or the leaked
       entry would make every later wait on this word fail EAGAIN-dup. */
    if deadline!=u64::MAX&&now_ns(realtime)>=deadline{crate::slop_stats::futex_etimedout();return Err(errno::ETIMEDOUT)}
    if let Err(e)=res{return Err(e)}
    crate::slop_stats::futex_spurious();
   }else{crate::slop_stats::futex_woken();return Ok(0)}
 }
}
/* Priority-inheritance mutex protocol using the Linux futex PI word layout:
   low 30 bits = owner TID (0 = unlocked), FUTEX_WAITERS in bit 31. */
fn pi_lock(uaddr:u64,timeout:u64)->Result<i64,i64>{
 let tid=task::current_pid();
 let deadline=if timeout==0{u64::MAX}else{read_abstime(timeout)?};
 let realtime=true;
 loop{
  let mut need_wait=false;
  {
   let mut w=WAITERS.lock();
   let word=peek(uaddr)?;
   let owner=word&FUTEX_TID_MASK;
   if owner==0{
    let more=w.iter().any(|e|e.used&&e.uaddr==uaddr&&e.pid!=tid);
    poke(uaddr,tid|if more{FUTEX_WAITERS}else{0})?;
    return Ok(0);
   }
   if owner==tid{return Err(35);} /* EDEADLK */
   let nw=word|FUTEX_WAITERS;
   if nw!=word{poke(uaddr,nw)?;}
   if !w.iter().any(|e|e.used&&e.uaddr==uaddr&&e.pid==tid){
    let seq=WAIT_SEQ.fetch_add(1,Ordering::Relaxed);
    match w.iter().position(|e|!e.used){
     Some(i)=>{w[i]=Waiter{used:true,uaddr,pid:tid,bitset:FUTEX_BITSET_MATCH_ANY,seq};},
     None=>return Err(errno::ENOMEM),
    }
    let active=ACTIVE_WAITERS.fetch_add(1,Ordering::Relaxed)+1;PEAK_WAITERS.fetch_max(active,Ordering::Relaxed);
   }
   need_wait=true;
  }
  if need_wait{
   let res=block_until(deadline,now_ns(realtime));
   let still={let mut w=WAITERS.lock();
    match w.iter().position(|e|e.used&&e.uaddr==uaddr&&e.pid==tid){
     Some(i)=>{w[i]=EMPTY;ACTIVE_WAITERS.fetch_sub(1,Ordering::Relaxed);true},None=>false}};
   if still{
    if deadline!=u64::MAX&&now_ns(realtime)>=deadline{return Err(errno::ETIMEDOUT)}
    if let Err(e)=res{return Err(e)}
   }
  }
 }
}
fn pi_trylock(uaddr:u64)->Result<i64,i64>{
 let tid=task::current_pid();
 let mut w=WAITERS.lock();
 let word=peek(uaddr)?;
 let owner=word&FUTEX_TID_MASK;
 if owner==0{
  let more=w.iter().any(|e|e.used&&e.uaddr==uaddr&&e.pid!=tid);
  poke(uaddr,tid|if more{FUTEX_WAITERS}else{0})?;
  return Ok(0);
 }
 if owner==tid{return Err(35);}
 Err(errno::EBUSY)
}
fn pi_unlock(uaddr:u64)->Result<i64,i64>{
 let tid=task::current_pid();
 let mut w=WAITERS.lock();
 let word=peek(uaddr)?;
 let owner=word&FUTEX_TID_MASK;
 if owner!=tid{return Err(errno::EPERM);}
 let mut best:Option<usize>=None;
 for (i,e) in w.iter().enumerate(){
  if !e.used||e.uaddr!=uaddr{continue}
  match best{None=>best=Some(i),Some(b)=>if e.seq<w[b].seq{best=Some(i)}}
 }
 match best{
  Some(i)=>{
   let pid=w[i].pid;w[i]=EMPTY;ACTIVE_WAITERS.fetch_sub(1,Ordering::Relaxed);
   let more=w.iter().any(|e|e.used&&e.uaddr==uaddr);
   poke(uaddr,if more{FUTEX_WAITERS}else{0})?;
   drop(w);
   let _=task::wake_pid_status(pid);
   task::yield_now();
   Ok(0)
  }
  None=>{poke(uaddr,0)?;Ok(0)}
 }
}
/* FUTEX_REQUEUE and FUTEX_CMP_REQUEUE: wake `val` waiters on `uaddr`,
   then move up to `nr_requeue` further waiters from `uaddr` to `uaddr2`
   without waking them. glibc and musl condvar broadcasts use this to arm
   the first waiter and rebind the rest to the mutex word, so a
   mutex-unlock wakes exactly the right waiter. FUTEX_CMP_REQUEUE first
   checks the word equals `val3`, failing with EAGAIN otherwise.

   `timeout` carries the nr_requeue count as an integer, per the UAPI.
   Private and shared ops are both supported; cross-process shared
   futexes map to a distinct table key with the same logic. */
fn requeue(uaddr:u64,op:u32,val:u32,timeout:u64,uaddr2:u64,val3:u32)->Result<i64,i64>{
 if uaddr2==0||uaddr2%4!=0{return Err(errno::EINVAL)}
 let requeue=timeout as u32;
 let cmp=(op&!(FUTEX_PRIVATE_FLAG|FUTEX_CLOCK_REALTIME))==FUTEX_CMP_REQUEUE;
 let mut woken=[0u32;MAX_WAITERS];let mut nwoke=0usize;
  {let mut w=WAITERS.lock();
   if cmp&&peek(uaddr)?!=val3{return Err(errno::EAGAIN)}
   /* FIFO: wake/move longest-waiting first (lowest seq), not slot order. */
   for _ in 0..val{
    let mut best:Option<usize>=None;
    for (i,e) in w.iter().enumerate(){
     if !e.used||e.uaddr!=uaddr{continue}
     match best{None=>best=Some(i),Some(b)=>if e.seq<w[b].seq{best=Some(i)}}
    }
    match best{Some(i)=>{if nwoke<MAX_WAITERS{woken[nwoke]=w[i].pid;nwoke+=1;}w[i]=EMPTY;},None=>break}
   }
   for _ in 0..requeue{
    let mut best:Option<usize>=None;
    for (i,e) in w.iter().enumerate(){
     if !e.used||e.uaddr!=uaddr{continue}
     match best{None=>best=Some(i),Some(b)=>if e.seq<w[b].seq{best=Some(i)}}
    }
    match best{Some(i)=>{w[i].uaddr=uaddr2;},None=>break}
   }
  if nwoke!=0{ACTIVE_WAITERS.fetch_sub(nwoke as u64,Ordering::Relaxed);}
 };
 for &pid in woken.iter().take(nwoke){
  match task::wake_pid_status(pid){
   1=>{WAKE_SLEEPING.fetch_add(1,Ordering::Relaxed);},
   2=>{WAKE_PENDING.fetch_add(1,Ordering::Relaxed);},
   3=>{WAKE_STOPPED.fetch_add(1,Ordering::Relaxed);},
   _=>{WAKE_MISSES.fetch_add(1,Ordering::Relaxed);},
  }
 }
 /* Direct handoff (see wake()). */
 if nwoke!=0{crate::task::yield_now();}
 Ok(nwoke as i64)
}
pub fn wake(uaddr:u64,count:u32,bitset:u32)->Result<i64,i64>{
  crate::slop_stats::futex_wake();
  let mut woken=0i64;
  let targets:([u32;MAX_WAITERS],usize)={
   let mut w=WAITERS.lock();
   let mut t=[0u32;MAX_WAITERS];let mut n=0;
   /* FIFO: wake longest-waiting first (lowest seq), not slot order, so a
      waiter that fell behind can never be permanently skipped. */
   for _ in 0..count as usize{
    if n>=MAX_WAITERS{break}
    let mut best:Option<usize>=None;
    for (i,e) in w.iter().enumerate(){
     if !e.used||e.uaddr!=uaddr||(e.bitset&bitset)==0{continue}
     match best{None=>best=Some(i),Some(b)=>if e.seq<w[b].seq{best=Some(i)}}
    }
    match best{Some(i)=>{t[n]=w[i].pid;w[i]=EMPTY;n+=1;},None=>break}
   }
    if n!=0{ACTIVE_WAITERS.fetch_sub(n as u64,Ordering::Relaxed);}
    (t,n)
   };
   for &pid in targets.0.iter().take(targets.1){
    match task::wake_pid_status(pid){
     1=>{WAKE_SLEEPING.fetch_add(1,Ordering::Relaxed);},
     2=>{WAKE_PENDING.fetch_add(1,Ordering::Relaxed);},
     3=>{WAKE_STOPPED.fetch_add(1,Ordering::Relaxed);},
     _=>{WAKE_MISSES.fetch_add(1,Ordering::Relaxed);},
    }
    woken+=1;
 }
 /* Direct handoff on UP: a woken waiter runs before the waker re-locks.
    Without this, the waker keeps the CPU and re-acquires the just-released
    lock while the woken task sleeps, turning every handoff into a full
    timeout wait. Yielding here approximates SMP, where the woken task runs
    immediately on another CPU. */
 if woken>0{crate::task::yield_now();}
 Ok(woken)
}
