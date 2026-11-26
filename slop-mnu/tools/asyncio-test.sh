#!/bin/sh
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/opencode/slop-target}
SCRATCH=${SCRATCH:-/tmp/opencode}
PROFILE=${PROFILE:-A}
TAG=${TAG:-asyncio}
TIMEOUT=${TIMEOUT:-240}
REPEATS=${REPEATS:-1}
SEED=$SCRATCH/asyncio-seed
IMG=$SCRATCH/asyncio.img
WORK=$(mktemp -d "${TMPDIR:-/tmp}/slop-asyncio.XXXXXX")
cp tests/minimal-linux.S "$WORK/minimal-linux.S.orig"
cp tools/build-initramfs.py "$WORK/build-initramfs.py.orig"
cleanup() {
  cp "$WORK/minimal-linux.S.orig" tests/minimal-linux.S
  cp "$WORK/build-initramfs.py.orig" tools/build-initramfs.py
  rm -f tests/musl/pyrun-dbg tests/pyrun-dbg.c
  rm -rf "$WORK"
}
trap cleanup EXIT INT TERM
rm -rf "$SEED"
mkdir -p "$SEED/usr/bin" "$SEED/usr/lib/python3.12"
cp -L /usr/bin/python3.12 "$SEED/usr/bin/python3"
(cd /usr/lib/python3.12 && find . -type f) | while read -r file; do
  mkdir -p "$SEED/usr/lib/python3.12/$(dirname "$file")"
  cp -p "/usr/lib/python3.12/$file" "$SEED/usr/lib/python3.12/$file"
done
cp tests/asyncio.py "$SEED/mini.py"
printf '%s\n' "$REPEATS" > "$SEED/repeats.txt"
mkdir -p build tests/glibc/lib64 tests/glibc/lib-x86_64
cp -L /usr/bin/python3.12 tests/glibc/python3.12
cp -L /lib64/ld-linux-x86-64.so.2 tests/glibc/lib64/
for lib in libc.so.6 libm.so.6 libz.so.1 libexpat.so.1; do
  cp -L "/lib/x86_64-linux-gnu/$lib" tests/glibc/lib-x86_64/ 2>/dev/null || cp -L "/lib/x86_64-linux-gnu/$lib" tests/glibc/ 2>/dev/null || true
done
cat > tests/pyrun-dbg.c <<'RUNC'
#include <stdio.h>
#include <unistd.h>
#include <sys/mount.h>
#include <sys/stat.h>
int main(void){
  mkdir("/mntpy",0755);
  if(mount("vda","/mntpy","ext4",0,NULL)!=0){
    if(mount("vda","/mntpy","ext2",0,NULL)!=0){printf("pyrun-dbg: mount failed\n");return 1;}
  }
  if(chdir("/mntpy")!=0){printf("pyrun-dbg: chdir failed\n");return 1;}
  char *argv[]={"/mntpy/usr/bin/python3","-u","/mntpy/mini.py",0};
  char *envp[]={"PYTHONDONTWRITEBYTECODE=1",0};
  execve("/mntpy/usr/bin/python3",argv,envp);
  printf("pyrun-dbg: exec failed\n");
  return 1;
}
RUNC
MUSL_GCC=${MUSL_GCC:-/usr/bin/musl-gcc}
"$MUSL_GCC" -static -O1 -o build/pyrun-dbg tests/pyrun-dbg.c
cp build/pyrun-dbg tests/musl/pyrun-dbg
python3 - <<'PY'
from pathlib import Path
p=Path('tools/build-initramfs.py')
s=p.read_text()
needle="('/bin/hello-net',Path('tests/musl/hello-net').read_bytes(),0o100755),"
entries={
 "'/bin/pyrun-dbg'": "('/bin/pyrun-dbg',Path('tests/musl/pyrun-dbg').read_bytes(),0o100755),",
 "'/bin/python3'": "('/bin/python3',Path('tests/glibc/python3.12').read_bytes(),0o100755),",
 "'/lib64/ld-linux-x86-64.so.2'": "('/lib64/ld-linux-x86-64.so.2',Path('tests/glibc/lib64/ld-linux-x86-64.so.2').read_bytes(),0o755),",
 "'/lib/x86_64-linux-gnu/libc.so.6'": "('/lib/x86_64-linux-gnu/libc.so.6',Path('tests/glibc/lib-x86_64/libc.so.6').read_bytes(),0o755),",
 "'/lib/x86_64-linux-gnu/libm.so.6'": "('/lib/x86_64-linux-gnu/libm.so.6',Path('tests/glibc/lib-x86_64/libm.so.6').read_bytes(),0o755),",
 "'/lib/x86_64-linux-gnu/libz.so.1'": "('/lib/x86_64-linux-gnu/libz.so.1',Path('tests/glibc/lib-x86_64/libz.so.1').read_bytes(),0o755),",
 "'/lib/x86_64-linux-gnu/libexpat.so.1'": "('/lib/x86_64-linux-gnu/libexpat.so.1',Path('tests/glibc/lib-x86_64/libexpat.so.1').read_bytes(),0o755),",
}
add="".join(value for key,value in entries.items() if key not in s)
s=s.replace(needle,needle+add,1)
p.write_text(s)
PY
cat > tests/minimal-linux.S <<'INNER_EOF'
.global _start
.section .text
_start:
    mov $59,%rax
    lea p(%rip),%rdi
    lea argv(%rip),%rsi
    lea envp(%rip),%rdx
    syscall
1:  jmp 1b
.section .rodata
p: .asciz "/bin/pyrun-dbg"
arg0: .asciz "pyrun-dbg"
hello_name: .asciz "/bin/hello"
.align 8
argv: .quad arg0,0
envp: .quad 0
INNER_EOF
mkdir -p /tmp/scratchpad
./tools/build-uefi.sh >/tmp/scratchpad/asyncio-build.log 2>&1
rm -f "$IMG"
mke2fs -t ext4 -b 4096 -N 16384 -O extent,^64bit,^metadata_csum,^dir_index,^huge_file,^flex_bg,^uninit_bg -d "$SEED" -q "$IMG" 131072
cp "$IMG" build/ext2.img
SERLOG=build/asyncio-serial.log
rm -f "$SERLOG"
set +e
SERIAL_LOG="$SERLOG" timeout "$TIMEOUT" ./tools/qemu-profile.sh "$PROFILE" >/dev/null 2>&1
status=$?
set -e
grep -a "ASYNCIO" "$SERLOG" | head -20 || true
if ! grep -q "ASYNCIO done ok" "$SERLOG"; then
  echo "asyncio test failed (qemu status $status)"
  exit 1
fi
if [ "$status" -ne 33 ]; then
  echo "guest QEMU status $status (expected 33)"
  exit 1
fi
echo "asyncio test: PASS (profile $PROFILE smp=${SMP:-1} accel=${ACCEL:-auto} repeats=$REPEATS)"
