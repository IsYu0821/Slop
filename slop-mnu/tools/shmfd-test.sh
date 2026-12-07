#!/bin/sh
# SHM/fd lifetime vertical (no libwayland): AF_UNIX + SCM_RIGHTS + memfd +
# MAP_SHARED mmap across fork, sender-first exit, fd close-then-access,
# fork-shared visibility, queued-fd abandon, 1000x reconnect plus 600x
# memfd lifecycle + 600x abandon (inode-exhaustion scale), no leaks.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/tmp/opencode/musl-install/bin/musl-gcc}
test -x "$MUSL" || MUSL=/usr/bin/musl-gcc
test -x "$MUSL" || { echo "musl-gcc not found"; exit 1; }
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-shmfd.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/shmfd-check
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -Wall -o build/shmfd-check tests/shmfd-check.c
cp build/shmfd-check tests/musl/shmfd-check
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
p: .asciz "/bin/shmfd-check"
arg0: .asciz "shmfd-check"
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
s=s.replace(needle,needle+"""('/bin/shmfd-check',Path('tests/musl/shmfd-check').read_bytes(),0o100755),
""",1)
p.write_text(s)
print("injected")
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/shmfd-build.log 2>&1 || { tail -n 20 /tmp/opencode/shmfd-build.log; exit 1; }
run_one() {
  smp=$1; accel=$2
  echo "shmfd: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/shmfd-smp$smp-$accel.log
  rm -f "$SERLOG"
  timeout_s=400
  if [ "$accel" = tcg ]; then timeout_s=1500; fi
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout $timeout_s ./tools/qemu-profile.sh B >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -a "shmfd:\|SHMFD_OK" "$SERLOG" | head -12 || true
  grep -q "SHMFD_OK" "$SERLOG" || { echo "shmfd test failed smp=$smp accel=$accel (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL"
run_one 4 "$KVM_ACCEL"
run_one 1 tcg
echo "shmfd: PASS (AF_UNIX + SCM_RIGHTS + memfd + mmap, 1000x reconnect + 600x lifecycle/abandon, no leaks)"
