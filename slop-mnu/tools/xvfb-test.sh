#!/bin/sh
# Unmodified Xvfb (software X, no Wayland/GL) vertical in-guest.
# Xvfb needs core fonts + xkb data + /bin/sh for xkbcomp. Driven by a
# musl-static guest orchestrator (tests/xvfb-check.c) using raw X protocol
# (Setup + GetInputFocus + QueryExtension). libX11/libxcb clients are
# phase 2 (they hang in xcb_connect while raw works; tracked separately).
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/tmp/opencode/musl-install/bin/musl-gcc}
test -x "$MUSL" || MUSL=/usr/bin/musl-gcc
test -x "$MUSL" || { echo "musl-gcc not found"; exit 1; }
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-xvfb.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/xvfb-check tests/musl/xcb-mini tests/musl/xcb-matrix
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -Wall -o build/xvfb-check tests/xvfb-check.c
cp build/xvfb-check tests/musl/xvfb-check
"$MUSL" -static -O1 -Wall -o build/xcb-absnb tests/xcb-absnb.c
cp build/xcb-absnb tests/musl/xcb-absnb
gcc -O1 -Wall -o build/xcb-mini tests/xcb-mini.c -lxcb
cp build/xcb-mini tests/musl/xcb-mini
"$MUSL" -static -O1 -Wall -o build/xcb-matrix tests/xcb-matrix.c
cp build/xcb-matrix tests/musl/xcb-matrix
BINS="/usr/bin/Xvfb /usr/bin/xkbcomp /usr/bin/bash"
LIBS=$(for b in $BINS; do ldd "$b" 2>/dev/null; done | grep -oE '/[^ ()]+' | sort -u)
DATADIRS="/usr/share/X11/xkb /usr/share/fonts/X11/misc /usr/share/fonts/X11/encodings"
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
p: .asciz "/bin/xvfb-check"
arg0: .asciz "xvfb-check"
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
    add.append(f"('{guest}',Path('{host}').read_bytes(),0o{mode:o}),")
for b in bins:
    stage(b, b, 0o100755)
for lib in libs:
    if lib.startswith('/lib') or lib.startswith('/usr/lib'):
        stage(lib, lib, 0o100755)
add.append("('/bin/xvfb-check',Path('tests/musl/xvfb-check').read_bytes(),0o100755),")
add.append("('/bin/xcb-mini',Path('tests/musl/xcb-mini').read_bytes(),0o100755),")
add.append("('/lib/xcb-shim.so',Path('tests/musl/xcb-shim.so').read_bytes(),0o100755),")
add.append("('/bin/xcb-absnb',Path('tests/musl/xcb-absnb').read_bytes(),0o100755),")
add.append("('/bin/xcb-matrix',Path('tests/musl/xcb-matrix').read_bytes(),0o100755),")
add.append("('/bin/sh',Path('/usr/bin/bash').read_bytes(),0o100755),")
for dd in datadirs:
    for root, dirs, files in os.walk(dd):
        for fn in files:
            host = os.path.join(root, fn)
            stage(host, host, 0o100644)
s = s.replace(needle, "\n".join(add) + "\n", 1)
have_dirs = {'/etc'}
for d in ['/usr', '/usr/bin', '/usr/lib', '/usr/lib/x86_64-linux-gnu',
           '/usr/libexec', '/lib64', '/lib', '/lib/x86_64-linux-gnu',
           '/run', '/run/user', '/usr/share', '/usr/share/X11',
           '/usr/share/fonts', '/usr/share/fonts/X11',
           '/tmp', '/tmp/.X11-unix']:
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
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/xvfb-build.log 2>&1 || { tail -n 20 /tmp/opencode/xvfb-build.log; exit 1; }
run_one() {
  smp=$1; accel=$2
  echo "xvfb: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/xvfb-smp$smp-$accel.log
  rm -f "$SERLOG"
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout 400 ./tools/qemu-profile.sh B >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -q "XVFB_OK" "$SERLOG" || { echo "xvfb test failed smp=$smp accel=$accel (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
  echo "xvfb: PASS (Xvfb raw X protocol)"
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL"
run_one 4 "$KVM_ACCEL"
run_one 1 tcg
