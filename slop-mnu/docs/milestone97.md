# Milestone 97 — AF_UNIX STREAM readiness, half-close, SO_PEERCRED

The AF_UNIX STREAM plane was already deep (bind/listen/connect/accept,
`SCM_RIGHTS`/`SCM_CREDENTIALS` over a stream, `SO_PASSCRED`,
`shutdown`, ring-buffer transport with EOF). This milestone fixes the
correctness gaps found by a new differential battery and makes the
readiness surface Linux-compatible.

## Readiness

`poll`/`select`/`ppoll`/`epoll` on sockets previously reported any
readiness against **any requested mask** (a fresh socketpair was always
"ready" for `POLLIN`). Both issues are fixed:

- `sys_poll` now parses the requested events mask from each `pollfd`
  and only reports requested events.
- Socket readiness is state-aware for AF_UNIX (`socket::poll_readable` /
  `poll_writable`): readable when bytes are buffered, the peer closed
  its write side (EOF), or a listening socket has a pending connection;
  writable with buffer space (listening sockets report writable, as on
  Linux). AF_INET keeps the legacy always-ready answer until the netns
  exposes real readiness.
- The `select` and `epoll` paths share the same socket-aware predicates.

## Half-close (`shutdown`)

`shutdown(fd, SHUT_WR)` now closes only the caller's write side:
the peer observes EOF after draining, and may still write to this end.
`SHUT_RD` EOFs the caller's reads. `SHUT_RDWR` both. Previously
`shutdown` closed both directions, so a peer could never write back
after the other's `SHUT_WR`, breaking every protocol that half-closes
(HTTP `shutdown(SHUT_WR)` ping, SSH EOF signalling, D-Bus teardown).
`close()` now also marks the peer's socket `gone`, which drives EPIPE on
its next write (Linux: `SIGPIPE`/`EPIPE` to a destroyed peer).

## SO_PEERCRED

`getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &cred, &len)` now reports the
`struct ucred` (pid, uid, gid) of the process that created the socket,
captured at `socket()` time — the Linux semantic relied on by D-Bus,
Wayland and OpenSSH for fast credential handoff. (See the note in the
compat ledger: the credential is captured at *socket creation*, which
matches Linux for the common cases; `socketpair` reports the creating
process for both ends.)

## New differential battery — DIFF_UNIXSTR_OK

Byte-exact native-vs-guest comparison covering: socketpair, bind /
listen / connect / accept with `poll` readiness before and after the
connect, partial reads (`read 3` after `write 5`), poll readiness
transitions, `shutdown(SHUT_WR)` with EOF on the peer's read side and
continued writability back, `SO_PEERCRED` pid/uid/gid values.

## Verified

acceptance PASS · differential PASS (native and guest, e2fsck clean,
exact free counts) · busybox 115/115 · `DIFF_UNIXSTR_OK` PASS in both ·
`DIFF_UNIXDG_OK` unchanged · fileexec (ext2+ext4) unchanged.

## Known remaining (unchanged)

- AF_INET socket readiness still reports always-ready (no netns readiness
  yet).
- Kernel-side `shutdown(SHUT_RD)` does not proactively discard pending
  data (matches Linux's "reads return 0" for the common tests; full
  discard semantics not yet modeled).
- `SCM_RIGHTS` across `fork`/`dup`/`exec` combined with `MSG_CMSG_CLOEXEC`
  beyond current coverage; `SCM_SECURITY`/`SCM_TIMESTAMP` not modeled.
