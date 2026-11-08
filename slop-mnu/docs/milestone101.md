# Milestone 101 — POSIX CPU clocks done properly

The guest `clock_gettime` returned `EINVAL` for glibc's encoded CPU
clock IDs, so `pthread_getcpuclockid`/`clock_getcpuclockid` were
unusable (the Python `test_time` battery: `OSError: [Errno 22]
Invalid argument`).

## What was wrong

1. Encoded CPU clocks were compared against `u64::MAX`, but glibc
   passes the ID in the low 32 bits of the syscall register (the top
   half is zero), so negative IDs arrived as large positive values and
   never matched — `clock_gettime` returned `EINVAL` unconditionally.
2. `CLOCK_PROCESS_CPUTIME_ID` returned only the calling process's own
   accounted ticks; thread CPU time was invisible to it.

## What changed

- `decode_encoded_cpu_clock`: truncates the ID to 32 bits, reads the
  sign in bit 31, extracts the tag (`2` = thread clock, `6` = process
  clock) and the tid/pid in the remaining bits. `clock_gettime` and
  `clock_getres` accept both plain (`2`/`3`) and encoded CPU clocks.
- `task::process_cpu_ns_sum(tgid)`: sums the accounted ticks of the
  leader and every live thread whose `tgid` matches. The plain
  `CLOCK_PROCESS_CPUTIME_ID` path uses it.
- `CLOCK_THREAD_CPUTIME_ID` returns the calling thread's own ticks.

## Verification

`test_time` PASS (59/59, 3 skip) · new unmodified-host-glibc smoke
(`tests/glibc-clock.c` + `tools/glibc-clock-test.sh`) PASS (dynamic
binary, `pthread_getcpuclockid` + `clock_gettime` + `clock_getres`) ·
acceptance PASS · differential PASS (e2fsck clean, exact free counts) ·
`check-source` PASS.

## Known remaining

- Dead thread's CPU clock reports `EINVAL` (Linux reports `ESRCH`);
  exact error-code parity is future work.
- `clock_nanosleep`/`timer_create` on the encoded clocks not wired up
  (Linux accepts them with `TIMER_ABSTIME` only on process clocks; not
  required by the current test battery).
