#!/bin/sh
# Unmodified distro .ko load gate (virtio-rng 7.0.0-38-generic).
# finit_module must succeed (init: virtio driver register + hwrng
# register; no HW present so no probe) and delete_module must succeed.
# Proves Slop resolves all 26 undefined symbols of a real distro .ko
# and runs init cleanly. No HW needed; KVM SMP1/SMP4 + TCG SMP1.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/tmp/opencode/musl-install/bin/musl-gcc}
test -x "$MUSL" || MUSL=/usr/bin/musl-gcc
test -x "$MUSL" || { echo "musl-gcc not found"; exit 1; }
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-kmod.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/kmod-check
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -Wall -o build/kmod-check tests/kmod-check.c
cp build/kmod-check tests/musl/kmod-check
# Stage UNCOMPRESSED distro .kos (host-side zstd -d; guest finit takes ELF).
zstd -d -f -o build/virtio-rng.ko /lib/modules/7.0.0-38-generic/kernel/drivers/char/hw_random/virtio-rng.ko.zst
zstd -d -f -o build/virtio-input.ko /lib/modules/7.0.0-38-generic/kernel/drivers/virtio/virtio_input.ko.zst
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
p: .asciz "/bin/kmod-check"
arg0: .asciz "kmod-check"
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
s=s.replace(needle,needle+"('/bin/kmod-check',Path('tests/musl/kmod-check').read_bytes(),0o100755),\n",1)
s=s.replace("('/lib/slotest.ko', Path('tests/kmod/slotest-strip.ko').read_bytes(), 0o100644),","('/lib/slotest.ko', Path('tests/kmod/slotest-strip.ko').read_bytes(), 0o100644),\n('/lib/virtio-rng.ko', Path('build/virtio-rng.ko').read_bytes(), 0o100644),\n('/lib/virtio-input.ko', Path('build/virtio-input.ko').read_bytes(), 0o100644),")
p.write_text(s)
print("injected")
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/kmod-build.log 2>&1 || { tail -n 20 /tmp/opencode/kmod-build.log; exit 1; }
run_one() {
  smp=$1; accel=$2
  echo "kmod: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/kmod-smp$smp-$accel.log
  rm -f "$SERLOG"
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout 400 ./tools/qemu-profile.sh B >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -q "KMOD_OK virtio_rng" "$SERLOG" || { echo "kmod test failed smp=$smp accel=$accel (qemu status $guest_status): virtio-rng"; tail -n 15 "$SERLOG"; exit 1; }
  grep -q "KMOD_OK virtio_input" "$SERLOG" || { echo "kmod test failed smp=$smp accel=$accel (qemu status $guest_status): virtio-input"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
  echo "kmod: PASS (unmodified distro virtio-rng.ko + virtio-input.ko load/unload)"
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL"
run_one 4 "$KVM_ACCEL"
run_one 1 tcg
