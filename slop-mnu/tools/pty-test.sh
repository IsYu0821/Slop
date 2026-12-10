#!/bin/sh
# PTY vertical: unmodified-kernel UAPI driven from userspace.
# Guest orchestrator (tests/pty-check.c, musl-static) exercises
# /dev/ptmx + /dev/pts/N: pair alloc, lock handshake, termios,
# canonical editing/echo, ISIG, job control (fg pgrp, SIGTTIN/
# SIGTTOU, winsize+SIGWINCH), TIOCSTI, FIONREAD, raw VMIN/VTIME,
# poll, /dev/tty routing, hangup semantics and pair-slot reuse.
# Then a small shell (/bin/psh) runs on a fresh PTY with a spinner
# child killed by Ctrl-C.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/usr/bin/musl-gcc}
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-pty.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/pty-check tests/musl/psh tests/musl/spin
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -Wall -D_DEFAULT_SOURCE -o build/pty-check tests/pty-check.c
"$MUSL" -static -O1 -Wall -o build/psh tests/psh.c
"$MUSL" -static -O1 -Wall -o build/spin tests/spin.c
cp build/pty-check tests/musl/pty-check
cp build/psh tests/musl/psh
cp build/spin tests/musl/spin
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
p: .asciz "/bin/pty-check"
arg0: .asciz "pty-check"
.align 8
argv: .quad arg0, 0
envp: .quad 0
# /bin/hello
INNER_EOF
python3 - <<'PY'
from pathlib import Path
p = Path('tools/build-initramfs.py')
s = p.read_text()
needle = "('/bin/hello-net',Path('tests/musl/hello-net').read_bytes(),0o100755),"
assert needle in s
s = s.replace(needle, needle + "('/bin/pty-check',Path('tests/musl/pty-check').read_bytes(),0o100755),"
              + "('/bin/psh',Path('tests/musl/psh').read_bytes(),0o100755),"
              + "('/bin/spin',Path('tests/musl/spin').read_bytes(),0o100755),", 1)
p.write_text(s)
print("injected")
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/pty-build.log 2>&1 || { tail -n 20 /tmp/opencode/pty-build.log; exit 1; }
run_one() {
  smp=$1; accel=$2
  echo "pty: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/pty-smp$smp-$accel.log
  rm -f "$SERLOG"
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout 300 ./tools/qemu-profile.sh B >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -a "PTY_OK\|SHELL_OK\|FAIL" "$SERLOG" | head -20 || true
  grep -q "PTY_OK" "$SERLOG" || { echo "pty test failed smp=$smp accel=$accel (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  grep -q "SHELL_OK" "$SERLOG" || { echo "shell smoke failed smp=$smp accel=$accel"; tail -n 15 "$SERLOG"; exit 1; }
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
  echo "pty: PASS (termios/line discipline/job control + shell smoke)"
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL"
run_one 4 "$KVM_ACCEL"
run_one 1 tcg
echo "pty: PASS (PTY subsystem vertical green)"
