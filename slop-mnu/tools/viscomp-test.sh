#!/bin/sh
# Visual composition: guest modesets a DRM dumb buffer with a
# deterministic pixel pattern and flips it; host screendumps the
# emulated display via QMP and asserts exact pixels. Proves pixels
# (not just protocol) reach the screen.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
PROFILE=${PROFILE:-B}
MUSL=${MUSL_GCC:-/usr/bin/musl-gcc}
BACKUP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/slop-viscomp.XXXXXX")
cp tests/minimal-linux.S "$BACKUP_DIR/minimal-linux.S"
cp tools/build-initramfs.py "$BACKUP_DIR/build-initramfs.py"
cleanup() {
  cp "$BACKUP_DIR/minimal-linux.S" tests/minimal-linux.S
  cp "$BACKUP_DIR/build-initramfs.py" tools/build-initramfs.py
  rm -f tests/musl/viscomp-check
  rm -rf "$BACKUP_DIR"
}
"$MUSL" -static -O1 -o build/viscomp-check tests/viscomp-check.c
cp build/viscomp-check tests/musl/viscomp-check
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
p: .asciz "/bin/viscomp-check"
arg0: .asciz "viscomp-check"
.align 8
argv: .quad arg0, 0
envp: .quad 0
# /bin/hello
INNER_EOF
python3 - tools/build-initramfs.py <<'PYEOF'
import pathlib
p = pathlib.Path("tools/build-initramfs.py")
s = p.read_text()
needle = "('/bin/hello-net',Path('tests/musl/hello-net').read_bytes(),0o100755),"
assert needle in s
s = s.replace(needle, needle + "('/bin/viscomp-check',Path('tests/musl/viscomp-check').read_bytes(),0o100755),")
p.write_text(s)
print("injected")
PYEOF
run_one() {
  smp=$1; accel=$2
  echo "viscomp: SMP=$smp accel=$accel"
  SERLOG=/tmp/opencode/viscomp-smp$smp-$accel.log
  QSOCK=/tmp/opencode/slop-viscomp-$smp-$accel.sock
  PPM=/tmp/opencode/viscomp-smp$smp-$accel.ppm
  rm -f "$QSOCK" "$SERLOG" "$PPM"
  PATH=/home/linux_mint/.cargo/bin:$PATH ./tools/build-uefi.sh >/tmp/opencode/viscomp-build.log 2>&1 || { tail -n 20 /tmp/opencode/viscomp-build.log; exit 1; }
  SERIAL_LOG="$SERLOG" timeout 180 ./tools/qemu-profile.sh "$PROFILE" -qmp "unix:$QSOCK,server,nowait" >/dev/null 2>&1 &
  QEMU_PID=$!
  qcleanup() { kill $QEMU_PID 2>/dev/null || true; wait $QEMU_PID 2>/dev/null || true; }
  trap 'qcleanup; cleanup' EXIT INT TERM
  READY=""
  for i in $(seq 1 90); do
    READY=$(grep -a "VISCOMP_READY" "$SERLOG" 2>/dev/null | head -1 || true)
    [ -n "$READY" ] && break
    sleep 1
  done
  [ -n "$READY" ] || { echo "viscomp: FAIL no VISCOMP_READY smp=$smp accel=$accel"; grep -a "viscomp" "$SERLOG" | head -5 || true; qcleanup; trap 'cleanup' EXIT INT TERM; return 1; }
  echo "viscomp: $READY"
  # The guest repaints a stable image after its READY print (which
  # scrolls the fb console once); let the second flip land first.
  sleep 5
  python3 - "$QSOCK" "$PPM" "$READY" <<'PYEOF'
import socket, json, sys
qsock, ppm, ready = sys.argv[1], sys.argv[2], sys.argv[3]
kv = dict(p.split('=') for p in ready.split() if '=' in p)
W, H = int(kv['w']), int(kv['h'])
BG = int(kv['bg'], 16) & 0xffffff
IN = int(kv['in'], 16) & 0xffffff
RED, GRN, BLU, WHT = 0xff0000, 0x00ff00, 0x0000ff, 0xffffff
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(qsock)
f = s.makefile('r')
f.readline()
def cmd(o):
    s.sendall((json.dumps(o) + '\n').encode())
    while True:
        line = f.readline()
        if not line: raise SystemExit("qmp eof")
        m = json.loads(line)
        if 'return' in m or 'error' in m: return m
r = cmd({"execute": "qmp_capabilities"})
assert 'return' in r, r
r = cmd({"execute": "screendump", "arguments": {"filename": ppm}})
assert 'return' in r, ("screendump failed", r)
print("qmp screendump ok")
PYEOF
  python3 - "$PPM" "$READY" <<'PYEOF'
import sys
ppm, ready = sys.argv[1], sys.argv[2]
kv = dict(p.split('=') for p in ready.split() if '=' in p)
W, H = int(kv['w']), int(kv['h'])
BG = int(kv['bg'], 16) & 0xffffff
IN = int(kv['in'], 16) & 0xffffff
RED, GRN, BLU, WHT = 0xff0000, 0x00ff00, 0x0000ff, 0xffffff
with open(ppm, 'rb') as fh:
    magic = fh.readline().strip()
    assert magic == b'P6', magic
    dims = fh.readline().split()
    PW, PH = int(dims[0]), int(dims[1])
    assert fh.readline().strip() == b'255'
    px = fh.read()
assert (PW, PH) == (W, H), ("size mismatch", PW, PH, W, H)
def at(x, y):
    o = (y * PW + x) * 3
    return px[o] << 16 | px[o+1] << 8 | px[o+2]
checks = [
    ("corner", at(2, 2), BG),
    ("center", at(PW//2, PH//2), IN),
    ("red", at(32+8, 32+8), RED),
    ("green", at(PW-32-8, 32+8), GRN),
    ("blue", at(32+8, PH-32-8), BLU),
    ("white", at(PW-32-8, PH-32-8), WHT),
]
bad = [(n, hex(g), hex(e)) for n, g, e in checks if g != e]
assert not bad, ("pixel mismatch", bad)
print("viscomp pixels ok w=%d h=%d" % (PW, PH))
PYEOF
  qcleanup
  trap 'cleanup' EXIT INT TERM
  echo "viscomp: PASS (SMP=$smp accel=$accel, pixels verified)"
}
KVM_ACCEL=kvm
[ -c /dev/kvm ] || KVM_ACCEL=tcg
run_one 1 "$KVM_ACCEL"
run_one 1 tcg
echo "viscomp: PASS (DRM pattern reaches the display, pixels verified)"
