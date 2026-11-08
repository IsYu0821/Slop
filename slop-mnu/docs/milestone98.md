# Milestone 98 — virtio-blk polling: the "test_int wedge" root cause

The guest stopped making progress under heavy disk I/O — the Python
official-suite `test_int` appeared to wedge after ~30 guest-seconds with
no output at all. Bisected by building a dedicated guest probe
(`tests/pybisect.c`) that imports each official-test dependency in a
child process with per-module markers and a faulthandler dump armed on
`SIGUSR1`; reproduced deterministically that the whole guest would halt
during heavy ext4 traffic, at different points on different runs.

The bug was in `virtio-blk`'s completion wait (`do_request_data`):

```rust
for _ in 0..2000 { core::hint::spin_loop(); }
if round%8==7 { cis!("sti","hlt","cli") }   // sleeps until the next tick
```

Every 8th round did `sti;hlt;cli`, so the CPU would sleep until the
next timer interrupt. With thousands of small requests (the interpreter
is demand-paged from the ext4 image) and a device that answers in
microseconds, the polling loop spent nearly all its time in the `hlt`
windows with interrupts masked. The guest's scheduler stopped being
able to run (no tick delivery, no output, the console itself frozen)
and everything looked like a hard wedge.

The wait now spins a bounded window with interrupts enabled and only
falls back to a single `hlt` per attempt when the device is actually
slow — the tick keeps firing throughout, the scheduler keeps running,
and the console keeps printing.

Measured impact: `test_bool` 27.0 s, `test_int` 51.1 s, PASS; the
`pybisect` probe passes 6/6 consecutive runs (previously 2/6 with
modules wedging at nondeterministic points); acceptance and differential
PASS.

Also closes `KI-5` (`test_int` starvation) for real: the earlier MS95
"fix" only raised the ceiling; the guest was still throttled into
unresponsiveness by the per-request `hlt`.
