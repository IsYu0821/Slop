# Slop Linux Compatibility Level 1

Target: x86-64 Linux user software and selected drivers running unmodified
on Slop/MNU under QEMU/KVM. This document fixes the Level 1 scope:
what is Stable (verified), Experimental (works with known limits), and
Unsupported (explicitly refused).

Architecture: x86-64 only. Tested with QEMU/KVM (`qemu-profile.sh A`
and SMP profiles). No bare-metal verification. No GUI, no systemd,
no containers.

## Stable

Verified by dedicated regression tests, repeat PASS, no known data loss
or hangs, Linux-compatible errno/blocking/lifetime on the covered paths.

### Binaries and loading
- x86-64 Linux ELF, static ELF, PIE, musl dynamic ELF, glibc dynamic ELF
  (`PT_INTERP`, shared libraries, `dlopen`, file-backed exec/mmap).
- Test: `tools/glibc-test.sh` (PASS), `tools/differential-test.sh`
  (`DIFF_NOPIE_OK`), `tools/fileexec-test.sh`.

### Processes and threads (1-4 threads, 1-2/4 vCPU)
- fork, exec, execveat, wait, signals, clone3, pthread, TLS, futex,
  condition variables; 1-4 threads stable; 1, 2 and 4 vCPU covered.
- Test: `tools/acceptance-test.sh` (PASS), `tools/glibc-pthread-test.sh`,
  `tools/differential-test.sh` (`DIFF_PTHREAD_OK`, `DIFF_COND_OK`),
  Python 1-4 thread barriers complete in <1s (guest harness).

### Linux IPC
- poll, select, epoll, eventfd, signalfd.
- AF_UNIX DGRAM and STREAM: socketpair, bind/listen/connect/accept,
  partial I/O, backpressure, shutdown/half-close, EOF, peer exit,
  poll/epoll readiness, SCM_RIGHTS, SCM_CREDENTIALS, SO_PEERCRED,
  MSG_CMSG_CLOEXEC, close-on-exec.
- Test: `tools/differential-test.sh` (`DIFF_UNIXDG_OK`, `DIFF_UNIXSTR_OK`,
  `DIFF_UNIXGAP_OK`, `DIFF_UNIXCMSG_OK`), `tools/glibc-scm-test.sh` (PASS),
  `tools/glibc-epoll-test.sh`.

### Software (unmodified host binaries)
- BusyBox: 115 checks (`tools/busybox-test.sh`: PASS).
- glibc Hello World: `tools/glibc-test.sh` (PASS).
- SQLite: `tools/python-sqlite-test.sh` (PASS where wired).
- Python 3.12 stdlib basics: bool/int/dict/list pass via
  `tools/python-official-test.sh`; file I/O, import, subprocess,
   `asyncio` core (loop close/coroutines/sleep/timeout/cancellation/tasks/
   Future/Task/Queue/Lock/Event/Condition/Semaphore/partial TCP+Unix I/O/
   EOF/refusal/subprocess/signal/fd registration: `tools/asyncio-test.sh`),
   socket/select/poll/epoll covered by differential + stdlib runs.
- Git local ops (init/add/commit/status/diff/log/branch/checkout/merge,
  concurrent readers, failed-op cleanup, close/reopen):
  `tools/git-local-test.sh` (PASS).
- HTTPS loopback (TLS 1.2/1.3, CA verify, hostname check + mismatch
  reject, conn refused, urandom, partial I/O, clean shutdown):
  `tools/tls-loopback-test.sh` (PASS).

### Filesystems and storage
- tmpfs + root initramfs read/write; ext2 normal read/write + fsync;
  file-backed exec; fsync; `mknod`/`mknodat` (fifo + device nodes,
  EEXIST on duplicate; EROFS on read-only ext2/ext4 mounts).
- virtio-blk, NVMe, AHCI/SATA; virtio-net, e1000; TCP/UDP; HTTP;
  loopback; epoll socket readiness.
- Test: acceptance, `tools/ext2-test.sh`, `tools/nvme-test.sh`,
  `tools/ahci-test.sh`, `tools/glibc-test.sh` net echo.

## Experimental (works, with known limits)

- **5+ Python threads / 5+ party barriers and GIL-heavy workloads**:
  complete slowly (tens of seconds) or stall; 1-4 threads are Stable.
  Repro saved in test logs; do not use for latency-sensitive work.
- **ext4** (normal ops, create/write/extend/sparse/large-file/fragmented/
  truncate, mkdir/rmdir/unlink/rename, chmod/chown, stat metadata, fsync):
  functional batteries pass on scratch images. Mutation is limited to
  depth-0/depth-1 extent trees; unsupported features and external xattrs
  are refused, and ambiguous I/O poisons further ext4 writes. There is
  **no JBD2, no journal replay, no crash recovery** — not for important
  data. See `docs/linux-driver-status.md` and `docs/known-limitations.md`.
- **8 vCPU**: boots and runs core tests; scheduling/latency limits
  documented per-test; not part of the Stable gate.
- **TCG (no KVM)**: smoke-tested only; timing-sensitive tests may be slow.

- **DRM/KMS UAPI subset** (`/dev/dri/card0`, one virtual connector/
  encoder/CRTC/primary plane): VERSION, GETRESOURCES, GETCONNECTOR,
  GETENCODER, GETCRTC, SETCRTC, GETPLANERESOURCES, GETPLANE, CREATE/
  MAP/DESTROY_DUMB, ADDFB/ADDFB2 (+GETFB/GETFB2), RMFB, PAGE_FLIP with
  completion events, GETCAP/SET_CLIENT_CAP, SET/DROP_MASTER. Page flip
  copies the framebuffer to the GOP scanout synchronously, then queues
  the event; there is no vsync, so tearing is possible. Verified by
  `tools/drm-test.sh` (raw-ioctl client, modeset, double-buffer flips
  with events, repeated open/close, no leaks; SMP1/SMP4 KVM + SMP1 TCG).

## Unsupported (explicitly refused, never faked)

- Wayland, X11/Xwayland, OpenSSH client/server, D-Bus: ENOSYS.
- `.ko` beyond the documented EDU vertical (see `docs/linux-driver-status.md`).
- systemd units, containers/namespaces beyond UTS/pid basics, auditors,
  32-bit ELFs.
- Unsupported `*at` flag combos: ENOSYS/EINVAL/EOPNOTSUPP.

## Reproduction

Each claim above names its test. Run the Level 1 gate (see Track 7) for
the full matrix; results are PASS/FAIL/CRASH/TIMEOUT/SKIP/ENVIRONMENT
LIMITATION per test, never inferred compatibility ratios.
