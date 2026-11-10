"""Guest driver for CPython 3.12 official tests on Slop.

Runs each test module listed in /mntpy/runtests.txt in a separate
subprocess (crash/timeout isolation), classifies the outcome, and prints
structured markers to stdout (captured via the serial log on the host).

Markers:
  PYOFF_PROV <key>=<value> ...   provenance (version, paths)
  PYOFF_BEGIN <name>              per-test start
  PYOFF_LOG <name> <line>         trailing output of failed tests (host parses)
  PYOFF_RESULT <name> <status> <secs> [detail]
                                  status in PASS/FAIL/CRASH/TIMEOUT/SKIP/
                                  RESDENIED, detail is short machine-readable
                                  extra info (e.g. skipped=3, rc=1, sig=-11)
  PYOFF_DONE                      end of run

No Slop-specific hacks: plain stdlib only (subprocess, sys, time, os, re).
"""
import os
import errno
import re
import select
import subprocess
import sys
import time

RUNLIST = "/mntpy/runtests.txt"
# Per-test timeout (guest seconds). The harness writes the value to
# /mntpy/timeout.txt; the guest cannot receive it via environ because
# pyrun uses a fixed envp.
def _load_timeout():
    try:
        with open("/mntpy/timeout.txt") as f:
            return int(f.read().strip())
    except (OSError, ValueError):
        return 120
PER_TEST_TIMEOUT = _load_timeout()
# SEEDMODE ram: copy the stdlib/test seed from disk to /tmp (tmpfs) once,
# then run test children from RAM. Decouples test execution from host disk
# latency variance; disk-FS coverage still uses SEEDMODE disk (default).
# The mode is recorded in every result line's provenance.
SEEDMODE = "disk"
RAMLIB = "/tmp/ramlib"
RAMREADY = "/tmp/ramlib.ready"
CHILD_ENV = None


def ensure_no_shadow():
    # The driver lives at /mntpy/test.py, which would shadow the stdlib
    # `test` package for child `python -m test.<name>` runs (cwd precedes
    # PYTHONPATH in sys.path). Run children from / so `test` resolves to
    # /mntpy/usr/lib/python3.12/test via PYTHONPATH.
    try:
        os.chdir("/")
    except OSError:
        pass


def seed_env():
    """Return the child environment, preparing the RAM seed if requested."""
    global SEEDMODE
    try:
        with open("/mntpy/seedmode.txt") as f:
            SEEDMODE = f.read().strip() or "disk"
    except OSError:
        SEEDMODE = "disk"
    print("PYOFF_SEEDMODE %s" % SEEDMODE, flush=True)
    if SEEDMODE != "ram":
        return None
    import shutil
    if not os.path.exists(RAMREADY):
        print("PYOFF_RAMCOPY start", flush=True)
        t0 = time.monotonic()
        if os.path.exists(RAMLIB):
            shutil.rmtree(RAMLIB)
        shutil.copytree("/mntpy/usr/lib/python3.12", RAMLIB, symlinks=True)
        with open(RAMREADY, "w") as f:
            f.write("ok\n")
        print("PYOFF_RAMCOPY done %.1f" % (time.monotonic() - t0), flush=True)
    env = dict(os.environ)
    env["PYTHONPATH"] = RAMLIB
    return env


def prov():
    info = []
    info.append("version=%s" % sys.version.replace("\n", " "))
    info.append("executable=%s" % sys.executable)
    info.append("prefix=%s" % sys.prefix)
    info.append("path=%s" % os.pathsep.join(sys.path))
    print("PYOFF_PROV " + " ".join(info), flush=True)
    try:
        import platform
        print("PYOFF_PROV platform=%s libc=%s" % (platform.platform(), "?"), flush=True)
    except Exception as e:
        print("PYOFF_PROV platform=unknown err=%r" % (e,), flush=True)


def classify(name, rc, secs, out):
    """Return (status, detail)."""
    if rc is not None and rc < 0:
        return ("CRASH", "sig=%d" % rc)
    tail = out[-4000:]
    ran = re.findall(r"^Ran (\d+) tests?", tail, re.M)
    skipped = re.findall(r"skipped=(\d+)", tail)
    nskip = sum(int(x) for x in skipped)
    nran = int(ran[-1]) if ran else -1
    if "ResourceDenied" in tail or "resource denied" in tail.lower():
        return ("RESDENIED", "rc=%d ran=%d skipped=%d" % (rc, nran, nskip))
    if rc == 0:
        if nran == 0 or ("NO TESTS RAN" in tail):
            return ("SKIP", "ran=0")
        if nran > 0 and nskip >= nran and re.search(r"^OK", tail, re.M):
            return ("SKIP", "all-skipped=%d" % nskip)
        return ("PASS", "ran=%d skipped=%d" % (nran, nskip))
    # rc != 0: unittest FAILED summary or hard error
    m = re.search(r"^FAILED \((.*)\)", tail, re.M)
    detail = m.group(1) if m else ("rc=%d" % rc)
    if nran == 0 and "skipped" in tail.lower():
        return ("SKIP", "ran=0 " + detail)
    return ("FAIL", detail)


def read_slop_stats():
    try:
        d = {}
        with open("/proc/slop-stats") as f:
            for line in f:
                parts = line.split()
                if len(parts) >= 2:
                    try:
                        d[parts[0]] = int(parts[1])
                        if len(parts) >= 3:
                            d[parts[0] + ".samples"] = int(parts[2])
                    except ValueError:
                        pass
        return d
    except OSError:
        return None


def read_child_cpu_ticks():
    """Read the reaped-child user/system accounting from /proc/self/stat."""
    try:
        with open("/proc/self/stat") as f:
            line = f.read()
        fields = line[line.rfind(")") + 2:].split()
        # Tail begins at field 3 (state); cutime/cstime are fields 16/17.
        return int(fields[13]), int(fields[14])
    except (OSError, ValueError, IndexError):
        return None


def read_process_stat(pid):
    """Return process CPU/fault/RSS counters from a live /proc/<pid>/stat."""
    try:
        with open("/proc/%d/stat" % pid) as f:
            line = f.read()
        fields = line[line.rfind(")") + 2:].split()
        return {
            "utime": int(fields[11]), "stime": int(fields[12]),
            "vsize": int(fields[20]), "rss_pages": int(fields[21]),
        }
    except (OSError, ValueError, IndexError):
        return None


def stat_deltas(before, after):
    out = []
    gauges = {"runq_len", "runq_candidate_pid", "runq_yield_current_pid", "futex_waiters", "tsc_hz"}
    for k, v in sorted(after.items()):
        d = v - before.get(k, 0)
        if k in gauges:
            out.append("%s=%d" % (k, v))
        elif d:
            out.append("%s=%d" % (k, d))
    return out


def run_one(name):
    print("PYOFF_BEGIN %s" % name, flush=True)
    stats_before = read_slop_stats()
    child_cpu_before = read_child_cpu_ticks()
    t0 = time.monotonic()
    # runone.py installs a faulthandler watchdog (100s) that dumps all
    # thread tracebacks and exits a stuck test, so hangs arrive back here
    # as FAIL with a location instead of a silent driver timeout.
    cmd = [sys.executable, "-u", "-S", "/mntpy/runone.py", name,
           str(PER_TEST_TIMEOUT)]
    deadline = PER_TEST_TIMEOUT
    try:
        p = subprocess.Popen(cmd, stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT, text=False, bufsize=0,
                             cwd="/", env=CHILD_ENV)
        pipe = p.stdout
        if pipe is None:
            raise RuntimeError("child stdout pipe was not created")
        print("PYOFF_PROCESS %s driver_pid=%d child_pid=%d" %
              (name, os.getpid(), p.pid), flush=True)
        outbuf = bytearray()
        pipe_open = True
        pipe_fd = pipe.fileno()
        exit_pipe_deadline = None
        last_beat = t0
        last_stats_sample = 0.0
        peak_futex_waiters = 0
        last_proc_sample = 0.0
        proc_peak = {"utime": 0, "stime": 0, "vsize": 0, "rss_pages": 0}
        rc = None
        timed_out = False
        while True:
            now = time.monotonic()
            if pipe_open:
                while True:
                    try:
                        ready, _, _ = select.select([pipe_fd], [], [], 0)
                    except (OSError, ValueError):
                        ready = []
                    if not ready:
                        break
                    try:
                        chunk = os.read(pipe_fd, 65536)
                    except OSError as e:
                        if e.errno in (errno.EAGAIN, errno.EWOULDBLOCK, errno.EINTR):
                            break
                        raise
                    if not chunk:
                        pipe_open = False
                        break
                    outbuf.extend(chunk)
                    if len(outbuf) > 1_048_576:
                        del outbuf[:-1_048_576]
            if now - last_proc_sample >= 1.0:
                sample = read_process_stat(p.pid)
                if sample is not None:
                    for k, v in sample.items():
                        if k in ("vsize", "rss_pages"):
                            proc_peak[k] = max(proc_peak[k], v)
                        else:
                            proc_peak[k] = v
                last_proc_sample = now
            if now - last_stats_sample >= 5.0:
                live_stats = read_slop_stats()
                if live_stats is not None:
                    peak_futex_waiters = max(peak_futex_waiters,
                                             live_stats.get("futex_waiters", 0))
                last_stats_sample = now
            if now - last_beat >= 30.0:
                print("PYOFF_BEAT %s elapsed=%.1f" % (name, now - t0), flush=True)
                last_beat = now
            prc = p.poll()
            if prc is not None:
                rc = prc
                if exit_pipe_deadline is None:
                    exit_pipe_deadline = now + 30.0
                if not pipe_open:
                    break
                if now >= exit_pipe_deadline:
                    pipe_open = False
                    try:
                        pipe.close()
                    except OSError:
                        pass
                    break
            elif not timed_out and now - t0 >= deadline:
                timed_out = True
                print("PYOFF_KILL %s elapsed=%.1f" % (name, now - t0), flush=True)
                try:
                    p.kill()
                except Exception as e:
                    print("PYOFF_KILLERR %s %r" % (name, e), flush=True)
            if pipe_open:
                try:
                    select.select([pipe_fd], [], [], 0.2)
                except (OSError, ValueError):
                    pipe_open = False
            else:
                time.sleep(0.2)
        secs = time.monotonic() - t0
        if rc is None:
            rc = p.poll()
        try:
            pipe.close()
        except OSError:
            pass
        out = outbuf.decode("utf-8", "replace")
        err = ""
        stats_after = read_slop_stats()
        if stats_before is not None and stats_after is not None:
            deltas = stat_deltas(stats_before, stats_after)
            child_cpu_after = read_child_cpu_ticks()
            if child_cpu_before is not None and child_cpu_after is not None:
                deltas.append("child_utime_ticks=%d" % (child_cpu_after[0] - child_cpu_before[0]))
                deltas.append("child_stime_ticks=%d" % (child_cpu_after[1] - child_cpu_before[1]))
            deltas.extend(("proc_utime_ticks=%d" % proc_peak["utime"],
                           "proc_stime_ticks=%d" % proc_peak["stime"],
                           "proc_max_vsize=%d" % proc_peak["vsize"],
                           "proc_peak_rss_kb=%d" % (proc_peak["rss_pages"] * 4),
                           "proc_peak_futex_waiters=%d" % peak_futex_waiters))
            print("PYOFF_STATS %s %s" % (name, " ".join(deltas)), flush=True)
        if timed_out:
            print("PYOFF_RESULT %s TIMEOUT %.1f timeout=%d" % (name, secs, PER_TEST_TIMEOUT), flush=True)
        elif rc is None:
            print("PYOFF_RESULT %s TIMEOUT %.1f timeout=%d" % (name, secs, PER_TEST_TIMEOUT), flush=True)
        else:
            status, detail = classify(name, rc, secs, out)
            print("PYOFF_RESULT %s %s %.1f %s" % (name, status, secs, detail), flush=True)
            if status in ("FAIL", "CRASH", "RESDENIED"):
                lines = out.splitlines()
                for i, line in enumerate(lines):
                    if re.match(r"^(FAIL|ERROR):\s", line):
                        print("PYOFF_CASE %s %s" % (name, line[:300]), flush=True)
                        cause = ""
                        for candidate in lines[i + 1:]:
                            if candidate.startswith("====") or re.match(r"^(FAIL|ERROR):\s", candidate):
                                break
                            if candidate.strip():
                                cause = candidate.strip()
                        if cause:
                            print("PYOFF_CAUSE %s %s" % (name, cause[:300]), flush=True)
                for line in out.splitlines()[-25:]:
                    print("PYOFF_LOG %s %s" % (name, line[:300]), flush=True)
        # A faulthandler watchdog dump (if any) survives in a file even when
        # the serial console or pipes are unusable; surface it for triage.
        try:
            with open("/mntpy/ftwatch_" + name) as wf:
                wdump = wf.read()
            if wdump.strip():
                print("PYOFF_WATCHDOG %s begin" % name, flush=True)
                for line in wdump.splitlines()[:40]:
                    print("PYOFF_WDLOG %s %s" % (name, line[:300]), flush=True)
                print("PYOFF_WATCHDOG %s end" % name, flush=True)
        except OSError:
            pass
    except Exception as e:
        secs = time.monotonic() - t0
        print("PYOFF_RESULT %s HARNESSFAIL %.1f err=%r" % (name, secs, e), flush=True)


def main():
    global CHILD_ENV
    ensure_no_shadow()
    prov()
    CHILD_ENV = seed_env()
    try:
        with open(RUNLIST) as f:
            names = [w.strip() for w in f.read().split() if w.strip() and not w.startswith("#")]
    except OSError as e:
        print("PYOFF_RESULT _harness HARNESSFAIL 0.0 runlist-missing=%r" % (e,), flush=True)
        print("PYOFF_DONE", flush=True)
        return
    print("PYOFF_PLAN count=%d %s" % (len(names), " ".join(names)), flush=True)
    for n in names:
        run_one(n)
    print("PYOFF_DONE", flush=True)


if __name__ == "__main__":
    main()
