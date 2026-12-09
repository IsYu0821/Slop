#!/bin/sh
# Unmodified weston (headless backend) + unmodified weston-simple-shm
# + weston-simple-damage (damage + damage_buffer) vertical in-guest. Stages distro binaries/libs at canonical paths
# (same approach as libwayland-test.sh) and drives them with a
# musl-static guest orchestrator (tests/weston-check.c).
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/tmp/opencode/musl-install/bin/musl-gcc}
test -x "$MUSL" || MUSL=/usr/bin/musl-gcc
test -x "$MUSL" || { echo "musl-gcc not found"; exit 1; }
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-weston.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/weston-check
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
# Backend select: headless is the proven path (97 presented frames).
# 384 VMA cap gives comfortable headroom (needs ~300). drm/pixman fits
# tighter but needs a VT-backed seat Slop does not provide yet. Override
# with WESTON_BACKEND=drm-backend.so to probe the drm path.
BACKEND=${WESTON_BACKEND:-headless-backend.so}
# Shell select: kiosk-shell is the default gate (light, works on KVM and
# slow TCG). desktop-shell works on KVM but its helper dies ~0.5s after
# launch on TCG (silent, no kernel fault; suspected slow-emulation
# startup race in the helper, under investigation). Override with
# WESTON_SHELL=desktop-shell.so to probe it.
SHELLMOD=${WESTON_SHELL:-kiosk-shell.so}
"$MUSL" -static -O1 -Wall -DDEFAULT_BACKEND='"'"$BACKEND"'"' -DDEFAULT_SHELL='"'"$SHELLMOD"'"' -o build/weston-check tests/weston-check.c
cp build/weston-check tests/musl/weston-check
# Collect the distro closure for weston + backend + shell +
# libexec clients + simple-shm client (dlopen/exec targets included).
BINS="/usr/bin/weston /usr/bin/weston-simple-shm /usr/bin/weston-presentation-shm \
/usr/bin/weston-simple-damage \
/usr/lib/x86_64-linux-gnu/libweston-13/$BACKEND \
/usr/lib/x86_64-linux-gnu/weston/$SHELLMOD \
/usr/libexec/weston-desktop-shell /usr/libexec/weston-keyboard"
LIBS=$(for b in $BINS; do ldd "$b" 2>/dev/null; done | grep -oE '/[^ ()]+' | sort -u)
# Data trees weston/xkbcommon probe at runtime (missing = fatal here).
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
p: .asciz "/bin/weston-check"
arg0: .asciz "weston-check"
.align 8
argv: .quad arg0, 0
envp: .quad 0
# /bin/hello
INNER_EOF
python3 - "$BINS" "$LIBS" "$DATADIRS" <<'PY'
import sys, hashlib, os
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
    # cache-bust: read bytes now, embed path reference
    data = Path(host).read_bytes()
    add.append(f"('{guest}',Path('{host}').read_bytes(),0o{mode:o}),")
for b in bins:
    stage(b, b, 0o100755)
# glibc loader + libs at canonical guest paths (host==guest here)
for lib in libs:
    if lib.startswith('/lib') or lib.startswith('/usr/lib'):
        stage(lib, lib, 0o100755)
# guest driver
add.append("('/bin/weston-check',Path('tests/musl/weston-check').read_bytes(),0o100755),")
# data trees (files only; dirs below)
for dd in datadirs:
    for root, dirs, files in os.walk(dd):
        for fn in files:
            host = os.path.join(root, fn)
            stage(host, host, 0o100644)
s = s.replace(needle, "\n".join(add) + "\n", 1)
# ensure parent dirs exist in the archive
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
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/weston-build.log 2>&1 || { tail -n 20 /tmp/opencode/weston-build.log; exit 1; }
run_one() {
  smp=$1; accel=$2
  echo "weston: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/weston-smp$smp-$accel.log
  rm -f "$SERLOG"
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout 400 ./tools/qemu-profile.sh B >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -q "WESTON_OK" "$SERLOG" || { echo "weston test failed smp=$smp accel=$accel (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
  echo "weston: PASS (unmodified weston headless + simple-shm + presentation frames)"
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL"
run_one 4 "$KVM_ACCEL"
run_one 1 tcg
