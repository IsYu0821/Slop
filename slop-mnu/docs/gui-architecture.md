# Slop GUI architecture (userspace)

```
GUI client (unmodified Linux binary)
  -> libwayland-client (unmodified .so)
  -> AF_UNIX socket
  -> userspace Wayland compositor (ordinary process, NOT kernel)
  -> Linux DRM/KMS fd (/dev/dri/card0)
  -> dumb buffer / framebuffer / page flip
  -> kernel GOP display backend (dumb software copy, no policy)

input path:
  xHCI/HID -> kernel input core -> evdev (/dev/input/eventN)
  -> userspace compositor -> Wayland keyboard/pointer events
  -> client
```

## Layer responsibilities

Kernel (mechanism only):

- `/dev/dri/card0`, DRM UAPI, master ownership, modes,
  connectors/encoders/CRTCs/planes, dumb buffers, mmap,
  framebuffer registration, page flip + completion events,
  permissions, process-exit cleanup, invalid-request rejection
- evdev event bytes + poll readiness + basic ioctls
- memfd/shared mappings, SCM_RIGHTS, poll/epoll, signals

Userspace compositor (policy, all of it):

- damage tracking, surface composition, z-order, clipping,
  cursor composition, output layout, animation,
  frame scheduling policy, focus, window placement, decoration

## Current state

- Unmodified `weston` (headless backend) + unmodified
  `weston-simple-shm` / `weston-presentation-shm` run in-guest
  (`tools/weston-test.sh`): compositor starts, client connects,
  ~97 presented frames with feedback. Staged at canonical distro
  paths; no Slop patches to weston or its libraries.
- xdg-shell minimum verified via `tools/libwayland-test.sh`
  (unmodified libwayland 1.22.0, 100 core cycles + xdg lifecycles,
  close handshake, protocol-error enforcement).
- DRM page flip is a synchronous GOP copy with no vsync or
  tearing protection; GPU acceleration is out of scope.

## Seat / VT decision (final)

- weston drm-backend was probed and loads (fits the VMA cap),
  but it requires libseat, and libseat (including its embedded
  seatd fallback) requires a VT (`/dev/tty0`: VT_OPENQRY,
  VT_ACTIVATE, KDSETMODE). Slop has a serial console by design
  and no VT subsystem.
- Decision: NO stub/fake `/dev/tty0`. A VT that claims to switch
  modes it cannot honor would be a Wayland-specific hack and a
  correctness liability (session switching, graphics/text mode,
  input routing all depend on real VT semantics).
- Consequence: weston runs headless (fully verified above).
  DRM-backend + evdev-to-seat input delivery wait on a real
  Slop session/VT story, which is a separate product track
  (VT multiplexing, KDSETMODE, session management, seat daemon
  integration) — not a weston bring-up hack.
- Input today: evdev kernel side is fully verified in-guest
  (`tools/evdev-test.sh`: /dev/input/event0 live events;
  `tools/evdev-mouse-test.sh`: mouse PASS). Compositor-side
  delivery (evdev → seat → Wayland keyboard/pointer events) is
  sequenced after the session/VT track.

## Crash isolation contract (to be enforced by tests)

- compositor crash must not panic the kernel, kill CUI/SSH/
  network/filesystem, leak DRM masters, framebuffers,
  evdev grabs, memfd/shared mappings, or client fds
- compositor must be restartable; DRM master must be
  reclaimable; console must fall back to text
