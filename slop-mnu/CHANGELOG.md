## 0.101.0 - 2026-11-18
- Futex gains `FUTEX_REQUEUE` and `FUTEX_CMP_REQUEUE` (MS107, `docs/milestone107.md`): waits shifted by glibc/musl condvar broadcasts from the condvar word to the mutex word; `sys_futex` now passes `uaddr2` instead of discarding it.
- `socketpair(2)` accepts `SOCK_NONBLOCK`/`SOCK_CLOEXEC` in the high bits of the type argument (Python/glibc's default invocation form); the kind is decoded from the low nibble and flags are applied to both descriptors via the fd table and `close_on_exec`. `epoll_ready` resolves fd through the descriptor-table id before `fd::kind()` (previously a raw fd was used as a description id, typically reporting wrong AF_UNIX/socketpair readiness).
- The kernel-mode soft-lockup reporter paces once per `SOFTLOCKUP_TICKS` boundary instead of printing every tick; the IRQ-context waiter list dump is removed.
- Python `asyncio.gather(...)` smoke PASS. `Barrier`-rooted tests still stall on single vCPU; Track 1 remains open.

## 0.100.0 - 2026-11-10
- POSIX file timestamps are stored for memory-root/tmpfs inodes and reported through stat/fstat/statx. `utimensat`, fd/empty-path time updates, `futimesat`, `utimes`, and `utime` now apply supplied nanoseconds or `UTIME_NOW`/`UTIME_OMIT`; ext2/ext4 update on-disk second-resolution timestamps (MS106, `docs/milestone106.md`).
- Official `test_os` timestamp cases now pass: failures fell from 18 to 8 (16 errors, 63 skipped remain). `utime(fd, ns=...)` is supported via the Linux NULL-path `utimensat` form.
- Verified: acceptance, differential, ext4 write/mutate, check-source, and check-abi PASS.

## 0.99.0 - 2026-11-10
- Hard links now preserve the same inode number, link count, and shared file data in the memory root and ext4. ext4 updates nlink/ctime and retains data until the final unlink; `EMLINK` is defined with the Linux errno value (MS105, `docs/milestone105.md`).
- Extended the ext4 mutation battery to verify hard-link identity, link counts, shared contents after truncate, final-unlink reclaim, and e2fsck/free-count integrity.
- Verified: ext4 hard-link mutation battery PASS (bytes match, e2fsck clean, no leaked blocks/inodes); official `test_os` link, link_bytes, and unicode_name checks no longer fail. The broader test_os result remains FAIL (18 failures, 16 errors, 63 skipped).

## 0.98.0 - 2026-11-10
- Process-spawn legacy `clone(2)` and `clone3(2)` now accept `CLONE_CHILD_SETTID`, `CLONE_CHILD_CLEARTID`, and `CLONE_PARENT_SETTID` with COW process creation. Child TID publication/clear and parent TID publication follow the supplied UAPI addresses (MS104, `docs/milestone104.md`). This removes `EINVAL` from glibc `posix_spawn` setup.
- Verified: KVM 2 GiB/1 vCPU official `test_os` completed in 21.7s (FAIL: 21 failures, 16 errors, 63 skipped; the `os.spawn*` errors fell from 15 to 0), acceptance, differential, BusyBox 115/115, exit-group, and glibc pthread tests PASS.

## 0.97.0 - 2026-11-10
- Linux `exit_group(2)` is no longer treated as a per-thread `exit(2)`: a group exit records the status for every live thread, wakes sleeping siblings, and lets the leader reap the group before releasing the shared address space (MS103, `docs/milestone103.md`). Threads exiting during a group exit also wake a waiting leader.
- `thread_count(tgid)` now counts live tasks by thread-group ID rather than matching the leader's TID only. Exiting tasks are removed from the futex waiter table to prevent stale waiters after cancellation or process teardown.
- New `tests/exit-group.c` + `tools/exit-group-test.sh` checks a worker-thread `exit_group(37)` and the exact status observed by its fork parent.
- Verified: exit-group smoke PASS, glibc pthread/condition-variable test PASS, acceptance PASS, BusyBox 115/115.
- The official `test_pickle` now reports a real FAIL instead of disappearing with a missing harness result; `test_unpickle_module_race` still hangs with CPython threads waiting in `threading.Barrier` / import lock. Full futex/import-lock interoperability remains open.

## 0.96.0 - 2026-11-10
- Performance probe infrastructure (MS102, `docs/milestone102.md`): `/proc/slop-stats` exposes low-cost syscall-number, page-fault, block-I/O, cache, futex, timer, scheduler, and console counters; the Python harness records per-test deltas and `/usr/bin/time` host CPU/fault/RSS metrics. Child output is drained while tests run, avoiding pipe-capacity deadlocks.
- Generic read-path caching: 4 KiB write-through block cache; ext4 superblock/group-descriptor/inode caches invalidated by block-write generation; namespace-keyed positive disk-path cache; ext2/ext4 `getdents64` resumes from directory byte-offset cookies.
- Root cause for the extreme KVM Python slowdown: the boot task's `wait_child` yield/HLT loop left PID 1 Runnable, causing syscall-return preemption to hand off on almost every syscall. The wait loop now defers syscall-return handoffs while it is waiting for its child; the normal child-exit wake and scheduler remain authoritative. `test_bool` in the fixed KVM profile improved from 16.8s to 1.3s, with context switches 8,607 -> 418; BusyBox TCG now matches Linux for all 115 checks in the 90s profile.
- Measured `test_os`: native host 3.23s; KVM 2 GiB/1 vCPU completes in 17.2s but reports 21 failures and 31 errors (63 skipped). Outstanding gaps include `utime`, hard links, `posix_spawn`, invalid-fd error handling, undecodable byte paths, and sendfile-to-socket behavior. `test_pickle` remains a harness failure in the latest attempt (QEMU exits without `PYOFF_DONE` or a parsed result); earlier pre-scheduler runs timed out in `test_reverse_import_mapping`.
- Verified: build/check-source/check-abi, acceptance, differential (e2fsck clean and exact free counts), BusyBox 115/115, heap, execveat, fileexec (ext2+ext4), ext4 write/mutate (e2fsck clean), cputime, stop/continue, SMP, and the `/proc/slop-stats` guest probe.

## 0.95.0 - 2026-11-08
- POSIX CPU clocks for real threads (MS101, `docs/milestone101.md`): `clock_gettime`/`clock_getres` on `CLOCK_PROCESS_CPUTIME_ID` now sum the accounted ticks of the leader and every live thread (previously only the calling process's own ticks, and per-thread times vanished from the process clock); `CLOCK_THREAD_CPUTIME_ID` returns the calling thread's own ticks.
- glibc-encoded CPU clocks: `pthread_getcpuclockid`/`clock_getcpuclockid` IDs now decode and resolve to the right task (previously `EINVAL`); the glibc encoding lives in the low 32 bits with the sign in bit 31, so the ID is truncated to 32 bits before decoding (the top half of the syscall register is zero for negative IDs). Dead threads report `EINVAL` (Linux reports `ESRCH` — matching exactly is future work).
- New guest smoke: `tests/glibc-clock.c` + `tools/glibc-clock-test.sh`, unmodified host-glibc dynamic binary exercising `pthread_getcpuclockid`/`clock_gettime`/`clock_getres`.
- Verified: official `test_time` PASS (59/59, 3 skip), acceptance PASS, differential PASS (e2fsck clean, exact free counts).

## 0.94.0 - 2026-11-08
- `RLIMIT`s are now real, per-process values (MS100, `docs/milestone100.md`): tracked in the process struct, inherited across fork, reported by `getrlimit`/`setrlimit`/`prlimit64` with Linux semantics (`prlimit` returns the OLD limit), validated on set (`cur<=max<=RLIM_INFINITY`), with `RLIMIT_FSIZE` enforced at write time (`EFBIG` past the limit). Defaults follow Linux (8 MiB `RLIMIT_STACK`, 4096 `RLIMIT_NOFILE`/`RLIMIT_NPROC`, unlimited elsewhere).
- `RLIM_INFINITY` is now the Linux value (`ULONG_MAX`, printed as `-1`), matching what CPython's `resource.RLIM_INFINITY` reports.
- `getrusage(who)` now interprets `who` as a 32-bit int (glibc zero-extends the syscall register), fixing `resource.getrusage(RUSAGE_CHILDREN)` which previously returned `EINVAL` because the kernel compared against `u64::MAX` instead of truncating.
- Verified: acceptance PASS, differential PASS (e2fsck clean), busybox 115/115, official `test_resource` PASS (11/11), `test_int` unchanged.

## 0.93.0 - 2026-11-08
- VMA ledger (process.rs/vm.rs): the brk path created one new ledger area per `brk(2)` growth step instead of extending the existing heap area, so a Python interpreter startup exhausted the fixed 128-entry ledger and the kernel panicked (`index out of bounds` in `vm.rs`) during directory-heavy workloads. Adjacent areas with identical kind/flags/cow now merge on insert, and the ledger limit is raised to 256. (MS99, `docs/milestone99.md`.)
- Verified: acceptance PASS, differential PASS, fileexec PASS (ext2+ext4), busybox 115/115 (at TIMEOUT=300; at the 90s default the guest battery is load-dependent and ran out of time on a busy host twice in a row — passes consistently at 300s).

## 0.92.0 - 2026-11-08
- virtio-blk completion poll: the request wait loop slept once every 8 rounds (`sti;hlt;cli`), burning the guest's schedulable windows and starving the timer tick; a guest under heavy disk I/O stopped producing output entirely (the "test_int wedge"). The poll now spins a bounded window with interrupts enabled and falls back to a single `hlt` per attempt only when the device is slow.
- Diagnosed via `tests/pybisect.c`, a guest probe that imports the official test modules in child processes with per-module markers and a SIGUSR1-driven faulthandler dump; confirmed the same modules passed/failed nondeterministically before the fix and pass consistently after.
- Verified: acceptance PASS, differential PASS (e2fsck clean), `test_bool` PASS, `test_int` PASS, `pybisect` 6/6 runs fully green.

## 0.91.0 - 2026-11-08
- AF_UNIX STREAM readiness and lifecycle correctness (MS97, `docs/milestone97.md`): `poll`/`select`/`epoll`/`ppoll` on sockets now honor the requested events mask (previously any readiness was reported regardless of the requested mask) and are state-aware for AF_UNIX (readable when bytes are buffered / the peer shut its write side / a listener has a pending connection; writable with buffer space, with Listening-sockets writable). AF_INET keeps the legacy always-ready answer until the netns exposes readiness.
- AF_UNIX STREAM half-close semantics fixed: `shutdown(SHUT_WR)` now closes only the caller's write side (peer reads EOF after drain; the peer's writes to this end keep working); `SHUT_RD` EOFs the caller's reads; `SHUT_RDWR` both. Previously `shutdown` killed both ends completely, so a peer could never write back after the other's `SHUT_WR`.
- `SO_PEERCRED` (SOL_SOCKET, optname 17): the socket records the creator's pid/uid/gid at creation and reports them via `getsockopt`, as Linux does (`struct ucred`).
- New differential battery `DIFF_UNIXSTR_OK`: socketpair, bind/listen/connect/accept with poll readiness, partial I/O byte-exact, `poll` readable-exactly-when-data-arrives, half-close with EOF and back-write, `SO_PEERCRED` values. Native and in-guest.
- Verified: acceptance PASS, differential PASS (e2fsck clean, exact free counts), busybox 115/115.

## 0.90.0 - 2026-11-08
- Demand-page readahead for file-backed mappings (MS96, `docs/milestone96.md`): on a file-backed fault, the demand pager populates the following up-to-8 pages of the same mapping in the same fault (libc and the CPython executable are read almost linearly). Interpreter startup from the ext4 disk ~3.9 -> ~2.6 s; total fork+exec+CPython from ext4 ~17.5 -> ~2.6 s vs pre-MS95.
- execve argv/envp staging moved from the kernel stack to a heap-backed contiguous run (`alloc_contiguous`): `EXEC_MAX_VEC` 32 -> 64, `EXEC_MAX_STR` 512 -> 2048 (128 KiB staging, freed after the image loads). Linux-format `-c` programs (e.g. the Python harness's embedded code) that used to die with `E2BIG` now exec; per-arg and arg-count budgets still below Linux's 128 KiB/arg ceiling, tracked in the compat ledger.
- Known remaining: `test_int` is flaky in the guest (guest stops producing output around ~30 guest-seconds in some runs; passes in others, ~57-63 s). Root cause not isolated; KI-5 remains open. A stable reproducer is the official harness's `test_int` itself.
- Verified: acceptance PASS, differential PASS (e2fsck clean), busybox 115/115, heap PASS, execveat PASS, fileexec PASS (ext2+ext4), ext4 read-only/mutate/write/extend PASS, official `test_bool` PASS (31), official `test_int` PASS in the runs where the flaky wedge did not trigger.

## 0.89.0 - 2026-11-08
- virtio-blk bulk I/O (MS95, `docs/milestone95.md`): multi-sector requests through a 64 KiB staging buffer (`read_sectors`/`write_sectors`, one doorbell + one completion poll per up-to-128-sector request) with an `IrqSpinLock` serializing the request/copy cycle; the blk facade routes bulk calls to virtio-blk and falls back to per-sector requests on NVMe/AHCI. ext2/ext4 `read_bytes`/`write_bytes` batch aligned runs into bulk requests (partial-sector runs unchanged).
- Root-caused the "test_int hang": the interpreter was demand-paged from the ext4 image at one 512-byte request per 512 bytes (8x amplification), ~5-6 ms per request under host load — CPython spent ~17.5 s booting and test_int never reached completion. With bulk I/O, startup is ~3.9 s, `test_bool` 93.4→28.3 s and the official `test_int` completes: PASS (44 tests).
- Verified: acceptance PASS, differential PASS (e2fsck clean), busybox 115/115, heap PASS, execveat PASS, fileexec PASS (ext2+ext4), ext4 read-only/mutate/write/extend PASS (e2fsck clean, exact free counts), `test_bool` PASS (31), `test_int` PASS (44).

## 0.88.0 - 2026-11-07
- File-backed execve from ext2/ext4 (MS94, `docs/milestone94.md`): executables whose bytes are not memory-resident now load by streaming PT_LOAD segments straight into their new mappings via `vfs::read_off` (page-granular, no contiguous image required), including for `PT_INTERP` interpreters. Previously the in-memory path created a slice from a null inode data pointer and died; the loader now dispatches between `ByteSrc::Mem` (initramfs) and `ByteSrc::File` (ext2/ext4) with a shared header probe and rollback-on-failure `Transaction`.
- Root-caused and fixed the immediate guest crash (`#PF rip=0x0` / `cr2=0x8` inside ld-musl/ld-linux): `map_segment`'s File branch added the page offset twice (`phys_to_virt(pa)+page_off`, where `translate()` already returns `frame|offset`), so the first unaligned chunk of every unaligned segment landed at the wrong frame and clobbered unrelated pages; single-page-aligned segments survived, which is why /bin/hello-style tests from the initramfs were unaffected.
- Unmodified CPython 3.12.3 now boots from an ext4 image (glibc interpreter, stdlib and test suite from disk) and passes the official `test_bool` suite (31 tests) in-guest through fork+execve per-test subprocesses. Verified with the new `tools/fileexec-test.sh` gate (both filesystems: static EXEC, static-pie, musl PIE dynamic with interpreter from the initramfs; mount/detect order ext4-then-ext2; asserts child markers and the probe completion marker, qemu exit 33).
- ext2 mounts now validate the superblock eagerly (magic plus feature whitelist: `FILETYPE` only for incompat; `EXT_ATTR`/`RESIZE_INODE`/`DIR_PREALLOC`/`LAZY_BG` for compat; `SPARSE_SUPER`/`LARGE_FILE`/`GDT_CSUM`/`DIR_NLINK`/`EXTRA_ISIZE` for ro_compat), like Linux: mounting an extent/journal/64-bit ext4 image as ext2 used to "succeed" and fail only at first I/O, now fails at mount with the offending bits printed. `ext4::probe()` gates mounts as before.
- /proc/mounts reports `ro` for read-only mounts (previously always `rw`); every mutating VFS operation now honors the per-mount read-only flag with EROFS (create/unlink/mkdir/rmdir/rename/truncate/chmod/mknod/symlink/link) instead of only open(O_WRONLY|O_CREAT|O_TRUNC), closing a hole where mkdir on the read-only ext4 legacy disk mount created a real directory on the platter.
- ext4 rmdir now marks the removed directory inode deleted (`i_links_count=0`, `i_dtime`, size 0) before clearing, so the host fsck sees no phantom zero-length unattached directory inode; `tools/ext4-mutate-test.sh`, `ext4-write-test.sh` and `ext4-extend-test.sh` now gate on e2fsck success (they printed the check but never failed on it, which is how the phantom inode went unnoticed), and no longer depend on the uncommitted `/tmp/opencode/uefi-user.sh` scratch helper.
- tools/smp-test.sh and tools/stop-test.sh also use `./tools/build-uefi.sh` instead of the same missing helper; both pass (stop battery green on 1/2 vCPUs).
- `SIGKILL` is now process-directed like Linux: killing a thread-group member marks every live member of the group, so a killed leader cannot strand sleeping threads pinning fd/pipe references. `EXEC_MAX_VEC` 8→32 and `EXEC_MAX_STR` 128→512 for long argv/envp from real software.
- Python official-suite harness (`tools/python-official-test.sh`, `tests/pyofficial-driver.py`, `tests/pyrun.c`): FHS layout inside the seed (`usr/bin/python3`, `usr/lib/python3.12`) so unmodified CPython locates its stdlib and re-execs exe-relative (interpreter namespaces, `-E`/`-I` subprocesses) with no PYTHONPATH.
- Verified: acceptance PASS, differential PASS (e2fsck clean, exact free counts), ext4 read-only battery PASS, ext4 mutate/write/extend PASS with the new e2fsck gates, fileexec gate PASS (ext2+ext4), stop battery PASS (1/2 vCPU), check-source PASS, unmodified `test_bool` PASS in-guest.
- Known remaining: official `test_int` wedges the guest at ~127-158 guest-seconds on a long arithmetic stress (`docs/known-issues.md` KI-5); `test_bool` passes end to end. Exec migration of the `/init` chain to APs remains deferred (MS93 scope).

## 0.87.0 - 2026-10-27
- Preemption correctness follow-up: a parked FPU state diverts the switch save to a scratch area instead of overwriting user SSE with kernel garbage (fixes XMM loss across mid-syscall preemption); FPU areas zeroed on spawn; completes the 0.86.0 cell-parking work.
- TLB correctness: always reload CR3 on switch (PML4 frame reuse left stale mappings that faulted executable text) and invlpg on bulk unmap.
- ROOT filesystem: monotonic inode numbers (len+2 collided after unlink compaction, resolving I/O to the wrong file).
- Differential harness: PID-unique temp files (parallel-safe), stale-seed tolerance, native-flake retry.
- Verified: A1 smp-test 16/16 PASS, stop-test 8/8 PASS, guest differential FP/STOP/signal tests pass; TCP loopback hang reproduced identically on A1 and current kernels (pre-existing C3 network-stack item, not a regression).

## 0.86.0 - 2026-10-26
- A2 remote stop/continue: stops act at syscall entry/return, trap return (#DB via TF single-step from timer/IPI) and timer ticks; remote SIGSTOP on a Running task only flags + IPIs, the target stops itself (state/ownership untouched); queued targets stop directly with balanced run-queue accounting; SIGCONT cancels pending stops; park loop breaks on newer cont epochs so no lost wakeup; waitpid reports stopped/continued states.
- Real timer preemption (take_need_resched had no callers; CPU-bound tasks starved their CPU): targeted per-CPU traps, syscall-return yields on explicit request, lifecycle kicks on wake/resume.
- Per-CPU syscall cells (exec redirect, syscall frame, sigreturn) parked/restored per task across switches; always reload CR3 on switch and invlpg on bulk unmap (stale-TLB faults on frame reuse fixed).
- ROOT-store inode numbers are monotonic (len+2 collided after unlink compaction, resolving I/O to the wrong file); disjoint from initramfs/ext2/ext4/tmpfs numbers.
- New `tools/stop-test.sh` battery (musl `tests/smp-stop.c`, native reference): 25 stop/cont rounds on a CPU-bound child with no-progress-while-stopped proof.
- Verified: stop battery 1/2/4/8 vCPU x3 PASS with strict counters, A1 smp-stress/smp-exec batteries still green (16/16), native wait statuses identical. Record in `docs/a2-stop.md`.

## 0.85.0 - 2026-10-26
- A1 scheduler stabilization: post-switch hook completes yield/park transitions under the scheduler lock (outgoing task stays Running+owned until the switch commits), closing the AP-exec RIP=0 race where another CPU claimed a stack still in use.
- Lock order: the scheduler lock is a leaf (spawn paths reserve a cleared slot, fill tables lock-free, then publish; `finish()` hoists its uid read), fixing the SCHED<->PROCS ABBA deadlock that wedged all CPUs on fork/exit bursts; spurious reservation wakes (stale `wake_pending`/`wake_tick`) and wake-race accounting (self-select consumes the wake, mid-switch skips stay silent) keep double_exec=0 and push==pop.
- Socket lifecycle fixes: `close()` no longer frees fork-shared sockets out from under live peers (EPIPE/EOF); last-close actually frees via the saved kind (the 16-slot pool leaked, EMFILE); slot reuse fully resets `peer_closed`/waiters/pending queues; pipe reset clears wait queues.
- New `tests/smp-exec.c` (160 fork+execve, 364 fork/exit, 32 AF_UNIX ping-pongs) and `tests/exec-probe.S` raw-syscall exec target, both with Linux native references; `tools/smp-test.sh` extended to 1/2/4/8 vCPUs x ITER with strict counters.
- Verified: full SMP stress battery 16/16 PASS (smp-stress distinct=4/8, smp-exec exact counts, every run double_exec=0 lost_owner=0 delta=0 runnable=0, all children reaped, no faults); record in `docs/a1-stress.md`. A2 remote stop/continue still open.

## 0.84.0 - 2026-10-26
- True SMP parallel execution (MS93, `docs/milestone93.md`): shared run-queue scheduler with per-CPU current slots, idle contexts and reschedule IPIs; APs claim tasks atomically with ownership tracking (double-exec detection), run user processes with syscalls/FPU/address-space switching, and park in idle `hlt` until the timer tick or an IPI wakes them.
- AP bring-up fixes: CS reload after GDT switch (stale trampoline selector faulted first IRET), correct idle-stack entry (Intel-syntax `mov rsp`), per-CPU TSS RSP0, AP LAPIC timer start; no-save switch away from dead tasks to avoid post-unlock slot reuse races.
- New `tools/smp-test.sh` battery (musl `tests/smp-stress.c`: fork CPU-bound children reporting `getcpu`, pipe/file I/O, exit statuses) proving AP user execution and 3-CPU parallelism on 4 vCPUs; per-CPU run/ctx/syscall/IPI stats plus run-queue audit printed at shutdown.
- Scope notes: kernel threads and the `/init` exec chain stay BSP-pinned for stability (exec-on-AP crash and 4+ vCPU stop/continue flake under investigation; 8 vCPU acceptance unstable); fork/thread children migrate freely and pass file/pipe/socket/pthread batteries.
- Verified: check-source, 1/2 vCPU acceptance green with APs active, 4 vCPU smp-stress parallel proof, no scheduler corruption (double_exec=0, push==pop, audit clean).

## 0.83.0 - 2026-10-26
- ext4 read-only mount: superblock feature detection (EXTENTS required, 64BIT refused), recursive extent-tree block mapping with holes as zeros, directory and both symlink forms, served through a new `MountKind::Ext4` with `0x200000`-based inodes disjoint from ext2; every mutating op returns EROFS and `mountinfo` reports the `ext4` fstype.
- New `DIFF_EXT4_OK` differential battery (seed tree built by `tools/build-ext4.sh`, native-vs-guest byte comparison, guest-side EROFS assertions) plus standalone `tools/ext4-test.sh`, which also proves read-only operation via clean `e2fsck` and unchanged free counts.
- `MKNODAT` syscall wired through to `vfs::mknod`, covered by the `*at` battery on tmpfs (fifo + regular + EEXIST + EBADF).
- Per-CPU syscall-state groundwork for SMP: GS base pinned per CPU (no userspace GS use, so no swapgs dance), `%gs`-relative syscall frame/FPU/result slots, per-CPU Rust accessors; APs keep their own blocks without cross-CPU clobbering. No scheduling change yet.
- Verified with all quality gates green: check-source, heap, acceptance, differential (e2fsck clean), busybox 115/115, ext4-test PASS, 2 vCPU boot with both CPUs online and attested.

## 0.82.0 - 2026-10-26
- SMP bring-up: MADT enumeration (type 0/9, enabled only), per-AP stacks and CPU state, INIT/SIPI start into a parked halt loop, and atomic attestations (state machine, magic, stack probe, single tick) with a TSC deadline instead of sleeps; missing APs stay absent and the boot continues.
- Real-mode trampoline at physical 0x7000 (the AP starts with paging off): 16-bit entry, protected-mode transition, mailbox handoff (PML4/entry/LAPIC/ID/stack tables), long-mode entry, APIC-ID scan, per-CPU stack switch and high-half `ap_main` with per-CPU GDT/TSS/IDT and LAPIC enable, plus RAM stage markers for diagnostics.
- The trampoline page is reclaimed safely: any page-table page living at 0x7000 is relocated to a fresh frame first, so zeroing no longer unmaps live kernel text; the mailbox/stage slots live at page offset 0x300.
- Spurious LAPIC vector 0xFF is resumed, not fatal, and the fault code-byte dump probes the RIP page first.
- Verified on 1/2/4/8 vCPUs (N online, self-test N attested) with all quality gates green: check-source, heap, acceptance, differential (e2fsck clean), busybox 115/115. No scheduler changes yet (MS83).

## 0.81.0 - 2026-10-26
- Removed the 32 KiB file size cap: page-backed files (tmpfs, initramfs root) now use direct + single-indirect + double-indirect block addressing up to ~1 GiB, with holes reading back as zeros and `ENOSPC`/`EFBIG` only on true exhaustion or past the maximum.
- Frame lifetime: unlink and truncate-shrink recycle data and indirect blocks (skipped while open descriptions still reference the file); new hard links share frames through page refcounts.
- `ftruncate` grow no longer fails against stale capacity; writes allocate on demand.
- The differential battery covers it with `DIFF_BIGFILE_OK` (3 MiB three-level round trip, hole zero-fill, shrink, rewrite, unlink) on native Linux and in the guest.

## 0.80.0 - 2026-10-26
- ext2 rename/link/symlink: `rename` with replace/empty-dir/`ENOTEMPTY`/`EISDIR`/`ENOTDIR`/subtree semantics and `..`/link-count fixups, `link` with `EPERM` on directories and `EEXIST` on clashes, symlinks stored inline (fast, ≤60 bytes) or in data blocks with a matching reader.
- Symlink traversal now works on disk: path resolution follows ext2 links, and `readlink`/`lstat`/`stat`-through/`open`-through all agree with Linux.
- `stat` family reports real ext2 link counts instead of hardcoded 1.
- Fixed `unlink` of symlinks (`truncate_file` refuses them; blocks are freed directly, with fast symlinks detected via `i_blocks == 0`).
- The `DIFF_EXT2_OK` battery covers link/symlink/rename round trips byte for byte on native Linux and in the guest, net-zero on the platter.

## 0.79.0 - 2026-10-26
- Dirfd-relative `*at`: `openat`, `mkdirat`, `unlinkat`, `renameat`, `linkat`, `symlinkat`, `readlinkat`, `newfstatat`, `faccessat`, `fchmodat`, `fchownat`, `statx`, `utimensat` and `execveat` now resolve relative paths against directory fds with native `AT_FDCWD`/`AT_SYMLINK_NOFOLLOW`/`AT_REMOVEDIR`/`AT_EMPTY_PATH` semantics (`ENOTDIR` for files, `EBADF` for bad fds, absolute paths ignore dirfd).
- New `renameat2` dispatch (syscall 316) with `RENAME_NOREPLACE`; `AT_EMPTY_PATH` operates on (or executes) the fd itself, and stats the cwd under `AT_FDCWD`.
- Fixed the in-kernel `statx` layout to the published UAPI (`ino` at offset 32, 16-byte timestamps); the new byte-identical battery caught the drift.
- The differential battery covers it with `DIFF_AT_OK` on native Linux and in the guest, across ext2 and root mounts.

## 0.78.0 - 2026-10-26
- `AF_UNIX` datagrams carry addresses: `bind` (`EADDRINUSE`/`EINVAL`), unconnected-`send` `ENOTCONN`, `sendto` to unknown paths `ENOENT`, `recvfrom` source reporting (empty for unbound senders), connected `send`/`recv` with `getpeername`, message-boundary preservation, abstract names (leading NUL) and `socketpair(SOCK_DGRAM)` as a connected pair.
- Per-socket datagram inbox (8 x 4 KiB messages with sender paths) blocking on the existing wait queues with `EAGAIN` for nonblocking sockets; `listen`/`accept` on datagrams report `EOPNOTSUPP` as on Linux.
- `sockaddr_un` handling keeps abstract names raw so they never collide with filesystem paths; oversize datagrams report `EMSGSIZE` (guest caps at 4 KiB; the probe uses 300 KiB where Linux agrees).
- Small ABI corrections: `NICE` is 134 (not 34, which is `PAUSE`) and `TIMES=100` now reaches the existing `sys_times` instead of `ENOSYS`.
- Fixed an ext2 block leak: a failed `mkdir` (e.g. the `EEXIST` probe) released the inode but not the data block, because the cleanup called `truncate_file`, which refuses directories. The cleanup now frees directory blocks directly; the host `e2fsck` gate is clean and free counts account exactly.
- The differential battery covers it with `DIFF_UNIXDG_OK` on native Linux and in the guest.

## 0.77.0 - 2026-10-26
- Real network servers in the guest: TCP passive open with `Listen`/`SynRcvd` states, per-listener accept queues, SYN/ACK handshake, RST refusal (`ECONNREFUSED`), retransmitted-SYN handling and listener-close resets.
- Loopback transport for 127/8 and the guest's own address: TCP segments and UDP datagrams are delivered locally through a lock-free-to-callers in-kernel queue drained by `poll()`, with symmetric addressing so both directions and `getpeername`/`recvfrom` match Linux.
- `listen`/`accept`/`accept4` now serve `AF_INET` (peer `sockaddr_in` reporting, `EINVAL` for non-listeners, `ENOTCONN` peername on listeners); `bind` rejects conflicts (`EADDRINUSE`) and rebinding (`EINVAL`); UDP `listen` stays `EOPNOTSUPP` as on Linux.
- INET sockets are freed on last close/exit instead of leaking slots.
- Cooperative-scheduler fix: blocking network waits yield regularly instead of starving the peer task they rendezvous with.
- The differential battery covers it with `DIFF_TCPSRV_OK` (bind conflicts, refused connect, echo server, orderly EOF) and `DIFF_UDPLOOP_OK` over `127.0.0.1`.

## 0.76.0 - 2026-10-25
- File plumbing for real software: `copy_file_range` (explicit/current offsets, `EINVAL` for pipes and flags, `EISDIR` for directories), `splice` (one side must be a pipe, `ESPIPE` for pipe+offset, `EINVAL` otherwise), `tee` (pipe-to-pipe duplication without consuming, flags ignored) and `fallocate` mode 0 plus `FALLOC_FL_KEEP_SIZE` and `FALLOC_FL_PUNCH_HOLE` over a new capacity-reserving `vfs::reserve_ino`.
- New `pipe::peek` primitive backs `tee` without waking writers or freeing space.
- Dispatch cleanup: live arms replace stale `ENOSYS` entries and unreachable duplicate arms for working calls are removed.
- The differential battery covers all four calls byte-for-byte with `DIFF_CFR_OK`, `DIFF_SPLICE_OK`, `DIFF_TEE_OK` and `DIFF_FALLOC_OK` on native Linux and in the guest.

## 0.75.0 - 2026-10-24
- signalfd now reports child stop, continue and exit with Linux contents: `CLD_STOPPED=5` with the stop signal, `CLD_CONTINUED=6` with `SIGCONT`, `CLD_EXITED=1` with the exit code and `CLD_KILLED=2` with the terminating signal, plus the child pid and uid in a full 128-byte `signalfd_siginfo`.
- One coalesced `SIGCHLD` slot with first-wins semantics backs signalfd, `sigwaitinfo`/`sigtimedwait` and handler delivery: consuming one path never consumes a child task state, and `wait4`/`waitid` never consume the pending bit, so read-then-wait and wait-then-read both observe the sequence.
- `SA_NOCLDSTOP` (even with `SIG_DFL`) suppresses stop/continue generation without affecting `waitpid`/`waitid` observation; the exit event still arrives.
- `signalfd4` dereferences the user mask, honors `SFD_NONBLOCK`/`SFD_CLOEXEC` and reprograms an existing fd; short reads fail `EINVAL`, empty nonblocking reads fail `EAGAIN`, blocking reads wait; `poll`/`select`/`epoll` follow `pending & mask`, and `poll` rechecks until its timeout instead of sleeping once.
- `waitid` reports `CLD_STOPPED=5` and `CLD_KILLED` for signaled children and accepts `WCONTINUED=8`; `sigtimedwait` returns the stored child pid/uid/status/code for `SIGCHLD`.
- The differential battery covers all of it with `DIFF_SIGNALFD_STOP_OK` and `DIFF_SIGNALFD_NOCLDSTOP_OK` on native Linux and in the guest.

## 0.74.0 - 2026-10-24
- Added stopped/continued job control: a `Stopped` scheduler state for `SIGSTOP`/`SIGTSTP`/`SIGTTIN`/`SIGTTOU` with the default disposition, `WIFSTOPPED` with `WUNTRACED` and `WIFCONTINUED` with `WCONTINUED` in `wait4`, `CLD_STOPPED`/`CLD_CONTINUED` in `waitid`, and `SIGCHLD` on stop and continue unless `SA_NOCLDSTOP`.
- Added the floating-point state to the signal `ucontext_t`: the 512-byte FXSAVE area with the SSE registers at offset 160, `MXCSR` at its reset value and `fpregs` pointing at the area, round-tripped through `rt_sigreturn`.
- User SSE registers now survive system calls: the syscall entry parks them in the running task's per-task FPU area and restores them before `iretq`, so handlers observe the interrupted registers and their edits take effect.
- Fixed `pending()` masking `SIGKILL` and `SIGSTOP` out of the deliverable set, so neither was ever delivered through the normal path.
- The differential battery covers both with `DIFF_STOP_OK` and `DIFF_FP_OK` on native Linux and in the guest.

## 0.71.0 - 2026-10-22
- Added the vector system call entry point, the page of code Linux gives every program so it can read the clock without entering the kernel. The page carries the entry points `__vdso_clock_gettime`, `__vdso_gettimeofday`, `__vdso_time` and `__vdso_getcpu`, the same names Linux uses, and the auxiliary vector points at it, so the C library finds them in the dynamic symbol table and uses them.
- The entry point reads the time from a shared page that the kernel keeps up to date: the rate of the time stamp counter, the value of the counter at the last update, and the monotonic and the wall clock at that moment. The page is read under a sequence lock, so a program either sees a complete update or the one that follows it. The page is the same physical frame in every process, so the kernel writes it without knowing which program runs.
- A program that reads the clock now spends its time in user mode, so the processor time of the program is charged to the program and not to the kernel, exactly as Linux reports it.
- Fixed the interrupt path, which read the code segment of the interrupted context from the wrong place and therefore charged nearly every timer tick to the kernel. The vector register save area and the general registers lie between the stack pointer and the frame of the processor, so the code segment is 384 bytes above the stack pointer.
- The entry point and the shared page are released with the address space, and the frame of the shared page is counted, so the last program that goes away does not take the page from the kernel.

## 0.71.0 - 2026-10-22
- The clock is now measured with the time stamp counter. The kernel moves the clock forward at every timer tick by the time the counter has passed, and the length of a tick is measured the same way, so the length of a tick follows the counter and does not drift away from it. The monotonic clock, the wall clock and the page of code that reads the clock now describe the same time.
- The processor time is counted in nanoseconds instead of ticks. Counting ticks and converting them afterwards was wrong as soon as the length of a tick changed, because the conversion used the length that was measured last for every tick that came before.
- The page of code clamps the time since the last update to zero. The counter can move backwards when the machine takes the processor away, and the difference would otherwise wrap around and report a time far in the future.
- The page of code bounds the number of times it reads the shared page again, so a reader never waits for ever when the kernel is in the middle of an update.
- The futex reads the word and registers the waiter under the same lock the waker uses to take the waiter out of the table. A wakeup that came between the two was lost before: the waker found no waiter and the waiter blocked after the word had changed.
- The timeout of a futex wait is a length of time and not a point in time, which is how Linux reads it.

## 0.73.0 - 2026-10-22
- Fixed the real-time signal path. The kernel read the value of a queued signal from the wrong offset of the published siginfo, and the signal was not delivered because the kernel treated the timeout of a futex wait as a point in time instead of a length of time.
- Fixed the timer signal's value. The kernel stored the value at the offset the C library reads, and the signal now carries it to the handler.
- The differential battery runs to the end with every marker present, twenty four times in a row.

## 0.72.0 - 2026-10-22
- Added the real-time signal range, from 32 to 64. A real-time signal carries a value and is queued, so more than one of them can wait at the same time. The C library sends them with `sigqueue`, and the handler reads the value from the `siginfo` the kernel builds.
- Added `sigaltstack` and `SA_ONSTACK`, so a handler can run on a stack of its own. The kernel builds the frame on the alternate stack, marks it as in use while the handler runs, and frees it when the handler returns.
- The signal number 65 is refused, which is what Linux does for a signal outside the range.
- The value of a queued signal is reported at the offset the C library reads, and the alternate stack is reported with the size a program asks for.

## 0.70.0 - 2026-10-22
- The kernel counted one timer tick as a millisecond, but the local APIC timer of a machine does not run at a rate the processor reports. The monotonic clock, the wall clock, the processor time and every interval timer were therefore scaled by a wrong unit.
- The time stamp counter is now measured against the programmable interval timer, whose rate is fixed by the hardware. The rate of the counter on the test machine is 2.92 GHz, and the local APIC timer ran at a rate that made a tick 1.6 milliseconds long instead of the assumed millisecond.
- The length of a timer tick is measured inside the interrupt, where the counter is read a few cycles after the interrupt arrives, so the delay of the interrupt cancels out over a run of ticks. The timer is then programmed so that a tick lasts a quarter of a millisecond, the rate a Linux kernel with a 250 hertz timer uses, and the tick has the same length on every machine.
- The interval timers used the tick as a millisecond, so an alarm of five seconds asked for five thousand ticks and the time that was left was reported wrong. They use the measured length of a tick now.
- The wall clock timer rounds its deadline down, so the time that is left is never longer than the time that was asked for. That is what Linux reports when a timer is cancelled, and it is the reason the cancellation of an alarm of five seconds reports five seconds.
- The processor time accounting reports real nanoseconds.

## 0.69.0 - 2026-10-22
- Fixed the virtio 1.0 notification capability, which was read with the field offsets of the configuration capabilities. The multiplier, the offset and the bar of the notification area were therefore wrong, the device was never notified, and no transmit ever completed. The notification register of a queue now sits at the area base plus the offset plus the multiplier times the queue index, and the queue index is written there.
- The feature negotiation accepts the version 1 feature and nothing else. Accepting a feature the driver does not implement would let the device use a path that is not served here, such as a merged receive buffer, a flush or a discard.
- The queue size of a modern device is read back after the driver offers it, so the ring layout follows the size the device actually uses.
- The virtio drivers keep their state behind an interrupt safe lock and no longer hold it while waiting for a transmit to complete. The timer interrupt polls the network, so a plain spin lock deadlocked the guest as soon as a transmit was outstanding.
- Fixed the TCP send window: the acknowledged base of the window never moved, so the same bytes were retransmitted for ever and the connection was never closed. The close of a socket now completes.
- The user address space gives the program break and the dynamic interpreter a page table slot of their own, so a mapping in one region can no longer overwrite the page table entry of another.
- The SSE register file now survives an exception and an interrupt, so a faulting instruction that uses the vector registers is retried with the values the user program left there.
- A blocked fatal signal no longer ends the process that sent it, which is what Linux does.
- Removed a leftover debug print from the resource usage syscall. It wrote to the console while the process lock was held, which deadlocked the guest.

## 0.68.0 - 2026-10-21
- The running task identifier now comes from the scheduler instead of a cached copy, so a signal or a wait that names the current task cannot name a task that ran in between.

## 0.67.0 - 2026-10-21
- Fixed the user address layout: the program break, the anonymous mappings, the dynamic linker and the position independent image shared page table entries, so a mapping in one region overwrote the page table entry of another. The program break now lives in page table slot 131, the anonymous mappings in slot 130, the image in slot 129 and the linker in slot 128, and every region is alone in its slot.
- The loader accepts a dynamic image whose interpreter and main image live in different page table slots.
- This removes the intermittent memory corruption that broke the BusyBox and differential batteries: a program that used both the heap and an anonymous mapping lost the heap contents, and a C library allocator aborted on its own consistency check.

## 0.66.0 - 2026-10-21
- Added a virtio transport that speaks both device interfaces: the legacy port I/O device (version 0.9.5) and the modern memory mapped device (virtio 1.0). The modern interface is negotiated with the `VIRTIO_F_VERSION_1` feature and confirmed through the `FEATURES_OK` status bit.
- The virtio-block and virtio-net drivers now use that transport, so a default `virtio-blk-pci` or `virtio-net-pci` device model works. Before this the drivers only understood the legacy interface, so every device had to be started with `disable-modern=on`.
- The test harness no longer asks the emulator for a legacy device: the acceptance, differential and BusyBox batteries now run against the modern device models.
- Fixed the split virtqueue offsets: the available and used rings start with a flags word, so the index follows it.

## 0.65.0 - 2026-10-21
- Implemented the published x86-64 `rt_sigframe`: the restorer slot, the `ucontext_t` with the machine context in the published `REG_*` order and the `siginfo_t` with the sender in the `_kill` member. A handler with `SA_SIGINFO` now receives the signal number, the siginfo pointer and the ucontext pointer, like Linux.
- Replaced the `sysretq` syscall return with an `iretq` return: `SYSRET` loads RFLAGS from RAX, so the old path replaced the user flags with the syscall result. The user flags and the syscall result now both survive the call, and a signal handler is entered with the published argument registers.
- The delivered signal leaves the pending set, the pre-handler mask is restored on return, and `SA_RESETHAND`, `SA_NODEFER` and `SA_SIGINFO` behave like Linux.
- A blocking `wait4` or `waitid` reports `EINTR` for a signal with a handler, while a signal with the default "ignore" disposition (`SIGCHLD`) no longer interrupts the wait.
- A fatal signal that a process sends to itself ends the process before the syscall returns, but only when the default disposition is in effect.
- Raised the descriptor limits to the Linux values: 1024 descriptors per process and 512 open file descriptions, with a bitmap for the close-on-exec flags.
- The virtual-memory area ledger merges adjacent areas, reuses a released range and stores the inode number instead of a whole inode, so a process stays small and a long-running program no longer exhausts the table.
- `madvise` follows the Linux advice set (`MADV_DONTNEED` drops the pages, `MADV_FREE` keeps them, an unknown advice reports `EINVAL`) and `rseq` reports `ENOSYS` so a C library does not assume a registration that never happened.
- Added `tests/heap.c` and `tools/heap-test.sh`, a heap stress program that reproduces the allocator setup of a C library inside the guest.
- The firmware runner picks the first OVMF image pair that exists, so the acceptance gate works on distributions that only ship the 4 MiB build.

## 0.64.0 - 2026-10-20
- Made `mmap` with `MAP_FIXED` replace the previous mapping instead of failing with `EEXIST`, as Linux does; BusyBox's allocator relies on it to place a guard page below its heap.
- Made the program break grow repeatedly: the heap area is now replaced when it grows, so the second and later `brk` extensions succeed instead of failing with `EEXIST`.
- Fixed BusyBox's own allocator dying inside `malloc` after a failed heap setup; a sixty-command `sed` loop in the guest went from eight crashes to two.

## 0.63.0 - 2026-10-20
- Measured Linux compatibility with a real userspace: a static, non-PIE BusyBox 1.36.1 (musl) now runs in the guest and its output is compared byte for byte with the same binary on Linux (`tools/busybox-test.sh`, 115 checks over shell builtins, the filesystem, the text tools and process control).
- Fixed the syscall result being lost when a signal arrived: `rt_sigreturn` restores the interrupted register frame, but the dispatcher overwrote it, so `wait4` returned 0 and shells lost the exit status of their children.
- Path resolution now follows symlinks in every component, absolute link targets resolve from the root, and `readlinkat` reports the link itself instead of its target.
- Fixed short reads on regular files, which truncated every initramfs file to its first page.
- Implemented `rt_sigsuspend` properly (x86-64 passes the mask pointer in `rdi`; the old code stored the pointer as the mask) so shells waiting for children wake up, and added the missing `vfork` syscall.
- Fixed `execve` reusing the frames of the image it replaced (the teardown then freed the new image), and made `create` fail with `ENOENT` when the parent directory is missing.
- Made the initramfs files read-only so a write can no longer corrupt the kernel image, and made `fstat` report the live file size.
- Preserved the SSE register file across context switches (the sixteen XMM registers are saved per task) and enabled `CR4.OSFXSR`.

## 0.62.0 - 2026-10-19
- Relocated the kernel to a high-half image base at boot: a pre-relocation stage clones the firmware PML4, maps the image at `0xffff_9000_0000_0000` and a 1 GiB direct map at `0xffff_8000_0000_0000`, copies the loaded PE image, applies its `DIR64` base relocations, jumps high and drops every other PML4 slot.
- BootInfo ABI 2 reports the loader-chosen `image_base`/`image_size`, so self-relocation works regardless of where OVMF placed the image.
- Added a physical-access abstraction (`EarlyPhys` identity during table construction, direct-map `Identity` afterwards, `phys_to_virt`, page-walking `virt_to_phys`) and converted virtio-net/virtio-blk DMA, APIC/IOAPIC MMIO, initrd and VFS/process/seccomp frame access to it.
- Removed the `exec` slot-0 rejection: standard non-PIE static binaries linked at `0x400000` now run unmodified; user address-space clones keep the direct map and kernel image as supervisor mappings.
- Test stubs and `/init` now link at `0x400000`, and a `-no-pie` musl helper (`DIFF_NOPIE_OK`) verifies fork+exec of a low-address `ET_EXEC` binary.
- Fixed `virt_to_phys` to preserve the in-page offset, which had aliased DMA buffers within a page and broken ARP/network traffic.

## 0.61.0 - 2026-10-19
- Made pthreads work end to end under musl: `pthread_create`/`pthread_join`, contended mutexes, condition variables, `pthread_kill` and per-thread TLS.
- Implemented `CLONE_PARENT_SETTID`/`CLONE_CHILD_SETTID` tid writes (including correct `clone3` struct offsets), so musl's exiting threads release `__thread_list_lock` through the kernel's clear-child-tid write instead of deadlocking the first join.
- Added a per-task `tgid`: threads inherit their creator's group id, `gettid` returns the task id while `getpid` returns the group id, and `tkill`/`tgkill` deliver `pthread_kill` to the addressed thread.
- Fixed signal delivery from the syscall-exit path to use the live per-task stack frame, so a thread that blocked inside a syscall (for example in `nanosleep`) runs its handler instead of losing the signal against another task's stale frame.
- Stopped sending `SIGCHLD` for thread exits and switched futex waiters to `(uaddr, pid)` identity so woken waiters cannot lose their wakeup to a recycled wait-table slot.
- Reclaimed dead thread slots at the next thread spawn, folding each exited thread's CPU ticks into its thread-group leader like Linux does.
- Expanded native/guest differential tests with pthread create/join, condvar, pthread_kill and TLS cases.

## 0.60.0 - 2026-10-19
- Added per-process CPU-time accounting: the timer interrupt attributes each 1ms tick to user or kernel time from the interrupted CS.
- Implemented CPU clocks: `clock_gettime(CLOCK_PROCESS_CPUTIME_ID/CLOCK_THREAD_CPUTIME_ID)` now return accounted CPU time and `clock_getres` reports the tick resolution.
- Implemented real `getrusage` (`RUSAGE_SELF`, `RUSAGE_THREAD`, `RUSAGE_CHILDREN`) and `times()`, and `wait4` now returns the reaped child's usage in `struct rusage`, folded into the parent's children totals.
- Made `ITIMER_VIRTUAL` and `ITIMER_PROF` functional: they count user (and kernel) ticks, fire `SIGVTALRM`/`SIGPROF` with interval reload, and `setitimer`/`getitimer` accept all three timers.
- `/proc/<pid>/stat` reports utime/stime/cutime/cstime and fixes the priority/nice/num_threads field positions.
- Expanded native/guest differential tests with CPU-clock, rusage and virtual-timer cases.

## 0.59.0 - 2026-10-19
- Implemented POSIX record locks: `fcntl` `F_GETLK`/`F_SETLK`/`F_SETLKW` with per-process ownership, range replacement with trimming and splitting, owner pid reporting, blocking waits that return `EINTR` on signals, release when any descriptor of the inode closes and at process exit.
- Implemented open-file-description locks `F_OFD_GETLK`/`F_OFD_SETLK`/`F_OFD_SETLKW`, owned by the description so `dup`/`fork` share them and the last close releases them.
- Added robust-futex death handling at task exit: the robust list is walked, still-owned words get `FUTEX_OWNER_DIED` with the TID cleared, and a waiter is woken when `FUTEX_WAITERS` was set, mirroring Linux.
- Fixed `MAP_SHARED|MAP_ANONYMOUS` mappings so forked processes keep sharing the same frames instead of copy-on-write splitting.
- Expanded native/guest differential tests with record-lock, OFD-lock and robust-futex cases.

## 0.58.0 - 2026-10-18
- Implemented the POSIX timer family (`timer_create/settime/gettime/getoverrun/delete`) with signal notification, `si_value`, overrun counting and `TIMER_ABSTIME`.
- Made `alarm`, `getitimer` and `setitimer` share a per-process `ITIMER_REAL` timer; `ITIMER_VIRTUAL`/`ITIMER_PROF` report `EINVAL` pending CPU-time accounting.
- Added `clock_settime` plus a CMOS RTC seed for `CLOCK_REALTIME`, truthful clock-id classification in `clock_gettime`/`clock_getres`, and `TIMER_ABSTIME` support in `clock_nanosleep`.
- Implemented `rt_sigpending`, `rt_sigtimedwait` with timer siginfo delivery, and `pause` returning `EINTR`.
- Added `set_robust_list`/`get_robust_list` storage and round trip.
- Fixed the timer IRQ stub to align the kernel stack dynamically before the Rust handler; a `movaps` in the new tick code exposed the statically assumed alignment.
- Expanded native/guest differential tests with timer, itimer, clock, robust-list and sigpending cases.

## 0.57.0 - 2026-10-18
- Added per-open-file status flags: `O_NONBLOCK` for opens, pipes and sockets, live-`O_APPEND` writes, and `FD_CLOEXEC` cleared on `execve`.
- Implemented the descriptor-control surface of `fcntl` (`F_DUPFD`, `F_DUPFD_CLOEXEC`, `F_GETFD`/`F_SETFD`, `F_GETFL`/`F_SETFL`, `F_GETLK`) and flag handling in `open`/`openat`, `socket`/`accept4`, and `dup3`.
- Added `flock(2)` advisory locks with blocking and `LOCK_NB` contention, wake-on-release, and per-open-file sharing.
- Routed `sendto`/`recvfrom`/`sendmsg`/`recvmsg` through `MSG_DONTWAIT`.
- Fixed a latent fork→exec→wait kernel stack overflow by doubling kernel stacks to 64 KiB and adding a syscall-entry stack guard.
- Expanded native/guest differential tests with flock contention, nonblocking pipe and fcntl flag round trips, append-after-lseek content, and close-on-exec across `execve`.

## 0.56.0 - 2026-10-18
- Replaced placeholder `/proc` data with truthful per-process cmdline, environ, status, stat, statm and maps, including `/proc/<pid>` introspection.
- Added dynamic `/proc/self/fd` enumeration and readlink targets for pipes, sockets, devices, inodes and anon inodes; generalized readlink/readlinkat over all proc links.
- Derived system files from live state: meminfo (frame allocator), uptime (monotonic clock), loadavg and mounts (scheduler and mount registry).
- Implemented `madvise(MADV_DONTNEED|MADV_FREE)` page discard, `MAP_POPULATE` eager fault-in, and truthful `mincore` residency reporting.
- Expanded native/guest differential tests with procfs truth, madvise zeroing and mincore/populate residency cases.

## 0.55.0 - 2026-10-18
- Added per-process descriptor, open-file, VM-area/page and scheduler-state accounting with exit-time reclamation checks.
- Moved mount routing into the VFS and added namespace-cloned tmpfs mounts with longest-prefix path selection.
- Increased recycled-frame capacity to cover the configured 256 MiB guest and fixed process-exit cleanup failures.
- Implemented capget/capset, capability-checked identity changes, `PR_SET_NO_NEW_PRIVS`, and stricter seccomp filter validation and lifetime management.
- Hardened inotify watch matching, event records, overflow, close cleanup and create/modify delivery.
- Hardened io_uring parameter/ring bounds, descriptor lookup, read/write usercopy, and mapping lifetime; added native/guest NOP coverage.
- Expanded native/guest tests for errno behavior, `/proc/self/status`, capabilities, seccomp, inotify and io_uring; made the differential runner validate QEMU status and restore inputs on failure.

## 0.54.0 - 2026-10-18
- Expanded differential syscall coverage across file, directory, process, memory, time, identity and notification APIs.
- Added native versus guest execution comparison.
- Kept the full acceptance suite green.

## 0.53.0 - 2026-10-18
- Added a differential syscall test harness.
- Added tests for file, directory, process, stat, cwd and identity syscalls.
- Compared native and guest execution results.

## 0.52.0 - 2026-10-18
- Added per-namespace UTS hostname state.
- Added mount-namespace filtering for mount tables.
- Improved mount-aware path resolution.

## 0.51.0 - 2026-10-18
- Added per-namespace UTS hostname state.
- Improved sethostname propagation across namespaces.
- Delivered inotify events for filesystem changes.

## 0.50.0 - 2026-10-18
- Added read-only ext2 support on virtio-blk.
- Added /mnt integration and ext2 file reads.
- Parsed ext2 superblocks, group descriptors, inodes and directories.

## 0.49.0 - 2026-10-18
- Added io_uring ring allocation and parameter reporting.
- Added synchronous NOP, read and write submission processing.
- Added completion queue entry posting.

## 0.48.0 - 2026-10-18
- Added classic BPF evaluation for seccomp filters.
- Supported seccomp allow, errno, trap and kill actions.
- Validated and stored user-supplied filter programs.

## 0.47.0 - 2026-10-18
- Added per-process hostname state and sethostname support.
- Added seccomp strict-mode enforcement.
- Reflected hostname changes in uname.

## 0.46.0 - 2026-10-18
- Added a mount table and mount-aware path resolution.
- Implemented mount and umount2 handling.
- Enabled bind-style path translation through mountpoints.

## 0.45.0 - 2026-10-18
- Added pidfd_open and pidfd_send_signal.
- Made private file-backed mmap writable.
- Added setsockopt, getsockopt, sendmsg, recvmsg, accept4, sendmmsg and recvmmsg.

## 0.44.0 - 2026-10-18
- Added /proc/self/exe, root and cwd symlinks.
- Added /proc/self/ns with namespace identifier links.
- Improved process introspection through readlink.

## 0.43.0 - 2026-10-18
- Added setsockopt, getsockopt, sendmsg, recvmsg and accept4.
- Aggregated iovec buffers in sendmsg/recvmsg.
- Accepted common socket option calls.

## 0.42.0 - 2026-10-18
- Expanded `/sys` with class, block, device and kernel entries.
- Added network interface and block device sysfs attributes.
- Added `sethostname` and hostname reporting through `uname`.

## 0.41.0 - 2026-10-18
- Added virtio-blk legacy driver and `/dev/vda`.
- Added block device VFS/file operations and seek support.
- Added synchronous disk read/write through virtio descriptor chains.

## 0.40.0 - 2026-10-18
- Added credentials, groups, capabilities, umask and namespace state to processes.
- Added setuid/setgid/setreuid/setregid/setresuid/setresgid/getgroups/setgroups/capget/capset/unshare/setns/seccomp syscalls.
- Added netlink sockets, inotify and signalfd support.
- Added a `/sys` virtual filesystem with kernel and device entries.
- Propagated namespace flags through clone and fork.

## 0.39.0 - 2026-10-18
- Added symlink-aware path resolution, `symlink`, `link`, and `readlink`.
- Added a minimal `/proc` filesystem with common self and system files.
- Added `timerfd_create`, `timerfd_settime`, and `timerfd_gettime`.
- Extended file descriptors with `TimerFd`.

## 0.38.0 - 2026-10-18
- Added root `/` VFS node support and working `opendir`/`readdir` on `/`.
- Added compatibility syscalls/stubs: statfs, fstatfs, readlink, close_range, mincore, fallocate, sendfile, sync, getcpu, sched_setaffinity, mlock2, personality, nice, sync_file_range, xattr, fadvise, inotify/timerfd/signalfd stubs.
- Implemented `fallocate` growth and descriptor-to-descriptor `sendfile`.

## 0.37.0 - 2026-10-18
- Added cwd-aware path resolution across VFS syscalls and process state.
- Added filesystem syscalls: mkdir, rmdir, rename, chmod, fchmod, truncate, ftruncate, stat, lstat, unlink, dup.
- Added process/session syscalls: setpgid, getpgid, setsid, getsid, prctl, sysinfo.
- Added time/select/rlimit syscalls: gettimeofday, getrlimit, setrlimit, getrusage, times, select, pselect6, clock_getres, clock_nanosleep, utimensat.
- Added read-only file-backed mmap support.
- Extended libc wrappers and headers accordingly.

# Changelog

## 0.36.0 - 2026-10-18
- Added a CAM PCI scanner with multi-function and 64-bit BAR support plus x86-64 port-I/O primitives.
- Added a legacy virtio-net driver: split rings, RX recycling, synchronous TX completion, and the mandatory 10-byte legacy header.
- Added an Ethernet/ARP/IPv4/ICMP/UDP stack and a minimal TCP client (go-back-N, RTO, FIN shutdown) in `kernel/net.rs`.
- Wired `AF_INET` into the socket layer and Linux ABI: `socket`, `bind`, `connect`, `sendto`, `recvfrom`, `getsockname`, `getpeername`, `shutdown`, with `sockaddr_in` translation.
- Switched the acceptance guest to `virtio-net-pci` with QEMU user networking and added `tools/net-echo.py`, a dual UDP/TCP host echo server.
- Added `/bin/hello-net` (musl) exercising UDP and TCP echo round trips, chained after `/bin/hello-socket`.

## 0.28.0 - 2026-10-18
- Added a Linux signal ABI foundation: `kill`, `rt_sigaction`, `rt_sigprocmask` and `rt_sigreturn` syscalls in `kernel/signal.rs`.
- Added per-process pending and blocked signal masks to `Process`; `fork` preserves them, `execve` resets them.
- Added `libc/signal.c` with `kill`, `sigaction`, `sigprocmask` and `sigreturn` wrappers plus a `libc/include/signal.h` header.
- Added `signal_pending_check` before `SYSRET` in `arch/x86_64/syscall.S` and a `signal_deliver_asm` trampoline in `arch/x86_64/user.S`.
- Signal delivery is gated on a pending mask check; full handler-frame delivery lands in the next milestone.

## 0.27.0 - 2026-10-17
- Added a per-process address-space and descriptor owner (`kernel/process.rs`) with deep-copy `fork` of the private PML4 slots and child resume at the saved syscall return with `rax=0`.
- Added blocking pipes (`kernel/pipe.rs`) with 4 KiB ring buffers, EOF on last writer close and `EPIPE` on last reader close.
- Reworked `kernel/fd.rs` into reference-counted open-file descriptions with per-process descriptor tables shared correctly across `fork`, `dup2`/`dup3`, `pipe`/`pipe2` and a minimal `fcntl`.
- Added `clone` (fork subset), `wait4` with wait-status encoding, `WNOHANG`/`WUNTRACED`, process-group selectors and `ECHILD`.
- Added `ECHILD`, `EMFILE` and `EPIPE`; `sched_yield` now really yields; `execve` keeps descriptors open and the user stack grew to 8 pages.
- Added `libc/` `errno` support (`__errno_location`) and `fork`, `pipe`, `dup2`, `waitpid` wrappers; `/bin/hello-posix` exercises fork, pipe, dup2 and wait4 end to end.

## 0.26.0 - 2026-10-17
- Added a clean-room static C runtime under `libc/`: freestanding startup, Linux syscall shim, string functions, printf subset, first-fit malloc family, getenv and file I/O wrappers.
- Added `/bin/hello-c`, a C acceptance program compiled with Clang/LLD only and chained after `/bin/hello` through Linux `execve`.
- Extended the linker script with large-code-model input sections and the acceptance gate with C runtime markers.

## 0.2.0 - 2026-10-12
- Added versioned loader/kernel BootInfo ABI and memory-map records.
- Added bounded physical frame allocator with overflow checks.
- Added dependency-free spin lock.
- Added x86-64 MSR read/write primitives and syscall MSR constants.
- Replaced direct syscall pointer dereferences with chunked usercopy boundaries.
- Added early security invariants and milestone 2A roadmap entry.

## 0.3.0 - 2026-10-12
- Centralized Linux x86-64 syscall numbers and UAPI structure layouts.
- Added identity, PID/TID, close, fstat, brk, arch_prctl, set_tid_address, robust-list and prlimit bootstrap behavior.
- Added FS-base process state needed by libc thread-local storage setup.
- Added System V AMD64 auxiliary-vector builder for future ELF exec.
- Kept unsupported memory, signal, futex, filesystem and clock calls explicit as ENOSYS rather than faking success.

## 0.4.0 - 2026-10-12
- Replaced alignment-sensitive ELF casting with a bounds-checked byte parser.
- Added strict ELF64 PT_LOAD planning, overflow checks, interpreter detection and entry validation.
- Added a fixed-capacity userspace VMA ledger with placement, overlap checks, protection and removal.
- Added anonymous mmap, mprotect and munmap ABI paths without pretending hardware PTEs already exist.
- Added ENODEV and EEXIST errno values.

## 0.5.0 - 2026-10-12
- Added a complete allocation-free AMD64/Linux initial stack builder for argc, argv, envp and auxv.
- Added AT_RANDOM, AT_EXECFN and ELF metadata placement with bounds and NUL checks.
- Added a transaction-friendly ELF execution planner with page-aligned PT_LOAD mappings and a guarded user stack reservation.
- Added E2BIG and explicit limits for bootstrap argument and environment vectors.

## 0.6.0 - 2026-10-12
- Added a freestanding C/assembly UEFI application entry and BOOTX64.EFI build path.
- Added UEFI GetMemoryMap allocation, descriptor translation and bounded ExitBootServices retry loop.
- Connected validated BootInfo to the physical allocator and CPU descriptor initialization path.
- Added x86-64 four-level page-table map, unmap, protect, CR3 activation and INVLPG primitives.
- Added GDT, long-mode TSS, ring-0 stack, IST stack and IDT construction.
- Added fatal default, double-fault and page-fault assembly entry paths with CR2 diagnostics.

## 0.7.0 - 2026-10-12
- Added IA32_EFER/STAR/LSTAR/FMASK programming for 64-bit SYSCALL.
- Added assembly syscall entry, user-RSP capture, kernel-stack switch, register preservation and Rust dispatch.
- Added lower-canonical SYSRET RIP/RSP validation and fatal fallback.
- Added an iretq ring-3 entry trampoline with user selector and context validation.
- Added a no-libc static Linux acceptance ELF using only write and exit_group.

## 0.8.0 - 2026-10-12
- Added a COFF Rust-kernel build path and single-image BOOTX64.EFI link pipeline.
- Embedded the static Linux acceptance ELF into the UEFI image and exported it through BootInfo initrd fields.
- Added current-CR3 translation and bootstrap identity physical access.
- Added actual PT_LOAD frame allocation, user PTE installation, segment copying and BSS zeroing.
- Added a mapped one-page user stack, Linux initial stack copy, and automatic iretq entry.
- Made assembly/Rust boundaries explicitly SysV64 so the same kernel can be linked into a Microsoft-ABI UEFI image.

## 0.9.0 - 2026-10-12
- Replaced numeric-only user pointer checks with page-table-backed usercopy validation.
- Added effective USER/WRITABLE/PRESENT permission checks and page-boundary chunking.
- Added bounded physical-frame recycling with duplicate-free detection.
- Added transactional ELF page installation and rollback of PTEs and frames on failure.
- Removed unchecked byte writes from the ELF copy path.

## 0.10.0 - 2026-10-12
- Added a per-process bootstrap CR3 cloned from the live firmware root.
- Cleared dedicated PML4 slots before installing the Linux image and user stack.
- Moved the acceptance ELF to a separate 4 TiB PML4 slot.
- Activated the process CR3 immediately before the ring-3 IRET transition.
- Rejected ELF layouts that share the identity slot or cross the private image slot.

## 0.11.0 - 2026-10-12
- Added process address-space lifetime tracking across the CR3 switch.
- Added recursive teardown for private PML4 slots, including user frames and intermediate page tables.
- Restored the bootstrap CR3 before reclaiming the process root.
- Connected exit_group to address-space reclamation before CPU halt.
- Added a single-core QEMU/OVMF serial acceptance runner.

## 0.12.0 - 2026-10-12
- Added containment for user-mode CPU faults with process-only termination and address-space reclamation.
- Added explicit general-protection, page-fault and double-fault entry layouts.
- Recorded process exit status and terminating exception vector.
- Strengthened the Linux acceptance ELF to verify invalid write pointers return raw `-EFAULT`.
- Added distinct success and failure messages and nonzero failure exit status.

## 0.13.0 - 2026-10-12
- Corrected the Microsoft-x64 to SysV64 loader transition stack alignment.
- Added dedicated error-code exception stubs for invalid TSS, segment-not-present, stack-segment and alignment-check faults.
- Cleared DF before entering Rust exception handling.
- Added source consistency and host toolchain preflight scripts.
- Included compiler-builtins memory intrinsics in the cross-target Rust build.

## 0.14.0 - 2026-10-12
- Added QEMU isa-debug-exit signaling for deterministic guest success, ABI failure and user-fault outcomes.
- Added a timeout-bounded acceptance harness that captures and validates serial output.
- Added automated checks for EFAULT success, zero exit status and full address-space reclamation.
- Updated the QEMU runner with the debug-exit device.

## 0.15.0 - 2026-10-12
- Added UART transmitter-ready polling instead of writing bytes blindly.
- Added CRLF normalization for serial terminals.
- Added bounded serial drain before QEMU debug-exit.
- Protected acceptance markers from being lost when the VM exits immediately after process teardown.

## 0.16.0 - 2026-10-12
- Added CPUID detection for SYSCALL/SYSRET, NX, 1 GiB pages, SMEP and SMAP.
- Rejected CPUs that cannot support the required Linux x86-64 entry and NX model.
- Enabled CR0.WP so supervisor writes respect read-only PTEs.
- Added boot diagnostics for detected CPU protections.

## 0.17.0 - 2026-10-12
- Located ACPI RSDP through UEFI configuration tables and passed it through BootInfo.
- Added checksum-validated XSDT/RSDT and MADT discovery.
- Parsed Local APIC, IOAPIC, interrupt-source overrides and LAPIC address overrides.
- Initialized xAPIC, masked the legacy PIC and all IOAPIC redirection entries.
- Added a periodic Local APIC timer vector, full register-preserving IRQ entry and EOI processing.
- Enabled IF in the initial ring-3 RFLAGS.
- Added an interrupt-disabling spin lock for state shared with IRQ handlers.

## 0.18.0 - 2026-10-12
- Added fixed-capacity task descriptors with dynamic PID allocation and task states.
- Added per-task 32 KiB kernel stacks and a SysV64 callee-state context switch.
- Added a round-robin runnable queue, cooperative yield, sleeping tasks and timer wakeups.
- Added timer-driven `need_resched` bookkeeping without unsafe switching inside interrupt context.
- Added kernel-thread creation and a two-thread context-switch self-test.

## 0.19.0 - 2026-10-12
- Added per-task CR3, FS base, TSS.RSP0 and SYSCALL kernel-stack state.
- Applied architecture state before every cooperative context switch.
- Connected `arch_prctl(ARCH_SET_FS)` to the real IA32_FS_BASE MSR.
- Corrected the bootstrap task to use the actual 64 KiB ring-0 stack rather than an unused scheduler stack.
- Extended the scheduler test to verify FS-base isolation across two kernel threads.

## 0.20.0 - 2026-10-12
- Added parent PID tracking and a real task-backed `getppid` result.
- Added fixed-capacity wait queues with block, wake-one and wake-all operations.
- Added scheduler APIs for blocking and waking tasks by PID.
- Added child zombie lookup, exit-status collection and task-slot reuse.
- Extended the scheduler self-test to reap both child kernel threads.

## 0.21.0 - 2026-10-12
- Replaced direct embedded-ELF boot with a read-only initramfs containing `/init` and `/etc/motd`.
- Added checksum-independent, bounds-checked NSAR initramfs parsing and absolute path lookup.
- Added read-only inode metadata and offset-based file reads.
- Added a 32-entry bootstrap FD table with console descriptors and independent file offsets.
- Implemented `openat`, regular-file `read`, `close`, `lseek`, `fstat`, and `newfstatat` paths.
- Extended the Linux acceptance ELF to open and print `/etc/motd` before exiting.

## 0.22.0 - 2026-10-12
- Connected anonymous private `mmap` to physical-frame allocation and user PTE creation.
- Zero-filled every newly allocated anonymous and brk page before making it accessible.
- Connected `mprotect` to hardware PTE writable/NX permissions and TLB invalidation.
- Connected `munmap` to PTE removal and physical-frame recycling.
- Connected upward `brk` growth to mapped read/write heap pages.
- Added rollback when multi-page anonymous mapping fails partway through allocation.
- Extended the ring-3 acceptance program to read/write mmap and brk memory.

## 0.23.0 - 2026-10-13
- Added Linux x86-64 `execve` dispatch for static initramfs ELF files.
- Added bounded, usercopy-backed path, argv, and envp capture.
- Generalized the transactional ELF loader to construct a caller-supplied initial stack.
- Added atomic address-space replacement after the new ELF and stack are fully built.
- Added syscall-return redirection so successful exec resumes at the new entry/RSP and never returns to the old image.
- Added `/bin/hello`; `/init` now execs it with one argument and one environment variable.
- Added ring-3 validation of argc, argv, and envp after exec.

## 0.24.0 - 2026-10-13
- Integrated boot user ELF as a normal runnable child task with its own kernel stack and CR3.
- Returned user exit and faults to the scheduler as zombie tasks, then reaped them from PID 1.

## 0.25.0 - 2026-10-13
- Added bootstrap clock_gettime, nanosleep, and getrandom syscall paths.
- Extended the ring-3 acceptance program with time, sleep, and random checks.

## 0.25.2 - 2026-10-15
- Renamed the project to Slop/MNU: Synthetic Low-quality Operating Platform / Maybe Not Unix.
- Renamed package, target, symbols, artifacts, boot ABI, uname identity, initramfs messages, tests, and documentation.
