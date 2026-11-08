# Milestone 95 — virtio-blk bulk I/O (64 KiB requests)

The disk path now transfers up to 128 sectors (64 KiB) per virtio-blk
request instead of one sector per request. This was the fix for the
"test_int hang": it was never a deadlock — it was I/O amplification.

## Problem

Every read or write in the kernel (ext2/ext4 block layer, and through it
every `vfs::read_off`, every demand-paged page of a file-backed executable,
every stdlib `.so` loaded by the dynamic linker from disk) went through
`blk::read_sector`/`write_sector` with a full ring setup, doorbell and
completion poll per 512 bytes. An 8 MB Python image cost ~16k requests;
the demand-paged libc and stdlib cost thousands more; each request cost
~1-6 ms under a loaded host. CPython's interpreter startup from the ext4
image took ~17.5 s (fork+exec+exit), so the official `test_int` starved
at ~127-158 guest-seconds with the driver forever waiting on the child.

## Fix

- `virtio-blk`: 64 KiB staging buffer (`DATA_MAX`), `read_sectors` /
  `write_sectors` issuing one descriptor chain (header + data + status)
  per request. `REQ_LOCK` serializes the kick/poll/copy cycle across CPUs
  (the shared staging buffer was previously unsynchronized end to end).
  The proven kick/poll logic (`do_request_data`) is reused unchanged,
  parameterized by data length. Flush path untouched.
- `driver/blk`: `read_sectors`/`write_sectors` facade — virtio-blk serves
  them as single requests; NVMe/AHCI fall back to per-sector loops.
- `ext2`/`ext4`: `read_bytes`/`write_bytes` batch aligned runs into bulk
  requests (≤128 sectors each); partial-sector runs are byte-identical to
  before. Full-sector writes no longer read-modify-write; the ext4 write
  path now issues one request per 64 KiB.

## Result

| probe | before | after |
|---|---|---|
| fork+exec CPython from ext4 (exit) | ~17.5 s | ~3.9 s |
| official `test_bool` | 93.4 s | 28.3 s (PASS, 31 tests) |
| official `test_int` | never finished (SIGKILL at deadline, ~127-158 guest s) | PASS (44 tests, ~63 s) |

## Verification (all run this milestone)

acceptance PASS · differential PASS (e2fsck clean, exact free counts) ·
busybox 115/115 · heap PASS · execveat PASS (profile B) · fileexec PASS
(ext2+ext4) · ext4 read-only/mutate/write/extend PASS (e2fsck clean,
net-zero leaks) · check-source PASS · official `test_bool` PASS · official
`test_int` PASS.

## Known remaining (unchanged)

- Demand-paging is one request per page with no readahead/fault-around;
  a 4 KiB readahead on first touch would cut CPython startup further.
- NVMe/AHCI bulk paths (facade falls back to per-sector).
- `KI-5` root-caused and closed by this milestone; see known-issues.md.
