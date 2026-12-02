# Slop kernel / userspace boundary

This document defines the hard boundary between the Slop kernel and
userspace. GUI, window management, rendering policy, and desktop
sessions live strictly in userspace. The kernel provides mechanisms
and Linux-compatible UAPIs only.

## Kernel side (mechanisms + Linux UAPI)

Allowed in the kernel:

- process, thread, scheduler, virtual memory, mmap, shared memory,
  memfd, file descriptors, sockets, AF_UNIX, SCM_RIGHTS,
  poll/epoll, eventfd, timerfd, signals
- PTY master/slave, termios, devpts, `/dev/ptmx`
- evdev: HID parsing, Linux input event codes, blocking/nonblocking
  read, poll readiness, VERSION/ID/NAME/GBIT/GKEY ioctls
- DRM/KMS UAPI on `/dev/dri/card0`: open/close, master ownership,
  modes, connectors, encoders, CRTCs, planes, dumb buffers, mmap,
  framebuffer registration, atomic-free modeset, page flip,
  page-flip completion events, permissions, per-file state,
  process-exit cleanup, buffer lifetime, invalid-request rejection
- a GOP-backed scanout copy as the display backend (no policy)
- low-level console for early boot, debug, panic, recovery,
  and userspace-not-running fallback (serial + GOP text framebuffer)
- Linux driver adapter (virtio-blk/net, e1000, AHCI, NVMe, xHCI,
  IOMMU), EDID-less static modes from GOP

## Userspace side (policy)

Everything else lives in userspace processes:

- terminal emulator, shell, Wayland compositor, window manager,
  X server/Xwayland, desktop shell, panel, launcher, wallpaper,
  cursor policy, focus policy, window placement, decorations,
  clipboard manager, drag-and-drop policy, input method,
  session manager, notification daemon, file manager,
  graphical login, application rendering, font rendering,
  widget toolkit, theme, software compositor, desktop environment

## Forbidden in the kernel

- window objects, desktop objects, application surface policy,
  z-order policy, focus policy, move/resize policy, title bars,
  decorations, panels, taskbars, launchers, wallpapers,
  clipboard policy, drag-and-drop policy, GUI event loops,
  Wayland object model, X11 window model, compositor protocol
  state, application-specific rendering, font engines, widgets,
  user session policy, graphical login policy
- GUI process prioritisation, GUI-only syscalls, Slop-only GUI
  ioctls, app-name-based kernel branches, Wayland/X11 scheduler
  hacks, compositor-only memory hacks
- a Wayland protocol server or X11 protocol server in the kernel

## IPC boundary

Linux applications talk to userspace servers only through stable
Linux UAPIs: AF_UNIX sockets (+SCM_RIGHTS), shm/memfd mappings,
DRM/KMS fds, evdev fds, PTY master fds, pipes, eventfd, signals.
No Slop-proprietary GUI channel exists.

## Audit status (HEAD 32f50da)

- `kernel/fb.rs`: GOP text console + 8x8 font. Mechanism/debug
  console only. No policy. OK.
- `kernel/console.rs`: serial + fb mirror. Debug console only. OK.
- `kernel/drm.rs`: UAPI dispatch + single-active-framebuffer
  `blit_to_gop` software copy. No multi-surface composition,
  no z-order, no blending, no focus. OK (backend, not policy).
- `kernel/device.rs` + `kernel/driver/xhci.rs` evdev path:
  HID parse, Linux codes, queue drain, poll readiness,
  basic ioctls. No seat/focus/grab policy. OK.
- Only in-kernel "Wayland" mention is a comment
  (`xhci.rs:1366`, "Wayland/libinput-style waiters"). No
  Wayland/X11 protocol code in the kernel. OK.
- `tests/wlvert-check.c`, `tests/libwayland-check.c`: pure
  userspace test fixtures (guest processes, musl/glibc).
  Raw Wayland protocol code stays in tests, never promoted
  to kernel features. OK.
- No tinywl/cage/weston vendored. No drawing helpers or
  compositor candidates in-tree. No screendump helper in
  kernel (QEMU-side only).
- Missing (userspace-track work, not kernel gaps to paper
  over): PTY subsystem (`/dev/ptmx`, devpts, termios modes,
  session/controlling-terminal/job control), xdg-shell in a
  standalone compositor, existing Wayland clients, desktop
  shell, Xwayland.
