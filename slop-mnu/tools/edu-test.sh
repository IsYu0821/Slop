#!/bin/sh
# Unmodified-kbuild EDU PCI driver vertical in-guest (profile A QEMU edu
# device 1234:11e8): finit_module load runs probe (MMIO IDENT, DMA matrix,
# INTx IRQ), delete_module runs remove. Load rc==0 IS the vertical pass.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/tmp/opencode/musl-install/bin/musl-gcc}
test -x "$MUSL" || MUSL=/usr/bin/musl-gcc
test -x "$MUSL" || { echo "musl-gcc not found"; exit 1; }
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-edu.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/edutest
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -Wall -o build/edutest tests/kmod/edutest.c
cp build/edutest tests/musl/edutest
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
p: .asciz "/bin/edutest"
arg0: .asciz "edutest"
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
s=s.replace(needle,needle+"('/bin/edutest',Path('tests/musl/edutest').read_bytes(),0o100755),\n",1)
needle2="('/lib/slotest.ko', Path('tests/kmod/slotest-strip.ko').read_bytes(), 0o100644),"
assert needle2 in s
s=s.replace(needle2,needle2+"('/lib/edu.ko', Path('tests/kmod/edu-strip.ko').read_bytes(), 0o100644),\n",1)
p.write_text(s)
print("injected")
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/edu-build.log 2>&1 || { tail -n 20 /tmp/opencode/edu-build.log; exit 1; }
run_one() {
  smp=$1; accel=$2
  echo "edu: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/edu-smp$smp-$accel.log
  rm -f "$SERLOG"
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout 400 ./tools/qemu-profile.sh A >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -q "EDUTEST_OK 100x reload" "$SERLOG" || { echo "edu test failed smp=$smp accel=$accel (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
  echo "edu: PASS (kbuild PCI driver probe/MMIO/DMA/IRQ/remove/unload)"
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL"
run_one 4 "$KVM_ACCEL"
run_one 1 tcg
