#!/bin/sh
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/opencode/slop-target}
MUSL=${MUSL_GCC:-/usr/bin/musl-gcc}
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-ext4l.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/ext4-large-test
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -o build/ext4-large-test tests/ext4-large-test.c
cp build/ext4-large-test tests/musl/ext4-large-test
SEED=/tmp/opencode/ext4l-seed
IMG=/tmp/opencode/ext4l.img
rm -rf "$SEED"
mkdir -p "$SEED/xdiag4"
printf 'unchanged\n' > "$SEED/xdiag4/keep.txt"
rm -f "$IMG"
mke2fs -t ext4 -b 4096 -N 256 -O extent,^64bit,^metadata_csum,^dir_index,^huge_file,^flex_bg,^uninit_bg -d "$SEED" -q "$IMG" 8192
cp "$IMG" build/ext4-large-test.img
dumpe2fs -h build/ext4-large-test.img 2>/dev/null | grep -E '^(Free blocks|Free inodes):' > /tmp/opencode/ext4l-before.txt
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
p: .asciz "/bin/ext4-large-test"
arg0: .asciz "ext4-large-test"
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
entry="('/bin/ext4-large-test',Path('tests/musl/ext4-large-test').read_bytes(),0o100755),"
p.write_text(s.replace(needle,needle+entry,1))
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/ext4l-build.log 2>&1 || { tail -n 20 /tmp/opencode/ext4l-build.log; exit 1; }
OVMF_CODE=${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}
OVMF_VARS_TEMPLATE=${OVMF_VARS_TEMPLATE:-/usr/share/OVMF/OVMF_VARS_4M.fd}
cp "$OVMF_VARS_TEMPLATE" build/OVMF_VARS.fd
LOG=/tmp/opencode/ext4l-guest.log
set +e
timeout 180 qemu-system-x86_64 -machine q35,accel=tcg -cpu max -m 256M -smp 1 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file=build/OVMF_VARS.fd \
  -drive format=raw,file=fat:rw:build/efi \
  -drive file=build/ext4-large-test.img,format=raw,if=none,id=hd0 \
  -device virtio-blk-pci,drive=hd0 \
  -device virtio-net-pci,netdev=net0 -netdev user,id=net0 \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -serial file:"$LOG" -display none -no-reboot -no-shutdown >/dev/null 2>&1
status=$?
set -e
echo "qemu status $status"
[ "$status" -eq 33 ] || { echo "guest QEMU status $status (expected 33)"; exit 1; }
grep -a "ext4l:\|EXT4L_OK" "$LOG" || true
grep -q "EXT4L_OK" "$LOG" || { echo "guest large test failed"; tail -n 15 "$LOG"; exit 1; }
mkdir -p /tmp/opencode/ext4l-mnt
mount -o loop,ro build/ext4-large-test.img /tmp/opencode/ext4l-mnt
python3 - <<'PY'
import os
root='/tmp/opencode/ext4l-mnt/xdiag4'
with open(root+'/large.bin','rb') as f:
    data=f.read()
assert len(data)==2097152
for block in range(512):
    expected=bytes((block*29+i*7)&0xff for i in range(4096))
    assert data[block*4096:(block+1)*4096]==expected, block
st=os.stat(root+'/large.bin')
assert st.st_size==2097152 and st.st_blocks==4096, st
path=root+'/huge-sparse.bin'
st=os.stat(path)
assert st.st_size==5368709120 and st.st_blocks==24, st
with open(path,'rb') as f:
    assert f.read(4)==b'HEAD'
    f.seek(2684354567)
    assert f.read(3)==b'MID'
    f.seek(4294967296)
    assert f.read(1)==b'\0'
    f.seek(5368709116)
    assert f.read(4)==b'TAIL'
assert open(root+'/keep.txt','rb').read()==b'unchanged\n'
PY
umount /tmp/opencode/ext4l-mnt
e2fsck -n -f build/ext4-large-test.img > "$BACKUP_DIR/e2fsck.log" 2>&1 || { cat "$BACKUP_DIR/e2fsck.log"; exit 1; }
cat "$BACKUP_DIR/e2fsck.log"
dumpe2fs -h build/ext4-large-test.img 2>/dev/null | grep -E '^(Free blocks|Free inodes):' > /tmp/opencode/ext4l-after.txt
python3 - <<'PY'
def counts(path):
    d={}
    for line in open(path):
        if line.startswith('Free blocks:'): d['b']=int(line.split(':')[1])
        if line.startswith('Free inodes:'): d['i']=int(line.split(':')[1])
    return d
before=counts('/tmp/opencode/ext4l-before.txt')
after=counts('/tmp/opencode/ext4l-after.txt')
assert before['b']-after['b']==515, (before,after)
assert before['i']-after['i']==2, (before,after)
print('large allocation exact: blocks=515 inodes=2')
PY
echo "ext4-large: PASS (2MiB allocated, 5GiB sparse, host bytes, e2fsck clean)"
