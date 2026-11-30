#!/bin/sh
# Linux DRM/KMS UAPI conformance (raw ioctls, no libdrm): version,
# resources, connector/mode, dumb buffers, mmap, ADDFB2, modeset,
# double-buffer page flips with completion events, error paths.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/usr/bin/musl-gcc}
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-drm.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/drm-check
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -o build/drm-check tests/drm-check.c
cp build/drm-check tests/musl/drm-check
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
p: .asciz "/bin/drm-check"
arg0: .asciz "drm-check"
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
s=s.replace(needle,needle+"('/bin/drm-check',Path('tests/musl/drm-check').read_bytes(),0o100755),",1)
p.write_text(s)
print("injected")
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/drm-build.log 2>&1 || { tail -n 20 /tmp/opencode/drm-build.log; exit 1; }
run_one() {
  smp=$1; accel=$2
  echo "drm: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/drm-smp$smp-$accel.log
  rm -f "$SERLOG"
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout 300 ./tools/qemu-profile.sh B >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -a "drm:\|DRM_OK" "$SERLOG" | head -12 || true
  grep -q "DRM_OK" "$SERLOG" || { echo "drm test failed smp=$smp accel=$accel (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL"
run_one 4 "$KVM_ACCEL"
run_one 1 tcg
echo "drm: PASS (UAPI subset on GOP: version/resources/modes/dumb/mmap/addfb/modeset/flip events)"
