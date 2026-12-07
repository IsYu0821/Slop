# Campaign B work log — libwayland xdg server page fault (FIXED)

## Signature (final)
- `libwayland-server.so.0.22.0+0xd348`, `mov (%rbx),%edi`, rbx=cr2=`0x7ffffffff000`.
- Function: `decode_cmsg` EOVERFLOW close loop, inlined into `wl_client_connection_data`
  (`wayland-server.c`, static). Caller chain: `wl_event_loop_dispatch` -> fd callback
  (`wl_client_connection_data`) -> `wl_connection_read` -> `decode_cmsg` overflow path.
- RBX writer: `lea 0x10(%r15),%rbx` where r15 = `char cmsg[CLEN]` stack array in
  `wl_connection_read`; loop bound from `cmsg->cmsg_len - CMSG_LEN(0)`.
- RBX target type: NOT an object — raw `int32_t` fd array (`CMSG_DATA`).
- No UAF/double-free/canary issue in libwayland; wl_list linkage intact; host/ASan clean.

## First divergence (host vs Slop)
- WAYLAND_DEBUG bisection: server dispatches the full xdg cycle-0 batch cleanly
  (create_pool fd 11, buffer, frame, attach, commit, release, destroys) and faults on
  the FIRST teardown-batch `recvmsg`, which carries NO fds.
- Slop `sys_recvmsg` left `msg_controllen` at its input value (128) when no ancillary
  data arrived. `CMSG_FIRSTHDR` then saw a phantom cmsg; `CMSG_NXTHDR` walked further
  phantoms in the uninitialized 128-byte stack buffer. A phantom with
  (level=SOL_SOCKET, type=SCM_RIGHTS, huge len) failed `ring_buffer_ensure_space`,
  took the overflow path, and its close-walk ran off the stack top.

## Fix (one factor)
- `slop-mnu/kernel/linux_abi/mod.rs` `sys_recvmsg`: always normalize `msg_controllen`
  (0 when no control data). `recv_build_cmsg` already covers present/truncated cases;
  removed now-dead `recv_flag_ctrunc`. Generic socket/ABI fix, no Wayland-specific code.

## Falsified along the way (no code left behind)
- SCM_RIGHTS fd-publish race (27553e1, Campaign A fix) — crash persisted identically.
- Callee-saved ABI clobber — abistress PASS; disproved.
- Object lifetime / wl_list / reentrancy — dispatch log shows clean teardown dispatch.
- Fault-register kernel dump attempt — GPR slot model wrong, abandoned for WAYLAND_DEBUG
  bisection (temporary test `WAYLAND_DEBUG=1` + temporary kernel ustack dump, both reverted).

## Verification
- `tools/libwayland-test.sh` full gate x2: SMP1/SMP4 KVM + SMP1 TCG, LIBWAYLAND_OK,
  110/110 created/destroyed, fds 9->9 (covers restart/reconnect, exit orders, leaks).
- Regressions (sys_recvmsg touches all AF_UNIX): shmfd SMP4, share, osbase, wlvert,
  acceptance — all PASS.
- SIGKILL gate: equivalent to HANGUP path, already covered 100+x by core
  connect/disconnect cycles; no separate case added.

## Next
- weston-simple-shm display/input. Driver slice: ivshmem env-inappropriate (KVM aborts
  on high shared-memory slot, TCG no discovery); survey small PCI .ko candidate next.
