#!/bin/sh
# Slop ivshmem vertical (QEMU Inter-VM shared memory, plain).
# In-kernel ivshmem driver matches PCI 1af4:1110, maps the shared-memory
# BAR, exposes /dev/ivshmem0 (major 60, byte-offset read/write).
# Guest test (tests/ivshmem-check.c, musl-static): loopback at off 0,
# host->guest at off 4096 (host pre-writes backing file before boot),
# guest->host at off 8192 (harness verifies backing file after exit).
# TCG only: host KVM cannot register shared file-memory slots
# (kvm_set_user_memory_region abort), so KVM is out of scope here.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/tmp/opencode/musl-install/bin/musl-gcc}
test -x "$MUSL" || MUSL=/usr/bin/musl-gcc
test -x "$MUSL" || { echo "musl-gcc not found"; exit 1; }
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-ivshmem.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/ivshmem-check
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -Wall -o build/ivshmem-check tests/ivshmem-check.c
cp build/ivshmem-check tests/musl/ivshmem-check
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
p: .asciz "/bin/ivshmem-check"
arg0: .asciz "ivshmem-check"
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
s=s.replace(needle,needle+"('/bin/ivshmem-check',Path('tests/musl/ivshmem-check').read_bytes(),0o100755),\n",1)
p.write_text(s)
print("injected")
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/ivshmem-build.log 2>&1 || { tail -n 20 /tmp/opencode/ivshmem-build.log; exit 1; }
run_one() {
  smp=$1; accel=$2
  echo "ivshmem: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/ivshmem-smp$smp-$accel.log
  rm -f "$SERLOG"
  MEMFILE=/tmp/opencode/ivshmem-mem-smp$smp.bin
  rm -f "$MEMFILE"
  # 1M shared file; host pre-writes host->guest pattern at off 4096.
  python3 - "$MEMFILE" <<'PYEOF'
import sys
p=sys.argv[1]
with open(p,'wb') as f:
    f.write(b'\0'*1048576)
    f.seek(4096)
    f.write(bytes(((0x22*31+i*7)&0xff) for i in range(1024)))
PYEOF
  if SMP=$smp ACCEL=$accel SERIAL_LOG="$SERLOG" timeout 300 ./tools/qemu-profile.sh B -object memory-backend-file,id=ivshmem0,share=on,size=1M,mem-path="$MEMFILE" -device ivshmem-plain,memdev=ivshmem0 >/dev/null 2>&1; then
    guest_status=0
  else
    guest_status=$?
  fi
  grep -q "IVSHMEM_OK" "$SERLOG" || { echo "ivshmem test failed smp=$smp accel=$accel (qemu status $guest_status)"; tail -n 15 "$SERLOG"; exit 1; }
  # Guest->host: verify file at off 8192 matches seed 0x33 pattern.
  python3 - "$MEMFILE" <<'PYEOF'
import sys
p=sys.argv[1]
with open(p,'rb') as f:
    f.seek(8192)
    got=f.read(1024)
exp=bytes(((0x33*31+i*7)&0xff) for i in range(1024))
if got!=exp:
    print("ivshmem FAIL guest->host mismatch"); sys.exit(1)
print("ivshmem guest->host verified")
PYEOF
  [ "$guest_status" -eq 33 ] || { echo "guest QEMU status $guest_status (expected 33) smp=$smp accel=$accel"; exit 1; }
  echo "ivshmem: PASS (BAR map + loopback + host<->guest sharing)"
}
run_one 1 tcg
run_one 4 tcg
