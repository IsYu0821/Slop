#!/bin/sh
# TLS loopback test (Track 3): unmodified host CPython + OpenSSL libs,
# self-signed CA/server cert generated on the host, server+client in
# one guest Python process over 127.0.0.1. No external network.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
export CARGO_TARGET_DIR=${SCRATCH:-/tmp/opencode}/slop-target
SCRATCH=${SCRATCH:-/tmp/opencode}
PROFILE=${PROFILE:-A}
TAG=${TAG:-tls-loopback}
TIMEOUT=${TIMEOUT:-180}
SEED=$SCRATCH/pyoff-seed
IMG=$SCRATCH/pyoff.img
WORK=$(mktemp -d "${TMPDIR:-/tmp}/slop-tls.XXXXXX")
cp tests/minimal-linux.S "$WORK/minimal-linux.S.orig"
cp tools/build-initramfs.py "$WORK/build-initramfs.py.orig"
cleanup() {
  cp "$WORK/minimal-linux.S.orig" tests/minimal-linux.S
  cp "$WORK/build-initramfs.py.orig" tools/build-initramfs.py
  rm -f tests/musl/pyrun-dbg tests/pyrun-dbg.c
  rm -rf "$WORK"
}
trap cleanup EXIT INT TERM
# fresh test CA/server cert (short-lived, loopback only)
TLSERVDIR="$WORK/tlsgen"
mkdir -p "$TLSERVDIR"
openssl req -x509 -newkey rsa:2048 -keyout "$TLSERVDIR/ca-key.pem" -out "$TLSERVDIR/ca-cert.pem" -days 30 -nodes -subj "/CN=SlopTestCA" >/dev/null 2>&1
openssl req -newkey rsa:2048 -keyout "$TLSERVDIR/srv-key.pem" -out "$TLSERVDIR/srv-req.pem" -nodes -subj "/CN=localhost" >/dev/null 2>&1
printf "subjectAltName=DNS:localhost,IP:127.0.0.1\n" > "$TLSERVDIR/san.ext"
openssl x509 -req -in "$TLSERVDIR/srv-req.pem" -CA "$TLSERVDIR/ca-cert.pem" -CAkey "$TLSERVDIR/ca-key.pem" -CAcreateserial -out "$TLSERVDIR/srv-cert.pem" -days 30 -extfile "$TLSERVDIR/san.ext" >/dev/null 2>&1
rm -rf "$SEED"
mkdir -p "$SEED/usr/bin" "$SEED/usr/lib/python3.12/test" "$SEED/tls"
cp -L /usr/bin/python3.12 "$SEED/usr/bin/python3"
(cd /usr/lib/python3.12 && find . -type f) | while read -r f; do
  mkdir -p "$SEED/usr/lib/python3.12/$(dirname "$f")"
  cp -p "/usr/lib/python3.12/$f" "$SEED/usr/lib/python3.12/$f"
done
cp tests/tls-loopback.py "$SEED/mini.py"
cp "$TLSERVDIR/ca-cert.pem" "$TLSERVDIR/srv-cert.pem" "$TLSERVDIR/srv-key.pem" "$SEED/tls/"
mkdir -p build tests/glibc/lib64 tests/glibc/lib-x86_64
cp -L /usr/bin/python3.12 tests/glibc/python3.12
cp -L /lib64/ld-linux-x86-64.so.2 tests/glibc/lib64/
for lib in libc.so.6 libm.so.6 libz.so.1 libexpat.so.1 libssl.so.3 libcrypto.so.3; do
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
python3 - <<PY
from pathlib import Path
p=Path('tools/build-initramfs.py')
s=p.read_text()
needle="('/bin/hello-net',Path('tests/musl/hello-net').read_bytes(),0o100755),"
entries={
 "'/bin/pyrun-dbg'": "('/bin/pyrun-dbg',Path('tests/musl/pyrun-dbg').read_bytes(),0o100755),",
 "'/bin/python3'": "('/bin/python3',Path('tests/glibc/python3.12').read_bytes(),0o100755),",
 "'/lib64/ld-linux-x86-64.so.2'": "('/lib64/ld-linux-x86-64.so.2',Path('tests/glibc/lib64/ld-linux-x86-64.so.2').read_bytes(),0o755),",
 "'/lib/x86_64-linux-gnu/libc.so.6'": "('/lib/x86_64-linux-gnu/libc.so.6',Path('tests/glibc/lib-x86_64/libc.so.6').read_bytes(),0o755),",
 "'/lib/x86_64-linux-gnu/libm.so.6'": "('/lib/x86_64-linux-gnu/libm.so.6',Path('tests/glibc/libm.so.6').read_bytes(),0o755),",
 "'/lib/x86_64-linux-gnu/libz.so.1'": "('/lib/x86_64-linux-gnu/libz.so.1',Path('tests/glibc/libz.so.1').read_bytes(),0o755),",
 "'/lib/x86_64-linux-gnu/libexpat.so.1'": "('/lib/x86_64-linux-gnu/libexpat.so.1',Path('tests/glibc/libexpat.so.1').read_bytes(),0o755),",
 "'/lib/x86_64-linux-gnu/libssl.so.3'": "('/lib/x86_64-linux-gnu/libssl.so.3',Path('tests/glibc/lib-x86_64/libssl.so.3').read_bytes(),0o755),",
 "'/lib/x86_64-linux-gnu/libcrypto.so.3'": "('/lib/x86_64-linux-gnu/libcrypto.so.3',Path('tests/glibc/lib-x86_64/libcrypto.so.3').read_bytes(),0o755),",
}
add="".join(v for k,v in entries.items() if k not in s)
s=s.replace(needle,needle+add,1)
p.write_text(s)
print("injected")
PY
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
p: .asciz "/bin/pyrun-dbg"
arg0: .asciz "pyrun-dbg"
envp: .quad 0
argv: .quad arg0, 0
# /bin/hello
INNER_EOF
./tools/build-uefi.sh >/tmp/scratchpad/tls-build.log 2>&1 || { echo "uefi build failed"; exit 1; }
cp /usr/share/OVMF/OVMF_VARS_4M.fd build/OVMF_VARS.fd
mke2fs -t ext4 -b 4096 -O extent,^64bit,^metadata_csum,^dir_index,^huge_file,^flex_bg,^uninit_bg -d "$SEED" -q "$IMG" 524288
cp "$IMG" build/ext2.img
SERLOG=build/tls-loopback-serial.log
rm -f "$SERLOG"
echo "running guest (TIMEOUT=$TIMEOUT)..."
if SERIAL_LOG="$SERLOG" timeout "$TIMEOUT" ./tools/qemu-profile.sh "$PROFILE" >/dev/null 2>&1; then
  guest_status=0
else
  guest_status=$?
fi
grep -a "TLSSTEP" "$SERLOG" | head -20 || true
if ! grep -q "TLS done ok" "$SERLOG"; then
  echo "tls loopback test failed (qemu status $guest_status)"
  exit 1
fi
echo "tls loopback test: PASS (profile $PROFILE)"
