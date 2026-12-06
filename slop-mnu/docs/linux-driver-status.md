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

- **QEMU `ivshmem-plain` + minimal in-tree consumer**: PCI match/
  probe, single BAR map, userspace-visible shared memory doorbell.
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
  lists both `ivshmem-plain` and `ivshmem-doorbell` on this host,
  so the planned `ivshmem-plain` vertical (PCI discovery, BAR
  sizing, BAR map, userspace mmap, read/write visibility, remove/
  unload, reload stress) is reachable. Implementation not yet
  started; next session for Track E.
