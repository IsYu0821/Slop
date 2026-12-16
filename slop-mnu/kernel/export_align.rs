//! Auto-generated stack-aligning wrappers for every exported Linux ABI
//! function. Linux modules may call exported symbols with RSP%16==0;
//! rustc-generated code assumes the SysV/Windows ABI entry alignment, so
//! every module->kernel entry goes through one of these naked trampolines.
//! (Data exports are not wrapped.)

#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_0() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kmalloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_1() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kzalloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_2() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kcalloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_3() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kmemdup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_4() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kfree,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_5() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kvfree,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_6() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ksize,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_7() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::krealloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_8() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mdelay,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_9() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::udelay,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_10() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__const_udelay,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_11() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__udelay,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_12() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::usleep_range,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_13() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::timer_init_key,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_14() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mod_timer,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_15() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mod_timer_pending,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_16() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::timer_reduce,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_17() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::add_timer,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_18() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::add_timer_on,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_19() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::add_timer_local,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_20() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::add_timer_global,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_21() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::timer_delete,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_22() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::timer_delete_sync,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_23() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::del_timer,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_24() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::del_timer_sync,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_25() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::timer_shutdown,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_26() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::timer_shutdown_sync,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_27() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__platform_driver_register,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_28() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::platform_driver_unregister,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_29() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::gpio_to_desc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_30() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::gpio_free,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_31() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::gpiod_direction_input,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_32() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::gpiod_direction_output_raw,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_33() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::gpiod_get_raw_value,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_34() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::gpiod_set_raw_value,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_35() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::gpiod_to_irq,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_36() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_unregister_driver,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_37() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_enable_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_38() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_disable_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_39() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_request_regions,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_40() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_release_regions,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_41() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_set_master,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_42() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_clear_master,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_43() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_set_drvdata,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_44() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_get_drvdata,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_45() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_ioremap_bar,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_46() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_iounmap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_47() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ioremap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_48() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::iounmap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_49() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ioread8,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_50() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ioread16,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_51() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ioread32,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_52() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::iowrite8,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_53() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::iowrite16,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_54() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::iowrite32,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_55() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::request_irq,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_56() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::request_threaded_irq,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_57() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::free_irq,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_58() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::disable_irq_nosync,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_59() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::enable_irq,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_60() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_alloc_irq_vectors,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_61() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_irq_vector,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_62() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_free_irq_vectors,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_63() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::capable,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_64() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::test_u64_arg,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_65() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::test_store_addr,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_66() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_alloc_coherent,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_67() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_free_coherent,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_68() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_map_single,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_69() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_unmap_single,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_70() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_sync_single_for_cpu,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_71() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_sync_single_for_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_72() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_map_sg,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_73() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_unmap_sg,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_74() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::abi_probe_6,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_75() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::abi_verify,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_76() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_register_simple,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_77() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::stack_chk_fail,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_78() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ubsan_trap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_79() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::k_memset,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_80() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::k_memcpy,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_81() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::k_memmove,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_82() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::k_strlen,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_83() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::k_strcmp,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_84() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::k_strncmp,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_85() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::k_strncpy,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_86() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16",
        "sub rsp, 16",
        "mov rax, [rbx+16]",
        "mov [rsp+0], rax",
        "mov rax, [rbx+24]",
        "mov [rsp+8], rax",
        "call {inner}",
        "add rsp, 16",
        "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::k_sprintf,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_87() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::k_vsnprintf,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_88() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__kmalloc_cache_noprof,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_90() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::sg_init_one,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_91() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ida_alloc_range,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_92() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ida_free,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_93() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__init_swait_queue_head,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_94() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::complete,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_95() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::register_chrdev_region,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_96() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::alloc_chrdev_region,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_97() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::unregister_chrdev_region,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_98() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::cdev_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_99() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::cdev_add,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_100() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::cdev_del,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_101() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::class_create,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_102() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::class_destroy,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_103() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::device_destroy,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_104() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dev_set_name,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_105() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dev_driver_string,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_106() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::device_register,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_107() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::device_unregister,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_108() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::device_property_read_u64_array,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_109() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::request_firmware,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_110() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::release_firmware,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_111() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dmi_get_system_info,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_112() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pxm_to_node,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_113() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::is_acpi_device_node,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_114() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::acpi_evaluate_integer,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_115() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::acpi_evaluate_object,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_116() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::acpi_get_handle,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_117() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::acpi_get_next_object,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_118() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::acpi_install_notify_handler,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_119() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::acpi_remove_notify_handler,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_120() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16",
        "sub rsp, 16",
        "mov rax, [rbx+16]",
        "mov [rsp+0], rax",
        "call {inner}",
        "add rsp, 16",
        "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::acpi_walk_namespace,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_121() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::register_acpi_notifier,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_122() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::unregister_acpi_notifier,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_123() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::register_memory_notifier,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_124() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::unregister_memory_notifier,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_125() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::register_pm_notifier,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_126() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::unregister_pm_notifier,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_127() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_alloc_aead,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_128() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_alloc_shash,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_129() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_alloc_sig,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_130() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_destroy_tfm,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_131() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_req_done,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_132() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_aead_setkey,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_133() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_aead_encrypt,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_134() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_aead_decrypt,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_135() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_shash_setkey,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_136() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_shash_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_137() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_shash_finup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_138() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_shash_export,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_139() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_shash_import,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_140() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_shash_tfm_digest,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_141() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::crypto_ecdh_shared_secret,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_142() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ecc_get_curve,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_143() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ecc_digits_from_bytes,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_144() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ecc_gen_privkey,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_145() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ecc_make_pub_key,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_146() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ecc_is_pubkey_valid_full,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_147() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::public_key_verify_signature,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_148() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mpi_alloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_149() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mpi_free,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_150() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mpi_read_raw_data,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_151() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mpi_read_buffer,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_152() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mpi_powm,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_153() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::proc_create_data,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_154() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::proc_mkdir_mode,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_155() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::proc_remove,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_156() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::remove_proc_entry,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_157() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::single_open,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_158() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::single_release,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_159() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::seq_lseek,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_160() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::seq_read,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_161() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::seq_read_iter,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_162() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__seq_puts,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_163() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::shrinker_alloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_164() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::shrinker_register,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_165() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::shrinker_free,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_166() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::module_put,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_167() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::try_module_get,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_168() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vga_set_legacy_decoding,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_169() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::iommu_sva_bind_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_170() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::iommu_sva_unbind_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_171() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::iommu_sva_get_pasid,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_172() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::console_lock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_173() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::console_unlock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_174() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__trace_set_current_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_175() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__mmap_lock_do_trace_start_locking,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_176() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__mmap_lock_do_trace_acquire_returned,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_177() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__mmap_lock_do_trace_released,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_178() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_buf_attach,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_179() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_buf_fd,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_180() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_buf_get,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_181() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::sg_init_table,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_182() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16",
        "sub rsp, 16",
        "mov rax, [rbx+16]",
        "mov [rsp+0], rax",
        "mov rax, [rbx+24]",
        "mov [rsp+8], rax",
        "call {inner}",
        "add rsp, 16",
        "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::sg_alloc_table_from_pages_segment,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_183() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::rb_insert_color,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_184() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::rb_erase,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_185() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__alloc_pages_noprof,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_186() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::get_free_pages_noprof,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_187() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::free_pages,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_188() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__free_pages,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_189() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__folio_put,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_190() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__kmalloc_large_noprof,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_191() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__vmalloc_noprof,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_192() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vmalloc_noprof,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_193() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vfree,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_194() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vmap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_195() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vunmap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_196() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kfree_sensitive,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_197() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__virt_addr_valid,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_198() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::devm_kmalloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_199() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::devm_ioremap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_200() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ioremap_cache,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_201() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ioremap_wc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_202() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::set_memory_decrypted,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_203() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::set_memory_encrypted,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_204() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::set_memory_wb,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_205() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::set_memory_uc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_206() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::set_pages_array_wb,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_207() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::set_pages_array_uc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_208() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::set_page_dirty_lock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_209() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::unmap_mapping_range,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_210() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::find_vma_intersection,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_211() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::follow_pfnmap_start,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_212() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::follow_pfnmap_end,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_213() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vm_insert_page,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_214() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vmf_insert_pfn_prot,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_215() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pin_user_pages,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_216() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::unpin_user_page,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_217() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::get_dev_pagemap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_218() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::memory_block_size_bytes,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_219() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::memory_failure_queue,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_220() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::offline_and_remove_memory,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_221() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::add_memory_driver_managed,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_222() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mod_node_page_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_223() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_map_page_attrs,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_224() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_unmap_page_attrs,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_225() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_map_sg_attrs,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_226() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_unmap_sg_attrs,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_227() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_set_mask,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_228() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_set_coherent_mask,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_229() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__request_region,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_230() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__release_region,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_231() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::full_name_hash,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_232() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::hrtimer_setup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_233() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::hrtimer_start_range_ns,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_234() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::hrtimer_cancel,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_235() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::delayed_work_timer_fn,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_236() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::queue_delayed_work_on,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_237() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::cancel_delayed_work_sync,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_238() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::wait_for_completion,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_239() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::wait_for_completion_interruptible,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_240() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mutex_lock_interruptible,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_241() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__init_rwsem,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_242() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::wake_up_process,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_243() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::get_task_pid,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_244() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::put_pid,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_245() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pid_vnr,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_246() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::task_active_pid_ns,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_247() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kthread_should_stop,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_248() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kthread_stop,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_249() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::close_fd,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_250() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::fget,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_251() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::filp_open,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_252() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::filp_close,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_253() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kernel_read,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_254() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kernel_write,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_255() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::iterate_fd,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_256() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::iov_iter_kvec,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_257() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_read_config_byte,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_258() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_read_config_word,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_259() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_read_config_dword,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_260() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_write_config_byte,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_261() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_write_config_word,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_262() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_write_config_dword,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_263() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pcie_capability_read_word,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_264() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_find_capability,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_265() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_save_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_266() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_restore_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_267() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_enable_msi,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_268() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_disable_msi,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_269() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_enable_msix_range,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_270() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_disable_msix,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_271() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_find_host_bridge,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_272() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_get_class,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_273() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_get_domain_bus_and_slot,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_274() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_dev_present,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_275() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_ats_supported,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_276() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_enable_atomic_ops_to_root,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_277() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_rebar_bytes_to_size,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_278() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_rebar_get_possible_sizes,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_279() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_release_resource,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_280() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_resize_resource,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_281() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_assign_unassigned_bus_resources,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_282() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_stop_and_remove_bus_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_283() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_iomap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_284() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pcibios_resource_to_bus,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_285() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pcie_reset_flr,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_286() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dev_pm_genpd_resume,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_287() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dev_pm_genpd_suspend,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_288() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dev_pm_domain_detach,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_289() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dev_pm_domain_set,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_290() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__pm_runtime_disable,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_291() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__pm_runtime_use_autosuspend,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_292() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pm_runtime_allow,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_293() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pm_runtime_forbid,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_294() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pm_vt_switch_required,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_295() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pm_vt_switch_unregister,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_296() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::cpufreq_get,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_297() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::clk_prepare,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_298() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::clk_unprepare,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_299() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::clk_enable,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_300() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::clk_disable,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_301() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::clk_set_rate,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_302() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::clk_round_rate,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_303() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::clk_get_rate,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_304() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__clk_get_name,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_305() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::devm_clk_get,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_306() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::devm_clk_bulk_get_all,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_307() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::devm_clk_put,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_308() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::devm_of_icc_get,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_309() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::icc_set_bw,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_310() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dev_pm_opp_add_dynamic,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_311() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dev_pm_opp_remove,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_312() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::devfreq_resume_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_313() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::devfreq_suspend_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_314() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::update_devfreq,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_315() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::devm_devfreq_add_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_316() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::devm_devfreq_remove_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_317() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::i2c_add_adapter,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_318() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::i2c_del_adapter,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_319() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::cc_platform_has,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_320() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::hv_get_isolation_type,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_321() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::BUG_func,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_322() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dump_stack,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_323() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::panic,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_324() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_dev_warn,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_325() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__printk_ratelimit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_326() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__msecs_to_jiffies,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_327() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__usecs_to_jiffies,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_328() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__ndelay,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_329() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::jiffies_to_timespec64,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_330() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ktime_get_raw_ts64,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_331() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ktime_get_real_ts64,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_332() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::set_normalized_timespec64,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_333() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::get_random_bytes,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_334() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::wait_for_random_bytes,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_335() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kvasprintf,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_336() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vprintk,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_337() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::k_memcmp,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_338() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::strchr,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_339() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::strcpy,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_340() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::strlcat,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_341() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::strncat,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_342() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::strsep,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_343() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::strstr,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_344() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::strcasecmp,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_345() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::simple_strtoul,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_346() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__bitmap_weight,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_347() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_find_first_bit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_348() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_find_first_zero_bit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_349() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_find_next_bit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_350() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__rcu_read_lock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_351() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__rcu_read_unlock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_353() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::on_each_cpu_cond_mask,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_354() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::complete_all,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_355() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::completion_done,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_356() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::wait_for_completion_killable,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_357() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::hwrng_register,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_358() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::hwrng_unregister,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_359() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__register_virtio_driver,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_360() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::unregister_virtio_driver,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_361() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::virtio_reset_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_362() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::virtio_transport::virtqueue_add_inbuf,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_363() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::virtio_transport::virtqueue_get_buf,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_364() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::virtio_transport::virtqueue_kick,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_365() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__kmalloc_noprof,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_366() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_raw_spin_lock_irqsave,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_367() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_raw_spin_unlock_irqrestore,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_368() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::input_alloc_absinfo,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_369() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::input_allocate_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_370() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::input_event,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_371() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::input_free_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_372() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::input_mt_init_slots,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_373() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::input_register_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_374() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::input_set_abs_params,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_375() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::input_unregister_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_376() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::virtqueue_add_inbuf_cache_clean,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_377() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::virtio_transport::virtqueue_add_outbuf,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_378() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::virtio_transport::virtqueue_detach_unused_buf,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_379() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::virtio_transport::virtqueue_get_vring_size,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_380() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16",
        "sub rsp, 16",
        "mov rax, [rbx+16]",
        "mov [rsp+0], rax",
        "call {inner}",
        "add rsp, 16",
        "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::virtio_transport::virtqueue_add_sgs,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_381() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::virtio_transport::virtqueue_disable_cb,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_382() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::virtio_transport::virtqueue_enable_cb,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_383() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::virtio_transport::virtqueue_kick_prepare,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_384() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::virtio_transport::virtqueue_notify,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_385() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_raw_spin_lock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_386() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_raw_spin_lock_irq,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_387() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_raw_spin_unlock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_388() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_raw_spin_unlock_irq,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_389() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mutex_init_generic,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_390() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mutex_lock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_391() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mutex_unlock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_392() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::down,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_393() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::down_interruptible,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_394() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::down_trylock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_395() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::up,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_396() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::down_read,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_397() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::down_read_trylock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_398() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::up_read,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_399() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::down_write,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_400() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::down_write_trylock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_401() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::up_write,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_402() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ww_mutex_lock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_403() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ww_mutex_lock_interruptible,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_404() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::ww_mutex_unlock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_405() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__init_waitqueue_head,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_406() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::init_wait_entry,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_407() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::prepare_to_wait_event,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_408() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::finish_wait,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_409() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__wake_up,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_410() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_copy_from_user,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_411() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_copy_to_user,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_412() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::strncpy_from_user,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_413() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::memdup_user,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_414() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vmemdup_user,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_415() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::sized_strscpy,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_416() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::strnlen,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_417() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__check_object_size,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_418() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__fortify_panic,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_419() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::___ratelimit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_420() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__list_add_valid_or_report,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_421() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__list_del_entry_valid_or_report,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_422() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__vma_start_write,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_423() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__dma_sync_sg_for_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_424() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__devm_request_region,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_425() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::remap_pfn_range,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_426() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vm_get_page_prot,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_427() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pgprot_writecombine,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_428() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::cachemode2protval,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_429() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vmalloc_to_page,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_430() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_max_mapping_size,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_431() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__SCT__WARN_trap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_432() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__SCT__tp_func_dma_fence_emit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_433() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::video_firmware_drivers_only,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_434() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::cc_mkdec,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_435() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::is_vmalloc_addr,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_436() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::is_virtio_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_437() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_get_device,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_438() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::pci_dev_put,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_439() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vga_get,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_440() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::vga_put,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_441() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::aperture_remove_conflicting_pci_devices,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_442() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::virtio_check_driver_offered_feature,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_443() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__kmem_cache_create_args,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_444() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__kvmalloc_node_noprof,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_445() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kmem_cache_alloc_noprof,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_446() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kmem_cache_destroy,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_447() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::kmem_cache_free,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_448() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drmm_kmalloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_449() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drmm_kfree,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_450() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drmm_mode_config_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_451() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::fd_install,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_452() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::get_unused_fd_flags,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_453() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::put_unused_fd,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_454() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::noop_llseek,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_455() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::fput,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_456() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::flush_work,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_457() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::queue_work_on,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_458() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::sg_alloc_table,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_459() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::sg_free_table,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_460() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_map_resource,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_461() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_unmap_resource,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_462() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_buf_export,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_463() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_fence_context_alloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_464() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_fence_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_465() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_fence_match_context,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_466() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_fence_release,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_467() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_fence_signal_locked,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_468() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_fence_unwrap_first,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_469() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_fence_unwrap_next,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_470() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_resv_reserve_fences,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_471() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_resv_add_fence,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_472() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_buf_dynamic_attach,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_473() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_buf_detach,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_474() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_buf_map_attachment,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_475() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_buf_unmap_attachment,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_476() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_buf_pin,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_477() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_buf_unpin,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_478() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_buf_put,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_479() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_dev_alloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_480() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_dev_get,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_481() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_dev_put,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_482() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_dev_register,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_483() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_dev_unplug,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_484() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_dev_enter,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_485() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_dev_exit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_486() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_dev_printk,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_487() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__drm_dev_dbg,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_488() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__drm_printfn_seq_file,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_489() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__drm_puts_seq_file,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_490() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__drm_atomic_helper_plane_duplicate_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_491() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_connector_destroy_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_492() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_connector_reset,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_493() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_crtc_destroy_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_494() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_crtc_reset,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_495() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_plane_destroy_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_496() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_plane_reset,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_497() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_shutdown,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_498() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_client_setup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_499() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_connector_attach_edid_property,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_500() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_connector_cleanup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_501() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_connector_unregister,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_502() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_crtc_arm_vblank_event,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_503() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_crtc_cleanup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_504() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_crtc_send_vblank_event,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_505() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_crtc_vblank_off,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_506() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_crtc_vblank_on,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_507() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_crtc_vblank_helper_disable_vblank_timer,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_508() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_debugfs_create_files,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_509() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_edid_free,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_510() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_dmabuf_release,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_511() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_dmabuf_vunmap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_512() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_fb_destroy,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_513() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_free_mmap_offset,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_514() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_map_detach,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_515() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_object_free,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_516() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_object_release,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_517() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_private_object_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_518() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_shmem_free,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_519() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_shmem_print_info,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_520() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_shmem_unpin_locked,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_521() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_shmem_vunmap_locked,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_522() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_unlock_reservations,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_523() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_unmap_dma_buf,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_524() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_vm_close,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_525() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_vm_open,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_526() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_helper_mode_fill_fb_struct,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_527() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_kms_helper_hotplug_event,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_528() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_mm_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_529() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_mm_print,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_530() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_mm_remove_node,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_531() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_mm_takedown,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_532() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_mode_config_reset,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_533() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_mode_probed_add,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_534() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_plane_enable_fb_damage_clips,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_535() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_send_event,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_536() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_set_preferred_mode,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_537() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_syncobj_add_point,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_538() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_syncobj_free,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_539() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_syncobj_replace_fence,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_540() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_add_modes_noedid,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_541() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_check,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_542() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_check_plane_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_543() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_commit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_544() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_dirtyfb,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_545() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_disable_plane,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_546() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_page_flip,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_547() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_set_config,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_548() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_update_plane,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_549() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_compat_ioctl,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_550() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_connector_attach_encoder,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_551() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_connector_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_552() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_connector_register,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_553() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_crtc_init_with_planes,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_554() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_crtc_vblank_get,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_555() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_crtc_vblank_helper_enable_vblank_timer,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_556() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_edid_connector_add_modes,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_557() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_edid_connector_update,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_558() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_event_reserve_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_559() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_fbdev_shmem_driver_fbdev_probe,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_560() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_framebuffer_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_561() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_create_mmap_offset,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_562() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_dmabuf_mmap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_563() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_dmabuf_vmap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_564() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_dumb_map_offset,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_565() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_fb_create_handle,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_566() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_handle_create,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_567() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_lock_reservations,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_568() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_map_attach,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_569() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_mmap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_570() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_plane_helper_prepare_fb,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_571() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_shmem_mmap,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_572() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_shmem_pin_locked,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_573() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_shmem_vmap_locked,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_574() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_helper_probe_single_connector_modes,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_575() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_ioctl,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_576() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_mm_insert_node_in_range,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_577() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_open,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_578() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_read,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_579() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_release,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_580() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_simple_encoder_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_581() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_syncobj_find_fence,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_582() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_vblank_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_583() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__drmm_universal_plane_alloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_584() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_get_crtc_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_585() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_connector_duplicate_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_586() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_crtc_duplicate_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_587() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_cvt_mode,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_588() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_edid_read_custom,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_589() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_get_unmapped_area,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_590() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_map_dma_buf,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_591() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_object_lookup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_592() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_prime_import,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_593() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_shmem_create,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_594() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_shmem_get_pages_sgt,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_595() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_gem_shmem_get_sg_table,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_596() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_syncobj_find,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_597() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_poll,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_598() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_atomic_helper_damage_merged,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_599() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_crtc_vblank_helper_get_vblank_timestamp_from_timer,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_600() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::sync_file_create,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_601() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::sync_file_get_fence,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_602() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::virtio_dma_buf_attach,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_603() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::virtio_dma_buf_export,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_604() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::seq_write,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_605() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::seq_printf,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_606() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::trace_event_buffer_reserve,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_607() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::trace_event_buffer_commit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_608() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::trace_event_printf,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_609() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::trace_event_raw_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_610() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::trace_event_reg,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_611() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::trace_handle_return,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_612() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::trace_raw_output_prep,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_613() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__trace_trigger_soft_disabled,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_614() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::bpf_trace_run3,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_615() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::perf_trace_buf_alloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_616() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::perf_trace_run_bpf_submit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_617() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::refcount_warn_saturate,
    );
}

#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_as_init() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::address_space_init_once,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_new_acpi_video_get_backlight_type() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__acpi_video_get_backlight_type,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_new_acpi_video_register_backlight() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::acpi_video_register_backlight,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_new_backlight_device_register() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::backlight_device_register,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_new_backlight_device_unregister() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::backlight_device_unregister,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_new_freezing_slow_path() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::freezing_slow_path,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_new_refrigerator() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::__refrigerator,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___bitmap_and() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__bitmap_and,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___bitmap_andnot() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__bitmap_andnot,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___bitmap_clear() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__bitmap_clear,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___bitmap_complement() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__bitmap_complement,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___bitmap_equal() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__bitmap_equal,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___bitmap_intersects() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__bitmap_intersects,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___bitmap_or() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__bitmap_or,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___bitmap_set() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__bitmap_set,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___bitmap_shift_left() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__bitmap_shift_left,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___bitmap_shift_right() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__bitmap_shift_right,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___bitmap_subset() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__bitmap_subset,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___drm_atomic_helper_connector_destroy_state() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__drm_atomic_helper_connector_destroy_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___drm_atomic_helper_connector_duplicate_state() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__drm_atomic_helper_connector_duplicate_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___drm_atomic_helper_connector_reset() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__drm_atomic_helper_connector_reset,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___drm_atomic_helper_crtc_destroy_state() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__drm_atomic_helper_crtc_destroy_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___drm_atomic_helper_crtc_duplicate_state() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__drm_atomic_helper_crtc_duplicate_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___drm_atomic_helper_plane_destroy_state() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__drm_atomic_helper_plane_destroy_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___drm_atomic_state_free() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__drm_atomic_state_free,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___folio_lock() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__folio_lock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___mmdrop() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__mmdrop,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___mmu_notifier_register() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__mmu_notifier_register,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___node_distance() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__node_distance,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___sg_page_iter_dma_next() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__sg_page_iter_dma_next,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___sg_page_iter_start() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__sg_page_iter_start,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___sw_hweight32() {
    core::arch::naked_asm!(
        "push rbx",
        "mov rbx, rsp",
        "sub rsp, 0x50",
        "and rsp, -16",
        "mov [rsp + 0x00], rcx",
        "mov [rsp + 0x08], rdx",
        "mov [rsp + 0x10], rsi",
        "mov [rsp + 0x18], rdi",
        "mov [rsp + 0x20], r8",
        "mov [rsp + 0x28], r9",
        "mov [rsp + 0x30], r10",
        "mov [rsp + 0x38], r11",
        "pushfq",
        "pop qword ptr [rsp + 0x40]",
        "call {inner}",
        "mov rcx, [rsp + 0x00]",
        "mov rdx, [rsp + 0x08]",
        "mov rsi, [rsp + 0x10]",
        "mov rdi, [rsp + 0x18]",
        "mov r8, [rsp + 0x20]",
        "mov r9, [rsp + 0x28]",
        "mov r10, [rsp + 0x30]",
        "mov r11, [rsp + 0x38]",
        "push qword ptr [rsp + 0x40]",
        "popfq",
        "mov rsp, rbx",
        "pop rbx",
        "ret",
        inner = sym crate::nvidia_compat::__sw_hweight32,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___sw_hweight64() {
    core::arch::naked_asm!(
        "push rbx",
        "mov rbx, rsp",
        "sub rsp, 0x50",
        "and rsp, -16",
        "mov [rsp + 0x00], rcx",
        "mov [rsp + 0x08], rdx",
        "mov [rsp + 0x10], rsi",
        "mov [rsp + 0x18], rdi",
        "mov [rsp + 0x20], r8",
        "mov [rsp + 0x28], r9",
        "mov [rsp + 0x30], r10",
        "mov [rsp + 0x38], r11",
        "pushfq",
        "pop qword ptr [rsp + 0x40]",
        "call {inner}",
        "mov rcx, [rsp + 0x00]",
        "mov rdx, [rsp + 0x08]",
        "mov rsi, [rsp + 0x10]",
        "mov rdi, [rsp + 0x18]",
        "mov r8, [rsp + 0x20]",
        "mov r9, [rsp + 0x28]",
        "mov r10, [rsp + 0x30]",
        "mov r11, [rsp + 0x38]",
        "push qword ptr [rsp + 0x40]",
        "popfq",
        "mov rsp, rbx",
        "pop rbx",
        "ret",
        inner = sym crate::nvidia_compat::__sw_hweight64,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w___task_pid_nr_ns() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::__task_pid_nr_ns,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w__find_last_bit() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::_find_last_bit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w__find_next_zero_bit() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::_find_next_zero_bit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w__raw_read_lock() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_raw_read_lock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w__raw_read_unlock() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::_raw_read_unlock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_alloc_pages_noprof() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::alloc_pages_noprof,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_aperture_remove_conflicting_devices() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::aperture_remove_conflicting_devices,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_bit_wait() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::bit_wait,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_cancel_delayed_work() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::cancel_delayed_work,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_devm_memunmap_pages() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::devm_memunmap_pages,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_dma_fence_add_callback() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_fence_add_callback,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_dma_fence_default_wait() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_fence_default_wait,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_dma_fence_signal() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::dma_fence_signal,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_downgrade_write() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::downgrade_write,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_add_affected_connectors() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_add_affected_connectors,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_add_affected_planes() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_add_affected_planes,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_commit() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_commit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_get_connector_state() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_get_connector_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_get_plane_state() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_get_plane_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_helper_prepare_planes() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_helper_prepare_planes,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_helper_swap_state() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_helper_swap_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_helper_update_legacy_modeset_state() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_helper_update_legacy_modeset_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_set_crtc_for_connector() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_set_crtc_for_connector,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_set_crtc_for_plane() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_set_crtc_for_plane,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_set_fb_for_plane() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_set_fb_for_plane,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_set_mode_prop_for_crtc() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_set_mode_prop_for_crtc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_state_alloc() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_state_alloc,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_state_default_clear() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_state_default_clear,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_state_default_release() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_state_default_release,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_atomic_state_init() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_atomic_state_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_connector_atomic_hdr_metadata_equal() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_connector_atomic_hdr_metadata_equal,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_connector_attach_colorspace_property() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_connector_attach_colorspace_property,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_connector_attach_hdr_output_metadata_property() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_connector_attach_hdr_output_metadata_property,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_connector_attach_vrr_capable_property() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_connector_attach_vrr_capable_property,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_connector_list_iter_begin() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_connector_list_iter_begin,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_connector_list_iter_end() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_connector_list_iter_end,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_connector_list_iter_next() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_connector_list_iter_next,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_connector_set_vrr_capable_property() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_connector_set_vrr_capable_property,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_connector_update_edid_property() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_connector_update_edid_property,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_crtc_enable_color_mgmt() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_crtc_enable_color_mgmt,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_dev_unregister() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::drm_dev_unregister,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_edid_override_connector_update() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_edid_override_connector_update,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_encoder_cleanup() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_encoder_cleanup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_encoder_init() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_encoder_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_fb_helper_set_suspend_unlocked() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_fb_helper_set_suspend_unlocked,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_fbdev_ttm_driver_fbdev_probe() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_fbdev_ttm_driver_fbdev_probe,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_file_get_master() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_file_get_master,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_format_info() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_format_info,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_framebuffer_cleanup() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_framebuffer_cleanup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_gem_mmap_obj() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_gem_mmap_obj,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_gem_prime_export() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_gem_prime_export,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_gem_prime_fd_to_handle() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_gem_prime_fd_to_handle,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_gem_prime_handle_to_fd() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_gem_prime_handle_to_fd,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_helper_hpd_irq_event() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_helper_hpd_irq_event,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_kms_helper_poll_disable() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_kms_helper_poll_disable,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_kms_helper_poll_enable() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_kms_helper_poll_enable,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_kms_helper_poll_fini() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_kms_helper_poll_fini,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_kms_helper_poll_init() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_kms_helper_poll_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_master_put() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_master_put,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_mode_config_cleanup() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_mode_config_cleanup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_mode_create() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_mode_create,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_mode_create_dp_colorspace_property() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_mode_create_dp_colorspace_property,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_mode_create_dvi_i_properties() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_mode_create_dvi_i_properties,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_mode_create_hdmi_colorspace_property() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_mode_create_hdmi_colorspace_property,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_mode_crtc_set_gamma_size() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_mode_crtc_set_gamma_size,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_mode_object_find() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_mode_object_find,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_mode_object_put() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_mode_object_put,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_mode_set_name() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_mode_set_name,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_mode_vrefresh() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_mode_vrefresh,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_modeset_acquire_fini() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_modeset_acquire_fini,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_modeset_acquire_init() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_modeset_acquire_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_modeset_backoff() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_modeset_backoff,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_modeset_drop_locks() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_modeset_drop_locks,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_modeset_lock_all() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_modeset_lock_all,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_modeset_lock_all_ctx() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_modeset_lock_all_ctx,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_modeset_unlock_all() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_modeset_unlock_all,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_object_attach_property() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_object_attach_property,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_object_property_set_value() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_object_property_set_value,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_plane_cleanup() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_plane_cleanup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_plane_create_alpha_property() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_plane_create_alpha_property,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_plane_create_blend_mode_property() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_plane_create_blend_mode_property,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_plane_create_color_properties() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_plane_create_color_properties,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_plane_create_rotation_property() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_plane_create_rotation_property,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_prime_gem_destroy() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_prime_gem_destroy,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_prime_pages_to_sg() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_prime_pages_to_sg,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_property_blob_get() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_property_blob_get,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_property_blob_put() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_property_blob_put,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_property_create() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_property_create,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_property_create_enum() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_property_create_enum,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_property_create_range() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_property_create_range,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_property_lookup_blob() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_property_lookup_blob,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_universal_plane_init() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_universal_plane_init,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_vma_node_is_allowed() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_vma_node_is_allowed,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_drm_vma_offset_lookup_locked() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::drm_vma_offset_lookup_locked,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_find_vma() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::find_vma,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_get_mem_cgroup_from_mm() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::get_mem_cgroup_from_mm,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_get_user_pages_remote() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::get_user_pages_remote,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_handle_mm_fault() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::handle_mm_fault,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_hmm_range_fault() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::hmm_range_fault,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_idr_get_next() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::idr_get_next,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_krealloc_node_align_noprof() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::krealloc_node_align_noprof,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_make_device_exclusive() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::make_device_exclusive,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_memremap_pages() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::memremap_pages,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_memset_io() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::memset_io,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_memunmap_pages() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::memunmap_pages,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_migrate_device_finalize() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::migrate_device_finalize,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_migrate_device_pages() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::migrate_device_pages,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_migrate_device_range() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::migrate_device_range,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_migrate_vma_finalize() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::migrate_vma_finalize,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_migrate_vma_pages() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::migrate_vma_pages,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_migrate_vma_setup() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::migrate_vma_setup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_mmput() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::mmput,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_mmu_interval_notifier_insert() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::mmu_interval_notifier_insert,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_mmu_interval_notifier_remove() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::mmu_interval_notifier_remove,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_mmu_interval_read_begin() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::mmu_interval_read_begin,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_mtree_load() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::mtree_load,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_mutex_is_locked() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mutex_is_locked,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_mutex_trylock() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::linux_compat::mutex_trylock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_out_of_line_wait_on_bit_lock() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::out_of_line_wait_on_bit_lock,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_pci_device_is_present() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::pci_device_is_present,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_pci_p2pdma_add_resource() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::pci_p2pdma_add_resource,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_pin_user_pages_remote() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::pin_user_pages_remote,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_proc_symlink() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::proc_symlink,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_radix_tree_delete() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::radix_tree_delete,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_radix_tree_gang_lookup() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::radix_tree_gang_lookup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_radix_tree_insert() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::radix_tree_insert,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_radix_tree_lookup() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::radix_tree_lookup,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_radix_tree_next_chunk() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::radix_tree_next_chunk,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_request_free_mem_region() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::request_free_mem_region,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_set_cpus_allowed_ptr() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::set_cpus_allowed_ptr,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_set_page_dirty() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::set_page_dirty,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_sort() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::sort,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_strrchr() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::strrchr,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_unlock_page() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::unlock_page,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_usleep_range_state() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::usleep_range_state,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_vmf_insert_mixed() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::vmf_insert_mixed,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_vmf_insert_pfn() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::vmf_insert_pfn,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_vzalloc_noprof() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::vzalloc_noprof,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_wake_up_bit() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::wake_up_bit,
    );
}
#[unsafe(naked)]
pub unsafe extern "sysv64" fn w_zone_device_page_init() {
    core::arch::naked_asm!(
        "push rbx", "mov rbx, rsp", "and rsp, -16", "call {inner}", "mov rsp, rbx", "pop rbx", "ret",
        inner = sym crate::nvidia_compat::zone_device_page_init,
    );
}
