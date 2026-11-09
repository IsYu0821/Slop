#!/bin/sh
# Linux exit_group(2) smoke: a worker thread exits its process and the
# parent observes the exact status. Knobs: PROFILE, ACCEL, SMP, MEM.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
PROFILE=${PROFILE:-A}
MUSL=${MUSL_GCC:-/usr/bin/musl-gcc}
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-exit-group.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/exit-group
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT
"$MUSL" -static -O1 -pthread -o build/exit-group tests/exit-group.c
cp build/exit-group tests/musl/exit-group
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
p: .asciz "/bin/exit-group"
arg0: .asciz "exit-group"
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
if needle not in s:
    raise SystemExit('could not locate hello-net initramfs entry')
s=s.replace(needle,needle+"('/bin/exit-group',Path('tests/musl/exit-group').read_bytes(),0o100755),",1)
p.write_text(s)
PY
./tools/build-uefi.sh >/tmp/opencode/exit-group-build.log 2>&1
SERLOG=build/exit-group-serial.log
rm -f "$SERLOG"
if SERIAL_LOG="$SERLOG" timeout 180 ./tools/qemu-profile.sh "$PROFILE" >/dev/null 2>&1; then
  guest_status=0
else
  guest_status=$?
fi
if ! grep -aq 'EXIT_GROUP_OK' "$SERLOG"; then
  echo "exit_group test failed (QEMU status $guest_status)"
  exit 1
fi
if [ "$guest_status" -ne 33 ]; then
  echo "guest QEMU status $guest_status (expected 33)"
  exit 1
fi
echo "exit_group test: PASS (profile $PROFILE)"
