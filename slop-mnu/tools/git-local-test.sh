#!/bin/sh
# Git local-operations test with unmodified host git.
# Exercises init/config/add/commit/status/diff/log/branch/checkout/merge,
# concurrent readers, failed-op cleanup (no stale locks), and close/reopen
# on a tmpfs workdir. Uses the host /usr/bin/git binary and host glibc
# libraries injected at their canonical paths (no Slop rebuild of git).
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
PROFILE=${PROFILE:-B}
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-git.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/git-runner tests/musl/git-bin
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM HUP
gcc -O1 -o tests/musl/git-runner tests/git-local.c
cp /usr/bin/git tests/musl/git-bin
# real host glibc files (unmodified bytes) at their canonical paths
mkdir -p tests/glibc/lib64 tests/glibc/lib-x86_64
cp -L /lib64/ld-linux-x86-64.so.2 tests/glibc/lib64/ld-linux-x86-64.so.2
cp /lib/x86_64-linux-gnu/libc.so.6 tests/glibc/lib-x86_64/libc.so.6
cp /lib/x86_64-linux-gnu/libz.so.1 tests/glibc/lib-x86_64/libz.so.1 2>/dev/null || true
cp /lib/x86_64-linux-gnu/libpcre2-8.so.0 tests/glibc/lib-x86_64/libpcre2-8.so.0 2>/dev/null || true
cat > tests/minimal-linux.S <<'INNER_EOF'
.global _start
.section .text
_start:
    mov $59,%rax
    lea p(%rip), %rdi
    lea argv(%rip), %rsi
    lea envp(%rip), %rdx
    syscall
1:  jmp 1b
# mov $59,%rax
.section .rodata
p: .asciz "/bin/git-runner"
arg0: .asciz "git-runner"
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
s=s.replace(needle,needle+"""('/bin/git-runner',Path('tests/musl/git-runner').read_bytes(),0o100755),
('/bin/git',Path('tests/musl/git-bin').read_bytes(),0o100755),
('/lib64/ld-linux-x86-64.so.2',Path('tests/glibc/lib64/ld-linux-x86-64.so.2').read_bytes(),0o755),
('/lib/x86_64-linux-gnu/libc.so.6',Path('tests/glibc/lib-x86_64/libc.so.6').read_bytes(),0o755),
('/lib/x86_64-linux-gnu/libz.so.1',Path('tests/glibc/lib-x86_64/libz.so.1').read_bytes(),0o755),
('/lib/x86_64-linux-gnu/libpcre2-8.so.0',Path('tests/glibc/lib-x86_64/libpcre2-8.so.0').read_bytes(),0o755),
""",1)
p.write_text(s)
print("injected")
PY
./tools/build-uefi.sh >/tmp/scratchpad/git-local-build.log 2>&1
SERLOG=build/git-local-serial.log
rm -f "$SERLOG"
if SERIAL_LOG="$SERLOG" timeout 300 ./tools/qemu-profile.sh "$PROFILE" >/dev/null 2>&1; then
  guest_status=0
else
  guest_status=$?
fi
grep -a "GITSTEP" "$SERLOG" | head -30 || true
if ! grep -q "GITDONE ok" "$SERLOG"; then
  echo "git local test failed (qemu status $guest_status)"
  exit 1
fi
echo "git local test: PASS (profile $PROFILE)"
