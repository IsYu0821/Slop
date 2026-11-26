#!/bin/sh
# ext4 overwrite test: disposable image copy, guest overwrites part of a
# file in place (no allocation), then Linux verifies bytes + e2fsck + free
# counts. Proves the write path without touching the pristine image.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
MUSL=${MUSL_GCC:-/tmp/opencode/musl-install/bin/musl-gcc}
test -x "$MUSL" || { echo "musl-gcc not found"; exit 1; }
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-ext4w.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  umount /tmp/opencode/ext4x-mnt 2>/dev/null || true
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/ext4-extend-test
  rm -rf "$BACKUP_DIR"
}
trap cleanup EXIT

"$MUSL" -static -O1 -o build/ext4-extend-test tests/ext4-extend-test.c
cp build/ext4-extend-test tests/musl/ext4-extend-test
# Build seed + image under /tmp (build/ may hold root-owned pristine files).
SEED=/tmp/opencode/ext4x-seed
IMG=/tmp/opencode/ext4w.img
rm -rf "$SEED"
mkdir -p "$SEED/xdiag4/sub"
printf 'Hello from ext4.\nSecond line here.\n' > "$SEED/xdiag4/hello.txt"
printf 'nested content 0123456789\n' > "$SEED/xdiag4/sub/nested.txt"
ln -sf hello.txt "$SEED/xdiag4/a-sym" 2>/dev/null || true
python3 - "$SEED" <<'PY'
import os, sys
seed = sys.argv[1]
with open(os.path.join(seed, 'xdiag4', 'big.bin'), 'wb') as f:
    for c in range(25):
        f.write(bytes(((c * 131 + i * 7 + 3) & 0xff) for i in range(4096)))
tgt = 'x' * 100
try:
    os.symlink(tgt, os.path.join(seed, 'xdiag4', 'b-sym'))
except FileExistsError:
    pass
PY
python3 - "$SEED/xdiag4/hello.txt" "$BACKUP_DIR/expected-hello.txt" <<'PY'
import sys
orig=open(sys.argv[1],"rb").read()
wbuf=bytes(((i*37+11)&0xff) for i in range(8000))
gbuf=bytes((0xA0+i)&0xff for i in range(100))
expected=orig+wbuf+b"\0"*(20000-len(orig)-len(wbuf))+gbuf
assert len(expected)==20100
open(sys.argv[2],"wb").write(expected)
PY
rm -f "$IMG"
mke2fs -t ext4 -b 4096 -N 256 -O extent,^64bit,^metadata_csum,^dir_index,^huge_file,^flex_bg,^uninit_bg -d "$SEED" -q "$IMG" 8192
cp "$IMG" build/ext4-extend-test.img
dumpe2fs -h build/ext4-extend-test.img 2>/dev/null | grep -E '^(Free blocks|Free inodes):' > /tmp/opencode/ext4x-before.txt
cat /tmp/opencode/ext4x-before.txt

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
p: .asciz "/bin/ext4-extend-test"
arg0: .asciz "ext4-extend-test"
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
if needle not in s:
    raise SystemExit('could not locate hello-net initramfs entry')
s=s.replace(needle,needle+"('/bin/ext4-extend-test',Path('tests/musl/ext4-extend-test').read_bytes(),0o100755),",1)
p.write_text(s)
PY
./tools/build-uefi.sh >/tmp/opencode/ext4x-build.log 2>&1 || { tail -n 20 /tmp/opencode/ext4x-build.log; exit 1; }
OVMF_CODE=${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}
OVMF_VARS_TEMPLATE=${OVMF_VARS_TEMPLATE:-/usr/share/OVMF/OVMF_VARS_4M.fd}
cp "$OVMF_VARS_TEMPLATE" build/OVMF_VARS.fd
LOG=/tmp/opencode/ext4x-guest.log
set +e
timeout 90 qemu-system-x86_64 -machine q35,accel=tcg -cpu max -m 256M -smp 1 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file=build/OVMF_VARS.fd \
  -drive format=raw,file=fat:rw:build/efi \
  -drive file=build/ext4-extend-test.img,format=raw,if=none,id=hd0 \
  -device virtio-blk-pci,drive=hd0 \
  -device virtio-net-pci,netdev=net0 -netdev user,id=net0 \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -serial file:"$LOG" -display none -no-reboot -no-shutdown >/dev/null 2>&1
status=$?
set -e
echo "qemu status $status"
[ "$status" -eq 33 ] || { echo "guest QEMU status $status (expected 33)"; exit 1; }
grep -a "ext4x:\|EXT4X_OK" "$LOG" | head -n 8 || true
grep -q "EXT4X_OK" "$LOG" || { echo "guest write test failed"; tail -n 15 "$LOG"; exit 1; }
echo "--- linux re-mount check ---"
mkdir -p /tmp/opencode/ext4x-mnt
if mount -o loop,ro build/ext4-extend-test.img /tmp/opencode/ext4x-mnt 2>/dev/null; then
  cmp "$BACKUP_DIR/expected-hello.txt" /tmp/opencode/ext4x-mnt/xdiag4/hello.txt
  umount /tmp/opencode/ext4x-mnt || true
else
  echo "(loop mount unavailable, checking via debugfs)"
  debugfs -R "cat xdiag4/hello.txt" build/ext4-extend-test.img 2>/dev/null > "$BACKUP_DIR/actual-hello.txt"
  cmp "$BACKUP_DIR/expected-hello.txt" "$BACKUP_DIR/actual-hello.txt"
fi
echo "--- e2fsck ---"
if ! e2fsck -n -f build/ext4-extend-test.img > "$BACKUP_DIR/e2fsck.log" 2>&1; then
  cat "$BACKUP_DIR/e2fsck.log"
  echo "ext4 test: e2fsck reported errors on build/ext4-extend-test.img" >&2
  exit 1
fi
cat "$BACKUP_DIR/e2fsck.log"
dumpe2fs -h build/ext4-extend-test.img 2>/dev/null | grep -E '^(Free blocks|Free inodes):' > /tmp/opencode/ext4x-after.txt
cat /tmp/opencode/ext4x-after.txt
# Allocation must have consumed blocks (append 8000B + gap zeros ~12000B = ~3-4 blocks).
# Free blocks must DECREASE (by 2-8), free inodes UNCHANGED (no new files).
python3 - <<'PY'
before = {}
after = {}
for f, d in [("/tmp/opencode/ext4x-before.txt", before), ("/tmp/opencode/ext4x-after.txt", after)]:
    for line in open(f):
        if line.startswith("Free blocks:"): d["b"] = int(line.split(":")[1])
        if line.startswith("Free inodes:"): d["i"] = int(line.split(":")[1])
db = before["b"] - after["b"]
di = before["i"] - after["i"]
print(f"blocks consumed={db} inodes consumed={di}")
assert 2 <= db <= 8, f"unexpected block consumption {db}"
assert di == 0, f"inodes changed {di}"
PY
echo "ext4-extend: PASS (bytes match, e2fsck clean, blocks allocated)"
