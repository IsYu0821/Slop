#!/bin/sh
# Frame-refcount / high-RAM regression: parent owns a memfd MAP_SHARED
# mapping + stack/heap canaries, forks a child that writes the inherited
# shared mapping and churns own anon memory, then exits; parent verifies
# stack, heap, shared visibility, waitpid, and clean munmap/close. Over
# 1000 iterations this crosses the 256 MiB physical boundary, which
# exposed frames >= 256 MiB being freed while still mapped (MAX_FRAMES
# under-provisioned) in the 512 MiB guest. Fails pre-fix at ~800.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/tmp/opencode/musl-install/bin/musl-gcc}
test -x "$MUSL" || MUSL=/usr/bin/musl-gcc
test -x "$MUSL" || { echo "musl-gcc not found"; exit 1; }
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-share.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/share-check
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -Wall -o build/share-check tests/share-check.c
cp build/share-check tests/musl/share-check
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
p: .asciz "/bin/share-check"
arg0: .asciz "share-check"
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
s=s.replace(needle,needle+"('/bin/share-check',Path('tests/musl/share-check').read_bytes(),0o100755),\n",1)
p.write_text(s)
print("injected")
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/share-test-build.log 2>&1 || { tail -n 20 /tmp/opencode/share-test-build.log; exit 1; }
run_one() {
  smp=$1; accel=$2
  echo "share: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/share-smp$smp-$accel.log
  rm -f "$SERLOG"
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout 400 ./tools/qemu-profile.sh B >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -a "share:\|SHARE_OK" "$SERLOG" | tail -4 || true
  grep -q "SHARE_OK" "$SERLOG" || { echo "share test failed smp=$smp accel=$accel (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL"
run_one 4 "$KVM_ACCEL"
run_one 1 tcg
echo "share: PASS (inherited MAP_SHARED memfd + fork, 1000x across 256MiB boundary)"
