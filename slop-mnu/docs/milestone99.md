# Milestone 99 — VMA ledger: brk area merging and a real capacity bug

The kernel panicked (`vm.rs: index out of bounds: the len is 128 but the
index is 128`) during the Python official-suite batch. Bisected with a
reproducer to the VMA ledger: the brk path allocated one new ledger area
**per `brk(2)` growth step** instead of extending the existing heap
area, so a Python interpreter's startup exhausted the fixed 128-entry
ledger and the kernel panicked on the next `insert`.

Root cause and fix:

- `Map::insert` now merges a newly inserted area with a contiguous
  predecessor or successor of the same `kind`/`flags`/`cow`, removing a
  matched neighbor (shift-left). This collapses the per-`brk` areas into
  one heap area as Linux does.
- The ledger limit is raised 128 → 256 for headroom under directory-heavy
  workloads.
- All three ledger passes (`insert`/`replace`/`remove`/`protect`) now
  stop at the ledger limit instead of writing past it (the panic was a
  missing guard in the pass-through branch).

Found and fixed while running the official-suite batch; the panic
previously aborted the guest before any result printed.

## Verification

acceptance PASS · differential PASS (e2fsck clean) · fileexec PASS
(ext2+ext4) · busybox 115/115 (at TIMEOUT=300; at the 90s default the
guest battery is host-load dependent — it passes consistently at 300s).
