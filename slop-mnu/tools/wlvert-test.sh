#!/bin/sh
# Minimal Wayland vertical: raw-protocol compositor + raw-protocol client
# over AF_UNIX, registry/compositor/shm/output/seat globals, memfd
# SHM pool via SCM_RIGHTS, buffer attach/damage/commit, frame callback,
# buffer release tied to a DRM dumb-buffer page flip shown on GOP.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/usr/bin/musl-gcc}
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-wlvert.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/wlvert-check
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -o build/wlvert-check tests/wlvert-check.c
cp build/wlvert-check tests/musl/wlvert-check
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
p: .asciz "/bin/wlvert-check"
arg0: .asciz "wlvert-check"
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
s=s.replace(needle,needle+"('/bin/wlvert-check',Path('tests/musl/wlvert-check').read_bytes(),0o100755),",1)
p.write_text(s)
print("injected")
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/wlvert-build.log 2>&1 || { tail -n 20 /tmp/opencode/wlvert-build.log; exit 1; }
run_one() {
  smp=$1; accel=$2
  echo "wlvert: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/wlvert-smp$smp-$accel.log
  rm -f "$SERLOG"
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout 400 ./tools/qemu-profile.sh B >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -a "wlvert:\|WL_OK" "$SERLOG" | head -12 || true
  grep -q "WL_OK" "$SERLOG" || { echo "wlvert test failed smp=$smp accel=$accel (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL"
run_one 4 "$KVM_ACCEL"
run_one 1 tcg
echo "wlvert: PASS (registry/binds/shm fd-passing/commit/release/frame + 100x reconnect)"
