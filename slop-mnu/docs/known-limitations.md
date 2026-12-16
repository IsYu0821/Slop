# Known limitations (Level 1)

This file lists verified restrictions. It is normative: anything not
listed here as limited is expected to work per the Stable lists.

## Concurrency

- **Python 5+ threads / 5+ party barriers**: GIL handoff stalls;
  1-4 threads complete in <1s, 5+ may take minutes or stall.
  Reproducer saved (barrier-5 harness + waiter snapshots). 1-4 threads
  are Stable; 5+ is Experimental. Tracked separately from Level 1.
- **8 vCPU**: boots and runs core tests; scheduling latency limits
  documented per-test. Stable gate covers 1, 2 and 4 vCPU.
- **TCG (no KVM)**: smoke-tested only; timing-sensitive tests may be
  slow. KVM is the Stable path; TCG is an Experimental extension gate.

## Storage and filesystems

- **ext4 is Experimental**: normal ops, create/write/extend/sparse/
  large-file/fragmented/truncate, mkdir/rmdir/unlink/rename, chmod/chown,
  stat metadata and fsync work on scratch images. Writes support depth-0
  and depth-1 extent trees; deeper-tree mutation, unwritten-extent
  conversion, external xattrs, flex_bg, metadata checksums, 64BIT and
  other unsupported features are refused. There is **no JBD2, no journal
  replay and no crash recovery**. Do not use for important data. ext2 +
  tmpfs + initramfs root are Stable.
- **No crash-consistency testing**: power-loss/replay scenarios are
  not covered; only clean-mount e2fsck + byte-platter verification.

## Network and drivers

- **No external network** in sandbox: HTTPS is loopback-only by design;
  external inaccessibility is not a Slop failure.
- **Drivers**: only the EDU vertical + in-tree virtio-blk/net, e1000,
  AHCI, NVMe, xHCI are fully verified. The distro virtio-gpu.ko reaches
  probe success in QEMU, but GEM/KMS runtime and acceleration are
  incomplete. Proprietary NVIDIA drivers are not supported; arbitrary
  `.ko` are refused unless they match the published profile. No sound,
  Wi-Fi or USB function drivers. QEMU/KVM only; no bare-metal verification.
- **GUI**: DRM/KMS UAPI subset only (`/dev/dri/card0`, dumb buffers,
  modeset, page-flip events; software copy to the GOP scanout, no
  vsync/tearing protection); no Wayland/X11 *servers* in the kernel
  and no desktop policy anywhere in the kernel (see
  `docs/kernel-userspace-boundary.md`). Raw Wayland wire coverage
  exists only as userspace test fixtures (`tools/wlvert-test.sh`)
  plus an unmodified-libwayland 1.22.0 self-vertical
  (`tools/libwayland-test.sh`) whose test compositor also
  covers an xdg-shell minimum (toplevel lifecycle, close,
  protocol-error enforcement); still no unmodified Wayland
  clients, no standalone compositor yet
  (see `docs/wayland-status.md`). No systemd, no containers.

## Software scope

- **OpenSSH**: not run in-guest (no peer to test against); loopback
  SSH is future work. Not claimed as working.
- **curl/wget/OpenSSL clients**: present on host; in-guest loopback
  use is covered indirectly by the TLS test; native client binaries
  not yet run in-guest.
- **Full `test_asyncio` suite**: the dedicated core gate covers loop close,
  coroutines, sleep, timeout/cancellation, tasks, Future/Task, Queue, Lock,
  Event, Condition, Semaphore, partial TCP/Unix I/O, EOF, refusal,
  subprocess, signals and fd registration. Representative official cases
  pass, but TCP `test_open_connection` still fails against its threaded
  server; the complete suite is not claimed.
- **multiprocessing / resource-heavy / very slow stdlib tests**: not
  attempted for Level 1; each run is classified PASS/FAIL/CRASH/
  TIMEOUT/SKIP/ENVIRONMENT LIMITATION, never inferred.

## Reproducibility

- Every Stable claim names its test script. Tests run serially
  (shared artifacts); harness trap logic restores `minimal-linux.S`
  and `build-initramfs.py` after each run (verify with
  `tools/check-source.sh`, which must pass).
- `CARGO_TARGET_DIR=/tmp/opencode/slop-target` for builds; do not
  touch other users' KVM/VMs.
- 8 vCPU, 5+ Python threads and TCG long runs live in the Experimental
  extension gate with published results, never hidden.
