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

- `tests/libwayland-check.c`: single test binary that forks a
  raw-protocol test compositor (child) and a raw-protocol test
  client (parent). Both are ordinary guest userspace processes
  communicating only over AF_UNIX. This is a protocol fixture,
  not a desktop and not general Wayland support.
- `tests/wlvert-check.c`: raw Wayland wire vertical (same shape).
- No standalone compositor binary yet; no xdg-shell yet;
  no unmodified Wayland client run yet (weston-simple-shm is
  the first target: deps are only libwayland-client+libffi+libc).
- DRM page flip is a synchronous GOP copy with no vsync or
  tearing protection; GPU acceleration is out of scope.

## Crash isolation contract (to be enforced by tests)

- compositor crash must not panic the kernel, kill CUI/SSH/
  network/filesystem, leak DRM masters, framebuffers,
  evdev grabs, memfd/shared mappings, or client fds
- compositor must be restartable; DRM master must be
  reclaimable; console must fall back to text
