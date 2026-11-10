# Milestone 104 — process-spawn clone flags

glibc's `posix_spawn` paths use `clone(2)`/`clone3(2)` with child-TID flags.
Slop rejected a legacy clone whose `CLONE_CHILD_SETTID`/`CLONE_CHILD_CLEARTID`
pointer was non-null, so Python `os.spawn*` tests failed with `EINVAL` before
the child could execute.

## What changed

- Process-spawn clone variants accept `CLONE_PARENT_SETTID`,
  `CLONE_CHILD_SETTID`, and `CLONE_CHILD_CLEARTID` while retaining the COW
  process address-space semantics used for `CLONE_VM`/`CLONE_VFORK` spawns.
- Parent TID is stored before clone returns. Child TID is stored in the forked
  address space before the child resumes user code; clear-TID is zeroed and
  futex-woken on process exit.
- `exit_group(2)` from MS103 now has an end-to-end pthread test: a worker
  terminates its process with status 37, and the fork parent observes that exact
  exit status.

## Verification

- Dedicated exit-group probe: PASS.
- Unmodified glibc pthread/condition-variable smoke: PASS.
- Official `test_os`, KVM 2 GiB/1 vCPU: **FAIL**, 21 failures, 16 errors, 63
  skipped, completed in 21.7s. All 15 `os.spawn*` EINVAL errors seen before the
  clone-flag fix disappeared; remaining issues include hard links, `utime`,
  `statvfs`, invalid-fd checks, byte paths, sendfile-to-socket, and directory
  cleanup.
- `test_pickle`, KVM 2 GiB/1 vCPU: **FAIL** at `test_unpickle_module_race`.
  Faulthandler shows threads stuck in CPython's barrier/import-lock
  interaction. Native test_pickle passes. Futex/import-lock race remains open.
- Build, check-source, check-abi, acceptance, differential, BusyBox 115/115,
  ext4 write/mutate, cputime, stop/continue, SMP, and `/proc/slop-stats` probe:
  PASS.
