# Slop CUI architecture (userspace-first)

```
shell
  -> PTY slave
  -> terminal emulator (userspace, preferred) or kernel debug console
  -> PTY master / framebuffer / serial
```

## Kernel side (mechanism only)

- `/dev/console`, `/dev/tty` device nodes
- early-boot/debug/panic/recovery text console
  (serial + GOP text framebuffer fallback)
- TCGETS/TIOCGWINSZ/TIOCGPGRP stubs on console fds
  (currently zero-filled; full termios is future work)

## Userspace side (policy + interaction)

- shell, terminal emulator, line editing, echo, job control,
  session/process-group/foreground management, SIGHUP/SIGINT/
  SIGTSTP/SIGTTIN/SIGTTOU handling, window resize

## Current state and gaps

- No `/dev/ptmx`, no devpts, no PTY master/slave pair,
  no termios canonical/raw modes, no session/controlling
  terminal, no job control. Terminal work must implement
  these as common Linux ABI in the kernel, driven by a
  userspace terminal emulator + shell — not by promoting
  the kernel console into a desktop shell.
- CUI and GUI must start/stop/fail independently. A
  compositor crash must leave shell/SSH/network/filesystem
  running and allow console fallback.
