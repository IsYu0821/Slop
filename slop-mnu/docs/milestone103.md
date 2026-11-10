# Milestone 103 — Linux process-wide exit and thread cleanup

## What changed

- `exit_group(2)` now has process-wide semantics. The kernel records the
  requested status for each live task in the thread group, wakes sleeping
  siblings, and has the leader wait until the remaining threads have exited
  before tearing down the shared process address space. A thread that invokes
  `exit_group` exits itself; the leader completes the group exit.
- Thread counts in `/proc/<pid>/status` use TGID membership and exclude dead
  tasks. Futex waiters belonging to an exiting task are removed so a stale
  waiter cannot be reused by a later TID.
- Added an unmodified Linux-style C probe: a worker thread calls
  `SYS_exit_group(37)`, and the fork parent verifies the child exits with code
  37 (`EXIT_GROUP_OK`).

## Verification

`tools/exit-group-test.sh` PASS · unmodified glibc pthread/condition-variable
test PASS · acceptance PASS · BusyBox 115/115 PASS.

The `test_os` battery remains FAIL (21 failures, 31 errors, 63 skipped).
The `test_pickle` harness now returns a structured FAIL with the
faulthandler trace instead of losing the QEMU result. Its remaining
`test_unpickle_module_race` hang has threads blocked in CPython's
barrier/import-lock interaction; the broader futex/import-lock race is not
resolved by this milestone.
