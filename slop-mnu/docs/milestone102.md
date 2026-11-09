# Milestone 102 — performance counters, block cache, and wait scheduling

## Measurement setup

The reproducible anchor profile is unmodified CPython 3.12.3 on native Linux
and Slop KVM with 2 GiB and 1 vCPU, booting the same FHS ext4 seed. The
official-test harness now records native wall/user/system time, context
switches, page faults, and peak RSS via `/usr/bin/time`; guest results include
per-test `/proc/slop-stats` deltas and sampled per-syscall cycle counts. Guest
child stdout/stderr is drained during execution so large test reports cannot
fill a pipe and block the test process.

## Root cause and fix

The first Slop-side scheduler bottleneck was the kernel bootstrap task waiting
for the initial user process. `wait_child()` repeatedly yielded and halted
while leaving PID 1 Runnable. The syscall-return heuristic saw that task as a
claimable run-queue entry and handed off on nearly every syscall. In the KVM
test_bool run, this produced 4,443 run-queue yields for 4,440 syscalls and 8,607
context switches. The kernel wait loop now marks that task to defer syscall-
return handoffs while it waits; explicit scheduling and child-exit wakeups can
still select it.

## Measured results

| Workload/profile | Before | After |
|---|---:|---:|
| `test_bool`, KVM 2 GiB/1 vCPU | 16.8 s; 8,607 context switches; 4,443 run-queue yields | 1.3 s; 418 context switches; 272 run-queue yields |
| BusyBox, TCG, 256 MiB/1 vCPU | timed out at 90 s during the shell/file battery | PASS, all 115 outputs match Linux within the 90 s profile |
| Pure Python microbenchmarks, native -> KVM 2 GiB/1 vCPU | arith 0.003 -> 0.003 s; string 0.002 -> 0.001 s; dict 0.005 -> 0.011 s; list 0.001 -> 0.001 s | Same inline code and CPython 3.12.3 binary; KVM guest `test_bool` import 0.491 s (0.488 s CPU), test run 0.172 s (0.172 s CPU), total child 0.980 s vs native 0.019 s import, 0.002 s run, 0.041 s child total |

The initial test_pickle block-I/O probe showed 3.536 GB and 904,646 device
read requests before caching. The write-through 4 KiB cache reduced this to
13.4 MB and 3,265 requests (902,484 cache hits); measured device wait fell
from 55.9 s to 0.33 s in that run. The test itself did not finish in that
pre-scheduler run, so that is an I/O-volume result, not a claimed wall-time
pass.

Native host baselines recorded under load were test_json 88.18 s (87.50 s
user), test_pickle 11.14 s (10.79 s user), and test_os 3.23 s (2.30 s user).
These differ substantially from earlier less-loaded host runs; the harness now
stores CPU time as well as wall time so host contention is visible.

## Implementation

- `/proc/slop-stats`: per-number syscall totals with one per-CPU atomic update
  per syscall; one-in-64 sampled syscall cycle timings; demand/COW/file faults;
  block requests/bytes/wait/poll counters; futex, timer, IPI, context-switch,
  run-queue, cache, getdents, and console/serial counters.
- `kernel/driver/blk.rs`: bounded 4 MiB direct-mapped 4 KiB read-through cache.
  Writes are synchronous write-through; successful writes refresh cached bytes,
  and a partial failed write invalidates the cache. A write generation prevents
  stale ext4 metadata and path-cache snapshots after mutation.
- `kernel/ext4.rs` and `kernel/vfs.rs`: generation-keyed superblock, group
  descriptor, inode, and positive disk-path caches. ext2/ext4 directory
  iteration now resumes from byte-offset cookies instead of rescanning already
  emitted directory entries.
- `kernel/task.rs`: the syscall-return yield heuristic now scans for a
  genuinely claimable task instead of trusting a stale push/pop delta; the
  bootstrap child-wait path defers that handoff while it waits.

## Verification and remaining work

PASS: cargo check, check-source, check-abi, acceptance, differential (e2fsck
clean), BusyBox 115/115, heap, execveat, fileexec ext2+ext4, ext4 write/mutate,
cputime, stop/continue, SMP, and the guest `/proc/slop-stats` probe.

`test_os` now completes under KVM 2 GiB/1 vCPU in 17.2 s, but is **FAIL** with
21 failures, 31 errors, and 63 skips. Among the remaining common ABI/VFS gaps
are timestamp updates (`utime`), hard links, `posix_spawn`/wait semantics,
invalid-fd error checks, undecodable byte paths, and sendfile-to-socket.
The latest test_pickle run is **HARNESS FAILURE**: QEMU exits without
`PYOFF_DONE` or a parsed test result. The `_asyncio`, full AF_UNIX STREAM,
JBD2/crash recovery, DRM/KMS, Wayland/X11, broader Linux software, and full
KVM/TCG memory matrix remain open.
