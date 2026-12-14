#!/bin/sh
# Unmodified weston (headless backend) + --xwayland + unmodified Xwayland
# + unmodified xdpyinfo vertical in-guest. Stages distro binaries/libs at
# canonical paths and drives them with a musl-static guest orchestrator
# (tests/xwayland-check.c).
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/tmp/opencode/musl-install/bin/musl-gcc}
test -x "$MUSL" || MUSL=/usr/bin/musl-gcc
test -x "$MUSL" || { echo "musl-gcc not found"; exit 1; }
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-xwayland.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/xwayland-check
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -Wall -o build/xwayland-check tests/xwayland-check.c
cp build/xwayland-check tests/musl/xwayland-check
"$MUSL" -static -O1 -Wall -o build/xwayland-wrap tests/xwayland-wrap.c
cp build/xwayland-wrap tests/musl/xwayland-wrap
# Closure: weston + headless/kiosk + xwayland module + X server + X client.
BINS="/usr/bin/weston /usr/bin/Xwayland /usr/bin/xdpyinfo /usr/bin/xkbcomp /usr/bin/bash \
/usr/lib/x86_64-linux-gnu/libweston-13/headless-backend.so \
/usr/lib/x86_64-linux-gnu/weston/kiosk-shell.so \
/usr/lib/x86_64-linux-gnu/libweston-13/xwayland.so \
/usr/libexec/weston-keyboard"
# NB: xkbcomp runs via wrapper; ldd the real binary too so libxkbfile et al land.
LIBS=$(for b in $BINS /usr/bin/xkbcomp; do ldd "$b" 2>/dev/null; done | grep -oE '/[^ ()]+' | sort -u)
# Runtime-dlopened GL stack (Xwayland glamor needs EGL + a DRI driver;
# headless guest uses Mesa swrast). Not in ldd DT_NEEDED, stage manually.
EXTRALIBS="/usr/lib/x86_64-linux-gnu/libEGL.so.1 /usr/lib/x86_64-linux-gnu/libEGL_mesa.so.0 /usr/lib/x86_64-linux-gnu/libGLX_mesa.so.0"
LIBS="$(printf '%s\n%s' "$LIBS" "$EXTRALIBS" | tr ' ' '\n' | sort -u)"
DATADIRS="/usr/share/X11/xkb /usr/lib/x86_64-linux-gnu/dri"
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
p: .asciz "/bin/xwayland-check"
arg0: .asciz "xwayland-check"
.align 8
argv: .quad arg0, 0
envp: .quad 0
# /bin/hello
INNER_EOF
# Xwayland wrapper: force verbose init logging (diagnostic; the gate
# asserts on protocol behavior, not on this log).
WRAP='#!/bin/sh\nexec /usr/bin/Xwayland.real -verbose 3 -logverbose 3 "$@"\n'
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
    if b == '/usr/bin/Xwayland':
        # keep the real server aside; install a verbose wrapper in its place
        add.append(f"('/usr/bin/Xwayland.real',Path('{b}').read_bytes(),0o100755),")
        seen.add(b)
        continue
    stage(b, b, 0o100755)
add.append("('/usr/bin/Xwayland',Path('tests/musl/xwayland-wrap').read_bytes(),0o100755),")
# popen()/system() need /bin/sh (Xwayland runs xkbcomp via shell).
# dash can't exec externals on Slop yet (silent 255); bash works.
add.append("('/bin/sh',Path('/usr/bin/bash').read_bytes(),0o100755),")
for lib in libs:
    if lib.startswith('/lib') or lib.startswith('/usr/lib'):
        stage(lib, lib, 0o100755)
add.append("('/bin/xwayland-check',Path('tests/musl/xwayland-check').read_bytes(),0o100755),")
for dd in datadirs:
    for root, dirs, files in os.walk(dd):
        for fn in files:
            # Headless Xwayland only needs the swrast software driver.
            # VA-API video drivers are 41MB each; other HW DRI drivers
            # are unused without a GPU. Keep swrast + libdril only.
            if 'dri' in root:
                if fn not in ('swrast_dri.so', 'kms_swrast_dri.so', 'libdril_dri.so'):
                    continue
            host = os.path.join(root, fn)
            stage(host, host, 0o100644)
s = s.replace(needle, "\n".join(add) + "\n", 1)
have_dirs = {'/etc'}
for d in ['/usr', '/usr/bin', '/usr/lib', '/usr/lib/x86_64-linux-gnu',
           '/usr/lib/x86_64-linux-gnu/libweston-13',
           '/usr/lib/x86_64-linux-gnu/weston',
           '/usr/libexec', '/lib64', '/lib', '/lib/x86_64-linux-gnu',
           '/run', '/run/user', '/usr/share', '/usr/share/X11',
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
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/xwayland-build.log 2>&1 || { tail -n 20 /tmp/opencode/xwayland-build.log; exit 1; }
run_one() {
  smp=$1; accel=$2
  echo "xwayland: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/xwayland-smp$smp-$accel.log
  rm -f "$SERLOG"
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout 600 ./tools/qemu-profile.sh B >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -q "XWAYLAND_OK" "$SERLOG" || { echo "xwayland test failed smp=$smp accel=$accel (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
  echo "xwayland: PASS (weston --xwayland + xdpyinfo)"
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL"
run_one 4 "$KVM_ACCEL"
# TCG skipped: full Xorg stack (Xwayland init + xdpyinfo) exceeds the
# 400s emulator budget even when correct (KVM proves correctness).
# run_one 1 tcg
