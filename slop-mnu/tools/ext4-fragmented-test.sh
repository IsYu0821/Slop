#!/bin/sh
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/opencode/slop-target}
MUSL=${MUSL_GCC:-/usr/bin/musl-gcc}
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-ext4f.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  umount /tmp/opencode/ext4f-mnt 2>/dev/null || true
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/ext4-fragmented-test
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT INT TERM
"$MUSL" -static -O1 -o build/ext4-fragmented-test tests/ext4-fragmented-test.c
cp build/ext4-fragmented-test tests/musl/ext4-fragmented-test
SEED=/tmp/opencode/ext4f-seed
IMG=/tmp/opencode/ext4f.img
rm -rf "$SEED"
mkdir -p "$SEED/xdiag4"
printf 'unchanged\n' > "$SEED/xdiag4/keep.txt"
printf 'boundary\n' > "$SEED/xdiag4/xattr.bin"
python3 - "$SEED/xdiag4/xattr.bin" <<'PY'
import os,sys
os.setxattr(sys.argv[1],'user.boundary',b'x'*512)
PY
rm -f "$IMG"
mke2fs -t ext4 -b 4096 -N 256 -O extent,^64bit,^metadata_csum,^dir_index,^huge_file,^flex_bg,^uninit_bg -d "$SEED" -q "$IMG" 8192
cp "$IMG" build/ext4-fragmented-test.img
dumpe2fs -h build/ext4-fragmented-test.img 2>/dev/null | grep -E '^(Free blocks|Free inodes):' > /tmp/opencode/ext4f-before.txt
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
p: .asciz "/bin/ext4-fragmented-test"
arg0: .asciz "ext4-fragmented-test"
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
entry="('/bin/ext4-fragmented-test',Path('tests/musl/ext4-fragmented-test').read_bytes(),0o100755),"
p.write_text(s.replace(needle,needle+entry,1))
PY
PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/ext4f-build.log 2>&1 || { tail -n 20 /tmp/opencode/ext4f-build.log; exit 1; }
OVMF_CODE=${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}
OVMF_VARS_TEMPLATE=${OVMF_VARS_TEMPLATE:-/usr/share/OVMF/OVMF_VARS_4M.fd}
cp "$OVMF_VARS_TEMPLATE" build/OVMF_VARS.fd
LOG=/tmp/opencode/ext4f-guest.log
run_guest() {
  image=$1
  log=$2
  cp "$OVMF_VARS_TEMPLATE" build/OVMF_VARS.fd
  timeout 1200 qemu-system-x86_64 -machine q35,accel=tcg -cpu max -m 256M -smp 1 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file=build/OVMF_VARS.fd \
  -drive format=raw,file=fat:rw:build/efi \
  -drive file="$image",format=raw,if=none,id=hd0 \
  -device virtio-blk-pci,drive=hd0 \
  -device virtio-net-pci,netdev=net0 -netdev user,id=net0 \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -serial file:"$log" -display none -no-reboot -no-shutdown >/dev/null 2>&1
}
set +e
run_guest build/ext4-fragmented-test.img "$LOG"
status=$?
set -e
echo "qemu status $status"
[ "$status" -eq 33 ] || { echo "guest QEMU status $status (expected 33)"; exit 1; }
grep -a "ext4f:\|EXT4F_OK" "$LOG" || true
grep -q "EXT4F_OK" "$LOG" || { echo "guest fragmented test failed"; tail -n 15 "$LOG"; exit 1; }
mkdir -p /tmp/opencode/ext4f-mnt
mount -o loop,ro build/ext4-fragmented-test.img /tmp/opencode/ext4f-mnt
python3 - <<'PY'
import os
root='/tmp/opencode/ext4f-mnt/xdiag4'
path=root+'/fragmented.bin'
st=os.stat(path)
assert st.st_size==20480 and st.st_blocks==24, st
with open(path,'rb') as f:
    data=f.read()
expected=bytearray(20480)
for block in range(0,5,2):
    expected[block*4096]=(block*13+7)&0xff
assert data==expected
keep=root+'/depth1-keep.bin'
st=os.stat(keep)
assert st.st_size==45056 and st.st_blocks==56, st
expected=bytearray(45056)
for block in range(0,11,2):
    expected[block*4096]=(block*19+11)&0xff
with open(keep,'rb') as f:
    assert f.read()==expected
assert open(root+'/xattr.bin','rb').read()==b'boundary\n'
assert open(root+'/keep.txt','rb').read()==b'unchanged\n'
PY
umount /tmp/opencode/ext4f-mnt
e2fsck -n -f build/ext4-fragmented-test.img > "$BACKUP_DIR/e2fsck.log" 2>&1 || { cat "$BACKUP_DIR/e2fsck.log"; exit 1; }
cat "$BACKUP_DIR/e2fsck.log"
dumpe2fs -h build/ext4-fragmented-test.img 2>/dev/null | grep -E '^(Free blocks|Free inodes):' > /tmp/opencode/ext4f-after.txt
python3 - <<'PY'
def counts(path):
    d={}
    for line in open(path):
        if line.startswith('Free blocks:'): d['b']=int(line.split(':')[1])
        if line.startswith('Free inodes:'): d['i']=int(line.split(':')[1])
    return d
before=counts('/tmp/opencode/ext4f-before.txt')
after=counts('/tmp/opencode/ext4f-after.txt')
assert before['b']-after['b']==10, (before,after)
assert before['i']-after['i']==2, (before,after)
print('fragmented final allocation exact: blocks=10 inodes=2')
PY
echo "ext4-fragmented: PASS (352 extents, depth1 split, out-of-order inserts, leaf reclaim, collapse, intact depth1, partial zeroing, xattr rejection, host bytes, e2fsck clean)"
REJECT_IMG=build/ext4-fragmented-reject.img
REJECT_SEED=/tmp/opencode/ext4f-reject-seed
rm -rf "$REJECT_SEED"
mkdir -p "$REJECT_SEED/xdiag4"
printf 'unchanged\n' > "$REJECT_SEED/xdiag4/keep.txt"
rm -f "$REJECT_IMG"
mke2fs -t ext4 -b 4096 -N 256 -O extent,^64bit,^metadata_csum,^dir_index,^huge_file,flex_bg,^uninit_bg -d "$REJECT_SEED" -q "$REJECT_IMG" 8192
REJECT_LOG=/tmp/opencode/ext4f-reject-guest.log
set +e
run_guest "$REJECT_IMG" "$REJECT_LOG"
status=$?
set -e
echo "reject qemu status $status"
[ "$status" -eq 35 ] || { echo "guest reject QEMU status $status (expected 35)"; exit 1; }
grep -a "ext4f:\|EXT4F_OK" "$REJECT_LOG" || true
grep -q "ext4f: mount failed errno=19" "$REJECT_LOG" || { echo "flex_bg image was not rejected"; tail -n 15 "$REJECT_LOG"; exit 1; }
echo "ext4-feature-reject: PASS (flex_bg refused with ENODEV)"
FULL_IMG=build/ext4-fragmented-full.img
FULL_SEED=/tmp/opencode/ext4f-full-seed
rm -rf "$FULL_SEED"
mkdir -p "$FULL_SEED/xdiag4"
python3 - "$FULL_SEED" <<'PY'
import os,sys
root=sys.argv[1]
path=os.path.join(root,'xdiag4','fullshrink.bin')
fd=os.open(path,os.O_CREAT|os.O_RDWR,0o600)
os.ftruncate(fd,45056)
for block in range(0,11,2):
    os.pwrite(fd,bytes([block+1]),block*4096)
os.close(fd)
open(os.path.join(root,'xdiag4','filler.bin'),'wb').close()
PY
rm -f "$FULL_IMG"
mke2fs -t ext4 -b 4096 -N 256 -O extent,^64bit,^metadata_csum,^dir_index,^huge_file,^flex_bg,^uninit_bg -d "$FULL_SEED" -q "$FULL_IMG" 8192
FULL_LOG=/tmp/opencode/ext4f-full-guest.log
set +e
run_guest "$FULL_IMG" "$FULL_LOG"
status=$?
set -e
echo "full shrink qemu status $status"
[ "$status" -eq 33 ] || { echo "guest full-shrink QEMU status $status (expected 33)"; exit 1; }
grep -a "ext4f:\|EXT4F_FULL_OK" "$FULL_LOG" || true
grep -q "EXT4F_FULL_OK" "$FULL_LOG" || { echo "full filesystem shrink failed"; tail -n 15 "$FULL_LOG"; exit 1; }
e2fsck -n -f "$FULL_IMG" > "$BACKUP_DIR/full-e2fsck.log" 2>&1 || { cat "$BACKUP_DIR/full-e2fsck.log"; exit 1; }
cat "$BACKUP_DIR/full-e2fsck.log"
echo "ext4-full-shrink: PASS (depth1 shrink with zero free blocks)"
