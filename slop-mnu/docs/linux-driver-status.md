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
  otherwise clean refusal (no fake success). Demonstrated: 21 MB
  distro nvidia.ko (595.91.07 / 7.0.0-38) resolves all 450 undefined
  symbols in a no-NVIDIA-device QEMU guest, runs full nvlink/RM init,
  reports `NVRM: No NVIDIA GPU found.` and returns clean `-ENODEV`;
  guest exits normally (33). This validates the loader + kernel-API
  compatibility surface, not GPU hardware support.
- NVIDIA GPUs (proprietary nvidia.ko stack and nouveau): not hardware-
  validated. Current 595.91.07 / 7.0.0-38 relocation inventory against
  Slop's kernel exports plus module-to-module `__ksymtab` exports is
  **0 missing** for nvidia.ko (450 undef), nvidia-modeset.ko (106),
  nvidia-drm.ko (259), nvidia-uvm.ko (328), and nvidia-peermem.ko (3)
  (weak imports excluded). The loader resolves `__ksymtab`/`__ksymtab_gpl`
  exports from previously loaded modules and removes them on unload; it
  still does not auto-load `depends=` modules or enforce unload refcounts.
  No QEMU NVIDIA device exists, so real probe/DMA/IRQ/modeset/UVM are
  untestable without VFIO passthrough of real HW. The host RTX 4060 is
  bound to the host NVIDIA stack; it was not detached or passed through.
  Slop has no guest IOMMU/VFIO stack. Same verdict for nouveau.
- Proprietary NVIDIA GPU support is not present. QEMU virtio-gpu.ko has
  reached probe success, but its GEM/KMS runtime remains incomplete and
  this is not a GPU-acceleration claim. Sound, Wi-Fi and USB function/class
  drivers beyond xHCI host + evdev mouse are also not present.
- Module signing enforcement, livepatch, parameters beyond the EDU path.
- Credible GPU path for a VM OS is virtio-gpu (QEMU
  virtio-gpu-pci/-gl present, in-tree virtio-gpu.ko exists):
  277 undef / 251 missing at first measurement, of which 117 are
  drm_* (real DRM core + dma-fence needed). Batch 1 (2026-12-14)
  resolves 135 generic-infra symbols. Batch 2 (same day, this
  commit) implements the full dma-fence/resv (12) + dma-buf (7)
  link set as a minimal functional core: signaled-bit tracking
  with callback dispatch, reservation tables with KERNEL<WRITE<
  READ<BOOKKEEP usage levels, buffer export/attach/pin/map against
  exporter ops (all struct layouts BTF-verified on 7.0.0-38).
  Batch 3 (same day, this commit) closes the link: DRM device
  lifecycle core is real (alloc/get/put/register/unplug/enter/exit
  with kref-synced registry, print passthroughs), the remaining
  GEM/KMS/atomic/vblank/syncobj/mm/EDID/helper/file-op symbols
  are clean -ENODEV/NULL stubs except for the minimal KMS successes
  needed to get through probe. 277/277 undefined symbols resolve
  (miss=0). Current QEMU `virtio-gpu-pci` test reaches
  `virtio: probe dev=16 OK`, services the first control-queue request,
  and unloads cleanly (isa-debug-exit 33). Full GEM rendering, atomic
  modesetting, scanout and accelerated userspace are not verified; the
  stubs remain the work list.
  Loader hardened in the same batch: __param accepted (defaults
  in effect), depends= warns instead of refusing (upstream finit
  semantics — resolution still fails loudly on truly-missing
  symbols), R_X86_64_PC64 applied, init-less library modules load.
  History: virtio_dma_buf.ko LOADS (rc=0); the first virtio-gpu.ko
  attempt originally failed cleanly on `drm_dev_unplug` before the
  symbol/KMS work. The later probe success is QEMU-testable with no
  host GPU dependency.

## Test mapping

- `tools/acceptance-test.sh` (device selftests: PCI, MMIO, IRQ, MSI).
- `tools/nvme-test.sh`, `tools/ahci-test.sh`, `tools/evdev-test.sh`.
- EDU vertical via the module test harness (see `docs/driver-compat.md`).
- Unmodified distro `.ko` load gate via `tools/kmod-test.sh`
  (finit/delete of distro virtio-rng.ko, no HW needed for load).

## Limits (must read)

- QEMU/KVM only; no bare-metal verification.
- Single published module profile; symbols outside it are refused.
- No power management, no suspend/resume, no hotplug.

## NVIDIA bring-up checkpoint (2026-12-16)

- Test artifact: `/tmp/opencode/kos/nvidia.ko`, NVIDIA 595.91.07,
  vermagic `7.0.0-38-generic SMP preempt mod_unload modversions `, 21,073,412 bytes.
- The old 4 MiB staging ceiling rejected it before ELF inspection. Module
  staging now grows on demand to a bounded 32 MiB-minus-one-page buffer;
  the section-to-frame table is sized from `SHF_ALLOC` pages instead of a
  fixed 256-entry array. Failed relocation now rolls mapped section pages
  back rather than indexing past that array or leaking them.
- Safe QEMU test contained no NVIDIA PCI device and did not detach host
  hardware. `finit_module` read/staged the full file, then correctly
  refused at the first unresolved export, `__tracepoint_sched_set_state_tp`,
  with `ENOEXEC`; test process exited 0 and QEMU exit was 33. After adding
  disabled static-key data, software IRQ disable-depth, registration-only
  empty platform-driver handling and no-chip GPIO results, the next clean
  refusals advanced through `down` (counting semaphore; rwsem adapters
  currently serialize readers and writers) to `mod_timer`. Log:
  `/tmp/slop-nvidia-sema2.log`.
- Timer work landed as real infrastructure: `struct timer_list` (BTF for
  7.0.0-38 vmlinux, size 40: `entry.next@0`, `entry.pprev@8`, `expires@16`,
  `function@24`, `flags@32`) is linked through its own hlist node, the
  BSP timer tick unlinks due timers into a claimed set and invokes
  callbacks outside the list lock, and `timer_delete_sync` waits for an
  in-flight callback. Exports: `timer_init_key`, `mod_timer`,
  `mod_timer_pending`, `timer_reduce`, `add_timer[_on/_local/_global]`,
  `timer_delete`, `timer_delete_sync`, `del_timer[_sync]`,
  `timer_shutdown[_sync]`. Also added `complete_all`/`completion_done`
  and `__SCT__cond_resched`/`__SCT__preempt_schedule` static-call
  trampolines. The next clean refusal is `register_chrdev_region`
  (`/tmp/opencode/nvidia-harness.log`, exit 33; test process exits 0);
  relocation inventory against current exports is 450 undef / 292 missing
  for `nvidia.ko`. These steps still do not indicate driver load/probe
  support.
- `modinfo` lists GSP firmware `nvidia/595.91.07/gsp_ga10x.bin` and
  `gsp_tu10x.bin`. The companion `nvidia-modeset`, `nvidia-drm`, and
  `nvidia-uvm` modules form a dependency stack; Slop has neither
  `request_firmware` support nor inter-module export resolution yet.
- A follow-up virtio-gpu QEMU regression still probes and unloads cleanly
  after the larger staging / dynamic frame-map changes
  (`/tmp/slop-nvidia-postsema-vgpu.log`, exit 33), including the IRQ,
  platform and GPIO compatibility paths.
- Remaining blocker is not the module file size: the proprietary stack has
  hundreds of unresolved kernel symbols across tracepoints, DRM, memory,
  DMA/IOMMU, firmware, driver model and userspace interfaces, plus real
  hardware bring-up. Do not add dummy exports to make `finit_module` appear
  successful. The host RTX 4060 remains bound to the host NVIDIA driver;
  no VFIO passthrough was attempted.

## Done: QEMU `edu` + normal-kbuild PCI `.ko` (via `tools/edu-test.sh`)

- Unmodified-kbuild `tests/kmod/edu.c` (1234:11e8, plain kbuild against
  distro 7.0.0-38 headers, same profile flags as slotest) registers via
  the real `pci_register_driver` export, matches the EDU device on
  profile A, probes (MMIO IDENT 0x010000EDU, DMA matrix, INTx IRQ vec
  0x58 verified, `edu full-ok dma+irq`), removes and unloads cleanly.
  KVM SMP1/SMP4 + TCG SMP1 PASS. Open question closed: probe dispatch
  for `.ko`-registered drivers works (not just in-kernel TEST_DRV).
  DONE (follow-up gate): reload 100x + fd-leak check in-gate
  (`tests/kmod/edutest.c` loops finit/delete 100x, asserts fd count
  flat; `tools/edu-test.sh` gates on `EDUTEST_OK 100x reload`).
  History note: virtio-blk presence + EDU initramfs once crashed
  boot post-devtmpfs reproducibly (page fault on unmapped
  0xffff900002800002, `movzx ecx,word[r9+2]`), worked around with
  a blk-free profile E; the crash stopped reproducing on current
  HEAD (10/10 EDU+virtio-blk boots green incl. full 100x reload),
  so the workaround was reverted (EDU back on profile A) and the
  episode is documented, not closed: no root cause found, no code
  change explains the flip. Binary forensics on the faulting rip
  identifies the instruction as `do_request_data`'s avail_idx read
  (`avail_slot`/`avail_idx` ring-index load in virtio_blk.rs), so a
  recurrence should start by logging RING base + qsize at that read
  (wild `size` vs unmapped ring page distinguishes the two
  hypotheses). Other suspects left standing: host-load dependent
  boot race, or stale-artifact correlation in the crash-era runs.
- **Unmodified distro `.ko` load** DONE (first: virtio-rng,
  `tools/kmod-test.sh`): 19 new exports (virtio driver registry,
  hwrng registry, IDA, completion/sWait, slab adapter, sg_init_one,
  stack guard + indirect thunk, random seed stub) let the distro
  7.0.0-38 virtio-rng.ko (26 undefs) finit/delete cleanly on
  KVM SMP1/SMP4 + TCG SMP1 (KMOD_OK, no HW needed for load;
  probe/idle without device is correct Linux behavior).
  Virtqueue data path returns clean errors until HW + backend
  exist (no fake success, no crash). Pattern for more drivers:
  survey undefs, implement exports, gate turns green.
- **Second distro `.ko` (virtio-input)**: +18 exports (thunk r8/rdx,
  __kmalloc_noprof, raw spinlock irqsave/restore over .ko ticket
  word, input core stubs, 4 more virtqueue ops) for 36 undefs;
  finit/delete clean on all 3 configs. Spinlock is real
  (test-and-set + Slop IRQ save/restore); input/virtqueue are
  clean-error stubs until HW + backend exist (load-level only).
- **QEMU `ivshmem-plain` + minimal in-tree consumer** DONE
  (`tools/ivshmem-test.sh`: in-kernel driver matches PCI 1af4:1110,
  maps largest MMIO BAR (shared window), exposes /dev/ivshmem0
  major 60 byte-offset read/write; guest loopback + host->guest
  (pre-written file) + guest->host (file verified post-run);
  TCG SMP1/SMP4 IVSHMEM_OK). KVM skipped: host KVM cannot register
  shared file-memory slots (`kvm_set_user_memory_region` abort) -
  environment limitation, not Slop. In-tree (not .ko): PCI framework
  + BAR mapping proof; .ko packaging already proven by EDU.
  MSI doorbell + `poll()` wakeup remain future (Track 5).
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

## virtio-gpu runtime bring-up (batch4-17, 2026-12-15)

Distro virtio-gpu.ko (277 undef, batch1-3 resolved all) now loads and
probes with real execution (no longer clean-fails at link).

- Slop-native virtio bus + modern transport (config/vring/IRQ stubs).
- PCI 64-bit BAR lo==0 fix (QEMU 0x7000000000).
- GS per-CPU compat: loader biases GS-prefixed PC32 relocs
  (__ref_stack_chk_guard, __preempt_count, cpu_number) to Slop
  PerCpuData fields (linux_canary, linux_preempt, cpu_index).
  Fixes stack-guard #PF.
- RSP-align naked trampolines for driver-called vectorized fns
  (printk, dma_resv_*, vt_find_vqs, schedule/timeout, msleep, etc.).
  Fixes movaps #GP from driver net-0 prologues (probe/init bodies
  keep entry alignment; standard entry misaligns their calls).
- Misaligned-call workaround for probe entry (DIAG-TMP, needs proper fix).
- kheap multi-page (contiguous frames) for 68KB vgdev; sg_alloc/kcalloc
  multi-page; kmem_cache_create returns real cache (fixes vbufs -12).
- vdev.features from HW; FEATURES_OK/DRIVER_OK set; status readback 0xf.
- find_vqs OK (2 queues, IRQ registered); used never advances (USED=0,
  KICK=0: driver bails before sending commands).
- vbufs alloc fixed (was -12 "failed to alloc vbufs" from NULL cache).

Status: finit rc=0, probe runs substantial init, delete rc=0, guest PASS 33
when IRQ blocked (-22 clean). With IRQ allowed: fetch #PF at
0x8004a0xx (unmapped, mid-instruction per .o disasm => control-flow
corruption, not a valid call site). No KICK/ADDSGS/config/devm/sg before
fault; no OOM/zero-size/large alloc failures. has_current_process runs
fine (not the fault site despite .map proximity; stub test unchanged).
Next: identify bad jump (likely uninitialized func ptr or corrupted return;
GDB memory access fails under KVM, need TCG or static trace).

## Fetch #PF at 0x8004axxx (current blocker, 2026-12-15)

After vbufs fix (kmem_cache real), init proceeds past vbufs alloc,
find_vqs OK (2 queues), IRQ 88 registered, then fetch #PF at
0x8004a0xx (unmapped, mid-instruction per .o disasm => control-flow
corruption, not a valid call site). No KICK/ADDSGS/config/devm/sg;
no OOM/zero-size/large alloc failures; no STO/SCHED/VIRQ (no waits/
yields/IRQs). has_current_process runs fine 3578x (not the fault site
despite .map proximity; stub test unchanged). Trampolines verified
correct (align math + restore). IRQ block avoids fault (clean -22),
so fault is post-IRQ-registration init code (pure driver-internal,
no my-function calls before fault). Suspect bad indirect call/return
(uninitialized func ptr or corrupted stack; canary intact so not
classic stack smash). GDB memory access fails under KVM (need TCG
or static trace). Next: identify jump site via binary trace or
disable-and-bisect init phases.

## Fetch fault follow-up (2026-12-15)

- has_current_process runs fine 3578x (hot path, usercopy/idt); stub test
  unchanged fault addr, so NOT the fault site (.map proximity misleading).
- Trampolines verified correct (align math + restore); schedule movaps gone.
- No STO/SCHED/VIRQ/KICK/ADDSGS before fault (no waits/yields/IRQs/cmds).
- USED=0, KICK=0 persist (driver bails before sending; no QEMU response needed).
- Fault 0x8004axxx stable across rebuilds (mid-instruction per .o => control
  corruption, not valid call). IRQ block avoids it (clean -22), so fault is
  post-IRQ-registration init code (pure driver-internal, no my-calls).
- GDB memory access fails under KVM (cannot inspect; need TCG or static trace).
- INDIRECT thunks are plain jmp (in .rdata, but direct map has no NX so OK).
- Stack canary intact (no __stack_chk_fail), so not classic stack smash.
- Next: static trace init post-find_vqs (find indirect call sites), or
  TCG+GDB with working memory access.

## virtio-gpu -19 status (2026-12-15)

Probe completes cleanly with rc=-19 (ENODEV), guest PASS 33, no crashes.
find_vqs OK (2 queues), IRQ registered, vbufs allocated, might_resched OK.
No KICK/USED (driver bails before sending commands), no config reads via
ops (vt_get never called; num_scanouts=1 verified via direct read).
-19 cause: QEMU 8.2.2 lacks working 3D (blob=on fails to boot even with
hostmem; virgl option absent/broken: hw-display-virtio-gpu-gl.so missing
qemu_egl_display). Driver likely requires VIRGL/BLOB/CONTEXT for full
bring-up; 2D fallback either absent in this version or needs unimplemented
GEM/KMS paths. Faking VIRGL bit does not change -19 (not the gate).
Fetch #PF (has_current_process+0xc1, mid-insn) was fixed by removing
tail-call in yield_now (jmp->call+ret) and might_resched no-yield workaround.
Naked RSP-align trampolines verified (no movaps faults). GS per-CPU verified.
Next: virgl-capable QEMU (different env) for rc=0, or implement 2D KMS path.

## virtio-gpu rc=-19 stable (2026-12-15)

- Fetch #PF resolved: tail-call in yield_now (`jmp` to schedule) jumped to
  garbage (mis-relocated? or RSP misalignment via tail-call not adjusting
  RSP); replaced with normal call+YLD2 marker. might_resched no-yield
  workaround also avoids schedule path (advisory preemption, safe to skip).
- Probe now runs fully: find_vqs OK (2 queues), IRQ OK, vbufs OK (kmem_cache
  real), might_resched OK, returns -19 ENODEV cleanly, guest PASS 33.
- -19 cause: QEMU 8.2.2 lacks working 3D (blob=on fails to boot; virgl
  option absent/broken: hw-display-virtio-gpu-gl.so missing symbol).
  Faking VIRGL bit does not change -19 (not VIRGL-gated? Or needs BLOB/
  CONTEXT which also missing). Likely requires 3D-capable QEMU for rc=0;
  2D path either absent in this driver version or needs unimplemented GEM/KMS.
- No KICK/USED (driver bails before sending commands), no config reads via
  ops (vt_get never called; num_scanouts=1 verified via direct read).
- Status: infrastructure complete and correct (clean load/probe/unload,
  no crashes, proper error propagation). rc=0 needs virgl/blob QEMU
  (environment) or 2D GEM/KMS implementation (future work).

## -19 root-cause exclusion (2026-12-15)

Probe returns clean -19 (ENODEV) after find_vqs OK + IRQ OK + vbufs OK +
might_resched x2 (no fetch fault with yield skipped). Ruled out:
- VIRGL missing: forcing bit0=1 via check_offered still -19 (not VIRGL-gated).
- KMS -19 stubs (drm_crtc/encoder/connector_init etc.): never called
  (no STUB19 prints), so -19 precedes KMS init.
- drm_dev_register: never called (no print), so not -19 source.
- vt_get (config reads): never called (no GET prints); num_scanouts=1
  verified via direct MMIO read, but driver never queries it via ops.
  Thunk at 0xc3f (config read) never runs (no thunk log beyond find_vqs).
- Alloc failures: none (no OOM/zero-size/large/kcalloc prints; kmem_cache
  real, sg multi-page, kheap multi-page all working).
- might_resched x2 both return cleanly (MR+MRret, no yield thanks to
  no-yield workaround; YLD never runs post-find_vqs).
Conclusion: -19 comes from driver-internal check after 2nd might_resched,
before first config read/KICK, without calling any Slop function.
Likely candidates (unverified): num_vbufs==0 check (but vbufs alloc'd?),
VIRGL-independent capability check, or QEMU without 3D (blob/virgl
unavailable/broken here) causing capability-based refusal. Next: binary
trace init 0xc78..0xc3f region (mov-only? verify no hidden branch) or
accept -19 as correct for headless 2D-less QEMU and focus on GEM/KMS for
future virgl-capable environment.

## -19 root cause narrowing (2026-12-15, continued)

- KMS inits (drm_crtc/encoder/connector_init) are NOT called during probe
  (no STUB19 prints; drm_err19_4 macro instrumented). So -19 precedes KMS.
- drm_mode_config_init returns 0 (real minimal init, BTF-verified layout).
  No effect on -19 (still -19), so not the blocker (or not reached?).
- Thunk calls logged: only find_vqs via thunk (0x80003730). No config-read
  thunk (0xc3f) ever runs => init bails before first config read, OR
  jumps over it (no branches found in disasm 0xc1b-0xc3f, straight movs).
- might_resched x2 both return cleanly (no yield since workaround).
  After 2nd MRret, no my-function calls, no KICK/config/devm/sg, clean -19.
- Conclusion: -19 comes from pure driver-internal check after 2nd might_resched
  and before 0xc3f thunk, with no Slop calls in between (impossible per disasm
  unless branch was missed, or fault-free early bail via r12 (initial -19
  never overwritten => init never reaches code that sets r12=0? But alloc_vbufs
  should set r12... unless alloc_vbufs not reached? But KCC (kmem_cache) ran,
  indicating alloc_vbufs started. Contradiction unresolved; needs binary trace
  with working debugger).

## Thunk verification + -19 narrowing (2026-12-15)

- Naked thunk_rax logs target: only find_vqs (0x80003730) logged; 0xc3f/0xc9c
  config-read thunks never fire (no GET logs). Init reaches might_resched
  x2 (0xc1b, 0xc78, both return cleanly) then returns -19 without config reads.
- vdev->config verified correct (0xffffffff809bac30 = VIRTIO_CONFIG_OPS);
  ops[0] == vt_get verified (0x80015a02/0x80015b7a across builds).
  Thunk would work if reached, but init skips 0xc3f (no branches found in
  0xc1b-0xc3f disasm; straight movs). Contradiction unresolved - likely
  disassembly misaligned or alternate path not traced.
- has_current_process+0xc1 fetch fault GONE after tail-call removal +
  might_resched no-yield workaround (was schedule path misalignment).
  Current -19 is clean (no crash), guest PASS 33, finit/delete rc=0.
- Next: binary trace 0xc1b->0xc3f with working debugger, or accept -19 as
  correct for headless no-3D QEMU (VIRGL/BLOB unavailable; 2D needs KMS).

## Thunk verification + stable -19 (2026-12-15, evening)

- Naked thunk_rax logs all indirect calls: find_vqs (0x80003730),
  vt_get x2 (0x80015b7a, config reads work, GET printed), unknown
  0x800134f7 (mid-vring_interrupt per .map? likely stale mapping;
  no crash, returns cleanly). No other thunks.
- vdev/config/ops verified correct in find_vqs (vdev==vgdev+8,
  config==ops table, ops[0]==vt_get). Thunk targets valid.
- Probe: find_vqs OK, IRQ OK, vbufs OK (kmem_cache real), might_resched x2
  (no yield, returns cleanly), 2x config reads OK, 4th thunk OK,
  then clean -19, guest PASS 33. No fetch faults (tail-call + no-yield
  fixes hold across rebuilds).
- -19 persists despite VIRGL/BLOB forcing, KMS stubs never called,
  drm_dev_register never called, no alloc failures. Likely correct
  refusal for headless no-3D QEMU (needs verification with virgl).


## NVIDIA 0-missing + virtio-gpu full probe/unload (2026-12-16)

- `nvidia.ko` (595.91.07, 7.0.0-38): all 450 undefined symbols resolve
  (0 missing). QEMU no-GPU guest runs real nvlink/RM init through
  `rm_init_rm()`, logs `NVRM: No NVIDIA GPU found.`, fails init with
  `-ENODEV`, and `delete_module` returns cleanly (guest exit 33; no
  #PF/#GP). Implemented for this: real workqueue/hrtimer/timer_list
  callbacks from the BSP timer tick, completion/semaphore/kthread
  primitives, char/cdev/class/device + procfs cookies, PCI config/caps/
  save-restore, PM/clk/devfreq/OPP/ICC/ACPI/GPIO stubs with honest
  errors, crypto/ECC/MPI honest `-ENOSYS`, firmware `-ENOENT`, fake
  current/kernel task structs, GS `numa_node`/`const_current_task`,
  `pv_ops` MSR/IRQ/CPUID hooks, and `__GFP_ZERO` honoring. (%s printf
  varargs remain register-only as documented.)
- Data-symbol classification fixed for module exports: Linux 7.0's
  `__num_possible_cpus` and `random_kmalloc_seed` are variables, not
  functions; exporting trampoline code bytes for them made RM read a
  bogus huge allocation size. Both are now real data-address exports
  (verified against host `/proc/kallsyms` + `System.map-7.0.0-38`).
- Export-entry stack alignment is now systematic: all 617 non-naked
  exported functions go through generated `kernel/export_align.rs`
  SysV trampolines (16-byte-aligning RSP before entering Rust; stack
  args copied for the >6-arg cases), avoiding `movaps` #GP when
  distro modules (built with kernel stack alignment) call SSE-spilling
  compat functions. Naked/aligned wrappers stay direct.
- Fixed a latent scheduler context-switch bug exposed by long module
  waits: `switch_context`/`switch_context_nosave` now save/restore
  RFLAGS (`pushfq`/`popfq`) per task (`build_kernel_stack`/`prime_idle`
  seed IF=1 frames). Previously a waiting task in `sti; hlt; cli`
  yielded with IF=0 and leaked cleared interrupts into the next task,
  wedging `schedule_timeout` polling loops.
- QEMU `virtio-gpu-pci` regression re-verified end-to-end after these
  changes: `/tmp/opencode/ko-harness.sh vgpu 70` → `VGPU_SHIM_OK`,
  `virtio: probe dev=16 OK`, `vgpu-check: finit virtio_gpu rc=0`,
  `VGPU_LOADED`, `VGPU_UNLOADED`, delete both modules rc=0, exit 33.
  `tools/check-source.sh` passes.
- Remaining gaps unchanged: no real NVIDIA hardware/VFIO validation, no
  GPU acceleration claim for virtio-gpu (GEM/KMS runtime stubs remain),
  no firmware loader, no full DRM atomic KMS / UVM MMU backend.


## NVIDIA companion stack: module-to-module exports + 0-missing (2026-12-16)

- Loader module-to-module exports: after applying relocations, each loaded
  module's `__ksymtab`/`__ksymtab_gpl` entries (PREL32 kernel_symbol layout)
  are parsed into a 512-entry registry keyed by owner base. Undefined
  symbols resolve against kernel exports first, then loaded-module exports;
  entries are removed on init failure/unload. Data and function exports both
  work (`prod.ko`/`cons.ko` QEMU pair test verifies function + data values,
  load order, and clean unload; temporary, not committed).
- Loader dynamic section tables: `nvidia-modeset.ko` has 1296 ELF section
  headers (previously refused by the fixed 128-section limit). SHF_ALLOC
  layout state is now heap-allocated per shnum (bounded 4096); the loader
  maps all sections correctly (modeset uses 915 pages).
- Companion inventory with kernel + module exports: nvidia-modeset 106 undef
  / 0 missing (adds `nvidia_get_rm_ops` from nvidia.ko plus backlight/ACPI-
  video/freezer/param_ops_bool/uint/`__x86_indirect_thunk_rbp`),
  nvidia-drm 259 / 0, nvidia-uvm 328 / 0, nvidia-peermem 3 / 0.
- New `kernel/nvidia_compat.rs` covers nvidia-drm/nvidia-uvm link needs:
  real bitmap operations (and/andnot/or/clear/set/complement/equal/
  intersects/subset/shift), `_find_last_bit`, `_find_next_zero_bit`,
  `__sw_hweight32/64`, generic `sort`, `strrchr`, `vzalloc_noprof`,
  `krealloc_node_align_noprof`, `memset_io`, `cancel_delayed_work`,
  `drm_property_blob_get`, cpumask/zero-page/memcg/param-ops data exports.
  DRM atomic/KMS helpers provide link-compatible minimal behavior; UVM
  MMU-notifier/migration/GUP/pagemap interfaces return honest errors
  (`-EOPNOTSUPP`) or no-op for unsupported runtime features. `dma_fence_
  {add_callback,signal,default_wait}`, `drm_dev_unregister`,
  `_raw_read_{lock,unlock}`, `mutex_{trylock,is_locked}` added to the
  existing compat core.
- Runtime QEMU validation with temporary fake nvidia export module (not
  committed): real distro `nvidia-modeset.ko` loads rc=0, real
  `nvidia-drm.ko` loads rc=0 (`[drm] [nvidia-drm] No NVIDIA GPUs found`),
  both unload cleanly; exit 33. `nvidia-uvm.ko` resolves all symbols,
  reaches its global init/kthread setup and exits `-ENODEV` in the fake
  no-RM/no-GPU environment (not a hardware/UVM claim). Regression:
  unmodified `nvidia.ko` still reaches `No NVIDIA GPU found` + clean
  `-ENODEV` (exit 33); `virtio-gpu.ko` probe/unload regression PASS;
  `tools/check-source.sh` PASS.
- Still no real NVIDIA hardware/VFIO validation, no auto-loading of
  `depends=`, no module-unload reference counts, no GSP firmware loader,
  and no full DRM atomic/KMS or UVM MMU/migration implementation. Those
  remain prerequisites before a real GPU can be initialized.

## Real RTX 4060 Laptop GPU via VFIO: unmodified NVIDIA 595.91.07 initializes (2026-12-16)

- Host setup for hardware validation: Mint desktop moved to the Intel iGPU
  (modesetting/iris); the RTX 4060 Laptop GPU (`10de:28a0`, `0000:01:00.0`)
  and its HDA audio function (`0000:01:00.1`) are bound together to
  `vfio-pci` (IOMMU group 14) and passed to QEMU q35 with `-m 2048M`.
- Guest Slop/MNU boots with the unmodified distro module set and the 73 MB
  GSP firmware embedded at `/lib/firmware/nvidia/595.91.07/gsp_ga10x.bin`.
  `nvidia.ko` loads, probes the real GPU, reads/validates BARs, loads GSP
  firmware, takes real MSI interrupts, and `/dev/nvidia0` opens successfully.
  `nvidia-modeset.ko`, `nvidia-drm.ko`, and `nvidia-uvm.ko` also load and
  initialize on the real GPU (`rc=0`), and `/dev/nvidiactl` opens.
  `nvidia-peermem.ko` returns `-EINVAL` as built (its `NV_MLNX_IB_PEER_MEM_
  SYMBOLS_PRESENT` branch is absent in this distro build), which is expected
  and unrelated to GPU use. The test exits QEMU via debug-exit 33.
- Linux char-device ioctl bridge verified on the real GPU: issuing
  `NV_ESC_CHECK_VERSION_STR` (`_IOWR('F', 210, nv_ioctl_rm_api_version_t)`)
  on `/dev/nvidiactl` returns `rc=0`, `reply=1` (recognized), and
  `versionString="595.91.07"`, exercising `file_operations.unlocked_ioctl`,
  kernel/user copies, and the live RM.
- Linux compatibility fixes required to get there:
  - `pci_find_capability` read the capability ID from `off+1` instead of
    `off`; fixed so MSI (and MSI-X when present) is discovered and the GPU
    uses MSI vector 0x50 instead of falling back to INTx.
  - PCI BAR discovery now disables memory/IO decode while probing BAR sizes
    (like Linux `pci_read_bases`), avoiding QEMU/KVM errors when assigning
    temporary all-ones BAR addresses on a VFIO device.
  - `pci_dev.class` uses the 24-bit class-code encoding (config >> 8);
    `resource.flags` keeps the raw PCI BAR type bits (`0x4` 64-bit, `0x8`
    prefetch, `0x1` IO) alongside `IORESOURCE_*` bits as NVIDIA expects.
  - Linux PCI driver registration deduplicates vendor/device pairs before
    handing IDs to the Slop PCI core (class-distinguished NVIDIA entries
    otherwise probed the same GPU twice).
  - `devm_clk_bulk_get_all` returns 0/NULL clocks on a non-DT x86 machine
    instead of `-ENODEV`, avoiding an NVIDIA unsigned-loop NULL dereference.
  - CPU `boot_cpu_data` is populated from real CPUID (PAT bit), enabling
    NVIDIA's PAT support; `shrinker_alloc` returns a real zeroed object so
    NVIDIA's system-memory page-pool setup succeeds instead of taking a
    failed-init cleanup path.
  - Linux `node_states` uses 1024-bit nodemasks (6×128 B), `node_data` is a
    1024-entry pointer table, and node 0 has a present-pages value so
    `get_num_physpages()` works.
  - `vmemmap_base` is backed by a direct-map contiguous 64 MiB fake
    `struct page` region (64-byte `struct page`, 1M PFN capacity), making
    NVIDIA's inline `pfn_to_page()`/`page_to_nid()` accesses real memory.
  - `sg_alloc_table_from_pages_segment` supports arbitrary segment counts
    instead of a 64-entry fixed stack cap.
  - Linux char-device `file_operations` bridge: per-open `struct file`,
    `struct inode` (Linux `i_rdev` encoding) and `address_space` layouts,
    invoking driver `open`/`unlocked_ioctl`/`release` from Slop's fd layer.
  - Linux IRQ primary handlers run with `HARDIRQ_OFFSET` in per-CPU
    `preempt_count`; without it, `spin_unlock`→`preempt_enable` inside
    NVIDIA's ISR scheduled away in interrupt context and hung.
- Verification log: `/tmp/opencode/gpu-harness.log` (temporary harness, not
  committed). `tools/check-source.sh` passes. Remaining gaps for full use:
  actual NVIDIA user-space ioctls/allocations, DRM/KMS atomic modesetting,
  UVM MMU/migration backend, and `nvidia-peermem` RDMA support are not yet
  exercised; one non-fatal `rs_server.c:879` lock-state assertion appears
  during init.

## UVM userspace entry point on real RTX 4060 (2026-12-16)

- `/dev/nvidia-uvm` (UVM dynamically allocated char major 229 in this boot,
  minor 0) opens successfully and `UVM_INITIALIZE` (`0x30000001`) returns
  `rc=0`, `rmStatus=NV_OK (0x0)`. This verifies UVM's char-device open/ioctl
  path, `current->mm` access, rwsem/mmap_lock compatibility, and the
  `__mmu_notifier_register` registration path.
- New compatibility pieces for UVM initialization:
  - fake per-task `mm_struct` backing (`mm_count@0`, `mm_users@0x84`,
    `mmap_lock@0x190`, `mm_lock_seq@0x1d0`, `pgd`, `task_size`) exposed via
    `task_struct.mm/active_mm` for user-context `current->mm` users.
  - `down_read/write` and trylocks mirror lock state into
    `rw_semaphore.count@0` (writer bit 1; readers nonzero with bit0 clear),
    cleared on unlock, so module-inline `rwsem_is_locked()` assertions work.
  - `__mmu_notifier_register` returns success without a real notifier
    backend (HMM/pageable page-fault migration remains unsupported).
- Current limits for CUDA/3D: UVM initialization succeeds, but actual RM
  allocation/context ioctls (`NV_ESC_RM_CONTROL`/`NV_ESC_RM_ALLOC` via
  `NV_ESC_IOCTL_XFER_CMD`), GPU registration into UVM, CUDA userland,
  DRM/KMS atomic modesetting, and real rendering are not yet exercised or
  implemented. `nvidia-peermem` remains unavailable in this distro build.
- Verification log: `/tmp/opencode/gpu-harness.log`, QEMU debug-exit 33;
  `tools/check-source.sh` passes.

## CUDA context creation on real RTX 4060 (2026-12-17)

- Unmodified `libcuda.so.595.91.07` now completes CUDA initialization and
  context creation against the real GPU:
  - `nvidia.ko`, `nvidia-modeset.ko`, `nvidia-drm.ko`, and `nvidia-uvm.ko`
    load with `rc=0`; `/dev/nvidiactl`, `/dev/nvidia0`, and `/dev/nvidia-uvm`
    are created.
  - `cuInit(0)` returns 0, `cuDeviceGetCount` reports 1 device,
    `cuDeviceGetName` reports `NVIDIA GeForce RTX 4060 Laptop GPU`,
    `cuCtxCreate` returns 0 with a non-NULL context, and
    `cuCtxDestroy` returns 0.
- Compatibility fixes required for context creation and UVM memory setup:
  - Implemented `pin_user_pages`/`unpin_user_page` over Slop's VM and frame
    refcounts. User pages are faulted on demand, pinned by incrementing the
    frame refcount, and returned as fake vmemmap `struct page *` tokens;
    unpin releases the frame. `os_lock_user_pages()` now pins anonymous user
    pages and no longer falls back to `os_lookup_user_io_memory()`.
  - Fixed `_find_next_bit()` for non-64-bit-aligned offsets, which caused
    `uvm_va_space_get_gpu_by_uuid()` to miss GPU id 1 and fail
    `UVM_REGISTER_GPU_VASPACE` with status `0x26`.
  - `init_arch_compat()` now programs `IA32_PAT` entry 1 as write-combining;
    QEMU's reset PAT made NVIDIA cache-mode setup return
    `NV_ERR_NOT_SUPPORTED`.
  - `FAKE_TASK` pid/tgid is updated per context switch, avoiding RM's
    recursive GPU-alloc-lock assertion caused by all tasks sharing the
    module-init task identity.
  - Zero-size `kmalloc`/`kzalloc`/`kcalloc`/`kmemdup`/`krealloc`/`vmalloc`
    allocations return Linux `ZERO_SIZE_PTR` (`16`), with matching free/size
    handling; this fixed `UVM_REGISTER_CHANNEL` returning
    `NV_ERR_NO_MEMORY`.
  - Char-device `mmap` now retains a Linux `vm_area_struct` per mapping and
    runs `vm_ops->close` when a mapping is replaced or unmapped (completion
    requests are drained after syscall dispatch). This fixed `UVM_FREE` of
    the semaphore pool returning `0x1f`.
  - Module-lock table expanded to 8192 hash-probed entries and waitqueue
    heads split into a separate table to avoid spurious table-full aliasing.
- Verification log: `/tmp/opencode/cuda-harness.log` (clean diagnostic build,
  157 lines; QEMU still exits through harness timeout 124 after the test
  finishes). `tools/check-source.sh` passes.
- Remaining gaps: `find_vma_intersection`/`follow_pfnmap_start` user-IO
  mapping lookup is still a stub (the context path no longer reaches it);
  CUDA memory allocation/copies/kernel launch, GPU UVM fault/migration
  backends, DRM/KMS atomic modesetting, and real rendering are not yet
  exercised.

## CUDA runtime and kernel execution on real RTX 4060 (2026-12-17)

- Both the driver API and the runtime API now execute GPU work end-to-end:
  - Driver API: `cuMemAlloc` (1 MiB), `cuMemcpyHtoD`/`cuMemcpyDtoH` round
    trip (`ok=1`), `cuModuleLoadData` of an `sm_89` cubin,
    `cuModuleGetFunction("add_one")`, `cuLaunchKernel` with a 1024×256 grid
    over 262144 elements (`CU_KERNEL_RESULT ok=1`), `cuModuleUnload`, and
    `cuMemFree` all returned 0.
  - Runtime API (`nvcc`-compiled test using `cudaMalloc`, `cudaMemcpy`,
    `<<<...>>>`, `cudaDeviceSynchronize`, `cudaFree`): `cudaGetDeviceCount`
    reported 1, the same 262144-element `add_one` kernel returned
    `RT_RESULT ok=1`, and the process exited 0.
  - Pinned host memory: `cudaMallocHost` plus H2D copy, GPU `add_one`, and
    D2H copy succeeded (`RT_PINNED_RESULT ok=1`), exercising the
    `pin_user_pages`/frame-refcount path beyond context creation.
- At this stage managed memory was not coherent: `cudaMallocManaged` returned 0
  and kernel synchronization returned 0, but host-visible contents remained
  unchanged (`RT_MANAGED_RESULT ok=0`). This was fixed by the CPU-fault/VMA
  work recorded below; the `UVM_INIT_FLAGS_DISABLE_HMM` workaround is still
  required for UVM initialization.
- Verification log: `/tmp/opencode/cuda-harness.log` (166 lines; QEMU still
  exits through harness timeout 124 after the test finishes).
  `tools/check-source.sh` passes; temporary test binaries live in
  `/tmp/opencode/cuda-test`, `/tmp/opencode/cuda-rt-test`, and
  `/tmp/opencode/cuda-driver-test`.

## CUDA managed memory and VMA fault path on real RTX 4060 (2026-12-17)

- Managed memory is now coherent across CPU and GPU:
  `cudaMallocManaged` + host initialization + `add_one` GPU kernel +
  `cudaDeviceSynchronize` produced `RT_MANAGED_RESULT ok=1` (`7001..269144`),
  and a subsequent D2D/D2H copy also matched (`RT_MANAGED_COPY_RESULT ok=1`).
  The regular and pinned-host tests continue to pass.
- Compatibility work enabling UVM CPU faults and migration:
  - User-page faults now consult the VMA's Linux `vm_ops->fault` before
    falling back to Slop's anonymous demand pager. A new
    `task::fault_user_page` snapshots the VMA under the process lock, releases
    it, constructs the Linux 7.0 `struct vm_fault` layout (`vma`, `pgoff`,
    page-aligned `address`, `real_address`, `flags`) and invokes the driver
    callback with interrupts enabled. This lets UVM run its managed-memory
    CPU fault handler outside Slop's process lock.
  - `vm_get_page_prot()` now maps Linux VMA flags to x86 PTE protection bits
    (present/user/write/NX), and char-device VMAs initialize `vm_page_prot`
    from those flags.
  - `vm_insert_page()` maps the driver-provided `struct page` directly into
    the current address space without reacquiring the process lock.
  - `unmap_mapping_range()` now walks the VMA ledgers of all live processes,
    matches the fake `address_space`, and zaps the corresponding user PTEs so
    UVM can invalidate stale CPU mappings before migration or protection
    upgrades.
  - The fake `task_struct` now has a valid kernel stack (`stack@0x20`) for
    `KSTK_EIP(current)` / `task_pt_regs()` reads used by UVM's perf-event
    fault notification, and the UVM CPU fault sets a fake read-lock state on
    `mmap_lock` for `uvm_assert_mmap_lock_locked()`.
  - `find_vma_intersection()` and `follow_pfnmap_start()` now resolve backed
    VMAs and report their PFN/protection state instead of returning stubs.
- Verification log: `/tmp/opencode/cuda-harness.log` (171 lines; QEMU exits
  via harness timeout 124 after `RT_DONE`). `tools/check-source.sh` passes.
- Remaining gaps: `UVM_INIT_FLAGS_DISABLE_HMM` is still required, and
  pageable-memory/HMM/mmu-notifier backends, DRM/KMS atomic modesetting,
  real rendering, and `nvidia-peermem` remain unimplemented or untested.
  `memremap_pages`/`request_free_mem_region` now return `-ENOSYS` error
  pointers, so a non-HMM-disabled UVM init fails cleanly instead of
  dereferencing NULL.
- Additional CUDA validation (same real GPU):
  - Driver VMM: 2 MiB allocation granularity, `cuMemCreate`,
    `cuMemAddressReserve`, `cuMemMap`, `cuMemSetAccess`, kernel execution
    on the mapped VA (`CU_VMM_RESULT ok=1`), `cuMemUnmap`,
    `cuMemAddressFree`, and `cuMemRelease` all returned 0.
  - `cuMemHostRegister` on a malloc buffer, `cuMemHostGetDevicePointer`,
    and `cuMemHostUnregister` all returned 0.
  - Runtime streams/events and UVM prefetch: `cudaStreamCreate`,
    `cudaEventCreate`, `cudaMemPrefetchAsync` to the GPU, stream kernel
    launch, event synchronization, and managed results all returned 0
    (`RT_MANAGED_RESULT ok=1`).

## nvidia-smi and kernel-thread CR3 lifetime on real RTX 4060 (2026-12-17)

- Unmodified `nvidia-smi` now runs end-to-end against the real GPU and exits
  0, reporting Driver Version `595.91.07`, CUDA Version `13.2`, GPU 0
  `NVIDIA GeForce RTX 4060 Laptop GPU`, 8188 MiB total memory, 53C, P3,
  7W/35W, and no running compute processes.
- Root cause fixed: kernel threads created by `spawn_kernel()` and
  `spawn_kernel_arg()` captured `PageTableRoot::current().pml4` (the
  caller's user CR3). When the loading process later `execve`d and freed its
  old PML4, those kthreads retained a dangling CR3 and caused a triple fault
  on the next context switch. Kernel threads now pin `KERNEL_CR3` (the
  persistent bootstrap root) like Linux kthreads.
- Validation: `/tmp/opencode/nvsmi.c` loads the module stack and execs
  `/bin/nvidia-smi`; QEMU returns debug-exit 33. The CUDA runtime test
  (including managed memory, streams, events, and prefetch) still passes
  (`RT_DONE`, 173-line log); `tools/check-source.sh` passes.

## Vulkan/EGL compute and process-teardown CR3 lifetime on real RTX 4060 (2026-12-17)

- The module alias window moved from `0xffffffff90000000` to
  `0xffffffffc0000000` (`ALIAS_MBASE = ALIAS_KBASE + 1 GiB`) so the embedded
  initramfs/kernel image can grow past 256 MiB without colliding with the
  64 MiB module area. Existing modules still load with PC32 relocations
  resolved.
- Vulkan compute now runs through the unmodified NVIDIA driver and libGLX/
  EGL stack:
  - Vulkan loader loads `nvidia_icd.json` / `libGLX_nvidia.so.0`, initializes
    the NVIDIA ICD (`vkCreateInstance` rc=0), and enumerates the RTX 4060
    (`NVIDIA GeForce RTX 4060 Laptop GPU`, API 1.4.329, vendor 0x10de,
    device 0x28a0, six queue families).
  - Feeding GLSL via `glslangValidator` produced SPIR-V; a Vulkan compute
    pipeline dispatched a shader that filled 262,144 output words. Results
    verified `VKC_RESULT ok=1 out0=5001 outlast=5256`, followed by
    `VKC_DONE` and clean process exit (QEMU debug-exit 33).
  - Required host runtime pieces included `libvulkan.so.1`, `libGLX_nvidia`,
    NVIDIA GL/EGL/TLS/Vulkan compiler libraries, X11/xcb dependencies,
    `libEGL.so.1`, `libGLdispatch.so.0`, `libEGL_nvidia`,
    `libnvidia-eglcore`, Vulkan ICD JSON, and GLVND/EGL external-platform
    JSON files.
- Fixed the process-exit triple fault after Vulkan teardown:
  - `Process::teardown_exit` activates the bootstrap kernel page tables and
    frees the user PML4, but the scheduler's `Task.cr3` still held the freed
    user CR3. When the timer interrupt preempted during descriptor close,
    `apply_arch_state()` reloaded the freed CR3 and execution faulted.
  - Teardown now binds the current task's saved CR3 to `bootstrap_cr3`
    before recycling the address space. Descriptor closing was also deferred
    to `TeardownTail::finish()` after the process-table lock is released,
    because NVIDIA release callbacks enable interrupts; holding `PROCS`
    across them caused timer-path lock inversion.
  - Clean validation: `/tmp/opencode/cuda-harness.sh` exits 33 with
    `VKC_DONE`, `resources: reclaimed pid=4 fds=4 ...`, and
    `process address space reclaimed status=0 vector=0`; no teardown fault.
- Vulkan offscreen graphics validation now passes on the real RTX 4060:
  - `vkgfx.c` creates a `B8G8R8A8_UNORM` 64x64 color-attachment image,
    renders a fullscreen triangle through a vertex/fragment pipeline into a
    render pass, copies the image to a host-visible buffer, and reads the
    pixels back.
  - Result: `VKG_RESULT ok=1 b=191 g=127 r=64 a=255`,
    `VKG_UNIFORM ok=1`, `VKG_DONE`; all 4096 pixels matched and QEMU exited
    33 (`resources: reclaimed pid=4 fds=4 ...`, status 0). Sources are
    `/tmp/opencode/vkgfx.c`, `vkgfx_vs.glsl`, and `vkgfx_fs.glsl`.
- EGL/OpenGL ES offscreen rendering also passes on the real RTX 4060:
  - `eglprobe.c` enumerates one NVIDIA EGL device via `eglQueryDevicesEXT`,
    initializes EGL 1.5 (`EGL_PLATFORM_DEVICE_EXT`), creates a 64x64 pbuffer
    and an OpenGL ES 2 context, clears to `(0.2, 0.4, 0.6, 1.0)`, and reads
    back the center pixel with `glReadPixels`.
  - Result: `EGL_INIT device ok 1.5 vendor='NVIDIA'`;
    `EGL_GL vendor='NVIDIA Corporation' renderer='NVIDIA GeForce RTX 4060
    Laptop GPU/PCIe/SSE2' version='OpenGL ES 3.2 NVIDIA 595.91.07'`;
    `EGL_RESULT ok=1 r=51 g=102 b=153 a=255 err=0x0`; `EGL_DONE ok=1`.
    QEMU exited 33 with clean process reclamation. This required adding
    GLVND `libGLESv2.so.2` and `libGLESv2_nvidia.so.2` alongside the
    existing EGL/NVIDIA libraries in the test manifest.
- Remaining gaps: Vulkan swapchain/DRM/KMS presentation and window-system
  EGL/GLX paths on the real GPU, HMM/pageable memory (UVM HMM disable flag
  still required), and `nvidia-peermem` remain to be implemented and
  validated.
## UVM HMM and pageable GPU memory on real RTX 4060 (2026-12-17)

- Direct GPU access to ordinary pageable `malloc` memory now works:
  - CUDA runtime test extended with a pageable host buffer (`malloc(4096 *
    sizeof(unsigned int))`), host initialization, `add_one<<<>>>`, device
    synchronize, and host readback:
    `RT_PAGEABLE_LAUNCH rc=0`, `RT_PAGEABLE_SYNC rc=0`,
    `RT_PAGEABLE_RESULT ok=1 out0=11001 outlast=15096`, `RT_DONE`.
  - Full runtime regression in the same run: regular device memory
    (`RT_RESULT ok=1`), managed memory (`RT_MANAGED_RESULT ok=1`,
    `RT_MANAGED_COPY_RESULT ok=1`), and pinned host memory
    (`RT_PINNED_RESULT ok=1`) all pass with clean process reclamation and
    QEMU debug-exit 33 (`fds=37`, `mmap_areas=92`).
- Compatibility work enabling pageable/HMM:
  - Expanded the fake `vmemmap` to 16 GiB PFN space (4M `struct page`s,
    256 MiB) so system RAM and a fake HMM `devmem` range can coexist.
  - Implemented fake HMM/devmem support in `nvidia_compat.rs`:
    `request_free_mem_region`, `memremap_pages` (populating `ZONE_DEVICE`
    page flags/pgmap/refcounts), `zone_device_page_init`, `find_vma`,
    `hmm_range_fault`, minimal `mmu_interval_notifier_*`, `migrate_vma_*`
    migration records, `hmm_cpu_fault` dispatch through
    `pgmap->ops->migrate_to_ram`, and `migrate_device_range/pages/finalize`
    so UVM can evict device-private pages during va-space teardown.
  - Added task VMA/page helpers used by the HMM path and forwarded CPU
    faults to the HPF/migration hook before Slop's demand pager.
  - The CUDA runtime provides `UVM_INIT_FLAGS_DISABLE_HMM` for one later
    context; compat clears that bit across `UVM_INITIALIZE` and restores the
    caller buffer after the ioctl.
- Fixed three bugs uncovered while bringing up HMM:
  - **Exec address-space reuse**: `exec_runtime` cloned the clean replacement
    address space from the live CR3 instead of the process's clean bootstrap
    root. For a PIE exec in high PML4 slots, the old non-PIE init image's
    slot-0 page-table page was inherited and then freed by `replace_image`,
    letting the allocator reuse the still-referenced PDPT and corrupt
    low-address NVIDIA mappings. New exec roots now clone from
    `bootstrap_cr3`.
  - **`vm_file` lifetime for driver VMAs**: `mmap` now takes a file reference
    for the VMA and `linux_vma_close` releases it after `vm_ops->close`;
    process exit/exec queues all Linux VMA closes. This fixes stale
    `vma->vm_file` access in `nvidia_fault` (previously crashed on
    `file->private_data` pointing into a freed/reused page).
  - **Module GS relocation prefix detection**: per-CPU accesses such as
    `cmove edi, %gs:[rip+disp]` use a two-byte `0F 44` opcode with no REX
    prefix. The loader only recognized `65 REX op modrm` and `65 op modrm`,
    leaving `numa_node` pointing outside Slop's per-CPU block. The loader now
    recognizes the `65 0F op modrm` and `65 REX 0F op modrm` forms as well.
  - `free_frame` no longer fails VMA/page-table teardown when the recycled
    page stack is full (capacity raised to 262,144 frames; overflow is
    dropped instead of making cleanup fail with `-ENOMEM`).
- Verification log: `/tmp/opencode/cuda-harness.log`; `tools/check-source.sh`
  passes. Pageable test source: `/tmp/opencode/cuda-pageable-test.cu`; test
  binary copied to `/tmp/opencode/vkprobe` for the harness.
- Remaining gaps: Vulkan swapchain/DRM/KMS presentation and window-system
  EGL/GLX paths on the real GPU, and `nvidia-peermem` module loading remain
  to be implemented and validated.

## Wayland EGL + Vulkan swapchain with nvidia-drm on real RTX 4060 (2026-12-18)

- With `nvidia-drm.ko` and `nvidia-modeset.ko` loaded alongside
  `nvidia.ko`/`nvidia-uvm.ko`, Weston 13 (`headless-backend`, `gl-renderer`,
  `kiosk-shell`) now runs on the unmodified NVIDIA stack:
  - Wayland EGL/GLES: `WTEST EGL init=1 1.5 v=NVIDIA`, config/surface/context
    creation succeeds, `glClear/glFinish/eglSwapBuffers` complete
    (`WTEST EGL swap=1`, readback `0,0,0,255`).
  - Vulkan Wayland WSI: instance, RTX 4060 physical device, Wayland surface,
    14 formats, 4 present modes, device, swapchain (2 images), acquire, and
    present all succeed (`WTEST VK dev/swapchain/acquire/present r=0`),
    followed by `WTEST_DONE` and clean process/address-space reclamation
    (QEMU debug-exit 33).
- Fixed the regressions exposed by loading `nvidia-drm`:
  - **Kernel-allocated sync fds**: `get_unused_fd_flags`,
    `put_unused_fd`, and `fd_install` now allocate/install real descriptors
    into the current process `FdTable` for driver-created sync files;
    `sync_file_create`/`sync_file_get_fence` track the `dma_fence` (with the
    upstream reference-count increment) and `close` releases it. This makes
    `NVIDIA_SEMSURF_FENCE_CREATE` succeed instead of failing in
    `nv_drm_create_sync_file` (`DRMERR: Failed to create sync file...`).
  - **Kthread handle table exhaustion**: the NVIDIA DRM semsurf fence context
    creates an `nv_kthread_q` worker per context. The compat `KTHREADS` table
    had only 16 slots and silently returned `-ENOMEM` after spawning, making
    `__nv_drm_semsurf_fence_ctx_new` fail and triggering Vulkan
    `VK_ERROR_INITIALIZATION_FAILED`. Capacity is now 64, a slot is reserved
    before spawning so a full table cannot orphan a kernel task, and
    `kthread_stop`/`wake_up_process` continue to map the fabricated
    `task_struct` handle to the Slop task.
  - **Sync-file polling**: `poll` now treats `OpenKind::SyncFile` readable when
    its `dma_fence` is signaled. This unblocks `vkQueuePresentKHR`, which
    waits on the semsurf fence via the sync fd.
  - **VMA close queue**: `PENDING_VMA_CLOSES` grew from 32 slots to 2048 and is
    drained at the end of syscall dispatch (serialized), so unmapping large
    Vulkan/DRM address spaces no longer drops close callbacks with
    `VMA close queue full` and releases `vm_file` references promptly.
  - Added `sched_get_priority_max`/`sched_get_priority_min` for Vulkan worker
    initialization and a minimal `/proc/stat` view for NVIDIA CPU topology
    probes.
- Validation on the full module stack (all QEMU debug-exit 33):
  - Vulkan compute: `VKC_RESULT ok=1 out0=5001 outlast=5256`, `VKC_DONE`.
  - Vulkan offscreen graphics: `VKG_RESULT ok=1 b=191 g=127 r=64 a=255`,
    `VKG_UNIFORM ok=1`, `VKG_DONE`.
  - CUDA runtime/pageable HMM regression: `RT_RESULT ok=1`,
    `RT_PAGEABLE_RESULT ok=1 out0=11001 outlast=15096`, `RT_DONE`.
  - Wayland EGL + Vulkan swapchain present: `WTEST_DONE` after `WTEST VK
    present r=0`; no `DRMERR` and no VMA-close-queue overflow.
- Remaining gaps: hardware KMS modeset/page-flip presentation (QEMU still has
  no connected KMS connector), X11/GLX window-system validation, and
  `nvidia-peermem` RDMA (the distro build returns `-EINVAL` because its
  InfiniBand peer-memory symbols are absent).

## Memfd lifetime + timerfd ABI fixes; Xwayland launch investigation (2026-12-18, continued)

- Fixed anonymous memfd lifetime so closing a memfd no longer either frees its
  backing pages while a VMA still maps them or leaks the inode forever:
  - `vfs` now tracks memfd references per inode: one reference per open file
    description plus one per live VMA mapping.
  - `Process::mmap`/`Map` operations (`insert`, `replace`, `remove`, `protect`,
    `clear`, `Clone`, `Drop`) adjust memfd VMA references so fork/COW splits,
    `munmap`, `MAP_FIXED`, and process teardown keep the inode alive until the
    final user disappears. `release_inner` and the open reservation path drop
    the descriptor reference; `free_memfd_inode_now` runs only at zero.
  - Validation: `/tmp/opencode/memfdtest.bin` creates/writes/maps/closes/munmaps
    2000 memfds and additionally exercises 200 fork + shared-mapping + child
    exit/unmap cycles (`MEMFD_RESULT ok=1 loops=2000`,
    `MEMFD_FORK ok=1 loops=200`), with no ref-table exhaustion or faults.
- Fixed timerfd semantics that were causing Weston's event loop to spin:
  - New timerfds are created disarmed (`it_value=0` instead of an immediate
    one-second timer); `timerfd_clock` records the creation clock.
  - `timerfd_settime` now honors `TFD_TIMER_ABSTIME` against the timer's
    clock (CLOCK_REALTIME vs CLOCK_MONOTONIC), uses the correct relative delay
    direction, and disarms on zero. `timerfd_gettime` reports nanoseconds
    (not microseconds) and zero when disarmed.
  - `poll`/`epoll` report a timerfd readable only once its expiry has passed,
    and nonblocking `read` returns `EAGAIN` before expiry.
  - Validation: `/tmp/opencode/tfdep.bin` sets a CLOCK_MONOTONIC absolute
    timer 200 ms ahead and blocks in `epoll_wait`; result:
    `TFE epoll n=1 after_ms=203`, `TFE read=8 v=1`.
- Re-ran core regressions on the cleaned kernel:
  - Wayland EGL + Vulkan swapchain: `WTEST EGL swap=1`,
    `WTEST VK acquire r=0`, `WTEST VK present r=0`, `WTEST_DONE`,
    clean process/address-space reclamation (exit 33).
  - CUDA runtime/pageable HMM: `RT_RESULT ok=1`,
    `RT_PAGEABLE_RESULT ok=1`, `RT_DONE` (exit 33).
- Xwayland/X11 staging and blocker:
  - Added `Xwayland`, `libweston-13/xwayland.so`, GL/GLX (`libGL`, `libGLX`,
    `libOpenGL`, GLVND), and the missing Xwayland runtime libraries to the
    test manifest (8 MB; `/tmp/opencode/xwl_final_add.txt`).
  - Weston 13 with `--xwayland` creates `/tmp/.X11-unix/X0` and, when a real
    X11 client opens it, logs `launching '/usr/bin/Xwayland'` and execs
    Xwayland. Xwayland then spawns `xkbcomp` successfully.
  - After `xkbcomp` exits, Xwayland (blocked in `wait4`) is woken by the child
    exit and the kernel hits `#PF error=0x10 rip=0 cs=8 cr2=0` with
    `current_pid` = Xwayland; the faulting stack is its task stack and the
    wait4 syscall is in-flight. This is a kernel bug in the child-exit/wait4
    wake (context resume) path, not an Xwayland library error. It reproduces
    with the cleaned kernel and blocks EGL/GLX X11 validation until fixed.
  - Next step for X11: isolate the `wait4` wake/`switch_context_nosave` path
    (why the resumed kernel stack/return path jumps to 0), then run EGL X11
    pbuffer/window and GLX tests under Xwayland.

## Xwayland crash root cause + fork/vfork/socket/AP fixes (2026-12-21)

- **Root cause of the Xwayland `rip=0` crash: kernel stack overflow in
  `Socket` allocation.** `Socket` embeds a 256 KiB stream buffer plus
  datagram queues, and `socket()`/`Socket::free()` used `Socket::new()` as a
  value to reset a slot. That built a ~262 KiB temporary on the 128 KiB
  kernel stack, overwriting neighbouring task stacks. The observed parent
  task context was zeroed by the child's `Socket` initialisation (the
  `memset` in `Socket::new()`), then resumed through a zeroed
  `switch_context` frame to `rip=0`. `Socket::reset_in_place()` now clears
  buffers/flags/queues field-by-field in place; no giant stack temporary is
  created. This also fixes the adjacent-listener `socket()` path and
  socket-close reuse path.
- **Fork/clone Linux ownership fixes**:
  - `Map::dup_linux_vmas()` clones each unique char-device VMA per fork with
    its own 192-byte `vm_area_struct`, increments `vm_file` refs, and calls
    `vm_ops->open` so child teardown cannot release the parent's mappings.
    Boot self-test prints `resources: fork VMA ownership self-test passed`.
  - `vfork(2)`, `clone(CLONE_VFORK)`, and `clone3(CLONE_VFORK)` now suspend
    the parent until the child successfully `execve`s or exits, matching
    Linux instead of letting both sides run concurrently. The wait table is
    populated before the child is published; exec and exit both notify the
    parent. `wait4(pid=-1)` now sign-extends the 32-bit pid argument
    (`0xffffffff` was previously treated as +4294967295, returning
    `ECHILD` to shells and glibc popen).
- **SMP bring-up stack alignment**: the AP trampoline jumped to `ap_main`
  with `rsp % 16 == 0` instead of the SysV entry alignment `8`, causing
  `movaps` #GP faults when APs printed during bring-up. The trampoline now
  subtracts 8 from the per-CPU stack pointer before the jump.
- **Validation (QEMU/KVM, no GPU)**:
  - Official `slop-mnu/tools/xwayland-test.sh`: PASS on both `SMP=1` and
    `SMP=4` (`weston --xwayland + xdpyinfo`, `XWAYLAND_OK`, QEMU exit 33).
  - Standalone glibc `popen("/usr/bin/xkbcomp -version","r")` stress
    (10 iterations) on CPU-only QEMU: every iteration `POP_ITER lines=1
    status=0`, `POP_STRESS_OK`; dash external-command child status and
    wait4(-1) now succeed.
  - `vfork` child busy/syscall loops and `fork` child exec tests pass with
    no kernel fault; all prior memory/timerfd regressions remain green.

## Desktop smoke test: Cinnamon 6.6.9 under Xvfb/Mesa (2026-12-22)

Ran an unmodified Linux Mint `cinnamon --replace` (6.6.9) under unmodified
`Xvfb :0` + `dbus-daemon --session` with Mesa llvmpipe software GLX in a
CPU-only KVM guest. The desktop shell stayed alive for the full 20 s smoke
window; only the harmless Wacom tablet database warning was logged. This
required fixing multiple generic Linux ABI gaps found by the desktop stack:

- **AF_UNIX pathname nodes**: `bind()` now creates the filesystem socket node
  in VFS (`S_IFSOCK`) so `stat`/`chmod`/`unlink` observe bound sockets.
  `dbus-daemon` requires `chmod(2)` on its socket path; without this it failed
  with `Could not set mode 0777 on socket`.
- **VMA ledger capacity**: `MAX_AREAS` raised 512 -> 1024 (Cinnamon's dynamic
  loader reached ~720 mappings). Kernel task stacks raised to 256 KiB and the
  boot/IRQ/IST stacks doubled so the larger `Map` ledger and `Process`
  copies cannot overflow; the boot stack previously overlapped `BOOT_INITRD`
  at 64 KiB of usable space.
- **`MAP_NORESERVE`**: accepted as a no-op in `mmap`. SpiderMonkey's GJS JIT
  reserves a 2 GiB `PROT_NONE` region with `MAP_NORESERVE`; rejecting the flag
  made `js::jit::InitializeJit()` fail and aborted Cinnamon.
- **Atomic stream writes**: `write`/`writev` now gather a whole request up to
  1 MiB before calling the socket/pipe write path, and `sendmsg`/`recvmsg`
  no longer truncate at 512 bytes. Interleaved 256-byte chunks between
  Cinnamon threads caused Xlib/XCB sequence-number loss; large replies were
  truncated by the receive buffer. This is generic stream-socket ABI
  correctness, not a desktop-specific patch.
- Validation: Cinnamon smoke reached `cinnamon-check: alive=1 exited=0`
  (shell started, loaded JavaScript/GJS and X11, survived 20 s, then was
  terminated by the harness); GNOME Shell and Plasma are next desktop
  targets.
