# Linux driver status (Level 1)

Scope: what `.ko` handling exists, under which profile, with which
limits. Slop does NOT claim general `.ko` compatibility.

## Supported (narrow, explicit)

- **Linux `.ko` loader**: normal (non-gpl-only) kbuild modules with
  vermagic verification against the Slop module profile; SysV-style
  module ABI subset documented in `docs/driver-compat.md`.
- **PCI match/probe/remove**: enumerated devices from the QEMU machine
  (virtio-blk/net, e1000, AHCI/SATA, NVMe, xHCI, MMIO BARs, IRQ/MSI/MSI-X
  programming + verification, module unload).
- **EDU vertical**: full load/probe/MMIO/DMA/IRQ/unload cycle as the
  reference end-to-end driver test.
- **In-tree drivers verified**: virtio-blk, virtio-net, e1000, AHCI,
  NVMe, xHCI (see acceptance + device selftests, all PASS).

## Explicitly not claimed

- Arbitrary third-party `.ko` (out-of-tree, proprietary, version-skewed):
  load is attempted only if vermagic/symbols match the Slop profile;
  otherwise clean refusal (no fake success).
- DRM/KMS, GPU, sound, Wi-Fi, USB function/class drivers beyond xHCI
  host + evdev mouse: ENOSYS / not present.
- Module signing enforcement, livepatch, parameters beyond the EDU path.

## Test mapping

- `tools/acceptance-test.sh` (device selftests: PCI, MMIO, IRQ, MSI).
- `tools/nvme-test.sh`, `tools/ahci-test.sh`, `tools/evdev-test.sh`.
- EDU vertical via the module test harness (see `docs/driver-compat.md`).

## Limits (must read)

- QEMU/KVM only; no bare-metal verification.
- Single published module profile; symbols outside it are refused.
- No power management, no suspend/resume, no hotplug.

## Next candidate (selected, not yet implemented)

- **QEMU `edu` (1234:11e8) + normal-kbuild minimal PCI `.ko`**: register via
  the real `pci_register_driver` export, match the EDU device already
  enumerated on profile A (`-device edu`), probe, MMIO BAR0 read, unload.
  Chosen because `ivshmem-plain` is environment-blocked on KVM (host aborts
  the shared-memory slot) and undiscovered on TCG, while EDU needs only
  PCI + MMIO (both present) with no DMA/IRQ for the basic path, and the
  result is verifiable from guest dmesg/`_printk` + BAR readback.
  Open implementation question: probe dispatch for `.ko`-registered drivers
  (vs the in-kernel TEST_DRV at 1234:ABCD via `pci_register_simple`).
- Verification plan (when implemented): kbuild `.ko` (unmodified Linux
  driver source, no Slop headers), load, PCI match, probe fires, BAR0
  MMIO read matches QEMU edu model, remove/unload, reload 100x, leak
  checks, KVM SMP1/SMP4 + TCG SMP1.
- **QEMU `ivshmem-plain` + minimal in-tree consumer** (deferred):
  PCI match/probe, single BAR map, userspace-visible shared memory doorbell.
  Chosen because it needs only PCI + BAR mmap (both present),
  no DMA/IRQ for the basic path, and the result is verifiable
  from guest userspace via shared-memory writes.
- Gap to close first (common infra, no driver-specific hacks):
  none for BAR-only bring-up; MSI doorbell + `poll()` wakeup
  later need the Track 5 primitives (completion/wait queue).
- Verification plan (when implemented): load, PCI match, probe,
  BAR map, userspace write/read roundtrip, remove/unload,
  reload 100x, leak checks, KVM SMP1/SMP4 + TCG SMP1.
- Not started: NVMe/xHCI/GPU/Wi-Fi remain out of scope.
- QEMU capability confirmed: `qemu-system-x86_64 -device help`
  lists both `ivshmem-plain` and `ivshmem-doorbell` on this host.
- Attempted bring-up result (NOT completed, not claimed):
  - KVM + `-object memory-backend-file,share=on` +
    `-device ivshmem-plain` aborts the HOST qemu with
    `kvm_set_user_memory_region: ... start=0xffffffff00000000 ...
    Invalid argument` (host KVM cannot register that shared
    file-memory slot here) - an environment/KVM limitation, not a
    Slop fault. Placement was auto (no fixed addr); the earlier
    `addr=0x9` abort was a separate invalid-placement issue.
  - TCG boots and Slop's PCI boot self-test passes
    (`pci: selftest PASS (5 devices sized, restore ok)`), but the
    extra device (`00:03.0 bar0=.../0x100`) does NOT change size
    when the memdev is moved 1M->2M, so ivshmem-plain is NOT yet
    unambiguously discovered/placed (likely needs an explicit
    PCIe root port and BAR-size verification). No driver, device
    node, userspace mmap, or read/write visibility implemented.
  - Next: place ivshmem on a q35 root port, verify BAR0 tracks the
    memdev size, then implement the Slop driver-core + userspace
    mmap and finally a normal-kbuild Linux consumer `.ko`.
