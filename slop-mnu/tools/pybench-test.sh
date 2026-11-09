#!/bin/sh
# Guest Python microbenchmarks vs native Linux, using the unmodified
# tests/pybench.c probe: mounts the same pyoff.img (stdlib seed) used by
# python-official-test.sh as /mntpy and execve's the unmodified CPython
# with identical inline benchmarks. Compare with native Linux (same code
# snippet) from the host.
# Knobs: MEM (default 2048M), SMP (default 1), PROFILE (default A),
#        ACCEL (kvm|tcg), PYOFF_IMG (default /tmp/slopwork/pyoff.img).
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
PROFILE=${PROFILE:-A}
PYOFF_IMG=${PYOFF_IMG:-/tmp/slopwork/pyoff.img}
if [ ! -f "$PYOFF_IMG" ]; then
  echo "pyoff.img missing ($PYOFF_IMG); run ./tools/python-official-test.sh once first" >&2
  exit 1
fi
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-pybench.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cp build/ext2.img "$BACKUP_DIR/ext2.img"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  cp "$BACKUP_DIR/ext2.img" build/ext2.img
  rm -f tests/musl/pybench
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT
MUSL=${MUSL_GCC:-/usr/bin/musl-gcc}
gcc -DPYBENCH_NATIVE -O1 -o build/pybench-native tests/pybench.c
echo "native Linux pybench:"
./build/pybench-native
"$MUSL" -static -O1 -o build/pybench tests/pybench.c
cp build/pybench tests/musl/pybench
PYBIN=${PYBIN:-/usr/bin/python3.12}
mkdir -p tests/glibc/lib64 tests/glibc/lib-x86_64
cp -L "$PYBIN" tests/glibc/python3.12
cp -L /lib64/ld-linux-x86-64.so.2 tests/glibc/lib64/ld-linux-x86-64.so.2
cp /lib/x86_64-linux-gnu/libc.so.6 tests/glibc/lib-x86_64/libc.so.6
cp -L /lib/x86_64-linux-gnu/libm.so.6 tests/glibc/libm.so.6 2>/dev/null || true
cp -L /lib/x86_64-linux-gnu/libz.so.1 tests/glibc/libz.so.1 2>/dev/null || true
cp -L /lib/x86_64-linux-gnu/libexpat.so.1 tests/glibc/libexpat.so.1 2>/dev/null || true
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
p: .asciz "/bin/pybench"
arg0: .asciz "pybench"
.align 8
argv: .quad arg0, 0
envp: .quad 0
# /bin/hello
INNER_EOF
cp "$PYOFF_IMG" build/ext2.img
python3 - <<'PY'
from pathlib import Path
p=Path('tools/build-initramfs.py')
s=p.read_text()
needle="('/bin/hello-net',Path('tests/musl/hello-net').read_bytes(),0o100755),"
if needle not in s:
    raise SystemExit('could not locate hello-net initramfs entry')
add = ""
for entry in [
    "('/bin/pybench',Path('tests/musl/pybench').read_bytes(),0o100755),",
    "('/lib64/ld-linux-x86-64.so.2',Path('tests/glibc/lib64/ld-linux-x86-64.so.2').read_bytes(),0o755),",
    "('/lib/x86_64-linux-gnu/libc.so.6',Path('tests/glibc/lib-x86_64/libc.so.6').read_bytes(),0o755),",
    "('/lib/x86_64-linux-gnu/libm.so.6',Path('tests/glibc/libm.so.6').read_bytes(),0o755),",
    "('/lib/x86_64-linux-gnu/libz.so.1',Path('tests/glibc/libz.so.1').read_bytes(),0o755),",
    "('/lib/x86_64-linux-gnu/libexpat.so.1',Path('tests/glibc/libexpat.so.1').read_bytes(),0o755),",
]:
    if entry not in s:
        add += entry
s = s.replace(needle, needle + add, 1)
p.write_text(s)
PY
./tools/build-uefi.sh >/tmp/opencode/pybench-build.log 2>&1
SERLOG=build/pybench-serial.log
rm -f "$SERLOG"
if SERIAL_LOG="$SERLOG" MEM=${MEM:-2048M} SMP=${SMP:-1} timeout 600 ./tools/qemu-profile.sh "$PROFILE" >/dev/null 2>&1; then
  guest_status=0
else
  guest_status=$?
fi
echo "guest pybench:"
grep -a 'PYBENCH' "$SERLOG" | head -12 || true
if ! grep -aq 'PYBENCH child_done' "$SERLOG"; then
  echo "pybench guest run did not complete (qemu status $guest_status)"
  exit 1
fi
echo "pybench test: PASS (profile $PROFILE MEM=${MEM:-2048M} SMP=${SMP:-1})"
