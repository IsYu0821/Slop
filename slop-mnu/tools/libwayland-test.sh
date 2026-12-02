#!/bin/sh
# Unmodified host libwayland conformance: libwayland-client +
# libwayland-server + libwayland-cursor ( distro .so bytes, copied
# unmodified) and wayland-scanner generated protocol code drive a
# 100-cycle registry/bind/roundtrip vertical in-guest plus an
# xdg-shell phase (toplevel lifecycles, server close, protocol-error
# enforcement) against a userspace test compositor. No Slop patches
# to the libraries: only canonical-path staging in the initramfs.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-libwayland.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/libwayland-check
  rm -f tests/glibc/lib64/ld-linux-x86-64.so.2
  rm -f tests/glibc/lib-x86_64/libc.so.6 tests/glibc/lib-x86_64/libwayland-client.so.0
  rm -f tests/glibc/lib-x86_64/libwayland-server.so.0 tests/glibc/lib-x86_64/libwayland-cursor.so.0
  rm -f tests/glibc/lib-x86_64/libffi.so.8
  rm -rf tests/glibc/icons
  rm -f build/libwayland-check build/wayland-protocol.c build/xdg-shell-protocol.c
  rm -f build/wayland-client-protocol.h build/wayland-server-protocol.h
  rm -f build/xdg-client-protocol.h build/xdg-server-protocol.h
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
wayland-scanner private-code /usr/share/wayland/wayland.xml build/wayland-protocol.c
wayland-scanner client-header /usr/share/wayland/wayland.xml build/wayland-client-protocol.h
wayland-scanner server-header /usr/share/wayland/wayland.xml build/wayland-server-protocol.h
wayland-scanner private-code /usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml build/xdg-shell-protocol.c
wayland-scanner client-header /usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml build/xdg-client-protocol.h
wayland-scanner server-header /usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml build/xdg-server-protocol.h
gcc -O1 -Ibuild -o build/libwayland-check tests/libwayland-check.c build/wayland-protocol.c build/xdg-shell-protocol.c \
  -lwayland-client -lwayland-server -lwayland-cursor
cp build/libwayland-check tests/musl/libwayland-check
mkdir -p tests/glibc/lib64 tests/glibc/lib-x86_64 tests/glibc/icons/DMZ-White/cursors
cp -L /lib64/ld-linux-x86-64.so.2 tests/glibc/lib64/ld-linux-x86-64.so.2
cp /lib/x86_64-linux-gnu/libc.so.6 tests/glibc/lib-x86_64/libc.so.6
cp -L /lib/x86_64-linux-gnu/libwayland-client.so.0 tests/glibc/lib-x86_64/libwayland-client.so.0
cp -L /lib/x86_64-linux-gnu/libwayland-server.so.0 tests/glibc/lib-x86_64/libwayland-server.so.0
cp -L /lib/x86_64-linux-gnu/libwayland-cursor.so.0 tests/glibc/lib-x86_64/libwayland-cursor.so.0
cp -L /lib/x86_64-linux-gnu/libffi.so.8 tests/glibc/lib-x86_64/libffi.so.8
cp /usr/share/icons/DMZ-White/index.theme tests/glibc/icons/DMZ-White/index.theme
cp /usr/share/icons/DMZ-White/cursors/left_ptr tests/glibc/icons/DMZ-White/cursors/left_ptr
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
p: .asciz "/bin/libwayland-check"
arg0: .asciz "libwayland-check"
.align 8
argv: .quad arg0, 0
envp: .quad 0
# /bin/hello
INNER_EOF
python3 - <<'PY'
from pathlib import Path
p=Path('tools/build-initramfs.py')
s=p.read_text()
needle="('/bin/hello-net',Path('tests/musl/hello-net').read_bytes(),0o100755),"
assert needle in s
s=s.replace(needle,needle+"""('/bin/libwayland-check',Path('tests/musl/libwayland-check').read_bytes(),0o100755),
('/lib64/ld-linux-x86-64.so.2',Path('tests/glibc/lib64/ld-linux-x86-64.so.2').read_bytes(),0o755),
('/lib/x86_64-linux-gnu/libc.so.6',Path('tests/glibc/lib-x86_64/libc.so.6').read_bytes(),0o755),
('/lib/x86_64-linux-gnu/libwayland-client.so.0',Path('tests/glibc/lib-x86_64/libwayland-client.so.0').read_bytes(),0o755),
('/lib/x86_64-linux-gnu/libwayland-server.so.0',Path('tests/glibc/lib-x86_64/libwayland-server.so.0').read_bytes(),0o755),
('/lib/x86_64-linux-gnu/libwayland-cursor.so.0',Path('tests/glibc/lib-x86_64/libwayland-cursor.so.0').read_bytes(),0o755),
('/lib/x86_64-linux-gnu/libffi.so.8',Path('tests/glibc/lib-x86_64/libffi.so.8').read_bytes(),0o755),
('/usr/share/icons/DMZ-White/index.theme',Path('tests/glibc/icons/DMZ-White/index.theme').read_bytes(),0o644),
('/usr/share/icons/DMZ-White/cursors/left_ptr',Path('tests/glibc/icons/DMZ-White/cursors/left_ptr').read_bytes(),0o644),
""",1)
p.write_text(s)
print("injected")
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/libwayland-build.log 2>&1 || { tail -n 20 /tmp/opencode/libwayland-build.log; exit 1; }
run_one() {
  smp=$1; accel=$2
  echo "libwayland: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/libwayland-smp$smp-$accel.log
  rm -f "$SERLOG"
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout 400 ./tools/qemu-profile.sh B >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -a "libwayland:\|LIBWAYLAND_OK" "$SERLOG" | head -12 || true
  grep -q "LIBWAYLAND_OK" "$SERLOG" || { echo "libwayland test failed smp=$smp accel=$accel (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL"
run_one 4 "$KVM_ACCEL"
run_one 1 tcg
echo "libwayland: PASS (unmodified 1.22.0 client/server/cursor + generated protocol, 100x cycles, no leaks)"
