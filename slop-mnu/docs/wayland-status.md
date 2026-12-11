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

- No DRM-backend compositor run yet (headless only; seat/VT
  decision below). The fixture compositor is still fork
  halves of one binary (separate processes, no shared state
  beyond the socket/SHM).
- No weston-simple-damage pixel proof yet (protocol requests
  proven, next section; screendump comparison is future work).

## Unmodified weston headless + clients (via `tools/weston-test.sh`)

- Unmodified distro `weston` (headless backend, desktop-shell,
  keyboard/shell helpers) + unmodified `weston-simple-shm` PROVEN
  in-guest: compositor starts, client connects and survives,
  `weston-presentation-shm` reports ~97 presented frames with
  feedback (full gate KVM SMP1/SMP4 + TCG SMP1, WESTON_OK),
  plus `weston-simple-damage` in both modes (classic
  `wl_surface.damage` and `damage_buffer`, request counts
  asserted via WAYLAND_DEBUG protocol log).
  The headless closure (~60 libs) needs ~300 VMAs, so `MAX_AREAS`
  is 512 (256/272/288 starve late dlopen with "failed to map
  segment"). Staged at canonical distro paths (no Slop patches to
  weston/libs).
- Common-ABI gaps closed for this (no Wayland-specific hacks):
  `sys_faccessat` rejected valid mode combos (`R_OK|X_OK`=5) with
  EINVAL — now any `mode&~7` check (xkbcommon include path).
  512 broke virtio-net (TX timeout + zero RX at hello-net)
  until the layout-dependent root cause was fixed: the
  legacy (0.9.5) interface programs a single 32-bit queue
  address, so desc/avail/used must be physically contiguous,
  but the kernel image loop interleaves page-table pages
  with data pages from the same frame pool, and at the 512
  layout a table frame (0x25eb000) landed inside the TX
  ring's 3 pages (0x25ea000/[hole]/0x25ec000). The device
  then computed avail/used at desc+offset into the wrong
  RAM: TX never completed and stray device writes corrupted
  PTEs (in-place PRESENT-bit clears such as 0x25ea062,
  fault on the used-ring tail page KIMAGE+0x1601002,
  non-deterministic fault/EIO/hang across boots). 384
  worked only by layout luck. Fix (common driver fix, no
  Wayland-specific code): `setup_queue` verifies contiguity
  and remaps each ring onto one `alloc_contiguous` run
  before the device learns any address. All gates green at
  512 (acceptance x3, weston 3 configs, EDU 3 configs).
- Weston argv bug fixed (NULL-skipping loop truncated flags;
  compositor ran on default socket). Startup flake resolved: the two
  observed causes were the argv truncation above and the VMA cap
  edge (256/272/288); at 384 no flake in repeated full gates.
- Seat / VT decision (final, see `docs/gui-architecture.md`): no
  stub/fake `/dev/tty0`. weston drm-backend needs libseat with a VT;
  Slop's serial console has no VT subsystem, and faking one would be
  a Wayland-specific hack with wrong session semantics. weston runs
  headless (verified above); DRM-backend + evdev→seat input wait
  on a real session/VT product track. evdev kernel side is green
  (`evdev-test.sh`, `evdev-mouse-test.sh`).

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

## Fixed: scanout color order (BGR report vs RGB DAC)

- `tools/viscomp-test.sh`: guest modesets a DRM dumb buffer with
  a deterministic XRGB8888 pattern (border/inner rect, four
  marker squares), flips, repaints after its READY print (the
  fb-console scroll would otherwise shift the image one text
  row), then idles; host QMP-screendumps and asserts exact
  pixels. KVM SMP1 + TCG SMP1 PASS.
- Root cause of the first mismatch (R/B swapped on screen):
  OVMF GOP on QEMU std VGA reports PixelFormat BGR(1), but the
  VBE scanout DAC is RGB — verified by host physical reads of
  VRAM vs the screendump PPM. Fix: treat the scanout as XRGB
  (`kernel/fb.rs` no longer trusts the BGR report; affects the
  console palette and the DRM flip convert path equally).
  All-diag hunts (PTE walks, VRAM dumps, mapping audits) reverted.
- Incidental finding documented for future test authors: the
  fb console shares the scanout buffer, so any guest print
  after the final flip scrolls/overwrites the presented image.
  viscomp-test repaints after its READY print and dumps late.

## Fixed: guest-only libwayland xdg crash (recvmsg controllen)

- `tools/libwayland-test.sh` xdg phase now passes guest
  (LIBWAYLAND_OK, 110/110, fds 9->9, KVM SMP1/SMP4 + TCG SMP1).
  Root cause was NOT in libwayland: Slop `sys_recvmsg` left the
  user `msg_controllen` untouched when no ancillary data arrived,
  keeping the input length (128). libwayland `decode_cmsg` then
  walked phantom cmsgs in its uninitialized `cmsg[CLEN]` stack
  buffer; a phantom (SOL_SOCKET, SCM_RIGHTS, huge len) hit the
  EOVERFLOW path whose close-walk runs off the stack top
  (rip `libwayland-server.so.0.22.0+0xd348` = `decode_cmsg`
  overflow close loop inlined into `wl_client_connection_data`;
  `mov (%rbx),%edi`, rbx=cr2=0x7ffffffff000 stack top).
  Fix: `sys_recvmsg` always normalizes `msg_controllen` (0 when
  no control data; `recv_build_cmsg` already handles present /
  truncated cases). Generic socket/ABI fix, no Wayland-specific
  code. Verified: libwayland full gate x2 (SMP1/SMP4 KVM, TCG),
  shmfd SMP4, share, osbase, wlvert, acceptance all PASS.
- Instruction-level identification (guest, verified via runtime
  address survey): rip maps to `libwayland-server.so.0.22.0`
  file offset `0xd348` (base `0x410000012000` derived from
  `wl_display_create` file offset `0xc7e0` vs runtime
  `0x41000001e7e0`; libc base `0x410000032000` separately).
   Faulting instruction is `mov (%rbx),%edi` with
  `rbx=cr2=0x7ffffffff000` (stack-top page, user read,
  non-present). Post-fix understanding: RBX was the walk cursor
  of the `decode_cmsg` EOVERFLOW close loop over phantom cmsgs,
  not a corrupted object pointer (object-lifetime/UAF hypotheses
  disproved by WAYLAND_DEBUG bisection: the server dispatched
  the full cycle-0 batch cleanly and crashed only on the first
  teardown `recvmsg`, whose stale controllen exposed the bug).
  Stack growth itself is healthy (1.2MB recursion probe passes
  guest). Pure fork/waitpid 2000x passes guest; staged pidgen
  matrix (fork, pipe, AF_UNIX, memfd, mmap, SCM_RIGHTS, shared
  mappings, 8 phases x 200) passes guest KVM SMP1/SMP4 + TCG.
- Callee-saved ABI ruled out as the RBX cause: a generic
  callee-saved stress (`tools/abistress-test.sh`) holds random
  patterns in RBX/R12-R15 across high-frequency signal delivery,
  blocking nanosleep, sched_yield, and fork/waitpid, and verifies
  them unchanged. PASS on KVM SMP1 + TCG SMP1 (single-threaded
  phase also passes on KVM SMP4). SMP4 `pthread_create` returns
  EAGAIN after a heavy fork storm (thread-slot issue), tracked
  separately.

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

1. ~~Composite test SHM buffers to the DRM dumb buffer and~~
   ~~verify via screendump + buffer hash~~ DONE (`tools/viscomp-test.sh`:
   pattern pixels verified on screen; SHM→compositor→DRM
   composition itself still open).
2. ~~Run unmodified weston-simple-damage against the fixture;~~
   DONE (`tools/weston-test.sh`: classic damage + damage_buffer
   request counts asserted; pixel proof is future work).
   Fix only common Linux ABI gaps (never Slop-only
   client hacks).
3. ~~Crash/restart isolation tests (client kill, compositor~~
   ~~kill+restart, fd/memfd/DRM/evdev leak checks, 100x).~~ DONE
   (`tools/restart-test.sh`: 100x client-SIGKILL with compositor
   surviving + compositor-SIGKILL restart, fast 100x crash loops
   for DRM dumb/memfd/evdev opens, /proc/meminfo MemFree and
   /proc/self/fd flat; KVM SMP1/SMP4 + TCG SMP1).
   The gate caught three real leaks, all fixed: DRM
   close_file never released owned dumb/fb (slots+frames leaked
   per crash); `virt_to_phys` rejected 1 GiB huge pages so
   `is_frame_virt` always failed and file pages (memfd SHM
   pools) were never freed; unaccepted AF_UNIX connections
   leaked server sockets (16 slots exhausted at boot 16).
   Residual: <=3 frames over 100-200 crash cycles (flat
   plateaus; 16 kB tolerance, tracked).
4. ~~Small userspace shell + terminal on PTY (needs PTY~~
   ~~subsystem first), then Xwayland evaluation.~~ DONE (PTY part):
   Unix98 PTY (`tools/pty-test.sh`: line discipline, termios,
   job control, /dev/tty, hangup + psh/spin shell smoke;
   KVM SMP1/SMP4 + TCG SMP1 PTY_OK + SHELL_OK).
   Xwayland evaluation IN PROGRESS (`tools/xwayland-test.sh` +
   `tests/xwayland-check.c`, not green yet): weston headless loads
   the xwayland module, Xwayland spawns and inits through
   glamor-fallback/swrast, XKB keymap, and extension init, binds
   xwayland_shell_v1, creates wm/root, then never serves new X
   clients (no Setup reply; raw/xdpyinfo fail). Host baseline:
   same stack serves xdpyinfo fine headless (seat NOT required;
   old seat hypothesis retracted). Slop findings so far: Xwayland
   gets correct `-listen 14 -listen 15` args; fds 14/15 are valid
   listening sockets (inherited); it polls only Wayland fd and
   never polls/accepts X listen (poll set is Wayland-only).
   Xwayland<->weston Wayland traffic works initially (globals,
   keymap, wm). Minimal Slop epoll+listen+connect test passes,
   exonerating Slop core event delivery. Harness now holds an X
   client open (reliable on-demand launch trigger) and tries both
   abstract+filesystem namespaces. Open: why Xwayland never
   polls X listen on Slop (same binary polls on host).
   Fixed along the way (common infra):
   tmpfs MAX_NODES 512->4096 (400-file closure hit ENOSPC);
   clone3 accepts CLONE_CLEAR_SIGHAND (modern popen broke);
   stage EGL/swrast, xkbcomp, bash-as-sh (dash can't exec yet).
   Xvfb raw protocol DONE (`tools/xvfb-test.sh`: unmodified Xvfb
   answers raw Setup + GetInputFocus + QueryExtension; KVM SMP1/SMP4
   + TCG SMP1 XVFB_OK; `-noreset` avoids a server-reset stall that
   drops post-first-client replies; a post-connect sleep covers
   the immediate-reconnect window). Real libxcb DONE (same gate:
   unmodified distro libxcb connects, Setup, QueryExtension,
   XCB_OK on all 3 configs; runs after raw). Root cause was a Slop
   `setitimer` ABI bug: `struct itimerval` carries timeval
   (MICROSECONDS) but Slop fed tv_usec to a nanosecond converter,
   so Xvfb's 5ms timer fired every 5us -> 30k+ SIGALRM storm that
   starved the single-threaded server (libxcb, connecting early,
   never got serviced; patient raw retries slipped through later).
   Fixed with `timeval_ns` (usec x1000); get path already used usec.
