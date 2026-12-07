# Slop Wayland status (honest scope)

## What works (tested)

- Raw Wayland wire vertical (`tools/wlvert-test.sh`): registry,
  compositor/shm/output/seat globals, memfd SHM pool via
  SCM_RIGHTS, buffer attach/damage/commit, frame callback,
  buffer release tied to a DRM dumb-buffer page flip.
  KVM SMP1/SMP4 + TCG SMP1, 100x reconnect, no leaks.
- Unmodified libwayland vertical (`tools/libwayland-test.sh`):
  host libwayland-client/server/cursor 1.22.0-2.1build1
  (Mint 22.3 / Ubuntu 24.04 base, glibc 2.39) plus
  wayland-scanner-generated protocol code drive a
  registry/bind/roundtrip vertical in-guest: display/server
  create, socket, connect, registry, global bind, roundtrip,
  event dispatch, disconnect, cleanup, 100x, fd/socket/task/
  mapping leak counters flat. KVM SMP1/SMP4 + TCG SMP1.
- The compositor and client in these tests are ordinary guest
  userspace processes (forked halves of one test binary)
  talking only over AF_UNIX. No kernel Wayland code exists.
- xdg-shell minimum in the same userspace test compositor
  (`tests/libwayland-check.c`, server side): xdg_wm_base v1
  (ping/pong, get_xdg_surface), xdg_surface (configure,
  ack_configure, window geometry validation), xdg_toplevel
  (title, app_id, configure, close). Verified in-guest:
  toplevel lifecycle with SHM buffer attach/commit, frame
  callback, buffer release, server-initiated close, plus six
  protocol-error enforcements (role, already_constructed,
  unconfigured_buffer, invalid_serial x2, invalid_size)
  each ending in disconnect.

## What does NOT exist (do not claim)

- No standalone compositor binary yet (the test fixture is
  fork halves of one binary; separate processes, no shared
  state beyond the socket/SHM).
- No unmodified Wayland client run (weston-simple-shm and
  weston-simple-damage are present on the host and are the
  first targets; deps are tiny).

## Fixed Slop SHM/fd bugs (via `tools/shmfd-test.sh`)

- VMA merge bug (`kernel/vm.rs`): adjacent same-file mmaps
  (e.g. two 256KB SHM views of offset 0) were merged into one
  VMA, corrupting file-offset math on faults (second view
  resolved past the end → segfault). Fix: never merge File
  VMAs. Verified by shmfd (crashed at iteration 0 before,
  runs cleanly after).
- memfd inode leak: last close never freed anonymous memfd
  inodes/pages (MAX_NODES=512 exhausted at ~400 memfds).
  Fix: `vfs::free_memfd_anonymous` on last close
  (`kernel/fd.rs` + `kernel/vfs.rs`). Verified by shmfd
  600x lifecycle + 600x abandon (no ENOSPC, fd counts flat).

## Known Slop blocker (guest-only libwayland crash)

- `tools/libwayland-test.sh` xdg phase passes on host
  (LIBWAYLAND_OK, 110/110, no leaks, ASan clean for the
  test logic) but the guest server still segfaults
  deterministically on the first xdg toplevel cycle
  (after pool/buffer/attach/commit; rip=0x41000001f348,
  user read from 0x7ffffff000). Core 100-cycle vertical
  passes guest SMP1/SMP4 KVM + TCG. This is a different bug
  from the fixed VMA/memfd issues above (shmfd proves SHM/fd
  passing + mmap + fork all work now). Buffer object verified
  sane (id/ver/iface) and release send completes before the
  crash. UAF audit done (xdg_win/srv_surf back-pointers).
  Repro: run `tools/libwayland-test.sh` on KVM; server dies
  at xdg i=0 with EPIPE on the client side. Needs deeper
  libwayland-server/Slop interaction investigation; unblocks
  weston-simple-shm and visual composition.
- Instruction-level identification (guest, verified via runtime
  address survey): rip maps to `libwayland-server.so.0.22.0`
  file offset `0xd348` (base `0x410000012000` derived from
  `wl_display_create` file offset `0xc7e0` vs runtime
  `0x41000001e7e0`; libc base `0x410000032000` separately).
  Faulting instruction is `mov (%rbx),%edi` with
  `rbx=0x7ffffff000` (stack-top page, user read, non-present).
  Stack growth itself is healthy (1.2MB recursion probe passes
  guest). Pure fork/waitpid 2000x passes guest; staged pidgen
  matrix (fork, pipe, AF_UNIX, memfd, mmap, SCM_RIGHTS, shared
  mappings, 8 phases x 200) passes guest KVM SMP1/SMP4 + TCG.
  So basic fork/waitpid/SHM/fd-passing all work in isolation;
  the xdg crash needs the full libwayland protocol
  combination (not reproduced by raw-syscall equivalents).
  Persists identically after the frame-refcount fix below
  (same rip + cr2), so it is a distinct fault-context issue,
  not frame reuse. Next step is a fault-context VMA/PTE dump
  at crash (bounded ring, not default-on logging).
- Callee-saved ABI ruled out as the RBX cause: a generic
  callee-saved stress (`tools/abistress-test.sh`) holds random
  patterns in RBX/R12-R15 across high-frequency signal delivery,
  blocking nanosleep, sched_yield, and fork/waitpid, and verifies
  them unchanged. PASS on KVM SMP1 + TCG SMP1 (single-threaded
  phase also passes on KVM SMP4). So the xdg `mov (%rbx),%edi`
  with `rbx=0x7ffffff000` is not a signal/context-switch/syscall
  clobber of RBX; RBX holds a genuinely bad pointer (object
  lifetime / dispatch reading a freed or wrong object). SMP4
  `pthread_create` returns EAGAIN after a heavy fork storm
  (thread-slot issue), tracked separately.

## Fixed: frame refcount across full guest RAM (unified root cause)

- `MAX_FRAMES` was 65536 (256 MiB) while the default guest is
  512 MiB (~112k usable frames). Frames at/above 256 MiB had
  no refcount tracking: `refcount_inc` was a no-op and
  `refcount_dec` reported "freed", so `release_frame` freed
  frames that were still mapped. Once the allocator crossed
  256 MiB (~iteration 800 of heavy mmap/fork churn) a live
  mapping's frame was reused, corrupting the parent's stack and
  register-resident locals plus the wait4 return value.
- Confirmed with in-kernel diagnostics: wait4 returned the
  correct pid (no mismatch) yet userspace saw a stale value;
  volatile (memory) values stayed correct while register values
  were garbage; a high-frame release was observed at
  `pa=0x10000000` (idx 65536) just before the failure.
- Fix: `MAX_FRAMES = 1<<20` (4 GiB of guest RAM), and
  `refcount_dec` returns false when already zero so a stray
  release never double-frees. `tools/share-test.sh`
  (inherited MAP_SHARED memfd + fork, 1000x across the 256 MiB
  boundary) fails pre-fix at ~800 (`munmap EINVAL`) and PASSes
  post-fix on KVM SMP1/SMP4 + TCG SMP1; shmfd at NLOOPS=1200
  (previously stale-PID at ~827) is now SHMFD_OK on KVM SMP1.
- SMP4 `shmfd` still shows a separate, early (~iteration 19),
  ~50%-flaky `mmap` ENODEV: `fd=3 no-fd` - the receiver fd
  chosen by install (lowest free slot = 3 after `close(sp[0])`)
  is absent from the fd table at mmap time on SMP4 only. SMP1
  stable. Distinct fd-table/SMP race, tracked separately.
- No standalone compositor binary, no desktop shell,
  no window manager, no Xwayland, no X11 clients.
- DRM page flip is a synchronous GOP copy: no vsync,
  tearing possible. GPU acceleration out of scope.
- Seat input (keyboard/pointer/wheel/focus/serial) is
  enumerated as globals only; evdev-to-seat delivery,
  keymaps, repeat, and grab cleanup are future work.

## Next steps (in order)

1. Visual composition: composite test SHM buffers to the
   DRM dumb buffer and verify via screendump + buffer hash
   (protocol is verified; pixels are not yet).
2. Run unmodified weston-simple-shm against the fixture;
   fix only common Linux ABI gaps (never Slop-only
   client hacks).
3. Crash/restart isolation tests (client kill, compositor
   kill+restart, fd/memfd/DRM/evdev leak checks, 100x).
4. Small userspace shell + terminal on PTY (needs PTY
   subsystem first), then Xwayland evaluation.
