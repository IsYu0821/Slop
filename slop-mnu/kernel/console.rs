use core::fmt::{self,Write};
const COM1:u16=0x3f8;const LSR:u16=COM1+5;const THR_EMPTY:u8=1<<5;const TX_EMPTY:u8=1<<6;
struct Serial;
impl Write for Serial{fn write_str(&mut self,s:&str)->fmt::Result{crate::slop_stats::console_bytes(s.len() as u64);crate::slop_stats::serial_bytes((s.len()+s.bytes().filter(|&b|b==b'\n').count()) as u64);for b in s.bytes(){write_byte(b)}Ok(())}}
#[inline]unsafe fn outb(port:u16,value:u8){unsafe{core::arch::asm!("out dx, al",in("dx")port,in("al")value,options(nomem,nostack,preserves_flags));}}
#[inline]unsafe fn inb(port:u16)->u8{let value:u8;unsafe{core::arch::asm!("in al, dx",out("al")value,in("dx")port,options(nomem,nostack,preserves_flags));}value}
fn wait(mask:u8){for _ in 0..1_000_000{if unsafe{inb(LSR)}&mask==mask{return}}}
fn write_byte(byte:u8){if byte==b'\n'{wait(THR_EMPTY);unsafe{outb(COM1,b'\r')}}wait(THR_EMPTY);unsafe{outb(COM1,byte)}}
pub fn init(){unsafe{outb(COM1+1,0);outb(COM1+3,0x80);outb(COM1,3);outb(COM1+1,0);outb(COM1+3,3);outb(COM1+2,0xc7);outb(COM1+4,0x0b);}}
pub fn flush(){wait(TX_EMPTY)}
pub fn write_bytes(bytes:&[u8]){unsafe{write_bytes_asm(bytes)}}
#[unsafe(naked)]
unsafe extern "sysv64" fn write_bytes_asm(_b:&[u8]){
    core::arch::naked_asm!(
        "push rbx","mov rbx, rsp","and rsp, -16",
        "call {inner}","mov rsp, rbx","pop rbx","ret",
        inner = sym write_bytes_inner,
    )
}
#[inline(never)]
unsafe extern "sysv64" fn write_bytes_inner(bytes:&[u8]){crate::slop_stats::console_bytes(bytes.len() as u64);crate::slop_stats::serial_bytes((bytes.len()+bytes.iter().filter(|&&b|b==b'\n').count()) as u64);for &b in bytes{write_byte(b)}if crate::fb::available(){if let Ok(s)=core::str::from_utf8(bytes){crate::fb::write_str(s)}}}
pub fn print(args:fmt::Arguments){let _=Serial.write_fmt(args);if crate::fb::available(){use core::fmt::Write;let mut w=FbWrite;let _=w.write_fmt(args);} }
struct FbWrite;impl Write for FbWrite{fn write_str(&mut self,s:&str)->fmt::Result{crate::fb::write_str(s);Ok(())}}
#[macro_export]macro_rules! print{($($arg:tt)*)=>($crate::console::print(format_args!($($arg)*)));}
#[macro_export]macro_rules! println{()=>($crate::print!("\n"));($fmt:expr)=>($crate::print!(concat!($fmt,"\n")));($fmt:expr,$($arg:tt)*)=>($crate::print!(concat!($fmt,"\n"),$($arg)*));}
