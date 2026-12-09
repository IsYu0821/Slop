#!/bin/sh
# Crash/restart isolation: N cycles of (client SIGKILL with the
# compositor surviving, compositor SIGKILL + restart), then fast
# 100x crash loops for DRM dumb buffers / memfd / evdev opens,
# with /proc/meminfo MemFree and /proc/self/fd flat across the run.
# Stages the same weston closure as weston-test.sh.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/tmp/opencode/musl-install/bin/musl-gcc}
test -x "$MUSL" || MUSL=/usr/bin/musl-gcc
test -x "$MUSL" || { echo "musl-gcc not found"; exit 1; }
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-restart.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/restart-check
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
BACKEND=${WESTON_BACKEND:-headless-backend.so}
SHELLMOD=${WESTON_SHELL:-kiosk-shell.so}
BINS="/usr/bin/weston /usr/bin/weston-simple-shm \
/usr/lib/x86_64-linux-gnu/libweston-13/$BACKEND \
/usr/lib/x86_64-linux-gnu/weston/$SHELLMOD \
/usr/libexec/weston-desktop-shell /usr/libexec/weston-keyboard"
LIBS=$(for b in $BINS; do ldd "$b" 2>/dev/null; done | grep -oE '/[^ ()]+' | sort -u)
DATADIRS="/usr/share/X11/xkb"
cat > tests/minimal-linux.S <<'INNER_EOF'
.global _start
.section .text
_start:
    mov $59, %rax
    lea p(%rip), %rdi
    lea argv(%rip), %rsi
    lea envp(%rip), %rdx
    syscall
1:  jmp 1b
# mov $59,%rax
.section .rodata
p: .asciz "/bin/restart-check"
arg0: .asciz "restart-check"
.align 8
argv: .quad arg0, 0
envp: .quad 0
# /bin/hello
INNER_EOF
python3 - "$BINS" "$LIBS" "$DATADIRS" <<'PY'
import sys, os
from pathlib import Path
bins = sys.argv[1].split()
libs = sys.argv[2].split()
datadirs = sys.argv[3].split()
p = Path('tools/build-initramfs.py')
s = p.read_text()
needle = "('/bin/hello-net',Path('tests/musl/hello-net').read_bytes(),0o100755),"
assert needle in s
add = [needle]
seen = set()
def stage(host, guest, mode):
    if guest in seen:
        return
    seen.add(guest)
    data = Path(host).read_bytes()
    add.append(f"('{guest}',Path('{host}').read_bytes(),0o{mode:o}),")
for b in bins:
    stage(b, b, 0o100755)
for lib in libs:
    if lib.startswith('/lib') or lib.startswith('/usr/lib'):
        stage(lib, lib, 0o100755)
add.append("('/bin/restart-check',Path('tests/musl/restart-check').read_bytes(),0o100755),")
for dd in datadirs:
    for root, dirs, files in os.walk(dd):
        for fn in files:
            host = os.path.join(root, fn)
            stage(host, host, 0o100644)
s = s.replace(needle, "\n".join(add) + "\n", 1)
have_dirs = {'/etc'}
for d in ['/usr', '/usr/bin', '/usr/lib', '/usr/lib/x86_64-linux-gnu',
           '/usr/lib/x86_64-linux-gnu/libweston-13',
           '/usr/lib/x86_64-linux-gnu/weston',
           '/usr/libexec', '/lib64', '/lib', '/lib/x86_64-linux-gnu',
           '/run', '/run/user', '/usr/share', '/usr/share/X11']:
    have_dirs.add(d)
for dd in datadirs:
    for root, dirs, files in os.walk(dd):
        have_dirs.add(root)
        for x in dirs:
            have_dirs.add(os.path.join(root, x))
for d in sorted(have_dirs):
    marker = f"('{d}', b'', 0o040755),"
    if marker not in s:
        s = s.replace("('/etc', b'', 0o040755),",
                      "('/etc', b'', 0o040755),\n    " + marker, 1)
p.write_text(s)
print(f"injected bins={len(bins)} libs={len(libs)}")
PY
run_one() {
  smp=$1; accel=$2; cycles=$3
  echo "restart: SMP=$smp accel=$accel cycles=$cycles"
  "$MUSL" -static -O1 -Wall -DDEFAULT_BACKEND='"'"$BACKEND"'"' -DDEFAULT_SHELL='"'"$SHELLMOD"'"' -DCYCLES="$cycles" -o build/restart-check tests/restart-check.c
  cp build/restart-check tests/musl/restart-check
  PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/restart-build.log 2>&1 || { tail -n 20 /tmp/opencode/restart-build.log; exit 1; }
  SERLOG=/tmp/opencode/restart-smp$smp-$accel.log
  rm -f "$SERLOG"
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout 1500 ./tools/qemu-profile.sh B >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -q "RESTART_OK" "$SERLOG" || { echo "restart test failed smp=$smp accel=$accel (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
  echo "restart: PASS (SMP=$smp accel=$accel cycles=$cycles, no leaks)"
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL" 100
run_one 4 "$KVM_ACCEL" 25
run_one 1 tcg 25
echo "restart: PASS (crash/restart isolation, flat MemFree + fds)"
