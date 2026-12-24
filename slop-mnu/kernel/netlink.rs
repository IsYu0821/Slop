//! Minimal NETLINK_ROUTE endpoint for glibc's resolver and Firefox's
//! NetlinkService.
//!
//! glibc calls __check_pf(), which dumps RTM_GETADDR/RTM_GETLINK over a
//! NETLINK_ROUTE socket and aborts the resolver if the kernel returns a
//! zero-length reply. We answer those dumps with the single QEMU user-net
//! IPv4 endpoint and terminate them with NLMSG_DONE. RTM_GETROUTE returns
//! the default route (with gateway, output interface and preferred source)
//! for the requested destination.
use crate::sync::SpinLock;

const MAX_NL:usize=crate::fd::MAX_OPEN;
const QCAP:usize=512;
const RTM_NEWLINK:u16=16;
const RTM_GETLINK:u16=18;
const RTM_NEWADDR:u16=20;
const RTM_GETADDR:u16=22;
const RTM_NEWROUTE:u16=24;
const RTM_GETROUTE:u16=26;
const NLMSG_DONE:u16=3;
const NLM_F_MULTI:u16=2;

struct NlSock{used:bool,len:usize,buf:[u8;QCAP]}
impl NlSock{const fn new()->Self{Self{used:false,len:0,buf:[0;QCAP]}}}
static NL:[SpinLock<NlSock>;MAX_NL]=[const{SpinLock::new(NlSock::new())};MAX_NL];

pub fn reset(id:u32){let i=id as usize;if i<MAX_NL{let mut s=NL[i].lock();s.used=true;s.len=0;s.buf=[0;QCAP];}}
pub fn has_data(id:u32)->bool{let i=id as usize;if i>=MAX_NL{return false}let s=NL[i].lock();s.len>=16}

fn put(out:&mut[u8],off:&mut usize,typ:u16,flags:u16,seq:u32,payload:&[u8]){
 let len=16+payload.len();let al=(len+3)&!3;
 if *off+al>out.len(){return}
 let o=*off;
 out[o..o+4].copy_from_slice(&(len as u32).to_ne_bytes());
 out[o+4..o+6].copy_from_slice(&typ.to_ne_bytes());
 out[o+6..o+8].copy_from_slice(&flags.to_ne_bytes());
 out[o+8..o+12].copy_from_slice(&seq.to_ne_bytes());
 out[o+12..o+16].copy_from_slice(&0u32.to_ne_bytes());
 out[o+16..o+len].copy_from_slice(payload);
 for b in &mut out[o+len..o+al]{*b=0}
 *off+=al;
}
fn attr(out:&mut[u8],off:&mut usize,typ:u16,data:&[u8]){
 let len=4+data.len();let al=(len+3)&!3;
 if *off+al>out.len(){return}
 let o=*off;
 out[o..o+2].copy_from_slice(&(len as u16).to_ne_bytes());
 out[o+2..o+4].copy_from_slice(&typ.to_ne_bytes());
 out[o+4..o+4+data.len()].copy_from_slice(data);
 for b in &mut out[o+4+data.len()..o+al]{*b=0}
 *off+=al;
}

pub fn send(id:u32,data:&[u8])->Result<usize,i64>{
 let i=id as usize;
 if i>=MAX_NL||data.len()<16{return Err(crate::errno::EINVAL)}
 let typ=u16::from_ne_bytes([data[4],data[5]]);
 let seq=u32::from_ne_bytes(data[8..12].try_into().unwrap());
 let mut p=[0u8;256];let mut plen=0usize;
 match typ{
  RTM_GETADDR=>{
   let mut b=[0u8;128];let mut o=0usize;
   b[0]=2;b[1]=24;b[2]=0;b[3]=0;b[4..8].copy_from_slice(&1u32.to_ne_bytes());
   o=8;
   let ip=crate::net::our_ip().to_be_bytes();
   attr(&mut b,&mut o,1,&ip); // IFA_ADDRESS
   attr(&mut b,&mut o,2,&ip); // IFA_LOCAL
   attr(&mut b,&mut o,3,b"eth0\0"); // IFA_LABEL
   plen=o;p[..plen].copy_from_slice(&b[..plen]);
   let mut s=NL[i].lock();s.used=true;s.len=0;let mut off=0usize;
   put(&mut s.buf,&mut off,RTM_NEWADDR,NLM_F_MULTI,seq,&p[..plen]);
   put(&mut s.buf,&mut off,NLMSG_DONE,NLM_F_MULTI,seq,&0u32.to_ne_bytes());
   s.len=off;
  }
  RTM_GETLINK=>{
   let mut b=[0u8;128];let mut o=0usize;
   // ifinfomsg: family, pad, type=ARPHRD_ETHER, index, flags, change
   b[0]=0;b[2]=1;b[3]=0;
   b[4..8].copy_from_slice(&1i32.to_ne_bytes());
   b[8..12].copy_from_slice(&0x0000_1043u32.to_ne_bytes());
   b[12..16].copy_from_slice(&0u32.to_ne_bytes());
   o=16;
   let mac=crate::driver::netdev::mac();
   attr(&mut b,&mut o,1,&mac); // IFLA_ADDRESS
   attr(&mut b,&mut o,3,b"eth0\0"); // IFLA_IFNAME
   attr(&mut b,&mut o,4,&1500u32.to_ne_bytes()); // IFLA_MTU
   plen=o;p[..plen].copy_from_slice(&b[..plen]);
   let mut s=NL[i].lock();s.used=true;s.len=0;let mut off=0usize;
   put(&mut s.buf,&mut off,RTM_NEWLINK,NLM_F_MULTI,seq,&p[..plen]);
   put(&mut s.buf,&mut off,NLMSG_DONE,NLM_F_MULTI,seq,&0u32.to_ne_bytes());
   s.len=off;
  }
  RTM_GETROUTE=>{
   /* Request: nlmsghdr + rtmsg(12) + attributes; extract RTA_DST. */
   let mut dst=[10u8,0,2,2];
   let mut q=28usize;
   while q+4<=data.len(){
    let al=u16::from_ne_bytes([data[q],data[q+1]])as usize;
    let at=u16::from_ne_bytes([data[q+2],data[q+3]]);
    if al<4||q+al>data.len(){break}
    if at==1&&al>=8{dst.copy_from_slice(&data[q+4..q+8]);}
    q+=(al+3)&!3;
   }
   let mut b=[0u8;128];let mut o=0usize;
   // rtmsg
   b[0]=2; b[1]=32; b[2]=0; b[3]=0;
   b[4]=254; b[5]=3; b[6]=0; b[7]=1;
   b[8..12].copy_from_slice(&0u32.to_ne_bytes());
   o=12;
   attr(&mut b,&mut o,1,&dst); // RTA_DST
   let ip=crate::net::our_ip().to_be_bytes();
   attr(&mut b,&mut o,7,&ip); // RTA_PREFSRC
   let gw=crate::net::gateway().to_be_bytes();
   attr(&mut b,&mut o,5,&gw); // RTA_GATEWAY
   attr(&mut b,&mut o,4,&1u32.to_ne_bytes()); // RTA_OIF
   let mut s=NL[i].lock();s.used=true;s.len=0;let mut off=0usize;
   put(&mut s.buf,&mut off,RTM_NEWROUTE,0,seq,&b[..o]);
   s.len=off;
  }
  _=>{
   let mut s=NL[i].lock();s.used=true;s.len=0;let mut off=0usize;
   put(&mut s.buf,&mut off,NLMSG_DONE,NLM_F_MULTI,seq,&0u32.to_ne_bytes());
   s.len=off;
  }
 }
 Ok(data.len())
}

pub fn recv(id:u32,dst:&mut[u8],_nonblock:bool)->Result<usize,i64>{
 let i=id as usize;
 if i>=MAX_NL{return Err(crate::errno::EBADF)}
 let mut s=NL[i].lock();
 if s.len<16{return Err(crate::errno::EAGAIN)}
 let mlen=u32::from_ne_bytes(s.buf[0..4].try_into().unwrap()) as usize;
 if mlen<16||mlen>s.len{return Err(crate::errno::EINVAL)}
 let n=core::cmp::min(mlen,dst.len());
 dst[..n].copy_from_slice(&s.buf[..n]);
 let oldlen=s.len;
 let rest=oldlen-mlen;
 for k in 0..rest{s.buf[k]=s.buf[mlen+k];}
 for b in &mut s.buf[rest..oldlen]{*b=0}
 s.len=rest;
 Ok(n)
}
