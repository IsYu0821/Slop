#!/bin/sh
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/opencode/slop-target}
MUSL=${MUSL_GCC:-/usr/bin/musl-gcc}
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-ext4s.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/ext4-sparse-test
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -o build/ext4-sparse-test tests/ext4-sparse-test.c
cp build/ext4-sparse-test tests/musl/ext4-sparse-test
SEED=/tmp/opencode/ext4s-seed
IMG=/tmp/opencode/ext4s.img
rm -rf "$SEED"
mkdir -p "$SEED/xdiag4"
printf 'unchanged\n' > "$SEED/xdiag4/keep.txt"
rm -f "$IMG"
mke2fs -t ext4 -b 4096 -N 256 -O extent,^64bit,^metadata_csum,^dir_index,^huge_file,^flex_bg,^uninit_bg -d "$SEED" -q "$IMG" 8192
cp "$IMG" build/ext4-sparse-test.img
dumpe2fs -h build/ext4-sparse-test.img 2>/dev/null | grep -E '^(Free blocks|Free inodes):' > /tmp/opencode/ext4s-before.txt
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
.section .rodata
p: .asciz "/bin/ext4-sparse-test"
arg0: .asciz "ext4-sparse-test"
hello_name: .asciz "/bin/hello"
.align 8
argv: .quad arg0, 0
envp: .quad 0
INNER_EOF
python3 - <<'PY'
from pathlib import Path
p=Path('tools/build-initramfs.py')
s=p.read_text()
needle="('/bin/hello-net',Path('tests/musl/hello-net').read_bytes(),0o100755),"
assert needle in s
entry="('/bin/ext4-sparse-test',Path('tests/musl/ext4-sparse-test').read_bytes(),0o100755),"
p.write_text(s.replace(needle,needle+entry,1))
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/ext4s-build.log 2>&1 || { tail -n 20 /tmp/opencode/ext4s-build.log; exit 1; }
OVMF_CODE=${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}
OVMF_VARS_TEMPLATE=${OVMF_VARS_TEMPLATE:-/usr/share/OVMF/OVMF_VARS_4M.fd}
cp "$OVMF_VARS_TEMPLATE" build/OVMF_VARS.fd
LOG=/tmp/opencode/ext4s-guest.log
set +e
timeout 120 qemu-system-x86_64 -machine q35,accel=tcg -cpu max -m 256M -smp 1 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file=build/OVMF_VARS.fd \
  -drive format=raw,file=fat:rw:build/efi \
  -drive file=build/ext4-sparse-test.img,format=raw,if=none,id=hd0 \
  -device virtio-blk-pci,drive=hd0 \
  -device virtio-net-pci,netdev=net0 -netdev user,id=net0 \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -serial file:"$LOG" -display none -no-reboot -no-shutdown >/dev/null 2>&1
status=$?
set -e
echo "qemu status $status"
[ "$status" -eq 33 ] || { echo "guest QEMU status $status (expected 33)"; exit 1; }
grep -a "ext4s:\|EXT4S_OK" "$LOG" || true
grep -q "EXT4S_OK" "$LOG" || { echo "guest sparse test failed"; tail -n 15 "$LOG"; exit 1; }
mkdir -p /tmp/opencode/ext4s-mnt
mount -o loop,ro build/ext4-sparse-test.img /tmp/opencode/ext4s-mnt
python3 - <<'PY'
import os
path='/tmp/opencode/ext4s-mnt/xdiag4/sparse.bin'
expected=bytearray(1048576)
expected[0:4]=b'HEAD'
expected[32768:32771]=b'GAP'
expected[65539:65542]=b'MID'
expected[1048572:1048576]=b'TAIL'
with open(path,'rb') as f:
    actual=f.read()
assert actual==expected, 'host sparse bytes differ'
st=os.stat(path)
assert st.st_size==1048576 and st.st_blocks==32 and st.st_nlink==1, st
assert open('/tmp/opencode/ext4s-mnt/xdiag4/keep.txt','rb').read()==b'unchanged\n'
PY
umount /tmp/opencode/ext4s-mnt
e2fsck -n -f build/ext4-sparse-test.img > "$BACKUP_DIR/e2fsck.log" 2>&1 || { cat "$BACKUP_DIR/e2fsck.log"; exit 1; }
cat "$BACKUP_DIR/e2fsck.log"
dumpe2fs -h build/ext4-sparse-test.img 2>/dev/null | grep -E '^(Free blocks|Free inodes):' > /tmp/opencode/ext4s-after.txt
python3 - <<'PY'
def counts(path):
    d={}
    for line in open(path):
        if line.startswith('Free blocks:'): d['b']=int(line.split(':')[1])
        if line.startswith('Free inodes:'): d['i']=int(line.split(':')[1])
    return d
before=counts('/tmp/opencode/ext4s-before.txt')
after=counts('/tmp/opencode/ext4s-after.txt')
assert before['b']-after['b']==4, (before,after)
assert before['i']-after['i']==1, (before,after)
print('sparse allocation exact: blocks=4 inodes=1')
PY
echo "ext4-sparse: PASS (holes, out-of-order extents, shrink/regrow, host bytes, e2fsck clean)"
