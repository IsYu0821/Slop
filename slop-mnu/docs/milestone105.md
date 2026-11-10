# Milestone 105 — hard links on ext4 and the memory root

Hard-link support is a common VFS/filesystem operation required by ordinary
Linux tools. The memory-root implementation had assigned a new inode to a
second name, and ext4 rejected link creation.

## What changed

- Memory-root hard links now reuse the source inode number and shared page
  references; `nlink` is derived from the live aliases.
- ext4 `link_path` checks the source and destination, rejects directory links,
  inserts a new dirent for the same inode, increments `i_links_count`, and
  updates ctime. `dir_insert` updates parent mtime/ctime on slack reuse as well
  as block append.
- `EMLINK` is defined as the Linux errno value (31).
- `tests/ext4-mutate-test.c` checks same inode/nlink, reads through the alias,
  truncate visibility through both names, and final-unlink reclamation.

## Verification

- ext4 mutation battery PASS: shared bytes and metadata checks match, e2fsck
  clean, free block/inode counts return to baseline.
- Official `test_os`: `test_link`, `test_link_bytes`, and `test_unicode_name`
  no longer fail. Remaining total: 18 failures, 16 errors, 63 skips.
- Related gates after the filesystem change: cargo check, acceptance,
  differential, ext4 write/mutate, and `/proc/slop-stats` smoke PASS.
