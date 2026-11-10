# Milestone 106 — POSIX inode timestamps

The official `test_os` group showed that `utimensat` returned success but
`stat` continued to report zero timestamps. The syscall path discarded the
requested times, while memory-root inodes did not store timestamp metadata.

## What changed

- In-memory `Inode` records now carry atime/mtime/ctime nanoseconds. Creation,
  write, truncate, and explicit timestamp updates preserve those values across
  path lookup, open, hard-link aliases, stat/fstat, and statx.
- `utimensat` parses Linux `timespec[2]`, `UTIME_NOW`, `UTIME_OMIT`,
  `AT_SYMLINK_NOFOLLOW`, `AT_EMPTY_PATH`, and NULL-path fd updates. Legacy
  `utime`, `utimes`, and `futimesat` convert their published time structures
  through the same common inode-time operation.
- ext2/ext4 inode timestamps are updated at their supported second resolution;
  the memory-root implementation preserves nanoseconds.

## Verification

- KVM 2 GiB/1 vCPU official `test_os`: FAIL with 8 failures, 16 errors, and 63
  skipped (down from 18 failures immediately before this change). All
  `UtimeTests` cases, including descriptor and nofollow variants, pass.
- acceptance PASS · differential PASS (e2fsck clean, free counts exact) ·
  ext4 mutate PASS (e2fsck clean, no leaked blocks/inodes) · check-source PASS ·
  check-abi PASS.

Remaining `test_os` failures include eventfd/select, fork warning behavior,
directory mode, memfd flags, undecodable byte paths, invalid-fd handling, and
the `statvfs`/sendfile/openpty features.
