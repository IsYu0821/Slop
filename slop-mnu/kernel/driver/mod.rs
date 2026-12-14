pub mod pci;
pub mod virtio;
pub mod virtio_net;
pub mod virtio_blk;
pub mod ivshmem;
pub mod blk;
pub mod nvme;
pub mod ahci;
pub mod xhci;
pub mod netdev;
pub mod e1000;
pub mod iommu;
pub trait Driver:Sync { fn name(&self)->&'static str; fn probe(&self,dev:&Device)->bool; fn attach(&self,dev:&Device)->Result<(),()>; }
pub enum Bus{Pci,Platform,Virtio} pub struct Device{pub bus:Bus,pub vendor:u32,pub device:u32,pub class:u32}
pub fn init(){
 let devices=pci::count();
 crate::println!("driver: PCI/platform/virtio contracts ready devices={}",devices);
 /* IOMMU first: all subsequent DMA (driver selftests included) must go
    through remapping once enabled. Identity-mapped, so backends are
    unaffected until real isolation is added. */
 match iommu::init(){
  Ok(())=>crate::println!("iommu: up"),
  Err(e)=>crate::println!("iommu: unavailable: {}",e),
 }
 iommu::selftest();
 match virtio_net::init(){
  Ok(mac)=>crate::println!("net: virtio-net up mac={:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",mac[0],mac[1],mac[2],mac[3],mac[4],mac[5]),
  Err(e)=>crate::println!("net: virtio-net unavailable: {}",e),
 }
 match virtio_blk::init(){
  Ok(cap)=>crate::println!("blk: virtio-blk up capacity={} sectors",cap),
  Err(e)=>crate::println!("blk: virtio-blk unavailable: {}",e),
 }

 match nvme::init(){
  Ok(cap)=>crate::println!("blk: nvme up capacity={} sectors",cap),
  Err(e)=>crate::println!("blk: nvme unavailable: {}",e),
 }
 nvme::selftest();
 match ahci::init(){
  Ok(cap)=>crate::println!("blk: ahci up capacity={} sectors",cap),
  Err(e)=>crate::println!("blk: ahci unavailable: {}",e),
 }
 ahci::selftest();
 match e1000::init(){
  Ok(m)=>crate::println!("net: e1000 up {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",m[0],m[1],m[2],m[3],m[4],m[5]),
  Err(e)=>crate::println!("net: e1000 unavailable: {}",e),
 }
 e1000::selftest();

 match xhci::init(){
  Ok(())=>crate::println!("usb: xhci up"),
  Err(e)=>crate::println!("usb: xhci unavailable: {}",e),
 }
 xhci::selftest();
 match ivshmem::init(){
  Ok(())=>crate::println!("ivshmem: up"),
  Err(e)=>crate::println!("ivshmem: unavailable: {}",e),
 }
  // Slop IRQ core self-test: register → IPI → dispatch → handler → unregister.
  crate::irq::selftest_irq_dispatch();
  // MSI/INTx vector gate self-tests (self-IPI, no hardware).
  crate::irq::selftest_msi_dispatch();
  crate::irq::selftest_intx_dispatch();
 // Linux IRQ adapter self-test over the Slop core (no module needed).
 crate::linux_compat::selftest_linux_irq();
 // Slop DMA core self-test (coherent + streaming + mask + leak check).
 crate::dma::selftest_dma();
 // Slop PCI core self-test: synthetic Linux driver to validate the
 // Linux-to-Slop adapter path (register/match/probe) without a module.
 crate::linux_compat::selftest_pci_adapter();
 // Slop PCI BAR sizing self-test (restore-checked, no crash).
 crate::driver::pci::selftest_bars();
 // Slop MMIO UC mapping self-test (map/read/unmap/double-unmap safe).
 crate::driver::pci::selftest_mmio();
 crate::driver::pci::selftest_msix();
 // Slop MSI programming self-test (cap walk + program + readback verify).
 crate::driver::pci::selftest_msi();
}
