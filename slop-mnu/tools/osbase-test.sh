#!/bin/sh
# OS base track: memfd/shared-mmap, SCM_RIGHTS/CLOEXEC/PEERCRED,
# epoll/eventfd/timerfd, monotonic clock, threads, fd reuse, evdev.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/usr/bin/musl-gcc}
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-osbase.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/osbase-check
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -o build/osbase-check tests/osbase-check.c
cp build/osbase-check tests/musl/osbase-check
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
p: .asciz "/bin/osbase-check"
arg0: .asciz "osbase-check"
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
s=s.replace(needle,needle+"('/bin/osbase-check',Path('tests/musl/osbase-check').read_bytes(),0o100755),",1)
p.write_text(s)
print("injected")
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/osbase-build.log 2>&1 || { tail -n 20 /tmp/opencode/osbase-build.log; exit 1; }
for smp in ${OSBASE_SMP:-1 4}; do
  echo "osbase: SMP=$smp"
  SERLOG=/tmp/opencode/osbase-smp$smp.log
  rm -f "$SERLOG"
  if SMP=$smp SERIAL_LOG="$SERLOG" timeout 300 ./tools/qemu-profile.sh B >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -a "osbase:\|OSBASE_OK" "$SERLOG" | head -8 || true
  grep -q "OSBASE_OK" "$SERLOG" || { echo "osbase test failed smp=$smp (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp"; exit 1; }
done
echo "osbase: PASS (memfd/shm, scm-rights/cloexec/peercred, epoll/eventfd/timerfd, threads, fd reuse, evdev)"
