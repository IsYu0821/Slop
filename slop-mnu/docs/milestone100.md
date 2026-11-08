# Milestone 100 — Per-process RLIMITs and a getrusage int32 fix

Two related gaps found by the official `test_resource` battery, fixed
without any test-specific hacks.

## Per-process RLIMITs

`Process` now carries a `[u64;16]` table of current RLIMIT values.
Defaults follow Linux (8 MiB `RLIMIT_STACK`, 4096 `RLIMIT_NOFILE` /
`RLIMIT_NPROC`, unlimited elsewhere). Semantics:

- `getrlimit`/`prlimit64` report `rlim_cur = table[i]`,
  `rlim_max = RLIM_INFINITY`.
- `setrlimit`/`prlimit64` with a new limit validate `cur <= max <=
  RLIM_INFINITY` and store `rlim_cur` per process; they inherit across
  fork (thread groups share the process struct).
- `prlimit64` returns the **OLD** limit (Linux behavior — the Python
  `resource.prlimit` binding depends on this).
- `RLIMIT_FSIZE` is enforced at write time in `fd::write`: once the
  offset reaches the limit, writes return `EFBIG` without touching the
  file (partial writes return the allowed remainder).

`RLIM_INFINITY` is now the Linux value (`ULONG_MAX`), printed by
CPython's `resource` module as `-1`.

## getrusage int32 truncation

`sys_getrusage(who)` compared `who` against `u64::MAX`. glibc passes
`who` in the low half of the same register that sign-extends on the
syscall boundary, so `RUSAGE_CHILDREN` (-1) arrives as
`0x0000_0000_ffff_ffff`, never matching. `who` is now truncated to
`i32`, matching the C ABI; `getrusage(RUSAGE_CHILDREN)` works.

## Verification

acceptance PASS · differential PASS (e2fsck clean, exact free counts) ·
busybox 115/115 · official `test_resource` PASS (11/11) · `test_int`
unchanged · `check-source` PASS.
