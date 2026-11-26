# Linux syscall status (Level 1)

Scope: x86-64 Linux syscalls exercised by the Level 1 gate on QEMU/KVM.
"Stable" means covered by a dedicated regression test with repeat PASS;
"Experimental" means it works but has known races, gaps, or missing
flags; "Unsupported" is explicitly refused with ENOSYS/EINVAL/EOPNOTSUPP.

## Stable (representative; full matrix in gate logs)

Process/thread: read/write/close/open/openat/close_range, stat/fstat/
newfstatat/statx, lseek, mmap/mprotect/munmap/brk/madvise, fork/clone/
clone3, execve/execveat, wait4/waitid, exit/exit_group, getpid/gettid/
getppid/getpgid/getsid/setpgid, uname, arch_prctl(SET_FS/GET_FS),
set_tid_address, set_robust_list, get_robust_list, prlimit64, futex
(WAIT/WAKE/WAIT_BITSET/WAKE_BITSET incl. CLOCK_REALTIME + ABS timeout,
REQUEUE/CMP_REQUEUE, ETIMEDOUT/EAGAIN semantics), sched_yield,
nanosleep, clock_gettime (all clocks incl. VDSO), clock_nanosleep,
getrandom/getentropy, alarm/setitimer/timer_create (loopback-tested),
signal syscalls (rt_sigaction/procmask/pending/return/suspend/timedwait),
sigaltstack, pipe/pipe2, dup/dup2/dup3, fcntl (DUPFD/CLOEXEC/NONBLOCK/
SETFL/SETFD/locks), ioctl (basic), fcntl locks + OFD locks, flock,
poll/select/pselect/epoll_create/epoll_ctl/epoll_wait/eventfd/signalfd/
timerfd/inotify, socket/socketpair/bind/listen/accept/connect/shutdown,
send/recv/sendto/recvfrom/sendmsg/recvmsg/sendmmsg, getsockopt/
setsockopt (SO_TYPE/SO_REUSEADDR/SO_PASSCRED/SO_PEERCRED/SO_RCVTIMEO),
SCM_RIGHTS/SCM_CREDENTIALS incl. MSG_CMSG_CLOEXEC, getpeername/
getsockname, symlink/readlink, mkdir/rmdir/unlink/link/rename/mknod/mknodat,
truncate/ftruncate/fallocate, chmod/fchmod/fchmodat/chown/fchown/lchown/
fchownat, utimens, fsync/
fdatasync/sync, getdents, chdir/getcwd, mount/umount (test harness),
statfs/fstatfs, sysinfo, getrlimit/setrlimit, getrusage, uname,
sched_getaffinity (report-only subset), getcpu, eventfd2, signalfd4,
timerfd_create/settime, inotify_init1/add_watch/rm_watch, fanotify
subset (where wired), memfd_create, copy_file_range/splice/tee,
openat2 (basic), execveat, pidfd_open/pidfd_getfd (subset).

## Experimental

- perf_event_open: minimal subset for self-test tools.
- userfaultfd, io_uring: presence probes only; full rings deferred.
- `sched_setaffinity` enforcement beyond report-only.
- 8 vCPU scheduling latency (functional, timing-sensitive).
- 5+ thread futex/GIL handoff latency (functional, slow; see
  known-limitations: 1-4 threads are Stable).

## Unsupported (explicit ENOSYS/EINVAL/EOPNOTSUPP)

- DRM/KMS ioctls, Wayland/X11 protocols, D-Bus: ENOSYS.
- `.ko` beyond the documented EDU vertical.
- `mknodat` on read-only ext2/ext4 mounts: EROFS (works on tmpfs/rootfs).
- Unsupported `*at` flag combos, `RENAME_NOREPLACE` where noted:
  documented EINVAL.
- 32-bit compat syscalls: ENOSYS.
- Namespaces beyond UTS/pid basics, cgroups v1/v2 controllers,
  audit, fanotify full API, kexec, reboot(2) magic.

## Verification

Each Stable entry is covered by a gate test (acceptance, differential,
busybox, glibc-*, pthread, futex, epoll, socket/SCM, fsync, ext2,
NVMe/AHCI, git-local, tls-loopback). See `docs/linux-compat-level-1.md`
for the test-to-claim mapping and `docs/known-limitations.md` for gaps.
