//! Unix98 pseudo-terminals: `/dev/ptmx` masters plus `/dev/pts/N` slaves.
//!
//! One kernel pair backs both ends. The slave side runs a line
//! discipline (canonical/raw editing, echo, ISIG, IXON/IXOFF,
//! OPOST); the master side sees raw bytes. Controlling terminal,
//! foreground process group, window size and hangup follow the
//! Linux job-control contract (simplifications are noted inline).
use crate::sync::IrqSpinLock;
use crate::wait_queue::WaitQueue;

pub const PTMX_MAJOR: u32 = 5;
pub const PTMX_MINOR: u32 = 2;
pub const PTS_MAJOR: u32 = 136;
pub const MAX_PTYS: usize = 16;
const INQ_SIZE: usize = 4096;
const OUTQ_SIZE: usize = 8192;
const LINE_SIZE: usize = 4096;

/* termios flag bits (octal, matching Linux/musl). */
pub const IGNBRK: u32 = 0o000001;
pub const BRKINT: u32 = 0o000002;
pub const IGNPAR: u32 = 0o000004;
pub const PARMRK: u32 = 0o000010;
pub const INPCK: u32 = 0o000020;
pub const ISTRIP: u32 = 0o000040;
pub const INLCR: u32 = 0o000100;
pub const IGNCR: u32 = 0o000200;
pub const ICRNL: u32 = 0o000400;
pub const IXON: u32 = 0o002000;
pub const IXANY: u32 = 0o004000;
pub const IXOFF: u32 = 0o010000;
pub const IMAXBEL: u32 = 0o020000;
pub const OPOST: u32 = 0o000001;
pub const ONLCR: u32 = 0o000004;
pub const OCRNL: u32 = 0o000010;
pub const ONOCR: u32 = 0o000020;
pub const CS8: u32 = 0o000060;
pub const CSTOPB: u32 = 0o000100;
pub const CREAD: u32 = 0o000200;
pub const PARENB: u32 = 0o000400;
pub const HUPCL: u32 = 0o001000;
pub const CLOCAL: u32 = 0o004000;
pub const ISIG: u32 = 0o000001;
pub const ICANON: u32 = 0o000002;
pub const ECHO: u32 = 0o000010;
pub const ECHOE: u32 = 0o000020;
pub const ECHOK: u32 = 0o000040;
pub const ECHONL: u32 = 0o000100;
pub const NOFLSH: u32 = 0o000200;
pub const TOSTOP: u32 = 0o000400;
pub const IEXTEN: u32 = 0o10000;
pub const ECHOCTL: u32 = 0o001000;
pub const ECHOKE: u32 = 0o004000;
const VINTR: usize = 0;
const VQUIT: usize = 1;
const VERASE: usize = 2;
const VKILL: usize = 3;
const VEOF: usize = 4;
const VTIME: usize = 5;
const VMIN: usize = 6;
const VSTART: usize = 8;
const VSTOP: usize = 9;
const VSUSP: usize = 10;
const VEOL: usize = 11;
const VREPRINT: usize = 12;
const VWERASE: usize = 14;
const VLNEXT: usize = 15;
const VEOL2: usize = 16;

/* ioctl numbers (Linux x86-64). */
pub const TCGETS: u64 = 0x5401;
pub const TCSETS: u64 = 0x5402;
pub const TCSETSW: u64 = 0x5403;
pub const TCSETSF: u64 = 0x5404;
pub const TIOCSPGRP: u64 = 0x5410;
pub const TIOCGPGRP: u64 = 0x540F;
pub const TIOCGWINSZ: u64 = 0x5413;
pub const TIOCSWINSZ: u64 = 0x5414;
pub const TIOCSTI: u64 = 0x5412;
pub const FIONREAD: u64 = 0x541B;
const TIOCINQ: u64 = 0x541B;
const TIOCOUTQ: u64 = 0x5411;
pub const TIOCSCTTY: u64 = 0x540E;
pub const TIOCNCTTY: u64 = 0x5420;
pub const TIOCSPTLCK: u64 = 0x40045431;
pub const TIOCGPTN: u64 = 0x80045430;
pub const TIOCGPTLCK: u64 = 0x80045439;
pub const TIOCGSID: u64 = 0x5429;
pub const TCFLSH: u64 = 0x540B;
pub const TCXONC: u64 = 0x540A;
pub const TCOOFF: u32 = 0;
pub const TCOON: u32 = 1;
pub const TCIOFF: u32 = 2;
pub const TCION: u32 = 3;
pub const TCIFLUSH: u32 = 0;
pub const TCOFLUSH: u32 = 1;
pub const TCIOFLUSH: u32 = 2;

#[derive(Clone, Copy)]
pub struct Termios {
    pub c_iflag: u32,
    pub c_oflag: u32,
    pub c_cflag: u32,
    pub c_lflag: u32,
    pub c_line: u8,
    pub c_cc: [u8; 32],
}

impl Termios {
    const fn default() -> Self {
        let mut cc = [0u8; 32];
        cc[VINTR] = 3;
        cc[VQUIT] = 28;
        cc[VERASE] = 127;
        cc[VKILL] = 21;
        cc[VEOF] = 4;
        cc[VMIN] = 1;
        cc[VSTART] = 17;
        cc[VSTOP] = 19;
        cc[VSUSP] = 26;
        cc[VREPRINT] = 18;
        cc[VWERASE] = 23;
        cc[VLNEXT] = 22;
        Self {
            c_iflag: BRKINT | ISTRIP | ICRNL | IXON,
            c_oflag: OPOST | ONLCR,
            c_cflag: CS8 | CREAD | 0o001617,
            c_lflag: ISIG | ICANON | ECHO | ECHOE | ECHOK | IEXTEN | ECHOCTL | ECHOKE,
            c_line: 0,
            c_cc: cc,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Winsize {
    pub ws_row: u16,
    pub ws_col: u16,
    pub ws_xpixel: u16,
    pub ws_ypixel: u16,
}

struct PtyPair {
    used: bool,
    master_open: bool,
    slave_count: u32,
    had_slave: bool,
    locked: bool,
    inq: [u8; INQ_SIZE],
    inq_head: usize,
    inq_len: usize,
    canon_avail: usize,
    eof_pending: bool,
    line: [u8; LINE_SIZE],
    line_lit: [u8; LINE_SIZE],
    line_len: usize,
    lit_next: bool,
    outq: [u8; OUTQ_SIZE],
    out_head: usize,
    out_len: usize,
    term: Termios,
    win: Winsize,
    fg_pgid: u32,
    sid: u32,
    stopped: bool,
    hungup: bool,
    inq_readq: WaitQueue,
    outq_readq: WaitQueue,
    spaceq: WaitQueue,
}

impl PtyPair {
    const fn new() -> Self {
        Self {
            used: false,
            master_open: false,
            slave_count: 0,
            had_slave: false,
            /* New pairs start locked (Linux grantpt/unlockpt handshake). */
            locked: true,
            inq: [0; INQ_SIZE],
            inq_head: 0,
            inq_len: 0,
            canon_avail: 0,
            eof_pending: false,
            line: [0; LINE_SIZE],
            line_lit: [0; LINE_SIZE],
            line_len: 0,
            lit_next: false,
            outq: [0; OUTQ_SIZE],
            out_head: 0,
            out_len: 0,
        term: Termios::default(),
        win: Winsize { ws_row: 24, ws_col: 80, ws_xpixel: 0, ws_ypixel: 0 },
        fg_pgid: 0,
        sid: 0,
            stopped: false,
            hungup: false,            inq_readq: WaitQueue::new(),
            outq_readq: WaitQueue::new(),
            spaceq: WaitQueue::new(),
        }
    }
}

static PAIRS: IrqSpinLock<[PtyPair; MAX_PTYS]> = IrqSpinLock::new([const { PtyPair::new() }; MAX_PTYS]);

fn with_pair<R>(idx: usize, f: impl FnOnce(&mut PtyPair) -> R) -> Option<R> {
    if idx >= MAX_PTYS {
        return None;
    }
    let mut t = PAIRS.lock();
    if !t[idx].used {
        return None;
    }
    Some(f(&mut t[idx]))
}

/* Signals generated by the line discipline. Delivered after the pair
   lock is released; callers collect at most one per input chunk. */
#[derive(Clone, Copy)]
struct PendingSig {
    pgid: u32,
    sig: i32,
}

fn deliver_sig(ps: Option<PendingSig>) {
    if let Some(s) = ps {
        if s.pgid == 0 {
            let _ = crate::task::signal_pid(crate::task::current_pid(), s.sig);
        } else {
            let _ = crate::task::signal_pgrp_fg(s.pgid, s.sig);
        }
    }
}

/* ---- allocation / open / close ---- */

pub fn alloc_pair() -> Result<u8, i64> {
    let mut t = PAIRS.lock();
    let i = t.iter().position(|p| !p.used).ok_or(crate::errno::ENFILE)?;
    t[i] = PtyPair::new();
    t[i].used = true;
    t[i].master_open = true;
    Ok(i as u8)
}

pub fn open_slave(idx: u8) -> Result<(), i64> {
    let mut t = PAIRS.lock();
    let p = t.get_mut(idx as usize).ok_or(crate::errno::ENXIO)?;
    if !p.used || p.locked {
        return Err(crate::errno::EIO);
    }
    p.slave_count += 1;
    p.had_slave = true;
    Ok(())
}

fn out_put(p: &mut PtyPair, b: u8) -> bool {
    if p.out_len >= OUTQ_SIZE {
        return false;
    }
    p.outq[(p.out_head + p.out_len) % OUTQ_SIZE] = b;
    p.out_len += 1;
    true
}

/* Output a byte with OPOST processing (used for echo and reprints,
   mirroring slave writes: NL -> CR NL under ONLCR). */
fn out_put_processed(p: &mut PtyPair, mut c: u8) {
    if p.term.c_oflag & OPOST != 0 {
        if c == b'\n' && p.term.c_oflag & ONLCR != 0 {
            let _ = out_put(p, b'\r');
            let _ = out_put(p, b'\n');
            return;
        }
        if c == b'\r' && p.term.c_oflag & OCRNL != 0 {
            c = b'\n';
        }
    }
    let _ = out_put(p, c);
}

fn inq_push(p: &mut PtyPair, b: u8) -> bool {
    if p.inq_len >= INQ_SIZE {
        return false;
    }
    p.inq[(p.inq_head + p.inq_len) % INQ_SIZE] = b;
    p.inq_len += 1;
    true
}

fn ixoff_check(p: &mut PtyPair) {
    if p.term.c_iflag & IXOFF == 0 {
        return;
    }
    if p.inq_len >= INQ_SIZE * 3 / 4 {
        let _ = out_put(p, p.term.c_cc[VSTOP]);
        p.outq_readq.wake_all();
    }
}

fn echo_byte(p: &mut PtyPair, c: u8) {
    if p.term.c_lflag & ECHO == 0 {
        return;
    }
    /* Newline and tab are echoed literally (cursor motion), not as
       ^J/^I: shells and line editing depend on it. Other control
       characters render as ^X under ECHOCTL. */
    if (c < 32 || c == 127) && c != b'\n' && c != b'\t' && p.term.c_lflag & ECHOCTL != 0 {
        out_put_processed(p, b'^');
        out_put_processed(p, if c == 127 { b'?' } else { c + b'@' });
        p.outq_readq.wake_all();
        return;
    }
    out_put_processed(p, c);
    p.outq_readq.wake_all();
}

fn echo_erase(p: &mut PtyPair) {
    if p.term.c_lflag & ECHO == 0 {
        return;
    }
    if p.term.c_lflag & ECHOE != 0 {
        out_put_processed(p, 8);
        out_put_processed(p, b' ');
        out_put_processed(p, 8);
    } else {
        out_put_processed(p, p.term.c_cc[VERASE]);
    }
    p.outq_readq.wake_all();
}

/* Move the edited line into the readable input queue. Bytes that do
   not fit are dropped (with IMAXBEL bell), like overflowed input. */
fn commit_line(p: &mut PtyPair) {
    let mut n = 0usize;
    while n < p.line_len {
        if !inq_push(p, p.line[n]) {
            break;
        }
        n += 1;
    }
    p.canon_avail += n;
    p.line_len = 0;
    p.inq_readq.wake_all();
}

/* One input byte (from master write or TIOCSTI) through the line
   discipline. Returns a terminal-generated signal, if any. */
fn input_byte(p: &mut PtyPair, mut c: u8) -> Option<PendingSig> {
    if c == b'\r' {
        if p.term.c_iflag & IGNCR != 0 {
            return None;
        } else if p.term.c_iflag & INLCR != 0 {
            c = b'\n';
        } else if p.term.c_iflag & ICRNL != 0 {
            c = b'\n';
        }
    } else if c == b'\n' && p.term.c_iflag & INLCR != 0 {
        c = b'\r';
    }
    if p.term.c_iflag & ISTRIP != 0 {
        c &= 0x7f;
    }
    if p.term.c_iflag & IXON != 0 {
        if c == p.term.c_cc[VSTART] && p.term.c_cc[VSTART] != 0 {
            p.stopped = false;
            p.spaceq.wake_all();
            return None;
        }
        if c == p.term.c_cc[VSTOP] && p.term.c_cc[VSTOP] != 0 {
            p.stopped = true;
            return None;
        }
        if p.stopped && p.term.c_iflag & IXANY == 0 {
            return None;
        }
        if p.stopped {
            p.stopped = false;
        }
    }
    let isig = p.term.c_lflag & ISIG != 0;
    if isig && c == p.term.c_cc[VINTR] && p.term.c_cc[VINTR] != 0 {
        if p.term.c_lflag & NOFLSH == 0 {
            p.inq_len = 0;
            p.inq_head = 0;
            p.canon_avail = 0;
            p.eof_pending = false;
            p.line_len = 0;
        }
        echo_byte(p, c);
        return Some(PendingSig { pgid: p.fg_pgid, sig: crate::signal::SIGINT });
    }
    if isig && c == p.term.c_cc[VQUIT] && p.term.c_cc[VQUIT] != 0 {
        if p.term.c_lflag & NOFLSH == 0 {
            p.inq_len = 0;
            p.inq_head = 0;
            p.canon_avail = 0;
            p.eof_pending = false;
            p.line_len = 0;
        }
        echo_byte(p, c);
        return Some(PendingSig { pgid: p.fg_pgid, sig: crate::signal::SIGQUIT });
    }
    if isig && c == p.term.c_cc[VSUSP] && p.term.c_cc[VSUSP] != 0 {
        echo_byte(p, c);
        return Some(PendingSig { pgid: p.fg_pgid, sig: crate::signal::SIGTSTP });
    }
    if p.term.c_lflag & ICANON == 0 {
        if p.inq_len < INQ_SIZE {
            inq_push(p, c);
            echo_byte(p, c);
            ixoff_check(p);
            p.inq_readq.wake_all();
        } else if p.term.c_iflag & IMAXBEL != 0 {
            let _ = out_put_processed(p, 7);
            p.outq_readq.wake_all();
        }
        return None;
    }
    if p.lit_next {
        p.lit_next = false;
        if p.line_len < LINE_SIZE {
            p.line[p.line_len] = c;
            p.line_lit[p.line_len] = 1;
            p.line_len += 1;
            echo_byte(p, c);
        }
        return None;
    }
    if c == p.term.c_cc[VLNEXT] && p.term.c_cc[VLNEXT] != 0 {
        p.lit_next = true;
        echo_byte(p, c);
        return None;
    }
    if c == p.term.c_cc[VERASE] && p.term.c_cc[VERASE] != 0 {
        if p.line_len > 0 {
            p.line_len -= 1;
            echo_erase(p);
        }
        return None;
    }
    if c == p.term.c_cc[VKILL] && p.term.c_cc[VKILL] != 0 {
        if p.term.c_lflag & ECHOKE != 0 {
            while p.line_len > 0 {
                p.line_len -= 1;
                echo_erase(p);
            }
            let _ = out_put_processed(p, b'\n');
            p.outq_readq.wake_all();
        } else {
            p.line_len = 0;
            if p.term.c_lflag & ECHOK != 0 {
                echo_byte(p, c);
                let _ = out_put_processed(p, b'\n');
                p.outq_readq.wake_all();
            }
        }
        return None;
    }
    if c == p.term.c_cc[VWERASE] && p.term.c_cc[VWERASE] != 0 && p.term.c_lflag & IEXTEN != 0 {
        while p.line_len > 0 {
            let last = p.line[p.line_len - 1];
            let is_space = last == b' ' || last == b'\t';
            p.line_len -= 1;
            echo_erase(p);
            if p.line_len == 0 || is_space {
                break;
            }
            let prev = p.line[p.line_len - 1];
            if prev == b' ' || prev == b'\t' {
                break;
            }
        }
        return None;
    }
    if c == p.term.c_cc[VREPRINT] && p.term.c_cc[VREPRINT] != 0 {
        if p.term.c_lflag & ECHO != 0 {
            let _ = out_put_processed(p, b'\n');
            for i in 0..p.line_len {
                let ch = p.line[i];
                if p.line_lit[i] == 0 && (ch < 32 || ch == 127) && p.term.c_lflag & ECHOCTL != 0 {
                    out_put_processed(p, b'^');
                    out_put_processed(p, if ch == 127 { b'?' } else { ch + b'@' });
                } else {
                    out_put_processed(p, ch);
                }
            }
            p.outq_readq.wake_all();
        }
        return None;
    }
    if (c == p.term.c_cc[VEOL] && p.term.c_cc[VEOL] != 0)
        || (c == p.term.c_cc[VEOL2] && p.term.c_cc[VEOL2] != 0)
        || c == b'\n'
    {
        if p.line_len < LINE_SIZE {
            p.line[p.line_len] = c;
            p.line_lit[p.line_len] = 0;
            p.line_len += 1;
            echo_byte(p, c);
            commit_line(p);
        } else if p.term.c_iflag & IMAXBEL != 0 {
            let _ = out_put_processed(p, 7);
            p.outq_readq.wake_all();
        }
        return None;
    }
    if c == p.term.c_cc[VEOF] && p.term.c_cc[VEOF] != 0 {
        if p.line_len == 0 && p.canon_avail == 0 && p.inq_len == 0 {
            p.eof_pending = true;
            p.inq_readq.wake_all();
        } else {
            commit_line(p);
        }
        return None;
    }
    if p.line_len < LINE_SIZE {
        p.line[p.line_len] = c;
        p.line_lit[p.line_len] = 0;
        p.line_len += 1;
        echo_byte(p, c);
    } else if p.term.c_iflag & IMAXBEL != 0 {
        let _ = out_put_processed(p, 7);
        p.outq_readq.wake_all();
    }
    ixoff_check(p);
    None
}

/* ---- master side ---- */

enum ReadMaster {
    Data,
    Eio,
    Gone,
    Wait,
}

pub fn close_master(idx: u8) {
    let fg = with_pair(idx as usize, |p| {
        p.master_open = false;
        /* A closed master hangs up the line: slave reads/writes fail,
           queued input is dropped. */
        p.hungup = true;
        p.inq_len = 0;
        p.inq_head = 0;
        p.canon_avail = 0;
        p.eof_pending = false;
        p.line_len = 0;
        p.inq_readq.wake_all();
        p.outq_readq.wake_all();
        p.spaceq.wake_all();
        p.fg_pgid
    });
    if let Some(fg) = fg {
        if fg != 0 {
            let _ = crate::task::signal_pgrp_fg(fg, crate::signal::SIGHUP);
            let _ = crate::task::signal_pgrp_fg(fg, crate::signal::SIGCONT);
        }
        let mut t = PAIRS.lock();
        if (idx as usize) < MAX_PTYS && t[idx as usize].used && !t[idx as usize].master_open && t[idx as usize].slave_count == 0 {
            t[idx as usize].used = false;
        }
    }
}

pub fn read_master(idx: u8, dst: &mut [u8], nonblock: bool) -> Result<usize, i64> {
    if dst.is_empty() {
        return Ok(0);
    }
    with_pair(idx as usize, |p| {
    });
    loop {
        let action = with_pair(idx as usize, |p| {
            if !p.master_open {
                return ReadMaster::Gone;
            }
            if p.out_len > 0 {
                return ReadMaster::Data;
            }
            if !p.had_slave || p.slave_count == 0 {
                return ReadMaster::Eio;
            }
            ReadMaster::Wait
        })
        .ok_or(crate::errno::EBADF)?;
        match action {
            ReadMaster::Data => {
                let mut t = PAIRS.lock();
                let p = match t.get_mut(idx as usize) {
                    Some(p) if p.used && p.master_open => p,
                    _ => return Err(crate::errno::EBADF),
                };
                let n = core::cmp::min(p.out_len, dst.len());
                let mut out_n = 0usize;
                while out_n < n {
                    let c = core::cmp::min(n - out_n, 512);
                    for i in 0..c {
                        dst[out_n + i] = p.outq[(p.out_head + out_n + i) % OUTQ_SIZE];
                    }
                    out_n += c;
                }
                p.out_head = (p.out_head + n) % OUTQ_SIZE;
                p.out_len -= n;
                p.spaceq.wake_all();
                drop(t);
                return Ok(n);
            }
            ReadMaster::Eio => return Err(crate::errno::EIO),
            ReadMaster::Gone => return Err(crate::errno::EBADF),
            ReadMaster::Wait => {
                if nonblock {
                    return Err(crate::errno::EAGAIN);
                }
                let registered = with_pair(idx as usize, |p| p.outq_readq.register().is_ok()).unwrap_or(false);
                if !registered {
                    return Err(crate::errno::EAGAIN);
                }
                if let Some(__ss)=crate::task::pending_stop_sig(){crate::task::stop_current(__ss);continue}if crate::task::has_eintr_signal() {
                    return Err(crate::errno::EINTR);
                }
                crate::task::block_current();
            }
        }
    }
}

pub fn write_master(idx: u8, src: &[u8], nonblock: bool) -> Result<usize, i64> {
    if src.is_empty() {
        return Ok(0);
    }
    let mut done = 0usize;
    let mut sig: Option<PendingSig> = None;
    loop {
        {
            let mut t = PAIRS.lock();
            let p = match t.get_mut(idx as usize) {
                Some(p) if p.used && p.master_open => p,
                _ => {
                    let s = sig;
                    drop(t);
                    deliver_sig(s);
                    return if done > 0 { Ok(done) } else { Err(crate::errno::EIO) };
                }
            };
            if p.had_slave && p.slave_count == 0 {
                let s = sig;
                drop(t);
                deliver_sig(s);
                return if done > 0 { Ok(done) } else { Err(crate::errno::EIO) };
            }
            let mut progress = false;
            while done < src.len() {
                if let Some(s) = input_byte(p, src[done]) {
                    if sig.is_none() {
                        sig = Some(s);
                    }
                }
                done += 1;
                progress = true;
                if p.inq_len >= INQ_SIZE {
                    break;
                }
                if done < src.len() && p.out_len >= OUTQ_SIZE {
                    break;
                }
                let _ = progress;
            }
            p.inq_readq.wake_all();
            if done < src.len() {
                if nonblock {
                    let s = sig;
                    drop(t);
                    deliver_sig(s);
                    return if done > 0 {
                        Ok(done)
                    } else {
                        Err(crate::errno::EAGAIN)
                    };
                }
                if p.spaceq.register().is_err() {
                    let s = sig;
                    drop(t);
                    deliver_sig(s);
                    return Ok(done);
                }
            } else {
                p.spaceq.wake_all();
            }
        }
        deliver_sig(sig);
        sig = None;
        if done >= src.len() {
            break;
        }
        if let Some(__ss)=crate::task::pending_stop_sig(){crate::task::stop_current(__ss);continue}if crate::task::has_eintr_signal() {
            return Ok(done);
        }
        crate::task::block_current();
    }
    Ok(done)
}

/* ---- slave side ---- */

fn fg_of(idx: usize) -> u32 {
    with_pair(idx, |p| p.fg_pgid).unwrap_or(0)
}

fn is_background(fg: u32) -> bool {
    if fg == 0 {
        return false;
    }
    crate::task::current_pgid() != fg
}

pub fn close_slave(idx: u8) {
    with_pair(idx as usize, |p| {
        if p.slave_count > 0 {
            p.slave_count -= 1;
        }
        p.inq_readq.wake_all();
        p.outq_readq.wake_all();
        p.spaceq.wake_all();
    });
    let mut t = PAIRS.lock();
    if (idx as usize) < MAX_PTYS && t[idx as usize].used && !t[idx as usize].master_open && t[idx as usize].slave_count == 0 {
        t[idx as usize].used = false;
    }
}

pub fn read_slave(idx: u8, dst: &mut [u8], nonblock: bool) -> Result<usize, i64> {
    if dst.is_empty() {
        return Ok(0);
    }
    loop {
        enum St {
            Data,
            Empty,
            Eio,
            Wait,
            WaitRaw { vmin: usize, vtime: usize },
        }
        let decision = with_pair(idx as usize, |p| {
            if !p.master_open || p.hungup {
                return St::Eio;
            }
            if p.term.c_lflag & ICANON != 0 {
                if p.canon_avail > 0 || p.eof_pending {
                    return St::Data;
                }
                return St::Wait;
            }
            let vmin = p.term.c_cc[VMIN] as usize;
            let vtime = p.term.c_cc[VTIME] as usize;
            if p.inq_len == 0 {
                if vmin == 0 && vtime == 0 {
                    return St::Empty;
                }
                return St::WaitRaw { vmin, vtime };
            }
            St::Data
        })
        .ok_or(crate::errno::EBADF)?;
        match decision {
            St::Eio => return Err(crate::errno::EIO),
            St::Empty => return Ok(0),
            St::Data => {
                let fg = fg_of(idx as usize);
                if is_background(fg) {
                    let pg = crate::task::current_pgid();
                    let _ = crate::task::signal_pgrp_fg(pg, crate::signal::SIGTTIN);
                    return Err(crate::errno::EIO);
                }
                let mut t = PAIRS.lock();
                let p = match t.get_mut(idx as usize) {
                    Some(p) if p.used && p.master_open && !p.hungup => p,
                    _ => return Err(crate::errno::EIO),
                };
                if p.term.c_lflag & ICANON != 0 {
                    if p.eof_pending && p.canon_avail == 0 {
                        p.eof_pending = false;
                        return Ok(0);
                    }
                }
                let mut n = core::cmp::min(p.inq_len, dst.len());
                if p.term.c_lflag & ICANON != 0 {
                    n = core::cmp::min(n, p.canon_avail);
                }
                let mut out_n = 0usize;
                while out_n < n {
                    let c = core::cmp::min(n - out_n, 512);
                    for i in 0..c {
                        dst[out_n + i] = p.inq[(p.inq_head + out_n + i) % INQ_SIZE];
                    }
                    out_n += c;
                }
                p.inq_head = (p.inq_head + n) % INQ_SIZE;
                p.inq_len -= n;
                if p.term.c_lflag & ICANON != 0 {
                    p.canon_avail -= n;
                }
                p.spaceq.wake_all();
                drop(t);
                return Ok(n);
            }
            St::Wait => {
                let fg = fg_of(idx as usize);
                if is_background(fg) {
                    let pg = crate::task::current_pgid();
                    let _ = crate::task::signal_pgrp_fg(pg, crate::signal::SIGTTIN);
                    return Err(crate::errno::EIO);
                }
                if nonblock {
                    return Err(crate::errno::EAGAIN);
                }
                let registered = with_pair(idx as usize, |p| p.inq_readq.register().is_ok()).unwrap_or(false);
                if !registered {
                    return Err(crate::errno::EAGAIN);
                }
                if let Some(__ss)=crate::task::pending_stop_sig(){crate::task::stop_current(__ss);continue}if crate::task::has_eintr_signal() {
                    return Err(crate::errno::EINTR);
                }
                crate::task::block_current();
            }
            St::WaitRaw { vmin, vtime } => {
                let fg = fg_of(idx as usize);
                if is_background(fg) {
                    let pg = crate::task::current_pgid();
                    let _ = crate::task::signal_pgrp_fg(pg, crate::signal::SIGTTIN);
                    return Err(crate::errno::EIO);
                }
                if nonblock {
                    return Err(crate::errno::EAGAIN);
                }
                if vmin == 0 {
                    let end = crate::time::ticks_after_ns(vtime as u64 * 100_000_000);
                    loop {
                        let have = with_pair(idx as usize, |p| {
                            if !p.master_open || p.hungup {
                                return -1;
                            }
                            p.inq_len as i64
                        })
                        .unwrap_or(-1);
                        if have != 0 {
                            break;
                        }
                        if crate::arch::x86_64::apic::ticks() >= end {
                            return Ok(0);
                        }
                        let registered =
                            with_pair(idx as usize, |p| p.inq_readq.register().is_ok()).unwrap_or(false);
                        if !registered {
                            return Err(crate::errno::EAGAIN);
                        }
                        if let Some(__ss)=crate::task::pending_stop_sig(){crate::task::stop_current(__ss);continue}if crate::task::has_eintr_signal() {
                            return Err(crate::errno::EINTR);
                        }
                        crate::task::block_current();
                    }
                    continue;
                }
                let registered = with_pair(idx as usize, |p| p.inq_readq.register().is_ok()).unwrap_or(false);
                if !registered {
                    return Err(crate::errno::EAGAIN);
                }
                if let Some(__ss)=crate::task::pending_stop_sig(){crate::task::stop_current(__ss);continue}if crate::task::has_eintr_signal() {
                    return Err(crate::errno::EINTR);
                }
                crate::task::block_current();
            }
        }
    }
}

pub fn write_slave(idx: u8, src: &[u8], nonblock: bool) -> Result<usize, i64> {
    if src.is_empty() {
        return Ok(0);
    }
    let fg = fg_of(idx as usize);
    if is_background(fg) {
        let tostop = with_pair(idx as usize, |p| p.term.c_lflag & TOSTOP != 0).unwrap_or(false);
        if tostop {
            let pg = crate::task::current_pgid();
            let _ = crate::task::signal_pgrp_fg(pg, crate::signal::SIGTTOU);
            return Err(crate::errno::EIO);
        }
    }
    let mut done = 0usize;
    while done < src.len() {
        let mut stalled = false;
        {
            let mut t = PAIRS.lock();
            let p = match t.get_mut(idx as usize) {
                Some(p) if p.used && p.master_open && !p.hungup => p,
                _ => {
                    return if done > 0 {
                        Ok(done)
                    } else {
                        Err(crate::errno::EIO)
                    }
                }
            };
            if p.stopped {
                if nonblock {
                    return if done > 0 { Ok(done) } else { Err(crate::errno::EAGAIN) };
                }
                if p.spaceq.register().is_err() {
                    return Ok(done);
                }
                stalled = true;
            } else {
                while done < src.len() {
                    let mut c = src[done];
                    if p.term.c_oflag & OPOST != 0 {
                        if c == b'\n' && p.term.c_oflag & ONLCR != 0 {
                            if p.out_len + 1 >= OUTQ_SIZE {
                                break;
                            }
                            out_put(p, b'\r');
                            out_put(p, b'\n');
                            done += 1;
                            continue;
                        }
                        if c == b'\r' && p.term.c_oflag & OCRNL != 0 {
                            c = b'\n';
                        }
                    }
                    if !out_put(p, c) {
                        break;
                    }
                    done += 1;
                }
                if done < src.len() {
                    if nonblock {
                        p.outq_readq.wake_all();
                        drop(t);
                        return if done > 0 {
                            Ok(done)
                        } else {
                            Err(crate::errno::EAGAIN)
                        };
                    }
                    if p.spaceq.register().is_err() {
                        p.outq_readq.wake_all();
                        drop(t);
                        return Ok(done);
                    }
                    stalled = true;
                }
                p.outq_readq.wake_all();
            }
        }
        if done >= src.len() {
            break;
        }
        if !stalled {
            break;
        }
        if let Some(__ss)=crate::task::pending_stop_sig(){crate::task::stop_current(__ss);continue}if crate::task::has_eintr_signal() {
            return Ok(done);
        }
        crate::task::block_current();
    }
    Ok(done)
}

/* ---- termios helpers ---- */

fn termios_to_user(dst: u64, t: &Termios) -> Result<(), i64> {
    let mut b = [0u8; 49];
    b[0..4].copy_from_slice(&t.c_iflag.to_ne_bytes());
    b[4..8].copy_from_slice(&t.c_oflag.to_ne_bytes());
    b[8..12].copy_from_slice(&t.c_cflag.to_ne_bytes());
    b[12..16].copy_from_slice(&t.c_lflag.to_ne_bytes());
    b[16] = t.c_line;
    b[17..49].copy_from_slice(&t.c_cc);
    crate::usercopy::copy_to_user(dst as usize, &b).map_err(|_| crate::errno::EFAULT)
}

fn termios_from_user(src: u64) -> Result<Termios, i64> {
    let mut b = [0u8; 49];
    crate::usercopy::copy_from_user(&mut b, src as usize).map_err(|_| crate::errno::EFAULT)?;
    let mut cc = [0u8; 32];
    cc.copy_from_slice(&b[17..49]);
    Ok(Termios {
        c_iflag: u32::from_ne_bytes([b[0], b[1], b[2], b[3]]),
        c_oflag: u32::from_ne_bytes([b[4], b[5], b[6], b[7]]),
        c_cflag: u32::from_ne_bytes([b[8], b[9], b[10], b[11]]),
        c_lflag: u32::from_ne_bytes([b[12], b[13], b[14], b[15]]),
        c_line: b[16],
        c_cc: cc,
    })
}

fn winsize_to_user(dst: u64, w: &Winsize) -> Result<(), i64> {
    let mut b = [0u8; 8];
    b[0..2].copy_from_slice(&w.ws_row.to_ne_bytes());
    b[2..4].copy_from_slice(&w.ws_col.to_ne_bytes());
    b[4..6].copy_from_slice(&w.ws_xpixel.to_ne_bytes());
    b[6..8].copy_from_slice(&w.ws_ypixel.to_ne_bytes());
    crate::usercopy::copy_to_user(dst as usize, &b).map_err(|_| crate::errno::EFAULT)
}

fn winsize_from_user(src: u64) -> Result<Winsize, i64> {
    let mut b = [0u8; 8];
    crate::usercopy::copy_from_user(&mut b, src as usize).map_err(|_| crate::errno::EFAULT)?;
    Ok(Winsize {
        ws_row: u16::from_ne_bytes([b[0], b[1]]),
        ws_col: u16::from_ne_bytes([b[2], b[3]]),
        ws_xpixel: u16::from_ne_bytes([b[4], b[5]]),
        ws_ypixel: u16::from_ne_bytes([b[6], b[7]]),
    })
}

/* ---- ioctls ---- */

fn drain_output(idx: usize) -> Result<(), i64> {
    loop {
        let empty = with_pair(idx, |p| p.out_len == 0 || !p.master_open || p.hungup).unwrap_or(true);
        if empty {
            return Ok(());
        }
        if let Some(__ss)=crate::task::pending_stop_sig(){crate::task::stop_current(__ss);continue}if crate::task::has_eintr_signal() {
            return Err(crate::errno::EINTR);
        }
        crate::task::sleep_until(crate::time::ticks_after_ns(1_000_000));
    }
}

fn ioctl_common(idx: usize, cmd: u64, arg: u64, is_master: bool) -> Result<i64, i64> {
    match cmd {
        TCGETS => {
            if arg == 0 {
                return Err(crate::errno::EFAULT);
            }
            let t = with_pair(idx, |p| p.term).ok_or(crate::errno::EBADF)?;
            termios_to_user(arg, &t)?;
            Ok(0)
        }
        TCSETS | TCSETSW | TCSETSF => {
            if arg == 0 {
                return Err(crate::errno::EFAULT);
            }
            if cmd == TCSETSW {
                drain_output(idx)?;
            }
            let nt = termios_from_user(arg)?;
            with_pair(idx, |p| {
                p.term = nt;
                if cmd == TCSETSF {
                    p.inq_len = 0;
                    p.inq_head = 0;
                    p.line_len = 0;
                    p.canon_avail = 0;
                    p.eof_pending = false;
                    p.spaceq.wake_all();
                }
            })
            .ok_or(crate::errno::EBADF)?;
            Ok(0)
        }
        TIOCGWINSZ => {
            if arg == 0 {
                return Err(crate::errno::EFAULT);
            }
            let w = with_pair(idx, |p| p.win).ok_or(crate::errno::EBADF)?;
            winsize_to_user(arg, &w)?;
            Ok(0)
        }
        TIOCSWINSZ => {
            if arg == 0 {
                return Err(crate::errno::EFAULT);
            }
            let nw = winsize_from_user(arg)?;
            let changed = with_pair(idx, |p| {
                let ch = p.win.ws_row != nw.ws_row || p.win.ws_col != nw.ws_col;
                p.win = nw;
                (ch, p.fg_pgid)
            })
            .ok_or(crate::errno::EBADF)?;
            if changed.0 && changed.1 != 0 {
                let _ = crate::task::signal_pgrp_fg(changed.1, crate::signal::SIGWINCH);
            }
            Ok(0)
        }
        TIOCSPGRP => {
            if arg == 0 {
                return Err(crate::errno::EFAULT);
            }
            let mut b = [0u8; 4];
            crate::usercopy::copy_from_user(&mut b, arg as usize).map_err(|_| crate::errno::EFAULT)?;
            let pg = u32::from_ne_bytes(b);
            with_pair(idx, |p| {
                p.fg_pgid = pg;
            })
            .ok_or(crate::errno::EBADF)?;
            Ok(0)
        }
        TIOCGPGRP => {
            if arg == 0 {
                return Err(crate::errno::EFAULT);
            }
            let fg = with_pair(idx, |p| p.fg_pgid).ok_or(crate::errno::EBADF)?;
            crate::usercopy::copy_to_user(arg as usize, &fg.to_ne_bytes()).map_err(|_| crate::errno::EFAULT)?;
            Ok(0)
        }
        TIOCSCTTY => {
            if is_master {
                return Err(crate::errno::ENOTTY);
            }
            let steal = arg != 0;
            let me = crate::task::current_pid();
            let sid = crate::task::current_sid();
            if me != sid {
                return Err(crate::errno::EPERM);
            }
            let has: bool = crate::task::with_current_process(|p| p.ctty != 0).unwrap_or(true);
            if has && !steal {
                return Err(crate::errno::EPERM);
            }
            crate::task::with_current_process(|p| {
                p.ctty = (idx as u32) + 1;
            });
            with_pair(idx, |p| {
                p.sid = sid;
            });
            Ok(0)
        }
        TIOCNCTTY => {
            let cur: u32 = crate::task::with_current_process(|p| p.ctty).unwrap_or(0);
            if cur == (idx as u32) + 1 {
                crate::task::with_current_process(|p| {
                    p.ctty = 0;
                });
            }
            Ok(0)
        }
        TIOCSTI => {
            if arg == 0 {
                return Err(crate::errno::EFAULT);
            }
            let mut b = [0u8; 1];
            crate::usercopy::copy_from_user(&mut b, arg as usize).map_err(|_| crate::errno::EFAULT)?;
            let mut sig: Option<PendingSig> = None;
            with_pair(idx, |p| {
                if p.inq_len < INQ_SIZE {
                    if let Some(s) = input_byte(p, b[0]) {
                        if sig.is_none() {
                            sig = Some(s);
                        }
                    }
                    p.inq_readq.wake_all();
                }
            });
            deliver_sig(sig);
            Ok(0)
        }
        TIOCGSID => {
            if arg == 0 {
                return Err(crate::errno::EFAULT);
            }
            let sid = with_pair(idx as usize, |p| p.sid).ok_or(crate::errno::EBADF)?;
            if sid == 0 {
                return Err(crate::errno::ENXIO);
            }
            match crate::usercopy::copy_to_user(arg as usize, &sid.to_ne_bytes()) {
                Ok(()) => Ok(sid as i64),
                Err(e) => Err(e),
            }
        }
        FIONREAD | TIOCINQ => {
            if arg == 0 {
                return Err(crate::errno::EFAULT);
            }
            let n = with_pair(idx, |p| {
                if is_master {
                    p.out_len as u32
                } else if p.term.c_lflag & ICANON != 0 {
                    core::cmp::min(p.canon_avail, p.inq_len) as u32
                } else {
                    p.inq_len as u32
                }
            })
            .ok_or(crate::errno::EBADF)?;
            crate::usercopy::copy_to_user(arg as usize, &n.to_ne_bytes()).map_err(|_| crate::errno::EFAULT)?;
            Ok(0)
        }
        TIOCOUTQ => {
            if arg == 0 {
                return Err(crate::errno::EFAULT);
            }
            let n = with_pair(idx, |p| p.out_len as u32).ok_or(crate::errno::EBADF)?;
            crate::usercopy::copy_to_user(arg as usize, &n.to_ne_bytes()).map_err(|_| crate::errno::EFAULT)?;
            Ok(0)
        }
        TCFLSH => {
            let mut b = [0u8; 4];
            crate::usercopy::copy_from_user(&mut b, arg as usize).map_err(|_| crate::errno::EFAULT)?;
            match u32::from_ne_bytes(b) {
                TCIFLUSH | TCIOFLUSH => {
                    with_pair(idx, |p| {
                        p.inq_len = 0;
                        p.inq_head = 0;
                        p.line_len = 0;
                        p.canon_avail = 0;
                        p.eof_pending = false;
                        p.spaceq.wake_all();
                        p.inq_readq.wake_all();
                    });
                }
                _ => {}
            }
            match u32::from_ne_bytes(b) {
                TCOFLUSH | TCIOFLUSH => {
                    with_pair(idx, |p| {
                        p.out_len = 0;
                        p.out_head = 0;
                        p.spaceq.wake_all();
                        p.outq_readq.wake_all();
                    });
                }
                _ => {}
            }
            Ok(0)
        }
        TCXONC => {
            let mut b = [0u8; 4];
            crate::usercopy::copy_from_user(&mut b, arg as usize).map_err(|_| crate::errno::EFAULT)?;
            match u32::from_ne_bytes(b) {
                TCOOFF => {
                    with_pair(idx, |p| p.stopped = true);
                }
                TCOON => {
                    with_pair(idx, |p| {
                        p.stopped = false;
                        p.spaceq.wake_all();
                    });
                }
                TCIOFF => {
                    with_pair(idx, |p| {
                        let v = p.term.c_cc[VSTOP];
                        if v != 0 {
                            let _ = out_put(p, v);
                            p.outq_readq.wake_all();
                        }
                    });
                }
                TCION => {
                    with_pair(idx, |p| {
                        let v = p.term.c_cc[VSTART];
                        if v != 0 {
                            let _ = out_put(p, v);
                            p.outq_readq.wake_all();
                        }
                    });
                }
                _ => return Err(crate::errno::EINVAL),
            }
            Ok(0)
        }
        _ => Err(crate::errno::ENOTTY),
    }
}

pub fn ioctl_master(idx: u8, cmd: u64, arg: u64) -> i64 {
    match cmd {
        TIOCGPTN => {
            if arg == 0 {
                return crate::errno::neg(crate::errno::EFAULT);
            }
            let v = idx as u32;
            return match crate::usercopy::copy_to_user(arg as usize, &v.to_ne_bytes()) {
                Ok(()) => 0,
                Err(e) => crate::errno::neg(e),
            };
        }
        TIOCSPTLCK => {
            if arg == 0 {
                return crate::errno::neg(crate::errno::EFAULT);
            }
            let mut b = [0u8; 4];
            if crate::usercopy::copy_from_user(&mut b, arg as usize).is_err() {
                return crate::errno::neg(crate::errno::EFAULT);
            }
            let lock_it = u32::from_ne_bytes(b) != 0;
            match with_pair(idx as usize, |p| p.locked = lock_it) {
                Some(_) => 0,
                None => crate::errno::neg(crate::errno::EBADF),
            }
        }
        TIOCGPTLCK => {
            if arg == 0 {
                return crate::errno::neg(crate::errno::EFAULT);
            }
            let v = match with_pair(idx as usize, |p| p.locked as u32) {
                Some(v) => v,
                None => return crate::errno::neg(crate::errno::EBADF),
            };
            match crate::usercopy::copy_to_user(arg as usize, &v.to_ne_bytes()) {
                Ok(()) => 0,
                Err(e) => crate::errno::neg(e),
            }
        }
        TIOCGSID => match ioctl_common(idx as usize, cmd, arg, true) {
            Ok(v) => v,
            Err(e) => crate::errno::neg(e),
        },
        _ => match ioctl_common(idx as usize, cmd, arg, true) {
            Ok(v) => v,
            Err(e) => crate::errno::neg(e),
        },
    }
}

pub fn ioctl_slave(idx: u8, cmd: u64, arg: u64) -> i64 {
    match ioctl_common(idx as usize, cmd, arg, false) {
        Ok(v) => v,
        Err(e) => crate::errno::neg(e),
    }
}

/* ---- poll ---- */

pub fn poll_master_readable(idx: u8) -> bool {
    with_pair(idx as usize, |p| p.out_len > 0 || !p.master_open || (p.had_slave && p.slave_count == 0)).unwrap_or(false)
}

pub fn poll_master_writable(idx: u8) -> bool {
    with_pair(idx as usize, |p| p.out_len < OUTQ_SIZE).unwrap_or(false)
}

pub fn poll_slave_readable(idx: u8) -> bool {
    with_pair(idx as usize, |p| {
        if !p.master_open || p.hungup {
            return true;
        }
        if p.term.c_lflag & ICANON != 0 {
            p.canon_avail > 0 || p.eof_pending
        } else {
            p.inq_len > 0
        }
    })
    .unwrap_or(false)
}

pub fn poll_slave_writable(idx: u8) -> bool {
    with_pair(idx as usize, |p| !p.stopped && p.out_len < OUTQ_SIZE && p.master_open && !p.hungup).unwrap_or(false)
}

/* ---- /dev/tty routing: current process's controlling terminal ---- */

pub fn ctty_slave() -> Option<u8> {
    let c = crate::task::with_current_process(|p| p.ctty).unwrap_or(0);
    if c == 0 {
        None
    } else {
        Some((c - 1) as u8)
    }
}

pub fn dev_tty_read(dst: &mut [u8], nonblock: bool) -> Result<usize, i64> {
    match ctty_slave() {
        Some(i) => read_slave(i, dst, nonblock),
        None => Ok(0),
    }
}

pub fn dev_tty_write(src: &[u8], nonblock: bool) -> Result<usize, i64> {
    match ctty_slave() {
        Some(i) => write_slave(i, src, nonblock),
        None => {
            crate::console::write_bytes(src);
            Ok(src.len())
        }
    }
}

pub fn dev_tty_ioctl(cmd: u64, arg: u64) -> i64 {
    match ctty_slave() {
        Some(i) => ioctl_slave(i, cmd, arg),
        None => crate::errno::neg(crate::errno::ENXIO),
    }
}

pub fn dev_tty_poll_readable() -> bool {
    match ctty_slave() {
        Some(i) => poll_slave_readable(i),
        None => true,
    }
}
