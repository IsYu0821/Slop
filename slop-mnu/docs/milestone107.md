# Milestone 107 — futex requeue, socketpair flags, softlockup pacing

Three independent functional changes bundled here as a milestone after
they were developed in isolation: the FUTEX_REQUEUE pair used by condvar
broadcasts, the `socketpair(2)` flag fix that Python's default invocation
depended on, and a pacing tweak to the kernel-mode soft-lockup reporter.

## What changed

- `kernel/futex.rs`: `FUTEX_REQUEUE` (3) and `FUTEX_CMP_REQUEUE` (4).
  glibc and musl condvar broadcasts end their broadcast by requeuing the
  remaining waiters from the condvar word to the associated mutex futex
  word; each mutex unlock then wakes exactly the next waiter in order.
  The dispatcher passes the new `uaddr2` through `sys_futex`, validates
  alignment, wakes up to `val` waiters on `uaddr`, and rebinds up to
  `nr_requeue` further waiters to `uaddr2` without waking them.
  `FUTEX_CMP_REQUEUE` additionally checks the word equals `val3`,
  failing with `EAGAIN` otherwise. Linux ABI: `sys_futex` now forwards
  `uaddr2` to the futex module instead of discarding it.
- `kernel/linux_abi/mod.rs`: `sys_socketpair(2)`: Python and glibc call
  `socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, ...)` (and sometimes
  `SOCK_NONBLOCK`); the kind argument carries those bits in its high
  bytes. The old code only accepted bare `SOCK_STREAM`/`SOCK_DGRAM` so
  any standard Python `socket.socketpair()` call failed with
  `ESOCKTNOSUPPORT` — meaning `socketpair` was effectively broken for
  real programs. The kind is now decoded from the low nibble; remaining
  high bits are validated (`SOCK_NONBLOCK`, `SOCK_CLOEXEC` only) and
  applied to both descriptors via the fd table and `close_on_exec`.
- `kernel/linux_abi/mod.rs`: epoll readiness (`epoll_ready`): the
  descriptor-table index was passed straight into `fd::kind`, treating
  the raw fd number as the description id. Any fd != its description id
  reported the wrong readiness (typically `false`), so Python selectors
  over socketpair/AF_UNIX spun without making progress. Resolve the
  description id with `fd_id(fd)` before `kind()`.
- `kernel/task.rs`: the soft-lockup reporter now paces once per
  `SOFTLOCKUP_TICKS` window per CPU (`LAST_REPORTED`) instead of
  printing every tick after the first stall; the in-IRQ waiter-list dump
  was removed (already available on demand in `/proc/slop-stats`).

## Verification

- acceptance PASS; BusyBox 115/115 PASS; differential PASS (e2fsck
  clean, free counts exact); ext4 hard-link mutation battery PASS;
  official `test_threading` no longer erroring out at import time.
- Python `asyncio.gather(...)` smoke PASS (matches native behavior);
  thread-heavy asyncio exercises (`test_asyncio`) remain limited by the
  scheduler single-vCPU preemption gap tracked in the handoff.

Known issue preserved: `Barrier`-rooted tests still stall on single
vCPU. Track 1 (Python Barrier/Condition) remains open; this milestone
does not close it.
