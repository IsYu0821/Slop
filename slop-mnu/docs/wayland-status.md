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

## Known Slop blocker (guest-only server crash)

- `tools/libwayland-test.sh` xdg phase passes on host
  (LIBWAYLAND_OK, 110/110, no leaks, ASan clean for the
  test logic) but the guest server segfaults deterministically
  on the first xdg toplevel cycle (after pool/buffer/attach/
  commit, when the client tears down; rip=0x41000001f348,
  user read from 0x7ffffff000). Core 100-cycle vertical
  passes guest SMP1/SMP4 KVM + TCG. Bisection: no SHM pool
  (NULL commit) passes guest; SHM pool + fd (even without
  attach, even 256B pool, even without client destroys)
  crashes. Buffer object verified sane (id/ver/iface) and
  release send completes before the crash. UAF audit done
  (xdg_win/srv_surf back-pointers, host + ASan clean).
  Repro: run `tools/libwayland-test.sh` on KVM; server dies
  at xdg i=0 with EPIPE on the client side. Kernel-side
  investigation (AF_UNIX recvmsg	fd-passing + disconnect
  path) is open future work; unblocking it gates
  weston-simple-shm and visual composition.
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
