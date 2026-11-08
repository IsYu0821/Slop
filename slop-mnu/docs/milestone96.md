# Milestone 96 — Demand-page readahead; heap-backed execve staging

Two changes that make the CPython-from-disk path measurably faster and
let it run real programs with long arguments.

## Demand-page readahead

On a fault for a page in a `VmKind::File` mapping, the demand pager now
also populates the following up-to-8 pages of the same mapping in the same
fault (present pages are skipped). libc and the CPython executable are
read almost entirely linearly, so this removes most of the per-page
request cost that remained after MS95.

| probe | before MS96 | after MS96 |
|---|---|---|
| fork+exec CPython from ext4 (exit) | ~3.9 s | ~2.6 s |

The change is deliberately small: the faulted page itself and up to
eight following pages follow the identical read/map path as the single
fault, so correctness, hole/zero-fill semantics and COW behavior are
unchanged.

## execve argv/envp staging on the heap

The argv/envp vectors were copied into fixed kernel-stack arrays
(`[[0u8;512];32]` each). This capped every single argument at 512 bytes
and 32 arguments total — real-world `python -c '<embedded program>'`
invocations (~1.5 KB) died with `E2BIG` before the kernel even looked at
the image.

The staging run now lives in a single `alloc_contiguous` heap block
(`EXEC_MAX_VEC=64` × `EXEC_MAX_STR=2048`, split into argv and envp
halves = 128 KiB total), copied through `copy_exec_vec` with a slot
stride. The block is released with `release_frame` after the image load
commits (or on every error path), so the per-exec frame cost is
bounded and reclaimed. Loading, commit and offset logic are unchanged.

Measured: `python3 -c '<~1.6 KB embedded program>'` executes
(previously `E2BIG`); the Python official-suite harness's embedded
code strings now exec on the same footing as ordinary commands.
Linux still permits much larger arguments (~128 KiB per argument);
the 2048-byte slot is a documented bound in this kernel, not a UAPI
claim.

## Known remaining

- `test_int` is flaky in the guest: the subprocess sometimes stops
  producing output around ~30 guest-seconds and the harness times out;
  other runs complete (~57-63 s). Tracked as KI-5; the wedge is not yet
  isolated (candidates: a scheduler/preemption edge under a CPU-bound
  child on a single vCPU, or a missed wakeup in the driver's
  `wait4(WNOHANG)` path). test_bool has never wedged.
- Demand-paging is one request per page with 8-page readahead; a
  bigger window or POPULATE-style prefaulting would trade memory for
  more time.

## Verification

acceptance PASS · differential PASS (e2fsck clean, exact free counts) ·
busybox 115/115 · heap PASS · execveat PASS · fileexec PASS (ext2+ext4) ·
ext4 read-only/mutate/write/extend PASS · official `test_bool` PASS
(31) · official `test_int` PASS in the runs where the flaky wedge did
not trigger.
