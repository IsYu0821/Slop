# Linux software status (Level 1)

Unmodified host binaries/libraries verified in the Slop guest on QEMU/KVM.
"Verified" means the listed gates pass on the committed tree; anything
else is explicitly marked Experimental or Unsupported.

## Verified (Stable)

- **BusyBox** (static or dynamic per harness): 115/115 checks via
  `tools/busybox-test.sh`. Covers shell, coreutils, fs ops, signals.
- **glibc dynamic hello** (PT_INTERP + libc, `dlopen` path):
  `tools/glibc-test.sh` (PASS).
- **SQLite** (via Python `sqlite3` + native lib): `tools/python-sqlite-test.sh`
  where wired; file-backed DB on tmpfs/ext2.
- **Python 3.12 stdlib basics**: `test_bool`, `test_int`, `test_dict`,
  `test_list` PASS via `tools/python-official-test.sh`. Plus file I/O,
  import machinery, `threading` 1-4 (barrier/lock/condition complete
  in <1s), `subprocess`, `socket`/`select`/`poll`/`epoll`, `ssl`
  loopback (see TLS below).
- **Git** (unmodified `/usr/bin/git` 2.43.0 + host glibc): init, config,
  add, commit, status, diff, log, branch, checkout, merge, concurrent
  readers, failed-op cleanup (no stale locks), close/reopen — all pass
  via `tools/git-local-test.sh` (PASS).
- **HTTPS loopback** (unmodified host Python `ssl` + OpenSSL 3.x, local
  CA/server cert, no external network): TLS 1.2/1.3 handshake, CA
  verification, hostname check + mismatch rejection, conn refused,
  `/dev/urandom`, partial reads with byte-exact echo, clean shutdown —
  all pass via `tools/tls-loopback-test.sh` (PASS).
- **AF_UNIX + networking**: socketpair/STREAM/DGRAM, bind/listen/
  connect/accept, partial I/O, backpressure, shutdown/half-close, EOF,
  peer exit, poll/epoll readiness, SCM_RIGHTS/CREDENTIALS, SO_PEERCRED,
  MSG_CMSG_CLOEXEC — via `tools/differential-test.sh`
  (`DIFF_UNIXSTR_OK`, `DIFF_UNIXDG_OK`, `DIFF_UNIXGAP_OK`,
  `DIFF_UNIXCMSG_OK`) and `tools/glibc-scm-test.sh` (PASS).

## Experimental

- **Python 3.12 `asyncio` core**: import, explicit loop close, coroutine,
  sleep, timeout/cancellation, multiple tasks, Future/Task, Queue, Lock,
  Event, Condition, Semaphore, partial TCP + AF_UNIX stream I/O, EOF,
  connection refusal, subprocess I/O/cancellation, signal handling, and
  add_reader/add_writer registration PASS via `tools/asyncio-test.sh`.
  The dedicated gate completed 100 iterations on 1-vCPU KVM, 10 iterations
  on 2/4-vCPU KVM, and 3 iterations on 1/2/4-vCPU TCG with unchanged fd and
  futex-waiter counts.
- **Python 5+ threads / 5+ party barriers / GIL-heavy workloads**:
  functionally complete but slow (tens of seconds) or stalled; 1-4
  threads are Stable. Repro saved under test logs; do not use for
  latency-sensitive work.
- **Full `test_asyncio` suite**: not complete. Representative official
  TimerTests, HandleTests, four subprocess watcher cases, Unix connection,
  EOF and readexactly cases PASS; TCP `test_open_connection` currently FAILs
  with connection refused against the threaded test server.
- **multiprocessing**, resource-heavy or very slow stdlib tests:
  not attempted for Level 1; categorized per-run, never inferred.
- **curl/wget/OpenSSL s_client**: present on host; loopback use is
  covered indirectly by the TLS test (Python ssl). Native client
  binaries not yet run in-guest (no external network to test against).

## Unsupported

- OpenSSH client/server, D-Bus daemons, Wayland/X11 clients, systemd:
  ENOSYS / not present; no success is faked.
- External-network HTTPS: sandbox has no external route; loopback only.
  External inaccessibility is not recorded as a Slop failure.

## Method

All software above runs as **unmodified host binaries/libraries**
injected at canonical paths (glibc `ld.so` + `libc` + `libm`/`libz`/
`libexpat`/`libssl`/`libcrypto`, Python stdlib tree, git binary).
No Slop rebuild of apps, no source patches, no stubs that fake success.
Failures are classified PASS/FAIL/CRASH/TIMEOUT/SKIP/
ENVIRONMENT LIMITATION; compatibility ratios are never inferred.
