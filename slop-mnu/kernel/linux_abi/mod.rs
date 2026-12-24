pub mod nr; pub mod stack; pub mod types;
use crate::errno; use core::mem::size_of; use types::*;

#[repr(C)] struct UtsName { sysname:[u8;65], nodename:[u8;65], release:[u8;65], version:[u8;65], machine:[u8;65], domainname:[u8;65] }

static mut HOSTNAME:[u8;65]=[0;65];
fn hostname_init(){unsafe{HOSTNAME[..4].copy_from_slice(b"slop");}}
fn hostname_bytes()->[u8;65]{let h=unsafe{HOSTNAME}; if h[0]==0 { let mut d=[0u8;65]; d[..4].copy_from_slice(b"slop"); d } else { h } }
pub fn dispatch(n:u64,a:[u64;6])->i64 {
 let r=dispatch_inner(n,a);
 crate::linux_compat::run_linux_workqueue();
 crate::linux_compat::drain_linux_vma_closes();
 r
}
fn dispatch_inner(n:u64,a:[u64;6])->i64 {
 if crate::task::with_current_process(|p|p.seccomp_mode).unwrap_or(0)==1 {
   match n { nr::READ|nr::WRITE|nr::EXIT|nr::RT_SIGRETURN=>{}, _=>crate::task::exit_signal(9), }
 }
 if crate::task::with_current_process(|p|p.seccomp_mode).unwrap_or(0)==2 {
  let (filter,len)=crate::task::with_current_process(|p|(p.seccomp_filter,p.seccomp_filter_len)).unwrap_or((0,0));
  if filter!=0 && len>0 {
   let data=SeccompData{nr:n as i32,arch:0xc000003e,ip:0,args:a};
   let action=seccomp_eval(crate::arch::x86_64::phys::phys_to_virt(filter as u64)as *const SockFilter,len as usize,&data);
    match action&0xffff0000 {
     0x80000000|0x00000000=>crate::task::exit_signal(9),
     0x00050000=>{let e=((action&0xffff)as i64).min(4095);return errno::neg(if e==0{errno::EPERM}else{e})},
     0x00030000=>crate::task::exit_signal(31),
     0x7fff0000|0x7ffc0000=>{},
     0x7ff00000|0x7fc00000=>return errno::neg(errno::ENOSYS),
     _ => crate::task::exit_signal(9),
   }
  }
 }
 match n {
    nr::READ=>sys_read(a[0],a[1],a[2]), nr::WRITE=>sys_write(a[0],a[1],a[2]), nr::CLOSE=>sys_close(a[0]),
    nr::OPEN=>sys_open(a[0],a[1],a[2]), nr::CREAT=>sys_creat(a[0],a[1]),
    nr::FSYNC=>sys_fsync(a[0] as usize), nr::FDATASYNC=>sys_fsync(a[0] as usize),
    nr::EVENTFD2=>sys_eventfd2(a[0],a[1]), nr::TIMERFD_CREATE=>sys_timerfd_create(a[0] as i32,a[1]),
    nr::TIME=>sys_time(a[0]), nr::TGKILL=>sys_tgkill(a[0] as u32,a[1] as u32,a[2] as i32), nr::TKILL=>sys_tgkill(crate::task::current_tgid(),a[0] as u32,a[1] as i32),
    nr::RT_SIGPENDING=>sys_rt_sigpending(a[0],a[1]), nr::RT_SIGTIMEDWAIT=>sys_rt_sigtimedwait(a[0],a[1],a[2],a[3]),
    nr::GETPRIORITY=>0, nr::SETPRIORITY=>0, nr::PAUSE=>sys_pause(), nr::ALARM=>sys_alarm(a[0]),
    nr::GETITIMER=>sys_getitimer(a[0],a[1]), nr::SETITIMER=>sys_setitimer(a[0],a[1],a[2]),
    nr::STAT=>sys_stat(a[0],a[1]), nr::LSTAT=>sys_lstat(a[0],a[1]), nr::UNLINK=>sys_unlink(a[0]),
    nr::SYMLINK=>sys_symlink(a[0],a[1]), nr::LINK=>sys_link(a[0],a[1]),
    nr::SYMLINKAT=>sys_symlinkat(a[0],a[1] as i64,a[2]), nr::LINKAT=>sys_linkat((a[0] as u32 as i32) as i64,a[1],a[2] as i64,a[3],a[4]),
    nr::FSTAT=>sys_fstat(a[0],a[1]), nr::LSEEK=>sys_lseek(a[0],a[1] as i64,a[2]),
    nr::OPENAT=>sys_openat((a[0] as u32 as i32) as i64,a[1],a[2],a[3]), nr::NEWFSTATAT=>sys_newfstatat((a[0] as u32 as i32) as i64,a[1],a[2],a[3]),
    nr::MMAP=>{crate::slop_stats::mmap_call();mmap_dispatch(a)},
    nr::MPROTECT=>proc_vm_unit(|p|p.mprotect(a[0] as usize,a[1] as usize,a[2])),
    nr::MUNMAP=>{crate::slop_stats::munmap_call();proc_vm_unit(|p|p.munmap(a[0] as usize,a[1] as usize))}, nr::BRK=>{crate::slop_stats::brk_call();proc_vm_u64(|p|Ok(p.brk(a[0])))},
    nr::SCHED_YIELD=>{crate::task::yield_now();0}, nr::GETPID=>crate::task::current_tgid() as i64, nr::GETTID=>crate::task::current_pid() as i64, nr::GETPPID=>crate::task::current_ppid() as i64,
    nr::EXECVE=>sys_execve(a[0],a[1],a[2]),
    nr::GETUID=>sys_getuid(), nr::GETGID=>sys_getgid(), nr::GETEUID=>sys_geteuid(), nr::GETEGID=>sys_getegid(),
    nr::SETUID=>sys_setuid(a[0] as u32), nr::SETGID=>sys_setgid(a[0] as u32), nr::SETREUID=>sys_setreuid(a[0] as u32,a[1] as u32),
    nr::SETREGID=>sys_setregid(a[0] as u32,a[1] as u32), nr::GETGROUPS=>sys_getgroups(a[0] as i32,a[1]),
    nr::SETGROUPS=>sys_setgroups(a[0] as usize,a[1]), nr::SETRESUID=>sys_setresuid(a[0] as u32,a[1] as u32,a[2] as u32),
    nr::GETRESUID=>sys_getresuid(a[0],a[1],a[2]), nr::SETRESGID=>sys_setresgid(a[0] as u32,a[1] as u32,a[2] as u32),
    nr::GETRESGID=>sys_getresgid(a[0],a[1],a[2]), nr::CAPGET=>sys_capget(a[0],a[1]), nr::CAPSET=>sys_capset(a[0],a[1]),
    nr::UMASK=>sys_umask(a[0] as u32), nr::UNSHARE=>sys_unshare(a[0]), nr::SETNS=>0,
    nr::SECCOMP=>sys_seccomp(a[0] as u32,a[1] as u32,a[2]),
    nr::INOTIFY_INIT=>sys_inotify_init(), nr::INOTIFY_INIT1=>sys_inotify_init1(a[0]), nr::INOTIFY_ADD_WATCH=>sys_inotify_add_watch(a[0] as usize,a[1],a[2]),
    nr::MEMFD_CREATE=>sys_memfd_create(a[0],a[1]), nr::TIMERFD_SETTIME=>sys_timerfd_settime(a[0] as usize,a[1],a[2],a[3]), nr::TIMERFD_GETTIME=>sys_timerfd_gettime(a[0] as usize,a[1]),
    nr::INOTIFY_RM_WATCH=>sys_inotify_rm_watch(a[0] as usize,a[1] as i32),
    nr::SIGNALFD4=>sys_signalfd4(a[0] as i32,a[1],a[2],a[3]),
    nr::MOUNT=>sys_mount(a[0],a[1],a[2],a[3],a[4]), nr::UMOUNT2=>sys_umount2(a[0],a[1]),
    nr::PIVOT_ROOT=>sys_pivot_root(a[0],a[1]), nr::CHROOT=>sys_chroot(a[0]),
    nr::SETHOSTNAME=>sys_sethostname(a[0],a[1]), nr::SETDOMAINNAME=>sys_setdomainname(a[0],a[1]),
    nr::REBOOT=>errno::neg(errno::EPERM), nr::IOPERM=>errno::neg(errno::EPERM), nr::IOPL=>errno::neg(errno::EPERM),
    nr::INIT_MODULE=>crate::module::sys_init_module(a[0] as usize,a[1] as usize),
    nr::DELETE_MODULE=>crate::module::sys_delete_module(a[0] as usize,a[1]),
    nr::FINIT_MODULE=>crate::module::sys_finit_module(a[0] as usize,a[1] as usize,a[2]),
    nr::SYSLOG=>0, nr::PERSONALITY=>0,
    nr::UNAME=>sys_uname(a[0]), nr::ARCH_PRCTL=>sys_arch_prctl(a[0],a[1]),
    nr::SET_TID_ADDRESS=>sys_set_tid_address(a[0]),
    nr::CLONE=>sys_clone(a), nr::WAIT4=>sys_wait4((a[0] as u32 as i32) as i64,a[1],a[2],a[3]),
    nr::KILL=>sys_kill(a[0] as u32,a[1] as i32),
    nr::RT_SIGACTION=>sys_rt_sigaction(a[0] as i32,a[1],a[2]),
    nr::SIGQUEUE=>sys_sigqueue(a[0] as u32,a[1] as i32,a[2]),
    nr::RT_SIGQUEUEINFO=>sys_rt_sigqueueinfo(a[0] as u32,a[1] as i32,a[2],a[3]),
    nr::RT_SIGPROCMASK=>sys_rt_sigprocmask(a[0],a[1],a[2]),
    nr::RT_SIGRETURN=>sys_rt_sigreturn(),
    nr::PIPE=>sys_pipe(a[0],0), nr::PIPE2=>sys_pipe(a[0],a[1]),
    nr::DUP2=>fd_result(crate::fd::dup2(a[0] as usize,a[1] as usize)), nr::DUP3=>sys_dup3(a[0] as usize,a[1] as usize,a[2]),
    nr::FCNTL=>sys_fcntl(a[0] as usize,a[1],a[2]),
    nr::FLOCK=>sys_flock(a[0] as usize,a[1]),
    nr::SET_ROBUST_LIST=>sys_set_robust_list(a[0],a[1]), nr::GET_ROBUST_LIST=>sys_get_robust_list(a[0] as u32,a[1],a[2]), nr::PRLIMIT64=>sys_prlimit(a),
    nr::CLOCK_GETTIME=>sys_clock_gettime(a[0],a[1]), nr::NANOSLEEP=>sys_nanosleep(a[0],a[1]),
    nr::GETRANDOM=>sys_getrandom(a[0],a[1],a[2]),
    nr::READV=>sys_readv(a[0],a[1],a[2] as i32),
    nr::WRITEV=>sys_writev(a[0],a[1],a[2] as i32),
    nr::GETDENTS64=>{let t0=crate::time::monotonic_ns();let r=sys_getdents64(a[0],a[1],a[2] as i32);crate::slop_stats::getdents_time(crate::time::monotonic_ns().saturating_sub(t0));r},
    nr::FUTEX=>sys_futex(a[0],a[1] as i32,a[2] as i32,a[3],a[4] as u64,a[5] as i32),
    nr::UNLINKAT=>sys_unlinkat((a[0] as u32 as i32) as i64,a[1],a[2]),
    nr::STATX=>sys_statx((a[0] as u32 as i32) as i64,a[1],a[2],a[3],a[4]),
    nr::MREMAP=>proc_vm_result(|p|p.mremap(a[0] as usize,a[1] as usize,a[2] as usize,a[3] as u64,a[4])),
    nr::MADVISE=>proc_vm_result(|p|p.madvise(a[0] as usize,a[1] as usize,a[2])),
    nr::MEMBARRIER=>0,
    /* rseq is not implemented: Linux reports ENOSYS so libc falls back to a
       registration-free thread-local storage path. */
    nr::RSEQ=>errno::neg(errno::ENOSYS),
    nr::PKEY_ALLOC=>0,
    nr::WAITID=>sys_waitid(a[0] as i32,a[1],a[2],a[3] as i32,a[4]),
    nr::READLINKAT=>sys_readlinkat((a[0] as u32 as i32) as i64,a[1],a[2],a[3]),
    nr::FACCESSAT=>sys_faccessat((a[0] as u32 as i32) as i64,a[1],a[2],a[3]),
    nr::FACCESSAT2=>sys_faccessat((a[0] as u32 as i32) as i64,a[1],a[2],a[3]),
    nr::ACCESS=>sys_faccessat(-100,a[0],a[1],0),
    nr::EXECVEAT=>sys_execveat((a[0] as u32 as i32) as i64,a[1],a[2],a[3],a[4]),
    nr::SCHED_GETAFFINITY=>sys_sched_getaffinity(a[0] as u32,a[1] as usize,a[2]),
    nr::SCHED_GET_PRIORITY_MAX=>sys_sched_priority(a[0],true), nr::SCHED_GET_PRIORITY_MIN=>sys_sched_priority(a[0],false),
    nr::POLL=>sys_poll(a[0],a[1] as i32,a[2] as i32),
    nr::PPOLL=>sys_ppoll(a[0],a[1] as i32,a[2],a[3]),
    nr::RT_SIGSUSPEND=>sys_rt_sigsuspend(a[0]),
    nr::SIGALTSTACK=>sys_sigaltstack(a[0],a[1]),
    nr::GETDENTS=>{let t0=crate::time::monotonic_ns();let r=sys_getdents64(a[0],a[1],a[2] as i32);crate::slop_stats::getdents_time(crate::time::monotonic_ns().saturating_sub(t0));r},
    nr::PREAD64=>sys_pread64(a[0],a[1],a[2] as i32,a[3] as i64),
    nr::PWRITE64=>sys_pwrite64(a[0],a[1],a[2] as i32,a[3] as i64),
    nr::EPOLL_CREATE1=>sys_epoll_create1(a[0]),
    nr::EPOLL_CTL=>sys_epoll_ctl(a[0] as usize,a[1] as i32,a[2] as usize,a[3]),
    nr::EPOLL_WAIT=>sys_epoll_wait(a[0] as usize,a[1],a[2] as i32,a[3] as i32),
    nr::EPOLL_PWAIT=>sys_epoll_wait(a[0] as usize,a[1],a[2] as i32,a[3] as i32),
    nr::TIMER_CREATE=>sys_timer_create(a[0] as i32,a[1],a[2]), nr::TIMER_SETTIME=>sys_timer_settime(a[0] as u32,a[1],a[2],a[3]), nr::TIMER_GETTIME=>sys_timer_gettime(a[0] as u32,a[1]), nr::TIMER_GETOVERRUN=>sys_timer_getoverrun(a[0] as u32), nr::TIMER_DELETE=>sys_timer_delete(a[0] as u32),
    nr::CLONE3=>sys_clone3(a[0]),
    nr::FORK=>sys_fork(),
    nr::VFORK=>sys_vfork(),
    nr::SOCKET=>sys_socket(a[0] as i32,a[1] as i32,a[2] as i32),
    nr::BIND=>sys_bind(a[0] as usize,a[1],a[2]),
    nr::SETSOCKOPT=>sys_setsockopt(a[0] as usize,a[1] as i32,a[2] as i32,a[3],a[4]),
    nr::GETSOCKOPT=>sys_getsockopt(a[0] as usize,a[1] as i32,a[2] as i32,a[3],a[4]),
    nr::SENDMSG=>sys_sendmsg(a[0] as usize,a[1],a[2] as i32),
    nr::RECVMSG=>sys_recvmsg(a[0] as usize,a[1],a[2] as i32),
    nr::ACCEPT4=>sys_accept4(a[0] as usize,a[1],a[2],a[3] as i32),
    nr::SENDMMSG=>sys_sendmmsg(a[0] as usize,a[1],a[2] as u32,a[3] as i32),
    nr::RECVMMSG=>sys_recvmmsg(a[0] as usize,a[1],a[2] as u32,a[3] as i32,a[4]),
    nr::LISTEN=>sys_listen(a[0] as usize,a[1] as i32),
    nr::ACCEPT=>sys_accept(a[0] as usize,a[1],a[2]),
    nr::CONNECT=>sys_connect(a[0] as usize,a[1],a[2]),
    nr::SENDTO=>sys_sendto(a[0] as usize,a[1],a[2] as usize,a[3],a[4],a[5]),
    nr::RECVFROM=>sys_recvfrom(a[0] as usize,a[1],a[2] as usize,a[3],a[4],a[5]),
    nr::SOCKETPAIR=>sys_socketpair(a[0] as i32,a[1] as i32,a[2] as i32,a[3]),
    nr::SHUTDOWN=>sys_shutdown(a[0] as usize,a[1] as i32),
    nr::GETSOCKNAME=>sys_getsockname(a[0] as usize,a[1],a[2]),
    nr::GETPEERNAME=>sys_getpeername(a[0] as usize,a[1],a[2]),
    nr::GETCWD=>sys_getcwd(a[0],a[1]),
    nr::STATFS=>sys_statfs(a[0],a[1]), nr::FSTATFS=>sys_fstatfs(a[0] as usize,a[1]),
    nr::READLINK=>sys_readlink(a[0],a[1],a[2]),
    nr::CLOSE_RANGE=>sys_close_range(a[0] as usize,a[1] as usize,a[2]),
    nr::FADVISE64=>0, nr::SYNC=>sys_sync(), nr::SYNCFS=>sys_syncfs(a[0] as usize), nr::GETCPU=>sys_getcpu(a[0],a[1]), nr::SCHED_SETAFFINITY=>0, nr::MINCORE=>sys_mincore(a[0],a[1],a[2]),
    nr::MLOCK2=>0, nr::PERSONALITY=>0, nr::NICE=>0, nr::SYNC_FILE_RANGE=>sys_sync_file_range(a[0] as usize,a[1],a[2],a[3]), nr::FALLOCATE=>sys_fallocate(a[0] as usize,a[1],a[2],a[3]),
    nr::SENDFILE=>sys_sendfile(a[0] as usize,a[1] as usize,a[2],a[3] as usize), nr::SPLICE=>sys_splice(a[0] as usize,a[1],a[2] as usize,a[3],a[4] as usize,a[5]), nr::TEE=>sys_tee(a[0] as usize,a[1] as usize,a[2] as usize,a[3]),
    nr::COPY_FILE_RANGE=>sys_copy_file_range(a[0] as usize,a[1],a[2] as usize,a[3],a[4] as usize,a[5]), nr::FUTIMESAT=>sys_futimesat((a[0] as u32 as i32) as i64,a[1],a[2]), nr::UTIMES=>sys_utimes(a[0],a[1]),
    nr::GETXATTR=>errno::neg(errno::ENODATA), nr::LGETXATTR=>errno::neg(errno::ENODATA), nr::FGETXATTR=>errno::neg(errno::ENODATA),
    nr::SETXATTR=>errno::neg(errno::EOPNOTSUPP), nr::LSETXATTR=>errno::neg(errno::EOPNOTSUPP), nr::FSETXATTR=>errno::neg(errno::EOPNOTSUPP),
    nr::LISTXATTR=>0, nr::LLISTXATTR=>0, nr::FLISTXATTR=>0,
    nr::REMOVEXATTR=>errno::neg(errno::ENODATA), nr::LREMOVEXATTR=>errno::neg(errno::ENODATA), nr::FREMOVEXATTR=>errno::neg(errno::ENODATA),
    nr::USERFAULTFD=>errno::neg(errno::ENOSYS), nr::MKNODAT=>sys_mknodat((a[0] as u32 as i32) as i64,a[1],a[2] as u32,a[3]),
    nr::SETPGID=>sys_setpgid(a[0] as u32,a[1] as u32), nr::GETPGID=>sys_getpgid(a[0] as u32),
    nr::SETSID=>sys_setsid(), nr::GETSID=>sys_getsid(a[0] as u32),
    nr::PRCTL=>sys_prctl(a[0] as i32,a[1],a[2],a[3],a[4]),
    nr::SYSINFO=>sys_sysinfo(a[0]),
    nr::MSYNC=>0, nr::MLOCK=>proc_result(|p|p.mlock(a[0] as usize,a[1] as usize)), nr::MUNLOCK=>proc_result(|p|p.munlock(a[0] as usize,a[1] as usize)), nr::MLOCKALL=>0, nr::MUNLOCKALL=>0,
    nr::CHDIR=>sys_chdir(a[0]), nr::FCHDIR=>sys_fchdir(a[0] as usize),
    nr::MKDIR=>sys_mkdir(a[0],a[1] as u32), nr::MKDIRAT=>sys_mkdirat((a[0] as u32 as i32) as i64,a[1],a[2] as u32),
    nr::RMDIR=>sys_rmdir(a[0]),
    nr::RENAME=>sys_rename(a[0],a[1]), nr::RENAMEAT=>sys_renameat((a[0] as u32 as i32) as i64,a[1],a[2] as i64,a[3]), nr::RENAMEAT2=>sys_renameat_flags((a[0] as u32 as i32) as i64,a[1],a[2] as i64,a[3],a[4]),
    nr::CHMOD=>sys_chmod(a[0],a[1] as u32), nr::FCHMOD=>sys_fchmod(a[0] as usize,a[1] as u32), nr::FCHMODAT=>sys_fchmodat((a[0] as u32 as i32) as i64,a[1],a[2] as u32,a[3]),
    nr::TRUNCATE=>sys_truncate(a[0],a[1]), nr::FTRUNCATE=>sys_ftruncate(a[0] as usize,a[1]),
    nr::DUP=>sys_dup(a[0] as usize),
    nr::GETTIMEOFDAY=>sys_gettimeofday(a[0],a[1]),
    nr::GETRLIMIT=>sys_getrlimit(a[0],a[1]), nr::SETRLIMIT=>sys_setrlimit(a[0],a[1]),
    nr::GETRUSAGE=>sys_getrusage(a[0],a[1]), nr::TIMES=>sys_times(a[0]),
    nr::CLOCK_GETRES=>sys_clock_getres(a[0],a[1]), nr::CLOCK_NANOSLEEP=>sys_clock_nanosleep(a[0],a[1],a[2],a[3]), nr::CLOCK_SETTIME=>sys_clock_settime(a[0],a[1]),
    nr::SELECT=>sys_select(a[0] as i32,a[1],a[2],a[3],a[4]),
    nr::PSELECT6=>sys_pselect6(a[0] as i32,a[1],a[2],a[3],a[4],a[5]),
    nr::UTIMENSAT=>sys_utimensat((a[0] as u32 as i32) as i64,a[1],a[2],a[3]),
    nr::CHOWN=>sys_chown(a[0],a[1]as u32,a[2]as u32), nr::FCHOWN=>sys_fchown(a[0]as usize,a[1]as u32,a[2]as u32), nr::LCHOWN=>sys_lchown(a[0],a[1]as u32,a[2]as u32), nr::FCHOWNAT=>sys_fchownat((a[0] as u32 as i32) as i64,a[1],a[2] as u32,a[3] as u32,a[4]),
    nr::UTIME=>sys_utime(a[0],a[1]),
    nr::IOCTL=>sys_ioctl(a[0] as usize,a[1],a[2]),
    nr::IO_URING_SETUP=>sys_io_uring_setup(a[0] as u32,a[1]), nr::IO_URING_ENTER=>sys_io_uring_enter(a[0] as usize,a[1] as u32,a[2] as u32,a[3] as u32,a[4],a[5]),
    nr::IO_URING_REGISTER=>sys_io_uring_register(a[0] as usize,a[1] as u32,a[2],a[3] as u32),
    nr::PIDFD_OPEN=>sys_pidfd_open(a[0] as u32,a[1]), nr::PIDFD_SEND_SIGNAL=>sys_pidfd_send_signal(a[0] as usize,a[1] as i32,a[2],a[3]),
    nr::PIDFD_GETFD=>errno::neg(errno::ENOSYS),
    nr::EXIT=>crate::task::exit(a[0] as i32), nr::EXIT_GROUP=>crate::task::exit_group(a[0] as i32), _=>errno::neg(errno::ENOSYS),
}}
fn fd_id(fd:u64)->Option<u32>{let r=crate::task::with_current_process(|p|p.fds.get(fd as usize)).flatten();r}

fn set_stat_times(st:&mut Stat,node:&crate::vfs::Inode){
 let (as_,an)=(node.atime_ns.div_euclid(1_000_000_000),node.atime_ns.rem_euclid(1_000_000_000));
 let (ms,mn)=(node.mtime_ns.div_euclid(1_000_000_000),node.mtime_ns.rem_euclid(1_000_000_000));
 let (cs,cn)=(node.ctime_ns.div_euclid(1_000_000_000),node.ctime_ns.rem_euclid(1_000_000_000));
 st.st_atime=as_;st.st_atime_nsec=an;st.st_mtime=ms;st.st_mtime_nsec=mn;st.st_ctime=cs;st.st_ctime_nsec=cn;
}
/// mmap with eager private-copy for writable file mappings.
/// process.rs rejects PROT_WRITE on file VMAs (no COW-file support there),
/// so emulate MAP_PRIVATE|PROT_WRITE by mapping anonymous memory and
/// pre-copying the file range (observably identical to demand-COW for a
/// private mapping; msync is correctly a no-op). SHARED|WRITE file maps
/// still fail honestly (write-back needs VMA support in process.rs).
fn mmap_dispatch(a:[u64;6])->i64{
 const MAP_FIXED:u64=0x10;const MAP_ANON:u64=0x20;const MAP_PRIVATE:u64=0x02;const MAP_SHARED:u64=0x01;
 let fl=a[3] & !0x800u64; /* MAP_DENYWRITE accepted but not enforced */
 let fd=(a[4] as u32 as i32) as i64;
 let anon=fl & MAP_ANON != 0;
 let writable=a[2] & 0x2 != 0;
 let shared=fl & MAP_SHARED != 0;
 if !anon {
  if let Some(id)=crate::task::with_current_process(|p|p.fds.get(fd as usize)).flatten(){
   if let Some(crate::fd::OpenKind::Drm(d))=crate::fd::kind(id){
    return match crate::drm::mmap_dumb(d,a[0] as usize,a[1] as usize,a[2],fl,a[5]){Ok(v)=>v as i64,Err(e)=>errno::neg(e)};
   }
   if matches!(crate::fd::kind(id),Some(crate::fd::OpenKind::CharDevice(_))){
    let base=match crate::task::with_current_vm(|p|p.reserve_device_mapping(a[0] as usize,a[1] as usize,a[2],fl)){
     Some(Ok(v))=>v,Some(Err(e))=>return errno::neg(e),None=>return errno::neg(errno::ESRCH),
    };
    return match crate::linux_compat::linux_char_mmap(id,base,a[1] as usize,a[2],fl,a[5]){
     Ok(vma)=>{crate::task::with_current_vm(|p|p.set_linux_vma(base,vma));base as i64}
     Err(e)=>{let _=crate::task::with_current_vm(|p|p.munmap(base,a[1] as usize));errno::neg(e)}
    };
   }
  }
 }
 let is_anon_file=crate::task::with_current_process(|p|{
  p.fds.get(fd as usize).and_then(|id|crate::fd::kind(id)).map_or(false,|k|matches!(k,crate::fd::OpenKind::IoUring))
 }).unwrap_or(false);
 let emulated_file = !anon && !is_anon_file && fd>=0 && crate::task::with_current_process(|p|{
  p.fds.get(fd as usize).and_then(|id|crate::fd::kind(id)).map_or(false,|k|match k{
   crate::fd::OpenKind::Inode(n)=>!(crate::vfs::inode_is_memfd_shared(n.ino)),
   _=>false,
  })
 }).unwrap_or(false) && (writable || shared);
 if emulated_file {
  /* Private-writable and shared regular-file mappings are backed by an
     anonymous mapping plus an eager copy of the file bytes. Private mappings
     are observably identical; shared regular-file users such as dconf only
     need a working writable shared view. */
  let addr=a[0] as usize; let len=a[1] as usize; let prot=a[2]; let off=a[5];
  let map_prot=prot|2;
  let base:usize=match crate::task::with_current_vm(|p|p.mmap(addr,len,map_prot,fl|MAP_ANON,(0xffffffffu32 as i32) as i64,0)){
   Some(Ok(v))=>v, Some(Err(e))=>return errno::neg(e), None=>return errno::neg(errno::ESRCH),
  };
  /* Copy file bytes [off, off+len); short read leaves zeros (BSS). */
  let mut done=0usize;
  while done<len {
   let chunk=core::cmp::min(4096,len-done);
   let mut tmp=[0u8;4096];
   let n={
    let id=match crate::task::with_current_process(|p|p.fds.get(fd as usize)).flatten(){Some(id)=>id,None=>{let _=crate::task::with_current_vm(|p|{let _=p.munmap(base,len);});return errno::neg(errno::EBADF)}};
    match crate::fd::read_at(id,(off as u64).wrapping_add(done as u64),&mut tmp[..chunk]){
     Ok(n)=>n,Err(e)=>{let _=crate::task::with_current_vm(|p|{let _=p.munmap(base,len);});return errno::neg(e)}
    }
   };
   if n==0{break}
   if crate::usercopy::copy_to_user(base+done,&tmp[..n]).is_err(){let _=crate::task::with_current_vm(|p|{let _=p.munmap(base,len);});return errno::neg(errno::EFAULT)}
   done+=n;
   if n<chunk{break}
  }
  if prot!=map_prot{
   let _=crate::task::with_current_vm(|p|p.mprotect(base,len,prot));
  }
  return base as i64;
 }
 proc_vm_result(|p|p.mmap(a[0] as usize,a[1] as usize,a[2],fl,fd,a[5]))
}
fn proc_result(f:impl FnOnce(&mut crate::process::Process)->Result<usize,i64>)->i64{match crate::task::with_current_process(f){Some(Ok(v))=>v as i64,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}}
fn proc_unit(f:impl FnOnce(&mut crate::process::Process)->Result<(),i64>)->i64{match crate::task::with_current_process(f){Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}}
fn proc_u64(f:impl FnOnce(&mut crate::process::Process)->Result<u64,i64>)->i64{match crate::task::with_current_process(f){Some(Ok(v))=>v as i64,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}}
/* Address-space operations must run on the thread-group leader's ledger:
   threads share one address space but carry private VMA copies, so routing
   through the current thread would hand out overlapping ranges. */
fn proc_vm_result(f:impl FnOnce(&mut crate::process::Process)->Result<usize,i64>)->i64{match crate::task::with_current_vm(f){Some(Ok(v))=>v as i64,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}}
fn proc_vm_unit(f:impl FnOnce(&mut crate::process::Process)->Result<(),i64>)->i64{match crate::task::with_current_vm(f){Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}}
fn proc_vm_u64(f:impl FnOnce(&mut crate::process::Process)->Result<u64,i64>)->i64{match crate::task::with_current_vm(f){Some(Ok(v))=>v as i64,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}}
fn fd_result(r:Result<i32,i64>)->i64{match r{Ok(v)=>v as i64,Err(e)=>errno::neg(e)}}
fn sys_read(fd:u64,ptr:u64,len:u64)->i64 {
 if len>isize::MAX as u64{return errno::neg(errno::EFAULT)}
 let id=match fd_id(fd){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 /* Sockets return one recv's worth; looping would block waiting for the
    remainder of a length the peer never promised. */
 let single_shot=matches!(crate::fd::kind(id),Some(crate::fd::OpenKind::Socket(_)));
 let mut done=0usize;let mut buf=[0u8;256];
 while done<len as usize{let wanted=core::cmp::min(buf.len(),len as usize-done);
  let n=match crate::fd::read(id,&mut buf[..wanted]){Ok(n)=>n,Err(e)=>{return if done==0{errno::neg(e)}else{done as i64}}};
  if n==0{break}
  let dst=match (ptr as usize).checked_add(done){Some(v)=>v,None=>return errno::neg(errno::EFAULT)};
  if let Err(e)=crate::usercopy::copy_to_user(dst,&buf[..n]){return if done==0{errno::neg(e)}else{done as i64}}
  done+=n;
  if single_shot||n<wanted{break}
 }
 done as i64
}
const ATOMIC_WRITE_MAX:usize=1024*1024;
fn atomic_write_kind(id:u32)->bool{
 matches!(crate::fd::kind(id),Some(crate::fd::OpenKind::Socket(_))|Some(crate::fd::OpenKind::PipeWrite(_))|Some(crate::fd::OpenKind::PtyMaster(_))|Some(crate::fd::OpenKind::PtySlave(_)))
}
fn sys_write(fd:u64,ptr:u64,len:u64)->i64 {
  if len>isize::MAX as u64{return errno::neg(errno::EFAULT)}
 let id=match fd_id(fd){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 /* A stream write must not be split across user copies: Xlib/XCB sends a
    whole protocol request with writev/write from multiple threads, and
    interleaving chunks produces xcb sequence-number assertions. */
 if atomic_write_kind(id)&&len as usize<=ATOMIC_WRITE_MAX{
  let n=len as usize;
  if n==0{return 0}
  let mut stack=[0u8;4096];
  let heap=if n>stack.len(){let p=crate::kheap::kzalloc(n);if p.is_null(){return errno::neg(errno::ENOMEM)}Some(p)}else{None};
  let buf=if let Some(p)=heap{unsafe{core::slice::from_raw_parts_mut(p,n)}}else{&mut stack[..n]};
  if let Err(e)=crate::usercopy::copy_from_user(buf,ptr as usize){
   if let Some(p)=heap{crate::kheap::kfree(p);}
   return errno::neg(e)
  }
  let r=crate::fd::write(id,buf);
  if let Some(p)=heap{crate::kheap::kfree(p);}
  return match r{Ok(n)=>n as i64,Err(e)=>errno::neg(e)}
 }
 let mut done=0usize; let mut buf=[0u8;256]; while done<len as usize {let n=core::cmp::min(buf.len(),len as usize-done);
  let src=match (ptr as usize).checked_add(done){Some(v)=>v,None=>return errno::neg(errno::EFAULT)};
  if let Err(e)=crate::usercopy::copy_from_user(&mut buf[..n],src){return if done==0{errno::neg(e)}else{done as i64}}
  match crate::fd::write(id,&buf[..n]){Ok(m)if m==n=>{}Ok(m)=>return (done+m)as i64,Err(e)=>return if done==0{errno::neg(e)}else{done as i64}}
  done+=n;} done as i64
}
fn sys_close(fd:u64)->i64{unit(crate::fd::close(fd as usize))}
fn set_stat_node(st:&mut Stat,node:&crate::vfs::Inode){
 st.st_ino=node.ino;st.st_mode=node.mode;st.st_nlink=node.nlink as u64;
 st.st_uid=node.uid;st.st_gid=node.gid;st.st_size=node.size as i64;
 st.st_rdev=crate::vfs::inode_rdev(node);st.st_blksize=4096;
 st.st_blocks=crate::vfs::inode_allocated_blocks(node.ino,node.rdev).unwrap_or((node.size+511)/512)as i64;
 set_stat_times(st,node);
}
fn sys_fstat(fd:u64,ptr:u64)->i64 {let id=match fd_id(fd){Some(id)=>id,None=>return errno::neg(errno::EBADF)};let mut st=Stat::default();
 match crate::fd::kind(id){
   Some(crate::fd::OpenKind::Inode(n))=>{let live_node=crate::vfs::inode_by_ino(n.ino).unwrap_or(n);set_stat_node(&mut st,&live_node);},
  Some(crate::fd::OpenKind::Console)=>{st.st_mode=S_IFCHR|0o666;st.st_nlink=1;},
  Some(crate::fd::OpenKind::PipeRead(_))|Some(crate::fd::OpenKind::PipeWrite(_))=>{st.st_mode=S_IFIFO|0o600;st.st_nlink=1;},
  Some(crate::fd::OpenKind::Socket(_))=>{st.st_mode=0o140000|0o600;st.st_nlink=1;},
  Some(crate::fd::OpenKind::EventFd(_, _))=>{st.st_mode=S_IFCHR|0o666;st.st_nlink=1;},
  Some(crate::fd::OpenKind::Epoll)=>{st.st_mode=S_IFCHR|0o666;st.st_nlink=1;},
  Some(crate::fd::OpenKind::TimerFd(_, _))=>{st.st_mode=S_IFCHR|0o666;st.st_nlink=1;},
  Some(crate::fd::OpenKind::CharDevice(dev))=>{st.st_mode=S_IFCHR|0o666;st.st_nlink=1;st.st_rdev=dev;},
  Some(crate::fd::OpenKind::BlockDevice(dev))=>{st.st_mode=crate::vfs::S_IFBLK|0o666;st.st_nlink=1;st.st_rdev=dev;st.st_size=crate::driver::virtio_blk::capacity() as i64*512;},
  Some(crate::fd::OpenKind::Inotify)|Some(crate::fd::OpenKind::SignalFd(_))|Some(crate::fd::OpenKind::Netlink)|Some(crate::fd::OpenKind::IoUring)|Some(crate::fd::OpenKind::PidFd(_))=>{st.st_mode=S_IFCHR|0o666;st.st_nlink=1;},
  Some(crate::fd::OpenKind::Drm(_))=>{st.st_mode=S_IFCHR|0o666;st.st_nlink=1;st.st_rdev=(226u64<<8)|0;},
  Some(crate::fd::OpenKind::PtyMaster(_))=>{st.st_mode=S_IFCHR|0o666;st.st_nlink=1;st.st_rdev=((crate::pty::PTMX_MAJOR as u64)<<8)|(crate::pty::PTMX_MINOR as u64);},
  Some(crate::fd::OpenKind::PtySlave(i))=>{st.st_mode=S_IFCHR|0o620;st.st_nlink=1;st.st_rdev=((crate::pty::PTS_MAJOR as u64)<<8)|(i as u64);},
  Some(crate::fd::OpenKind::DmaBuf(o))=>{st.st_mode=crate::vfs::S_IFREG|0o600;st.st_nlink=1;st.st_size=crate::drm_core::dmabuf_size(o) as i64;},
  Some(crate::fd::OpenKind::SyncFile(_))=>{st.st_mode=S_IFCHR|0o600;st.st_nlink=1;st.st_rdev=0;},
  None=>return errno::neg(errno::EBADF),
 }
 st.st_blksize=4096;copy_obj(ptr,&st)}
fn sys_lseek(fd:u64,off:i64,whence:u64)->i64{let id=match fd_id(fd){Some(id)=>id,None=>return errno::neg(errno::EBADF)};match crate::fd::seek(id,off,whence){Ok(v)=>v as i64,Err(e)=>errno::neg(e)}}
fn sys_set_tid_address(ptr:u64)->i64{let _=crate::task::with_current_process(|p|p.set_clear_child_tid(ptr));crate::task::current_pid() as i64}
fn sys_clone(a:[u64;6])->i64{
 const CLONE_VM:u64=0x100;const CLONE_FS:u64=0x200;const CLONE_FILES:u64=0x400;const CLONE_SIGHAND:u64=0x800;
 const CLONE_VFORK:u64=0x4000;
 const CLONE_THREAD:u64=0x10000;const CLONE_SYSVSEM:u64=0x40000;const CLONE_SETTLS:u64=0x80000;
 const CLONE_PARENT_SETTID:u64=0x100000;const CLONE_CHILD_CLEARTID:u64=0x200000;const CLONE_CHILD_SETTID:u64=0x1000000;
 /* musl uses this private flag in place of Linux CLONE_CHILD_SETTID. */
  const CLONE_DETACHED:u64=0x400000;
  const SIGCHLD:u64=17;
  let flags=a[0]&!SIGCHLD;
  const CLONE_NEWUSER:u64=0x10000000;
  const CLONE_NEWNS:u64=0x00020000;
  const PRIVILEGED_NS:u64=0x04000000|0x08000000|0x20000000|0x40000000|0x02000000|0x00000080|CLONE_NEWNS;
  if flags&PRIVILEGED_NS!=0&&flags&CLONE_NEWUSER==0&&!current_has_cap(CAP_SYS_ADMIN){return errno::neg(errno::EPERM)}
  if flags&CLONE_THREAD!=0{
   let allowed=CLONE_VM|CLONE_FS|CLONE_FILES|CLONE_SIGHAND|CLONE_THREAD|CLONE_SYSVSEM|CLONE_SETTLS|CLONE_PARENT_SETTID|CLONE_CHILD_CLEARTID|CLONE_CHILD_SETTID|CLONE_DETACHED|0x04000000|0x08000000|0x10000000|0x20000000|0x40000000|0x02000000|0x00000080|0x00020000;
   if flags&!allowed!=0{return errno::neg(errno::EINVAL)}
   if a[1]==0{return errno::neg(errno::EINVAL)}
   let frame=match crate::arch::x86_64::syscall::capture_fork_frame(){Some(f)=>f,None=>return errno::neg(errno::EINVAL)};
   match crate::task::spawn_thread(frame,a[1],a[4],a[3],a[2],flags){Ok(pid)=>pid as i64,Err(e)=>errno::neg(e)}
   }else{
   /* Process-spawn clone variants (including glibc posix_spawn's
      CHILD_SETTID/CLEARTID flags) get a COW address space. VM/VFORK parent
      suspension is the documented vfork deviation; the child must exec or
      exit immediately. */
   let allowed=CLONE_VM|CLONE_VFORK|CLONE_PARENT_SETTID|CLONE_CHILD_CLEARTID|CLONE_CHILD_SETTID|CLONE_DETACHED|0x04000000|0x08000000|0x10000000|0x20000000|0x40000000|0x02000000|0x00000080|0x00020000;
   if flags&!allowed!=0||a[4]!=0{return errno::neg(errno::EINVAL)}
   let mut frame=match crate::arch::x86_64::syscall::capture_fork_frame(){Some(f)=>f,None=>return errno::neg(errno::EINVAL)};
   if a[1]!=0{frame.rsp=a[1]}
   let set_tid=if flags&CLONE_CHILD_SETTID!=0{a[3]}else{0};
   let clear_tid=if flags&CLONE_CHILD_CLEARTID!=0{a[3]}else{0};
   let pid=match crate::task::fork_process_with_tids(frame,flags,set_tid,clear_tid){Ok(pid)=>pid,Err(e)=>return errno::neg(e)};
   if flags&CLONE_PARENT_SETTID!=0&&a[2]!=0{let rc=copy_obj(a[2],&pid);if rc<0{return rc}}
   if flags&CLONE_VFORK!=0{crate::task::vfork_wait(pid);}
   pid as i64
  }
 }
fn sys_wait4(pid:i64,status_ptr:u64,options:u64,rusage:u64)->i64{
 const WNOHANG:u64=1;const WUNTRACED:u64=2;const WCONTINUED:u64=8;
 if options&!(WNOHANG|WUNTRACED|WCONTINUED)!=0{return errno::neg(errno::EINVAL)}
 let untraced=options&WUNTRACED!=0;let cont=options&WCONTINUED!=0;
 loop{match crate::task::reap_child_opts(pid,options&WNOHANG!=0,untraced,cont){
  Ok(crate::task::WaitOutcome::Reaped(cpid,status,utime,stime))=>{
   if status_ptr!=0{let s=status as i32;let r=copy_obj(status_ptr,&s);if r<0{return r}}
   if rusage!=0{let b=rusage_buf(utime,stime,0);if let Err(e)=crate::usercopy::copy_to_user(rusage as usize,&b){return errno::neg(e)}}
   return cpid as i64;
  }
  Ok(crate::task::WaitOutcome::Stopped(cpid,status))=>{
   if status_ptr!=0{let s=status;let r=copy_obj(status_ptr,&s);if r<0{return r}}
   return cpid as i64;
  }
  Ok(crate::task::WaitOutcome::Continued(cpid))=>{
   if status_ptr!=0{let s=0xffffi32;let r=copy_obj(status_ptr,&s);if r<0{return r}}
   return cpid as i64;
  }
  Ok(crate::task::WaitOutcome::NoHang)=>return 0,
  Ok(crate::task::WaitOutcome::Blocked)=>{
   /* A queued signal interrupts the wait, exactly like Linux. */
   if crate::task::has_deliverable_signal(){return errno::neg(errno::EINTR)}
   crate::task::block_current();
  }
  Err(e)=>{return errno::neg(e)},
 }}
}
fn sys_kill(pid:u32,sig:i32)->i64{
 /* kill(-pgid, sig) signals a whole process group (job control);
    kill(0, sig) targets the caller's own group. kill(-1) (everyone)
    is intentionally unsupported. */
 let spid=pid as i32;
 if spid==0{
  let pg=crate::task::current_pgid();
  return match crate::task::signal_pgrp(pg,sig){Ok(())=>0,Err(e)=>errno::neg(e)};
 }
 if spid < -1 {
  let pg=(-(spid as i64)) as u32;
  return match crate::task::signal_pgrp(pg,sig){Ok(())=>0,Err(e)=>errno::neg(e)};
 }
 /* sig 0 only probes for the existence of the target. */
 if sig==0{let exists=crate::task::sched_pids().iter().any(|&p|p==pid);return if exists{0}else{errno::neg(errno::ESRCH)}}
 match crate::signal::send(pid,sig){Ok(())=>{
  /* A fatal signal aimed at the caller ends the caller before the syscall
     returns, exactly like Linux. A signal with a handler is delivered
     normally, so the check only applies to the default disposition. */
  let blocked=crate::task::with_current_process(|p|p.sigmask&crate::signal::bit(sig)!=0).unwrap_or(false);
  if pid==crate::task::current_pid()&&!blocked&&crate::signal::default_terminates(sig)&&crate::signal::action_get(sig).map(|a|a.handler==crate::signal::SIG_DFL).unwrap_or(true){crate::task::exit_signal(sig);}
  0
 } Err(e)=>errno::neg(e)}
}
/* Sends a signal that carries a value. The value is a union of an integer
   and a pointer; the kernel keeps the integer. */
/* The C library's sigqueue builds the information and calls
   rt_sigqueueinfo, but programs that call the syscall directly use this
   number, so it has to work as well. */
fn sys_sigqueue(pid:u32,sig:i32,value:u64)->i64{
 if !crate::signal::valid(sig){return errno::neg(errno::EINVAL)}
 let r=crate::signal::send_value(pid,sig,value);
 match r{Ok(())=>0,Err(e)=>errno::neg(e)}
}
/* Sends a signal that carries a value. The information is the published
   one: the number of the signal, the code, the sender and the value. This
   is the call the C library makes. */
/* musl calls SYS_rt_sigqueueinfo(pid, sig, &info, sizeof(info)). */
fn sys_rt_sigqueueinfo(pid:u32,sig:i32,info_ptr:u64,_size:u64)->i64{
 if info_ptr==0{return errno::neg(errno::EFAULT)}
 let mut b=[0u8;128];
 if let Err(e)=crate::usercopy::copy_from_user(&mut b,info_ptr as usize){return errno::neg(e)}
 let signo=i32::from_ne_bytes(b[0..4].try_into().unwrap());
 if signo!=sig{return errno::neg(errno::EINVAL)}
 let code=i32::from_ne_bytes(b[8..12].try_into().unwrap());
 let value=u64::from_ne_bytes(b[20..28].try_into().unwrap());
 if !crate::signal::valid(signo){return errno::neg(errno::EINVAL)}
 match crate::signal::send_value(pid,signo,value){Ok(())=>0,Err(e)=>errno::neg(e)}
}
/* Sets or reports the alternate stack a signal handler runs on. The layout
   is the published one: the address, the flags and the size. */
fn sys_sigaltstack(newptr:u64,oldptr:u64)->i64{
 if oldptr!=0{
  let (a,f,sz)=crate::task::with_current_process(|p|(p.altstack_addr,p.altstack_flags,p.altstack_size)).unwrap_or((0,0,0));
  let mut buf=[0u8;24];
  buf[0..8].copy_from_slice(&a.to_ne_bytes());
  buf[8..12].copy_from_slice(&(f as u32).to_ne_bytes());
  buf[16..24].copy_from_slice(&sz.to_ne_bytes());
  if let Err(e)=crate::usercopy::copy_to_user(oldptr as usize,&buf){return errno::neg(e)}
 }
 if newptr!=0{
  let mut buf=[0u8;24];
  if let Err(e)=crate::usercopy::copy_from_user(&mut buf,newptr as usize){return errno::neg(e)}
  let addr=u64::from_ne_bytes(buf[0..8].try_into().unwrap());
  let flags=u32::from_ne_bytes(buf[8..12].try_into().unwrap()) as u64;
  /* ss_size follows ss_flags with padding to an 8-byte boundary. */
  let size=u64::from_ne_bytes(buf[16..24].try_into().unwrap());
  if flags&!(crate::signal::SS_ONSTACK|crate::signal::SS_DISABLE)!=0{return errno::neg(errno::EINVAL)}
  let (addr,size)=if flags&crate::signal::SS_DISABLE!=0{(0,0)}else{
   if size<crate::signal::MINSIGSTKSZ{return errno::neg(errno::ENOMEM)}
   if addr==0{return errno::neg(errno::ENOMEM)}
   if addr.checked_add(size).map_or(true,|e|e>=crate::usercopy::USER_MAX as u64){return errno::neg(errno::ENOMEM)}
   (addr,size)
  };
  crate::task::with_current_process(|p|{p.altstack_addr=addr;p.altstack_size=size;p.altstack_flags=(flags&crate::signal::SS_ONSTACK) as u32;});
 }
 0
}
fn sys_rt_sigaction(sig:i32,act:u64,old:u64)->i64{
 /* Linux reports the previous disposition in oldact before installing the new one. */
 let prev=match crate::signal::action_get(sig){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 if old!=0{let bytes=unsafe{core::slice::from_raw_parts((&prev as*const crate::signal::Action).cast::<u8>(),core::mem::size_of::<crate::signal::Action>())};if let Err(e)=crate::usercopy::copy_to_user(old as usize,bytes){return errno::neg(e)}}
 if act!=0{
  let mut a=crate::signal::Action{handler:0,flags:0,restorer:0,mask:0};
  let b=unsafe{core::slice::from_raw_parts_mut((&mut a as*mut crate::signal::Action).cast::<u8>(),core::mem::size_of::<crate::signal::Action>())};
  if let Err(e)=crate::usercopy::copy_from_user(b,act as usize){return errno::neg(e)}
  if let Err(e)=crate::signal::action_set(sig,a){return errno::neg(e)}
 }
 0
}
fn sys_rt_sigprocmask(how:u64,set:u64,old:u64)->i64{
 let new_mask=if set==0{0}else{match user_u64(set){Ok(v)=>v,Err(e)=>{return errno::neg(e)}}};
  let prev=match crate::signal::mask_op(how,new_mask){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 if old!=0{let bytes=unsafe{core::slice::from_raw_parts((&prev as*const u64).cast::<u8>(),8)};if let Err(e)=crate::usercopy::copy_to_user(old as usize,bytes){return errno::neg(e)}}0
}
/* rt_sigsuspend(sigset_size, newset, oldset): install the new mask, sleep
   until a signal arrives, then restore the previous mask. */
fn sys_rt_sigsuspend(newset:u64)->i64{
 let new_mask=if newset==0{0}else{match user_u64(newset){Ok(v)=>v,Err(e)=>{return errno::neg(e)}}};
 let prev=match crate::signal::mask_op(crate::signal::SETMASK,new_mask){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let _=prev;
 /* Sleep until a signal is deliverable; the signal wakes this task. */
 loop{
  if crate::signal::pending().is_some(){break}
  if !crate::task::block_current_until_signal(){break}
 }
 /* The suspend mask stays in effect: the signal that ends the sleep is
    delivered at the syscall exit, and it must still be unblocked then. */
 errno::neg(errno::EINTR)
}
fn sys_rt_sigreturn()->i64{unsafe{crate::arch::x86_64::syscall::signal_restore_frame()}}
fn sys_unlinkat(dirfd:i64,path:u64,flags:u64)->i64{
 const AT_REMOVEDIR:u64=0x200;
 if flags&!AT_REMOVEDIR!=0{return errno::neg(errno::EINVAL)}
 let (out,n)=match at_resolve(dirfd,path,false){Ok(v)=>v,Err(e)=>return e};
 let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 if flags&AT_REMOVEDIR!=0{match crate::vfs::rmdir(p){Ok(())=>0,Err(e)=>errno::neg(e)}}else{match crate::vfs::unlink(p){Ok(())=>0,Err(e)=>errno::neg(e)}}
}
fn sys_pipe(ptr:u64,flags:u64)->i64{let(r,w)=match crate::fd::pipe2(flags){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let pair=[r as u32,w as u32];let bytes=unsafe{core::slice::from_raw_parts(pair.as_ptr()as*const u8,8)};
 match crate::usercopy::copy_to_user(ptr as usize,bytes){Ok(())=>0,Err(e)=>{let _=crate::fd::close(r as usize);let _=crate::fd::close(w as usize);errno::neg(e)}}}
fn sys_dup3(oldfd:usize,newfd:usize,flags:u64)->i64{
 if flags&!0x80000!=0||oldfd==newfd{return errno::neg(errno::EINVAL)}
 match crate::fd::dup2(oldfd,newfd){
  Ok(fd)=>{if flags&0x80000!=0{let _=crate::task::with_current_process(|p|p.fds.set_close_exec(newfd,true));}fd as i64}
  Err(e)=>errno::neg(e),
 }
}
struct Flock{l_type:i16,l_whence:i16,l_start:i64,l_len:i64,l_pid:i32}
fn read_flock(ptr:u64)->Result<Flock,i64>{
 if ptr==0{return Err(errno::EFAULT)}
 let mut b=[0u8;32];
 crate::usercopy::copy_from_user(&mut b,ptr as usize)?;
 Ok(Flock{l_type:i16::from_ne_bytes(b[0..2].try_into().unwrap()),l_whence:i16::from_ne_bytes(b[2..4].try_into().unwrap()),l_start:i64::from_ne_bytes(b[8..16].try_into().unwrap()),l_len:i64::from_ne_bytes(b[16..24].try_into().unwrap()),l_pid:i32::from_ne_bytes(b[24..28].try_into().unwrap())})
}
fn write_flock(ptr:u64,f:&Flock)->Result<(),i64>{
 if ptr==0{return Err(errno::EFAULT)}
 let mut b=[0u8;32];
 b[0..2].copy_from_slice(&f.l_type.to_ne_bytes());b[2..4].copy_from_slice(&f.l_whence.to_ne_bytes());
 b[8..16].copy_from_slice(&f.l_start.to_ne_bytes());b[16..24].copy_from_slice(&f.l_len.to_ne_bytes());
 b[24..28].copy_from_slice(&f.l_pid.to_ne_bytes());
 crate::usercopy::copy_to_user(ptr as usize,&b)
}
/* Resolves the würfl range against the file size and current offset. */
fn flock_range(f:&Flock,size:u64,cur:u64)->Result<(u64,u64),i64>{
 let base=match f.l_whence{0=>0i128,1=>cur as i128,2=>size as i128,_=>return Err(errno::EINVAL)};
 let start=base+f.l_start as i128;
 if start<0||start>u64::MAX as i128{return Err(errno::EOVERFLOW)}
 if f.l_len==0{return Ok((start as u64,u64::MAX))}
 let end=start+f.l_len as i128;
 if end<0||end>u64::MAX as i128{return Err(errno::EINVAL)}
 if f.l_len<0{Ok((end as u64,start as u64))}else{Ok((start as u64,end as u64))}
}
fn sys_fcntl_locks(fd:u64,cmd:u64,arg:u64)->i64{
 use crate::record_lock::{F_RDLCK,F_WRLCK,F_UNLCK,Owner};
 let ofd=cmd>=36;
 let getlk=cmd==5||cmd==36;
 let blocking=cmd==7||cmd==38;
 let id=match fd_id(fd){Some(i)=>i,None=>return errno::neg(errno::EBADF)};
 let (ino,size)=match crate::fd::kind(id){
  Some(crate::fd::OpenKind::Inode(n))=>(n.ino,crate::vfs::inode_size(n.ino).unwrap_or(n.size)),
  _=>return errno::neg(errno::EINVAL),
 };
 let mut f=match read_flock(arg){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 if f.l_type!=F_RDLCK&&f.l_type!=F_WRLCK&&f.l_type!=F_UNLCK{return errno::neg(errno::EINVAL)}
 if getlk&&f.l_type==F_UNLCK{return errno::neg(errno::EINVAL)}
 let (start,end)=match flock_range(&f,size,crate::fd::offset_get(id)){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let pid=crate::task::current_pid();
 let owner=if ofd{Owner::Ofd(id)}else{Owner::Pid(pid)};
 if getlk{
  let exclusive=f.l_type==F_WRLCK;
  match crate::record_lock::query(ino,owner,exclusive,start,end){
   None=>{f.l_type=F_UNLCK;f.l_pid=0;}
   Some((rpid,rexcl,s,e))=>{f.l_type=if rexcl{F_WRLCK}else{F_RDLCK};f.l_whence=0;f.l_start=s as i64;f.l_len=if e==u64::MAX{0}else{(e-s)as i64};f.l_pid=rpid as i32;}
  }
  return match write_flock(arg,&f){Ok(())=>0,Err(e)=>errno::neg(e)};
 }
 if f.l_type==F_UNLCK{return match crate::record_lock::unlock(ino,owner,start,end){Ok(())=>0,Err(e)=>errno::neg(e)}}
 let exclusive=f.l_type==F_WRLCK;
 match crate::record_lock::set(ino,owner,exclusive,start,end,blocking){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_fcntl(fd:usize,cmd:u64,arg:u64)->i64{
 let O_ACCMODE:u32=3;
 match cmd{
  0=>fd_result(crate::fd::dup_from(fd,arg as usize)), // F_DUPFD
  1=>match crate::task::with_current_process(|p|p.fds.get_close_exec(fd)){Some(Some(v))=>if v{1}else{0},_=>errno::neg(errno::EBADF)}, // F_GETFD
  2=>match crate::task::with_current_process(|p|p.fds.set_close_exec(fd,arg&1!=0)){Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::EBADF)}, // F_SETFD
  3=>match fd_id(fd as u64){Some(id)=>i64::from(crate::fd::access_mode(id).unwrap_or(0)|crate::fd::flags(id)),None=>errno::neg(errno::EBADF)}, // F_GETFL
  4=>match fd_id(fd as u64){
   Some(id)=>{
    let a=(arg as u32)&(crate::fd::O_APPEND|crate::fd::O_NONBLOCK);
    crate::fd::flags_set(id,a,(crate::fd::O_APPEND|crate::fd::O_NONBLOCK)&!a);
    0
   }
   None=>errno::neg(errno::EBADF)
  }, // F_SETFL
  5|6|7|36|37|38=>sys_fcntl_locks(fd as u64,cmd,arg), // F_GETLK/F_SETLK/F_SETLKW and F_OFD_*
  9=>fd_result(crate::fd::dup_from(fd,0)), // F_SETPIPE_SZ (unimplemented; reserve a slot low)
  10=>4096, // F_GETPIPE_SZ
  1030=>{ // F_DUPFD_CLOEXEC
   match crate::fd::dup_from(fd,arg as usize){
    Ok(newfd)=>{let _=crate::task::with_current_process(|p|p.fds.set_close_exec(newfd as usize,true));newfd as i64}
    Err(e)=>errno::neg(e),
   }
  }
  1033=>{ // F_ADD_SEALS
   match fd_id(fd as u64){
    Some(id)=>match crate::fd::kind(id){Some(crate::fd::OpenKind::Inode(n))=>match crate::vfs::memfd_seals_add(n.ino,arg as u32){Ok(())=>0,Err(e)=>errno::neg(e)},_=>errno::neg(errno::EINVAL)},None=>errno::neg(errno::EBADF)
   }
  }
  1034=>{ // F_GET_SEALS
   match fd_id(fd as u64){
    Some(id)=>match crate::fd::kind(id){Some(crate::fd::OpenKind::Inode(n))=>match crate::vfs::memfd_seals_get(n.ino){Some(v)=>v as i64,None=>errno::neg(errno::EINVAL)},_=>errno::neg(errno::EINVAL)},None=>errno::neg(errno::EBADF)
   }
  }
  _=>0
 }
}
fn copy_path<'a>(ptr:u64,out:&'a mut[u8])->Result<&'a str,i64>{for i in 0..out.len(){crate::usercopy::copy_from_user(&mut out[i..i+1],ptr as usize+i)?;if out[i]==0{return core::str::from_utf8(&out[..i]).map_err(|_|errno::EINVAL)}}Err(errno::ENAMETOOLONG)}
fn sys_openat(dirfd:i64,path:u64,flags:u64,mode:u64)->i64{
 const AT_FDCWD:i64=-100;const O_CREAT:u64=0o100;const O_EXCL:u64=0o200; if flags&!0o37777777!=0{return errno::neg(errno::EINVAL)}
 let follow=flags&(O_CREAT|O_EXCL)!=(O_CREAT|O_EXCL);
 let (out,n)=match at_resolve(dirfd,path,follow){Ok(v)=>v,Err(e)=>return e};
 let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
  open_common(p,flags,mode)
}
fn sys_newfstatat(dirfd:i64,path:u64,ptr:u64,flags:u64)->i64{
 const AT_FDCWD:i64=-100;const AT_EMPTY_PATH:u64=0x1000;const AT_SYMLINK_NOFOLLOW:u64=0x100;const AT_NO_AUTOMOUNT:u64=0x800;
 if flags&!(AT_EMPTY_PATH|AT_SYMLINK_NOFOLLOW|AT_NO_AUTOMOUNT)!=0{return errno::neg(errno::EINVAL)}
 let mut b=[0u8;128];
 let raw=match copy_path(path,&mut b){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let follow=flags&AT_SYMLINK_NOFOLLOW==0;
 if flags&AT_EMPTY_PATH!=0&&raw.is_empty(){
  if dirfd==AT_FDCWD{
   /* Linux stats the working directory itself in this case. */
   let (cwd,cwdlen)=crate::task::with_current_process(|pr|(pr.cwd,pr.cwd_len)).unwrap_or(([b'/' ;128],1));
   let n=if cwdlen==0{1}else{cwdlen};
   let p=core::str::from_utf8(&cwd[..n.min(128)]).unwrap_or("/");
   let node=match crate::vfs::lookup(p){Ok(n)=>n,Err(e)=>return errno::neg(e)};
    let mut st=Stat::default();set_stat_node(&mut st,&node);return copy_obj(ptr,&st);
   }
  return sys_fstat(dirfd as u64,ptr);
 }
 let (out,n)=match at_resolve(dirfd,path,follow){Ok(v)=>v,Err(e)=>return e};
  let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};let node=match crate::vfs::lookup(p){Ok(n)=>n,Err(e)=>return errno::neg(e)};let mut st=Stat::default();set_stat_node(&mut st,&node);copy_obj(ptr,&st)}
fn field(s:&str)->[u8;65]{let mut x=[0;65];let b=s.as_bytes();let n=core::cmp::min(64,b.len());x[..n].copy_from_slice(&b[..n]);x}
fn sys_uname(ptr:u64)->i64{let ns=crate::task::with_current_process(|p|p.ns_uts).unwrap_or(1);let hn=crate::task::uts_hostname(ns);let nodename=core::str::from_utf8(&hn).unwrap_or("slop").trim_end_matches('\0');let u=UtsName{sysname:field("Linux"),nodename:field(nodename),release:field("6.6.0-mnu"),version:field("Slop/MNU 0.51.0"),machine:field("x86_64"),domainname:field("localdomain")};copy_obj(ptr,&u)}
fn sys_arch_prctl(code:u64,addr:u64)->i64 {const SET_GS:u64=0x1001;const SET_FS:u64=0x1002;const GET_FS:u64=0x1003;const GET_GS:u64=0x1004;match code{SET_GS=>{if addr==0||addr>=crate::usercopy::USER_MAX as u64{return errno::neg(errno::EPERM)}crate::task::set_current_gs_base(addr);0},SET_FS=>if crate::process::set_fs_base(addr){0}else{errno::neg(errno::EPERM)},GET_FS=>copy_obj(addr,&crate::task::fs_base()),GET_GS=>copy_obj(addr,&crate::task::read_kernel_gs_base()),_=>errno::neg(errno::EINVAL)}}
fn sys_prlimit(a:[u64;6])->i64{if a[0]!=0&&a[0]!=crate::task::current_pid() as u64{return errno::neg(errno::ESRCH)} let idx=a[1] as usize; if idx>=crate::task::with_current_process(|p|p.rlimit.len()).unwrap_or(0) {return errno::neg(errno::EINVAL)}
 let old_lim=crate::task::with_current_process(|p|p.rlimit[idx]).unwrap_or(crate::process::RLIM_INFINITY);
 if a[2]!=0{let mut b=[0u8;16];if crate::usercopy::copy_from_user(&mut b,a[2] as usize).is_err(){return errno::neg(errno::EFAULT)} let cur=u64::from_ne_bytes(b[0..8].try_into().unwrap());let max=u64::from_ne_bytes(b[8..16].try_into().unwrap());if cur>max||max>crate::process::RLIM_INFINITY{return errno::neg(errno::EINVAL)} crate::task::with_current_process(|p|p.rlimit[idx]=cur);}
 if a[3]!=0{copy_obj(a[3],&Rlimit{cur:old_lim,max:crate::process::RLIM_INFINITY})} else {0}
}
fn copy_obj<T>(dst:u64,obj:&T)->i64{let bytes=unsafe{core::slice::from_raw_parts((obj as *const T).cast::<u8>(),size_of::<T>())};match crate::usercopy::copy_to_user(dst as usize,bytes){Ok(())=>0,Err(e)=>errno::neg(e)}}

fn result(r:Result<usize,i64>)->i64{match r{Ok(v)=>v as i64,Err(e)=>errno::neg(e)}}
fn unit(r:Result<(),i64>)->i64{match r{Ok(())=>0,Err(e)=>errno::neg(e)}}
/* Linux allows ~128 KB of argv+envp per exec. The staging buffer lives
   on the heap (alloc_contiguous), not the kernel stack: the copies never
   hold it past the load, so it is released afterwards. */
const EXEC_MAX_VEC:usize=64;const EXEC_MAX_STR:usize=2048;
const EXEC_STAGING:usize=EXEC_MAX_VEC*EXEC_MAX_STR; /* argv block; envp block follows */
fn user_u64(ptr:u64)->Result<u64,i64>{let mut b=[0u8;8];crate::usercopy::copy_from_user(&mut b,ptr as usize)?;Ok(u64::from_ne_bytes(b))}
fn copy_exec_vec(base:u64,buf:&mut[u8],lens:&mut[usize;EXEC_MAX_VEC])->Result<usize,i64>{if base==0{return Ok(0)}for i in 0..EXEC_MAX_VEC{let p=user_u64(base.checked_add((i*8)as u64).ok_or(errno::EFAULT)?)?;if p==0{return Ok(i)}let slot=&mut buf[i*EXEC_MAX_STR..(i+1)*EXEC_MAX_STR];let mut ended=false;for j in 0..EXEC_MAX_STR{crate::usercopy::copy_from_user(&mut slot[j..j+1],p as usize+j)?;if slot[j]==0{lens[i]=j;ended=true;break}}if !ended{return Err(errno::E2BIG)}}Err(errno::E2BIG)}
fn sys_execve(path_ptr:u64,argv_ptr:u64,envp_ptr:u64)->i64{ let (out,nr)=match resolve_path_ptr(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let mut path_buf=[0u8;EXEC_MAX_STR];let pn=core::cmp::min(nr,path_buf.len()-1);path_buf[..pn].copy_from_slice(&out[..pn]);path_buf[pn]=0;
 let path=match core::str::from_utf8(&path_buf[..pn]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 sys_execve_resolved(path,argv_ptr,envp_ptr)
}
fn sys_execve_resolved(path:&str,argv_ptr:u64,envp_ptr:u64)->i64{
 let node=match crate::vfs::lookup(path){Ok(n)=>n,Err(e)=>return errno::neg(e)};
 /* Staging: one heap run holds argv and envp blocks (2 x 128 KiB). */
 let pages=(2*EXEC_STAGING+4095)/4096;
 let staging_pa=match crate::memory::alloc_contiguous(pages){Some(v)=>v,None=>return errno::neg(errno::ENOMEM)};
 macro_rules! free_staging {()=>{for i in 0..pages{let _=crate::memory::release_frame(staging_pa+(i as u64)*4096);}}}
 let mut staging_bytes=unsafe{core::slice::from_raw_parts_mut(crate::arch::x86_64::phys::phys_to_virt(staging_pa) as *mut u8,pages*4096)};
 let (ab,eb)=staging_bytes.split_at_mut(EXEC_STAGING);
 let mut al=[0usize;EXEC_MAX_VEC];let ac=match copy_exec_vec(argv_ptr,ab,&mut al){Ok(v)=>v,Err(e)=>{free_staging!();return errno::neg(e)}};
 let mut el=[0usize;EXEC_MAX_VEC];let ec=match copy_exec_vec(envp_ptr,eb,&mut el){Ok(v)=>v,Err(e)=>{free_staging!();return errno::neg(e)}};
 let mut av=["";EXEC_MAX_VEC];for i in 0..ac{av[i]=match core::str::from_utf8(&ab[i*EXEC_MAX_STR..i*EXEC_MAX_STR+al[i]]){Ok(v)=>v,Err(_)=>{free_staging!();return errno::neg(errno::EINVAL)}}}
 let mut ev=["";EXEC_MAX_VEC];for i in 0..ec{ev[i]=match core::str::from_utf8(&eb[i*EXEC_MAX_STR..i*EXEC_MAX_STR+el[i]]){Ok(v)=>v,Err(_)=>{free_staging!();return errno::neg(errno::EINVAL)}}}
 let fallback=[path];let argv=if ac==0{&fallback[..]}else{&av[..ac]};
 let bootstrap=match crate::task::with_current_process(|p|p.bootstrap_cr3){Some(v)=>v,None=>return errno::neg(errno::ENOEXEC)};
 /* Resident images (initramfs) load straight from memory; files whose
    inodes carry no data pointer (ext2/ext4) stream through read_off. */
 let loaded_result=if node.data.is_null(){
  unsafe{crate::exec_runtime::load_static_file(&node,argv,&ev[..ec],path,bootstrap)}
 }else{
  let image=unsafe{core::slice::from_raw_parts(node.data as *const u8,node.size as usize)};
  unsafe{crate::exec_runtime::load_static_args(image,argv,&ev[..ec],path,bootstrap)}
 };
 free_staging!();
 let loaded=match loaded_result{Ok(v)=>v,Err(e)=>{crate::println!("execve: load failed path={} err={}",path,e);return errno::neg(errno::ENOEXEC)}};
 match crate::task::with_current_process(|p|p.replace_image(loaded.cr3,loaded.image_slot,loaded.stack_slot,loaded.interp_slot)){Some(Ok(()))=>{},Some(Err(e))=>return errno::neg(e),None=>return errno::neg(errno::ENOEXEC)}
 let _=crate::task::with_current_process(|p|{p.set_exe_path(path);p.reset_exec_state();p.set_exec_meta(&loaded);p.fds.close_on_exec();
 /* Register the stack VMA so stacks deeper than the pre-committed top
    pages demand-fault in instead of dying. Fresh map: cannot run out. */
 if loaded.stack_top>loaded.stack_base{let mut fl=crate::vm::VmFlags::USER;fl.0|=crate::vm::VmFlags::READ.0;fl.0|=crate::vm::VmFlags::WRITE.0;let _=p.vm.insert(loaded.stack_base as usize,(loaded.stack_top-loaded.stack_base) as usize,fl,crate::vm::VmKind::Stack,false);}});
 crate::posix_timer::release_pid(crate::task::current_pid());
 crate::task::set_current_fs_base(0);
 crate::task::set_current_gs_base(0);
 unsafe{crate::arch::x86_64::syscall::commit_exec_return(loaded.entry,loaded.rsp)}
 crate::println!("execve: committed {} rip={:#x} rsp={:#x}",path,loaded.entry,loaded.rsp);
 crate::task::notify_vfork_done();0
}

/* Decodes the glibc-encoded CPU clock IDs: a negative ID carries the
   tid/pid in the high bits and the kind in the low three bits. */
fn decode_encoded_cpu_clock(clock:u64)->Option<(bool,u64)>{
 /* glibc encodes CPU clocks in the low 32 bits with the sign in bit 31;
    the top half of the syscall register is zero, so truncate first. */
 let c=clock as u32 as i32;
 if c>=0{return None}
 let ac=-(c as i64) as u64;
 let tag=ac&7;
 let id=(ac-tag)/8;
 match tag{
  2=>Some((true,id)),   /* thread clock: -(tid<<3|2) */
  6=>Some((false,id)),  /* process clock: -(pid<<3|6); pid==0 means caller */
  _=>None,
 }
}
fn clock_ns(clock:u64)->Option<u64>{
 match clock{
  0|5|8|11=>Some(crate::time::realtime_ns()),
  1|4|6|7|9|10=>Some(crate::time::monotonic_ns()),
  /* Clone tasks are separate processes in this kernel, so the process and
     thread CPU clocks coincide with the caller's own accounted ticks. */
  2=>Some(crate::task::process_cpu_ns_sum(crate::task::current_tgid())),
  3=>Some(crate::task::with_current_process(|p|p.utime_ns.saturating_add(p.stime_ns)).unwrap_or(0)),
  _=>{
   if let Some((thread,id))=decode_encoded_cpu_clock(clock){
    if thread{
     crate::task::with_process_pid(id as u32,|p|p.utime_ns.saturating_add(p.stime_ns))
    }else{
     let tgid=if id==0{crate::task::current_tgid()}else{id as u32};
     Some(crate::task::process_cpu_ns_sum(tgid))
    }
   }else{None}
  }
 }
}
fn sys_clock_gettime(clock:u64,ptr:u64)->i64{
 let ns=match clock_ns(clock){Some(v)=>v,None=>return errno::neg(errno::EINVAL)};
 let ts=Timespec{tv_sec:(ns/1_000_000_000)as i64,tv_nsec:(ns%1_000_000_000)as i64};
 copy_obj(ptr,&ts)
}
fn sys_clock_settime(clock:u64,ptr:u64)->i64{
 if clock!=0{return errno::neg(errno::EINVAL)}
 let mut ts=Timespec::default();
 let b=unsafe{core::slice::from_raw_parts_mut((&mut ts as*mut Timespec).cast::<u8>(),core::mem::size_of::<Timespec>())};
 if let Err(e)=crate::usercopy::copy_from_user(b,ptr as usize){return errno::neg(e)}
 if ts.tv_sec<0||ts.tv_nsec<0||ts.tv_nsec>=1_000_000_000{return errno::neg(errno::EINVAL)}
 crate::time::set_realtime_ns((ts.tv_sec as u64).saturating_mul(1_000_000_000).saturating_add(ts.tv_nsec as u64));
 0
}
fn sys_nanosleep(req:u64,rem:u64)->i64{let mut ts=Timespec::default();let b=unsafe{core::slice::from_raw_parts_mut((&mut ts as*mut Timespec).cast::<u8>(),core::mem::size_of::<Timespec>())};if let Err(e)=crate::usercopy::copy_from_user(b,req as usize){return errno::neg(e)}if ts.tv_sec<0||ts.tv_nsec<0||ts.tv_nsec>=1_000_000_000{return errno::neg(errno::EINVAL)}let ns=(ts.tv_sec as u64).saturating_mul(1_000_000_000).saturating_add(ts.tv_nsec as u64);crate::task::sleep_until(crate::time::ticks_after_ns(ns));if rem!=0{let zero=Timespec::default();let _=copy_obj(rem,&zero);}0}
fn sys_getrandom(ptr:u64,len:u64,flags:u64)->i64{if flags&!3!=0{return errno::neg(errno::EINVAL)}if len>isize::MAX as u64{return errno::neg(errno::EFAULT)}let mut done=0usize;let mut buf=[0u8;64];while done<len as usize{let n=core::cmp::min(buf.len(),len as usize-done);crate::time::fill_random(&mut buf[..n]);if let Err(e)=crate::usercopy::copy_to_user(ptr as usize+done,&buf[..n]){return if done==0{errno::neg(e)}else{done as i64}}done+=n;}done as i64}
fn sys_flock(fd:usize,op:u64)->i64{
 let id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let ino=match crate::fd::kind(id){
  Some(crate::fd::OpenKind::Inode(n))=>n.ino,
  Some(crate::fd::OpenKind::BlockDevice(_))|Some(crate::fd::OpenKind::CharDevice(_))=>fd as u64+1,
  None=>return errno::neg(errno::EBADF),
  _=>return 0, // pipes, sockets and anon descriptions accept flock as a no-op
 };
 match crate::flock::flock(id,ino,op){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_getcwd(ptr:u64,len:u64)->i64{
 if len==0{return errno::neg(errno::EINVAL)}
 let (cwd,cwdlen)=crate::task::with_current_process(|pr|(pr.cwd,pr.cwd_len)).unwrap_or(([b'/' ;128],1));
 let n=if cwdlen==0{1}else{cwdlen};
 if len<(n as u64){return errno::neg(errno::ERANGE)}
 if let Err(e)=crate::usercopy::copy_to_user(ptr as usize,&cwd[..n]){return errno::neg(e)}
 // ensure null terminator if space
 if (n as u64)<len{let zero=[0u8;1];let _=crate::usercopy::copy_to_user(ptr as usize+n,&zero);}
 n as i64
}
fn sys_ioctl(fd:usize,cmd:u64,arg:u64)->i64{
 /* musl declares ioctl request as signed int, so numbers with bit 31
    set (e.g. all _IOR ioctls) arrive sign-extended to 64 bits; Linux
    declares cmd as unsigned int, i.e. compares the low 32 bits. */
 let cmd=(cmd as u32) as u64;
 let id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 match crate::fd::kind(id){
  Some(crate::fd::OpenKind::Console)=>{
   match cmd{
    0x5401=>{ // TCGETS
     if arg!=0{let zeros=[0u8;36];let _=crate::usercopy::copy_to_user(arg as usize,&zeros);}
     0
    }
    0x5413=>{ // TIOCGWINSZ
     if arg!=0{let zeros=[0u8;8];let _=crate::usercopy::copy_to_user(arg as usize,&zeros);}
     0
    }
    0x540F|0x540E=>{ // TIOCGPGRP/TIOCSPGRP
     if cmd==0x540F && arg!=0{let v=crate::task::current_pgid();let _=crate::usercopy::copy_to_user(arg as usize,&v.to_ne_bytes());}
     0
    }
    _=>errno::neg(errno::ENOTTY)
   }
  }
  Some(crate::fd::OpenKind::Socket(_))=>{
   /* FIONBIO: set/clear O_NONBLOCK. Other socket ioctls keep the legacy
      stub-success so existing networking is unaffected. */
   if cmd==0x5421{
    let mut b=[0u8;4];
    if crate::usercopy::copy_from_user(&mut b,arg as usize).is_err(){return errno::neg(errno::EFAULT)}
    let on=i32::from_ne_bytes(b);
    if on!=0{crate::fd::flags_set(id,crate::fd::O_NONBLOCK,0);}
    else{crate::fd::flags_set(id,0,crate::fd::O_NONBLOCK);}
    return 0;
   }
   0
  }
  Some(crate::fd::OpenKind::PipeRead(_))|Some(crate::fd::OpenKind::PipeWrite(_))=>{
   /* FIONBIO: set/clear O_NONBLOCK. Pipes are not ttys: TCGETS etc. must
      fail (ENOTTY) so isatty() is false, like Linux. */
   if cmd==0x5421{
    let mut b=[0u8;4];
    if crate::usercopy::copy_from_user(&mut b,arg as usize).is_err(){return errno::neg(errno::EFAULT)}
    let on=i32::from_ne_bytes(b);
    if on!=0{crate::fd::flags_set(id,crate::fd::O_NONBLOCK,0);}
    else{crate::fd::flags_set(id,0,crate::fd::O_NONBLOCK);}
    return 0;
   }
   errno::neg(errno::ENOTTY)
  }
  Some(crate::fd::OpenKind::CharDevice(dev))=>{
   if let Some(r)=crate::linux_compat::linux_char_ioctl(id,cmd as u32,arg){r}
   else{crate::device::ioctl((dev>>8)as u32,(dev&0xff)as u32,cmd,arg)}
  },
  Some(crate::fd::OpenKind::Drm(d))=>crate::drm::ioctl(d,cmd,arg),
  Some(crate::fd::OpenKind::PtyMaster(i))=>crate::pty::ioctl_master(i,cmd,arg),
  Some(crate::fd::OpenKind::PtySlave(i))=>crate::pty::ioctl_slave(i,cmd,arg),
  _=>errno::neg(errno::ENOTTY)
 }
}
fn sys_readv(fd:u64,ptr:u64,count:i32)->i64{
 if count<=0{return errno::neg(errno::EINVAL)}
 let id=match fd_id(fd){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let mut total=0i64;
 for i in 0..count{
  let mut hdr=[0u8;16];
  if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,ptr as usize+(i as usize*16)){return errno::neg(e)}
  let base=u64::from_ne_bytes(hdr[0..8].try_into().unwrap());
  let len=u64::from_ne_bytes(hdr[8..16].try_into().unwrap());
  if len==0{continue}
  let mut done=0u64;
  while done<len{
   let mut buf=[0u8;512];
   let n=core::cmp::min(buf.len(),(len-done)as usize);
   let got=match crate::fd::read(id,&mut buf[..n]){Ok(g)=>g,Err(e)=>return if total==0{errno::neg(e)}else{total}};
   if got==0{break}
   if let Err(e)=crate::usercopy::copy_to_user(base as usize+done as usize,&buf[..got]){return if total==0{errno::neg(e)}else{total}}
   done+=got as u64;
   total+=got as i64;
  }
 }
 total
}
fn sys_writev(fd:u64,ptr:u64,count:i32)->i64{
 if count<=0{return errno::neg(errno::EINVAL)}
 let id=match fd_id(fd){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 if atomic_write_kind(id){
  let mut total=0usize;
  for i in 0..count as usize{
   let mut hdr=[0u8;16];
   if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,ptr as usize+i*16){return errno::neg(e)}
   let len=usize::from_ne_bytes(hdr[8..16].try_into().unwrap());
   total=match total.checked_add(len){Some(v)=>v,None=>return errno::neg(errno::EINVAL)};
   if total>ATOMIC_WRITE_MAX{return errno::neg(errno::EINVAL)}
  }
  if total==0{return 0}
  let mut stack=[0u8;4096];
  let heap=if total>stack.len(){let p=crate::kheap::kzalloc(total);if p.is_null(){return errno::neg(errno::ENOMEM)}Some(p)}else{None};
  let buf=if let Some(p)=heap{unsafe{core::slice::from_raw_parts_mut(p,total)}}else{&mut stack[..total]};
  let mut off=0usize;
  for i in 0..count as usize{
   let mut hdr=[0u8;16];
   if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,ptr as usize+i*16){if let Some(p)=heap{crate::kheap::kfree(p);}return errno::neg(e)}
   let base=u64::from_ne_bytes(hdr[0..8].try_into().unwrap()) as usize;
   let len=usize::from_ne_bytes(hdr[8..16].try_into().unwrap());
   if len==0{continue}
   if let Err(e)=crate::usercopy::copy_from_user(&mut buf[off..off+len],base){if let Some(p)=heap{crate::kheap::kfree(p);}return errno::neg(e)}
   off+=len;
  }
  let r=crate::fd::write(id,buf);
  if let Some(p)=heap{crate::kheap::kfree(p);}
  return match r{Ok(n)=>n as i64,Err(e)=>errno::neg(e)}
 }
 let mut total=0i64;
 for i in 0..count{
  let mut hdr=[0u8;16];
  if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,ptr as usize+(i as usize*16)){return errno::neg(e)}
  let base=u64::from_ne_bytes(hdr[0..8].try_into().unwrap());
  let len=u64::from_ne_bytes(hdr[8..16].try_into().unwrap());
  if len==0{continue}
  let mut done=0u64;
  while done<len{
   let mut buf=[0u8;512];
   let n=core::cmp::min(buf.len(),(len-done)as usize);
   if let Err(e)=crate::usercopy::copy_from_user(&mut buf[..n],base as usize+done as usize){return errno::neg(e)}
   match crate::fd::write(id,&buf[..n]){Ok(m)=>{done+=m as u64;total+=m as i64;if m<n{return total}},Err(e)=>return if total==0{errno::neg(e)}else{total}}
  }
 }
 total
}
fn sys_getdents64(fd:u64,ptr:u64,count:i32)->i64{
 if count<=0{return errno::neg(errno::EINVAL)}
 let id=match fd_id(fd){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
  let inode=match crate::fd::kind(id){Some(crate::fd::OpenKind::Inode(n))=>n,_=>return errno::neg(errno::ENOTDIR)};
  if inode.mode&0o170000!=crate::vfs::S_IFDIR{return errno::neg(errno::ENOTDIR)}
  let start=crate::fd::offset_get(id);
 let mut buf=[0u8;1024];
 let mut off=0usize;
 let cap=core::cmp::min(count as usize,buf.len());
 let mut saw_entry=false;
  let (emitted,next)=match crate::vfs::readdir_from_ino(inode.ino,start,|ino,mode,name,next_cookie|{
  saw_entry=true;
  let b=name.as_bytes();let nl=core::cmp::min(b.len(),63);let reclen=(19+nl+1+7)&!7;
  if off+reclen>cap{return false}
  buf[off..off+8].copy_from_slice(&ino.to_ne_bytes());
  buf[off+8..off+16].copy_from_slice(&next_cookie.to_ne_bytes());
  buf[off+16..off+18].copy_from_slice(&(reclen as u16).to_ne_bytes());
  buf[off+18]=match mode&0o170000{0o040000=>4u8,0o100000=>8u8,_=>0};
  buf[off+19..off+19+nl].copy_from_slice(&b[..nl]);buf[off+19+nl]=0;
  off+=reclen;true
 }){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 if off==0{
  if saw_entry{return errno::neg(errno::EINVAL)}
  crate::fd::offset_set(id,next);return 0
 }
 let _=emitted;
 if let Err(e)=crate::usercopy::copy_to_user(ptr as usize,&buf[..off]){return errno::neg(e)}
 crate::fd::offset_set(id,next);
 off as i64
}
fn sys_futex(uaddr:u64,op:i32,val:i32,timeout:u64,uaddr2:u64,val3:i32)->i64{
 match crate::futex::dispatch(uaddr,op as u32,val as u32,timeout,uaddr2,val3 as u32){Ok(v)=>v,Err(e)=>errno::neg(e)}
}

/* statx: fills a linux statx buffer from the path or fd. Layout follows the
   published Linux UAPI exactly (mode@28, spare@30, ino@32, size@40). */
#[repr(C)] struct StatxTs{tv_sec:i64,tv_nsec:u32,__reserved:u32}
#[repr(C)] struct Statx{stx_mask:u32,stx_blksize:u32,stx_attributes:u64,stx_nlink:u32,stx_uid:u32,stx_gid:u32,stx_mode:u16,__spare0:[u16;1],stx_ino:u64,stx_size:u64,stx_blocks:u64,stx_attributes_mask:u64,atime:StatxTs,btime:StatxTs,ctime:StatxTs,mtime:StatxTs,stx_rdev_major:u32,stx_rdev_minor:u32,stx_dev_major:u32,stx_dev_minor:u32,__spare2:[u64;14]}
impl Statx{fn zeroed()->Self{Self{stx_mask:0,stx_blksize:0,stx_attributes:0,stx_nlink:0,stx_uid:0,stx_gid:0,stx_mode:0,__spare0:[0;1],stx_ino:0,stx_size:0,stx_blocks:0,stx_attributes_mask:0,atime:StatxTs{tv_sec:0,tv_nsec:0,__reserved:0},btime:StatxTs{tv_sec:0,tv_nsec:0,__reserved:0},ctime:StatxTs{tv_sec:0,tv_nsec:0,__reserved:0},mtime:StatxTs{tv_sec:0,tv_nsec:0,__reserved:0},stx_rdev_major:0,stx_rdev_minor:0,stx_dev_major:0,stx_dev_minor:0,__spare2:[0;14]}}}
fn statx_ts(ns:i64)->StatxTs{StatxTs{tv_sec:ns.div_euclid(1_000_000_000),tv_nsec:ns.rem_euclid(1_000_000_000) as u32,__reserved:0}}
fn sys_statx(dirfd:i64,path:u64,flags:u64,mask:u64,buf:u64)->i64{
 const AT_FDCWD:i64=-100;const AT_EMPTY_PATH:u64=0x1000;const AT_SYMLINK_NOFOLLOW:u64=0x100;const AT_NO_AUTOMOUNT:u64=0x800;
 if flags&!(AT_EMPTY_PATH|AT_SYMLINK_NOFOLLOW|AT_NO_AUTOMOUNT|0x6000)!=0{return errno::neg(errno::EINVAL)}
 let _=mask;
 let follow=flags&AT_SYMLINK_NOFOLLOW==0;
 let inode=if flags&AT_EMPTY_PATH!=0{
  let mut b=[0u8;128];
  let raw=match copy_path(path,&mut b){Ok(v)=>v,Err(e)=>return errno::neg(e)};
  if raw.is_empty(){
   if dirfd==AT_FDCWD{
    let (cwd,cwdlen)=crate::task::with_current_process(|pr|(pr.cwd,pr.cwd_len)).unwrap_or(([b'/' ;128],1));
    let n=if cwdlen==0{1}else{cwdlen};
    let p=core::str::from_utf8(&cwd[..n.min(128)]).unwrap_or("/");
    match crate::vfs::lookup(p){Ok(n)=>n,Err(e)=>return errno::neg(e)}
   }else{
     match fd_id(dirfd as u64){Some(id)=>match crate::fd::kind(id){Some(crate::fd::OpenKind::Inode(n))=>crate::vfs::inode_by_ino(n.ino).unwrap_or(n),_=>return errno::neg(errno::EBADF)},None=>return errno::neg(errno::EBADF)}
   }
  }else{
   let (out,nr)=match at_resolve(dirfd,path,follow){Ok(v)=>v,Err(e)=>return e};
   let p=match core::str::from_utf8(&out[..nr]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
   match crate::vfs::lookup(p){Ok(n)=>n,Err(e)=>return errno::neg(e)}
  }
 }else{
  let (out,nr)=match at_resolve(dirfd,path,follow){Ok(v)=>v,Err(e)=>return e};
  let p=match core::str::from_utf8(&out[..nr]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
  match crate::vfs::lookup(p){Ok(n)=>n,Err(e)=>return errno::neg(e)}
 };
 let mut st=Statx::zeroed();
 st.stx_ino=inode.ino;
  st.stx_mode=inode.mode as u16;
    st.stx_nlink=inode.nlink;
  st.stx_size=inode.size;
 st.stx_blksize=4096;
 st.stx_blocks=crate::vfs::inode_allocated_blocks(inode.ino,inode.rdev).unwrap_or((inode.size+511)/512);
  st.atime=statx_ts(inode.atime_ns);st.mtime=statx_ts(inode.mtime_ns);st.ctime=statx_ts(inode.ctime_ns);
 st.stx_uid=inode.uid;st.stx_gid=inode.gid;
 let rdev=crate::vfs::inode_rdev(&inode);
 st.stx_rdev_major=((rdev>>8)&0xfff)as u32;st.stx_rdev_minor=((rdev&0xff)|((rdev>>12)&0xfffff00))as u32;
 st.stx_mask=0x1|0x2|0x4|0x8|0x10|0x20|0x40|0x80|0x100|0x200|0x400;
 copy_obj(buf,&st)
}
fn sys_waitid(idtype:i32,id:u64,info:u64,options:i32,rusage:u64)->i64{
 const P_PID:i32=0;const P_PGID:i32=1;const P_ALL:i32=2;const WEXITED:i64=4;const WNOHANG:i64=1;const WNOWAIT:i64=0x01000000;const WSTOPPED:i64=2;const WCONTINUED:i64=8;
 let opts=options as i64;
 if opts&!(WEXITED|WNOHANG|WNOWAIT|WSTOPPED|WCONTINUED)!=0{return errno::neg(errno::EINVAL)}
 let selector=match idtype{P_PID=>id as i64,P_PGID=>-(id as i64),P_ALL=>-1,_=>return errno::neg(errno::EINVAL)};
 let nohang=opts&WNOHANG!=0;let untraced=opts&WSTOPPED!=0;let cont=opts&WCONTINUED!=0;
 loop{
  match crate::task::reap_child_opts(selector,nohang,untraced,cont){
   Ok(crate::task::WaitOutcome::Reaped(pid,status,_,_))=>{
    /* Exited children report CLD_EXITED with the exit code; signal deaths
       report CLD_KILLED with the terminating signal (no core dumps). */
    let signaled=status&0x7f!=0;
    let si_code:u32=if signaled{crate::signal::CLD_KILLED as u32}else{crate::signal::CLD_EXITED as u32};
    let si_status:u32=if signaled{status as u32&0x7f}else{(status>>8) as u32&0xff};
    let si_signo:u32=if signaled{status as u32&0x7f}else{17};
    let mut b=[0u8;128];
    b[0..4].copy_from_slice(&si_signo.to_ne_bytes());
    b[4..8].copy_from_slice(&(0i32).to_ne_bytes());
    b[8..12].copy_from_slice(&si_code.to_ne_bytes());
    b[12..16].copy_from_slice(&0u32.to_ne_bytes());
    b[16..20].copy_from_slice(&pid.to_ne_bytes());
    b[20..24].copy_from_slice(&0u32.to_ne_bytes());
    b[24..28].copy_from_slice(&si_status.to_ne_bytes());
    if let Err(e)=crate::usercopy::copy_to_user(info as usize,&b){return errno::neg(e)}
    if rusage!=0{let zeros=[0u8;144];if let Err(e)=crate::usercopy::copy_to_user(rusage as usize,&zeros){return errno::neg(e)}}
    return 0;
   }
   Ok(crate::task::WaitOutcome::Stopped(pid,status))=>{
    /* CLD_STOPPED=5, status carries the stop signal. */
    let stop_sig=((status>>8)&0xff) as u32;
    let mut b=[0u8;128];
    b[0..4].copy_from_slice(&17u32.to_ne_bytes());
    b[4..8].copy_from_slice(&(0i32).to_ne_bytes());
    b[8..12].copy_from_slice(&5u32.to_ne_bytes());
    b[12..16].copy_from_slice(&0u32.to_ne_bytes());
    b[16..20].copy_from_slice(&pid.to_ne_bytes());
    b[20..24].copy_from_slice(&0u32.to_ne_bytes());
    b[24..28].copy_from_slice(&stop_sig.to_ne_bytes());
    if info!=0{if let Err(e)=crate::usercopy::copy_to_user(info as usize,&b){return errno::neg(e)}}
    return 0;
   }
   Ok(crate::task::WaitOutcome::Continued(pid))=>{
    /* CLD_CONTINUED=6. */
    let mut b=[0u8;128];
    b[0..4].copy_from_slice(&17u32.to_ne_bytes());
    b[4..8].copy_from_slice(&(0i32).to_ne_bytes());
    b[8..12].copy_from_slice(&6u32.to_ne_bytes());
    b[12..16].copy_from_slice(&0u32.to_ne_bytes());
    b[16..20].copy_from_slice(&pid.to_ne_bytes());
    b[20..24].copy_from_slice(&0u32.to_ne_bytes());
    b[24..28].copy_from_slice(&18u32.to_ne_bytes());
    if info!=0{if let Err(e)=crate::usercopy::copy_to_user(info as usize,&b){return errno::neg(e)}}
    return 0;
   }
   Ok(crate::task::WaitOutcome::NoHang)=>return 0,
   Ok(crate::task::WaitOutcome::Blocked)=>{if crate::task::has_deliverable_signal(){return errno::neg(errno::EINTR)}crate::task::block_current()},
   Err(e)=>return errno::neg(e),
  }
 }
}
fn sys_readlinkat(dirfd:i64,path:u64,buf:u64,bufsiz:u64)->i64{
 /* readlinkat reports the link itself: the last component is not followed. */
 let (out,nr)=match at_resolve(dirfd,path,false){Ok(v)=>v,Err(e)=>return e};
 let p=match core::str::from_utf8(&out[..nr]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 let node=match crate::vfs::lookup(p){Ok(n)=>n,Err(e)=>return errno::neg(e)};
 if node.mode & 0o170000 != 0o120000 {return errno::neg(errno::EINVAL)}
 let mut tb=[0u8;4096];
 let len=match crate::vfs::readlink_content(&node,&mut tb){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let n=core::cmp::min(len,bufsiz as usize);
 if let Err(e)=crate::usercopy::copy_to_user(buf as usize,&tb[..n]){return errno::neg(e)}
 n as i64
}
fn sys_faccessat(dirfd:i64,path:u64,mode:u64,flags:u64)->i64{
 const AT_EACCESS:u64=0x200;const AT_SYMLINK_NOFOLLOW:u64=0x100;
 if flags&!(AT_EACCESS|AT_SYMLINK_NOFOLLOW)!=0{return errno::neg(errno::EINVAL)}
 if mode&!7!=0{return errno::neg(errno::EINVAL)}
 let follow=flags&AT_SYMLINK_NOFOLLOW==0;
 let (out,n)=match at_resolve(dirfd,path,follow){Ok(v)=>v,Err(e)=>return e};
 let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::lookup(p){Ok(_)=>0,Err(e)=>errno::neg(e)}
}
fn sys_execveat(dirfd:i64,path:u64,argv:u64,envp:u64,flags:u64)->i64{
 const AT_FDCWD:i64=-100;const AT_EMPTY_PATH:u64=0x1000;const AT_SYMLINK_NOFOLLOW:u64=0x100;
 if flags&!(AT_EMPTY_PATH|AT_SYMLINK_NOFOLLOW)!=0{return errno::neg(errno::EINVAL)}
 let mut b=[0u8;128];
 let raw=match copy_path(path,&mut b){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 if flags&AT_EMPTY_PATH!=0&&raw.is_empty(){
  if dirfd==AT_FDCWD{return errno::neg(errno::ENOENT)}
  let (fdp,fdn)=match fd_abs_path(dirfd as usize){Ok(v)=>v,Err(e)=>return errno::neg(e)};
  let fp=match core::str::from_utf8(&fdp[..fdn]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
  return sys_execve_resolved(fp,argv,envp);
 }
 let (out,n)=match at_resolve(dirfd,path,true){Ok(v)=>v,Err(e)=>return e};
 let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 sys_execve_resolved(p,argv,envp)
}
fn sys_sched_priority(policy:u64,max:bool)->i64{
 match policy{0|3|5=>0,1|2=>if max{99}else{1},_=>errno::neg(errno::EINVAL)}
}
fn sys_sched_getaffinity(pid:u32,len:usize,mask:u64)->i64{
 if pid!=0&&pid!=crate::task::current_pid(){return errno::neg(errno::ESRCH)}
 if len<8{return errno::neg(errno::EINVAL)}
 let one=1u64;
 if let Err(e)=crate::usercopy::copy_to_user(mask as usize,&one.to_ne_bytes()){return errno::neg(e)}
 8
}
fn sys_poll(fds:u64,nfds:i32,timeout:i32)->i64{
 if nfds<0{return errno::neg(errno::EINVAL)}
 if timeout< -1{return errno::neg(errno::EINVAL)}
 /* Linux poll waits until a descriptor is ready, the timeout expires, or a
    handled signal arrives. The old code slept once without rechecking, so an
    event arriving during the wait (e.g. a SIGCHLD for signalfd) was lost. */
 let mut to_ns:u64=if timeout>0{(timeout as u64).saturating_mul(1_000_000)}else if timeout<0{u64::MAX}else{0};
 let infinite=timeout<0;
 loop{
  let mut ready=0i64;
  for i in 0..nfds.min(1024){
   let mut b=[0u8;8];
   if let Err(e)=crate::usercopy::copy_from_user(&mut b,(fds as usize)+(i as usize*8)){return errno::neg(e)}
   let fd=i32::from_ne_bytes(b[0..4].try_into().unwrap());
   if fd<0{continue}
   /* Linux poll reports only the requested events. */
   let want=u16::from_ne_bytes([b[4],b[5]]);
    match fd_id(fd as u64){
     Some(id)=>{
      let readable=match crate::fd::kind(id){
       Some(crate::fd::OpenKind::Console)=>true,
       Some(crate::fd::OpenKind::PipeRead(p))=>crate::pipe::has_data(p),
       Some(crate::fd::OpenKind::Inode(_))=>true,
       Some(crate::fd::OpenKind::Socket(sid))=>crate::socket::poll_readable(sid),
       Some(crate::fd::OpenKind::EventFd(c,_))=>c!=0,
       Some(crate::fd::OpenKind::SignalFd(mask))=>crate::fd::signalfd_readable(mask),
       Some(crate::fd::OpenKind::CharDevice(dev))=>crate::device::poll_readable((dev>>8) as u32,(dev&0xff) as u32),
       Some(crate::fd::OpenKind::PidFd(pid))=>crate::task::pid_exited(pid),
       Some(crate::fd::OpenKind::Drm(d))=>crate::drm::has_event(d),
       Some(crate::fd::OpenKind::SyncFile(sid))=>crate::linux_compat::sync_file_is_signaled(sid),
       Some(crate::fd::OpenKind::TimerFd(_,_))=>crate::fd::timerfd_readable(id),
       Some(crate::fd::OpenKind::PtyMaster(i))=>crate::pty::poll_master_readable(i),
       Some(crate::fd::OpenKind::PtySlave(i))=>crate::pty::poll_slave_readable(i),
       Some(crate::fd::OpenKind::Netlink)=>crate::netlink::has_data(id),
       _=>false,
      };
      let writable=match crate::fd::kind(id){
       Some(crate::fd::OpenKind::Console)=>true,
       Some(crate::fd::OpenKind::PipeWrite(p))=>crate::pipe::poll_writable(p),
       Some(crate::fd::OpenKind::Socket(sid))=>crate::socket::poll_writable(sid),
       Some(crate::fd::OpenKind::EventFd(_, _))=>true,
       Some(crate::fd::OpenKind::PtyMaster(i))=>crate::pty::poll_master_writable(i),
       Some(crate::fd::OpenKind::PtySlave(i))=>crate::pty::poll_slave_writable(i),
       Some(crate::fd::OpenKind::Netlink)=>true,
       _=>false,
      };
      let error=match crate::fd::kind(id){Some(crate::fd::OpenKind::PipeWrite(p))=>crate::pipe::poll_error(p),_=>false};
      let hangup=match crate::fd::kind(id){Some(crate::fd::OpenKind::PipeRead(p))=>crate::pipe::poll_hangup(p),_=>false};
      /* Honor the requested mask: only report events the caller asked for. */
      let mut rev=0u16;
      if want&0x1!=0 && readable{rev|=0x1}
      if want&0x4!=0 && writable{rev|=0x4}
      if error{rev|=0x8}
      if hangup{rev|=0x10}
      let addr=(fds as usize)+(i as usize*8)+6;
      if let Err(e)=crate::usercopy::copy_to_user(addr,&rev.to_ne_bytes()){return errno::neg(e)}
      if rev!=0{ready+=1;}
     }
     None=>{
      let addr=(fds as usize)+(i as usize*8)+6;
      if let Err(e)=crate::usercopy::copy_to_user(addr,&0x20u16.to_ne_bytes()){return errno::neg(e)}
      ready+=1;
     }
    }
  }
  if ready>0{return ready}
  /* A handled signal interrupts the wait, like wait4 and friends. */
  if crate::task::has_deliverable_signal(){return errno::neg(errno::EINTR)}
  if !infinite && to_ns==0{return 0}
  let step=core::cmp::min(to_ns,20_000_000u64);
  crate::task::sleep_until(crate::time::ticks_after_ns(step));
  to_ns=to_ns.saturating_sub(step);
 }
}
fn sys_ppoll(fds:u64,nfds:i32,timeout:u64,sigmask:u64)->i64{
 let t=if timeout==0{-1i32}else{
  let mut b=[0u8;16];
  if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut b,timeout as usize)}{return errno::neg(e)}
  let sec=i64::from_ne_bytes(b[0..8].try_into().unwrap());
  let nsec=i64::from_ne_bytes(b[8..16].try_into().unwrap());
  if sec<0||nsec<0{return errno::neg(errno::EINVAL)}
  if sec>i32::MAX as i64{i32::MAX}else{(sec as i32).saturating_mul(1000).saturating_add((nsec/1_000_000)as i32)}
 };
 if sigmask!=0{return errno::neg(errno::EINVAL)}
 sys_poll(fds,nfds,t)
}
fn sys_pread64(fd:u64,ptr:u64,len:i32,off:i64)->i64{
 if len<0||off<0{return errno::neg(errno::EINVAL)}
 let id=match fd_id(fd){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let mut buf=[0u8;512];
 let mut done=0usize;
 while done<len as usize{
  let n=core::cmp::min(buf.len(),len as usize-done);
  match crate::fd::read_at(id,off as u64+done as u64,&mut buf[..n]){Ok(g)=>{if g==0{break}if let Err(e)=crate::usercopy::copy_to_user(ptr as usize+done,&buf[..g]){return errno::neg(e)}done+=g},Err(e)=>return if done==0{errno::neg(e)}else{done as i64}}
 }
 done as i64
}
fn sys_pwrite64(fd:u64,ptr:u64,len:i32,off:i64)->i64{
 if len<0||off<0{return errno::neg(errno::EINVAL)}
 let id=match fd_id(fd){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let mut buf=[0u8;512];
 let mut done=0usize;
 while done<len as usize{
  let n=core::cmp::min(buf.len(),len as usize-done);
  if let Err(e)=crate::usercopy::copy_from_user(&mut buf[..n],ptr as usize+done){return errno::neg(e)}
  match crate::fd::write_at(id,off as u64+done as u64,&buf[..n]){Ok(g)=>done+=g,Err(e)=>return if done==0{errno::neg(e)}else{done as i64}}
 }
 done as i64
}
fn sys_fork()->i64{
 let frame=match crate::arch::x86_64::syscall::capture_fork_frame(){Some(f)=>f,None=>return errno::neg(errno::EINVAL)};
 match crate::task::fork_process(frame,0){Ok(pid)=>pid as i64,Err(e)=>errno::neg(e)}
}
fn sys_vfork()->i64{
 let frame=match crate::arch::x86_64::syscall::capture_fork_frame(){Some(f)=>f,None=>return errno::neg(errno::EINVAL)};
 let pid=match crate::task::fork_process_with_tids(frame,0x4000,0,0){Ok(pid)=>pid,Err(e)=>return errno::neg(e)};
 crate::task::vfork_wait(pid);
 pid as i64
}
fn sys_clone3(args:u64)->i64{
 let mut b=[0u8;64];
 if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut b,args as usize)}{return errno::neg(e)}
 let flags=u64::from_ne_bytes(b[0..8].try_into().unwrap())&!17;
  const CLONE_VM:u64=0x100;const CLONE_VFORK:u64=0x4000;const CLONE_THREAD:u64=0x10000;
  const CLONE_PARENT_SETTID:u64=0x100000;const CLONE_CHILD_CLEARTID:u64=0x200000;const CLONE_CHILD_SETTID:u64=0x1000000;const CLONE_DETACHED:u64=0x400000;
 let ctid=u64::from_ne_bytes(b[16..24].try_into().unwrap());
 let ptid=u64::from_ne_bytes(b[24..32].try_into().unwrap());
 let stack=u64::from_ne_bytes(b[40..48].try_into().unwrap());
 let tls=u64::from_ne_bytes(b[56..64].try_into().unwrap());
 /* CLONE_THREAD (pthreads): share the thread-group address space. A bare
    CLONE_VM/CLONE_VFORK spawn (glibc posix_spawn, Rust std Command) must
    exec or exit immediately; the child gets a COW copy instead of shared
    tables (parent suspension is not implemented -- the same documented
    deviation as vfork(2)). Sharing live tables with a concurrently running
    parent corrupts both sides at the child's exec teardown. */
 if flags&CLONE_THREAD!=0{
  if flags&CLONE_VM==0{return errno::neg(errno::EINVAL)}
  if stack==0{return errno::neg(errno::EINVAL)}
  /* clone3 passes the stack BOTTOM plus size (unlike legacy clone which
     passes the top); the child starts at the top, like Linux. */
  let size=u64::from_ne_bytes(b[48..56].try_into().unwrap());
  let top=match stack.checked_add(size){Some(v)=>v,None=>return errno::neg(errno::EINVAL)};
  if top==0{return errno::neg(errno::EINVAL)}
  let frame=match crate::arch::x86_64::syscall::capture_fork_frame(){Some(f)=>f,None=>return errno::neg(errno::EINVAL)};
  match crate::task::spawn_thread(frame,top,tls,ctid,ptid,flags){Ok(pid)=>pid as i64,Err(e)=>errno::neg(e)}
  }else{
   let allowed=CLONE_VM|CLONE_VFORK|CLONE_PARENT_SETTID|CLONE_CHILD_CLEARTID|CLONE_CHILD_SETTID|CLONE_DETACHED|0x04000000|0x08000000|0x10000000|0x20000000|0x40000000|0x02000000|0x00000080|0x00020000|0x100000000;
   /* CLONE_CLEAR_SIGHAND (clone3-only): popen/posix_spawn pass it; the child
      always execs immediately, and exec resets caught handlers anyway, so
      accepting it as a no-op is safe (same observable behavior). */
   if flags&!allowed!=0{return errno::neg(errno::EINVAL)}
   let mut frame=match crate::arch::x86_64::syscall::capture_fork_frame(){Some(f)=>f,None=>return errno::neg(errno::EINVAL)};
   if stack!=0{let size=u64::from_ne_bytes(b[48..56].try_into().unwrap());frame.rsp=match stack.checked_add(size){Some(v)=>v,None=>return errno::neg(errno::EINVAL)};}
   let child_set=if flags&CLONE_CHILD_SETTID!=0{ctid}else{0};
   let child_clear=if flags&CLONE_CHILD_CLEARTID!=0{ctid}else{0};
   let pid=match crate::task::fork_process_with_tids(frame,flags,child_set,child_clear){Ok(pid)=>pid,Err(e)=>return errno::neg(e)};
   if flags&CLONE_PARENT_SETTID!=0&&ptid!=0{let rc=copy_obj(ptid,&pid);if rc<0{return rc}}
   if flags&CLONE_VFORK!=0{crate::task::vfork_wait(pid);}
   pid as i64
  }
 }

/* Reads a sockaddr_un path into a fixed buffer, requiring the AF_UNIX family.
   Filesystem paths are NUL-terminated; abstract names start with a NUL byte
   and may contain interiors NULs, so they use the full length. */
fn sockaddr_path(addr:u64,len:u64)->Result<([u8;108],usize),i64>{
  if len<2{return Err(errno::EINVAL)}
 let mut hdr=[0u8;2];
 if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut hdr,addr as usize)}{return Err(e)}
 if u16::from_ne_bytes(hdr)!=1{return Err(errno::EAFNOSUPPORT)}
 let path_len=core::cmp::min(len as usize-2,108);
 let mut b=[0u8;108];
 if path_len==0{return Ok((b,0))}
 if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut b[..path_len],addr as usize+2)}{return Err(e)}
 if b[0]==0{
  /* Abstract: the name is the raw bytes after the leading NUL, whose length
     is path_len-1; keep the leading NUL so filesystem and abstract names
     never collide. Trailing NULs are part of the wire length on Linux, but
     the kernel compares the full sun_path, so keep path_len as given. */
  return Ok((b,path_len));
 }
 let end=b[..path_len].iter().position(|&c|c==0).unwrap_or(path_len);
 if core::str::from_utf8(&b[..end]).is_err(){return Err(errno::EINVAL)}
 Ok((b,end))
}
fn write_sockaddr_un(addr:u64,addrlen:u64,path:&[u8])->Result<(),i64>{
 if addr==0{return Ok(())}
 let want={let mut b=[0u8;4];if crate::usercopy::copy_from_user(&mut b,addrlen as usize).is_ok(){u32::from_ne_bytes(b)as usize}else{0}};
 let report_len=2+path.len().min(108);
 let report=core::cmp::min(want.max(2),report_len);
 let mut sa=[0u8;110];
 sa[0..2].copy_from_slice(&1u16.to_ne_bytes());
 if report>2{sa[2..report].copy_from_slice(&path[..report-2]);}
 if report>0{if let Err(e)=crate::usercopy::copy_to_user(addr as usize,&sa[..report]){return Err(e)}}
 if addrlen!=0{let l=report as u32;crate::usercopy::copy_to_user(addrlen as usize,&l.to_ne_bytes())?;}
 Ok(())
}
fn sockaddr_in_of(addr:u64,len:u64)->Result<(u32,u16),i64>{
 if len<8{return Err(errno::EINVAL)}
 let mut b=[0u8;8];
 if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut b,addr as usize)}{return Err(e)}
 if u16::from_ne_bytes([b[0],b[1]])!=2{return Err(errno::EAFNOSUPPORT)}
 Ok((u32::from_be_bytes([b[4],b[5],b[6],b[7]]),u16::from_be_bytes([b[2],b[3]])))
}
fn write_sockaddr_in(addr:u64,addrlen:u64,ip:u32,port:u16)->Result<(),i64>{
 if addr==0{return Ok(())}
 let want={let mut b=[0u8;4];if crate::usercopy::copy_from_user(&mut b,addrlen as usize).is_ok(){u32::from_ne_bytes(b)as usize}else{0}};
 let mut sa=[0u8;16];
 sa[0..2].copy_from_slice(&2u16.to_ne_bytes());
 sa[2..4].copy_from_slice(&port.to_be_bytes());
 sa[4..8].copy_from_slice(&ip.to_be_bytes());
 let report=core::cmp::min(want.max(8),16);
 crate::usercopy::copy_to_user(addr as usize,&sa[..report])?;
 if addrlen!=0{let l=16u32;crate::usercopy::copy_to_user(addrlen as usize,&l.to_ne_bytes())?;}
 Ok(())
}
fn sys_socket(domain:i32,ty:i32,_proto:i32)->i64{
 let id=match domain{
  1=>{let k=ty as u32&0xf;match crate::socket::socket(if k==5{1}else{k}){Ok(s)=>s,Err(e)=>return errno::neg(e)}},
  2=>match ty as u32&0xf{
   crate::socket::SOCK_DGRAM=>match crate::net::udp_open(){Ok(i)=>crate::socket::INET_UDP_BASE+i,Err(e)=>return errno::neg(e)},
   crate::socket::SOCK_STREAM=>match crate::net::tcp_open(){Ok(i)=>crate::socket::INET_TCP_BASE+i,Err(e)=>return errno::neg(e)},
   _=>return errno::neg(errno::EINVAL),
  },
  16=>match ty as u32&0xf{
   3|crate::socket::SOCK_DGRAM=>0u8,
   _=>return errno::neg(errno::EINVAL),
  },
  _=>return errno::neg(errno::EAFNOSUPPORT),
 };
 let desc=if domain==16{
  match crate::fd::alloc_file(crate::fd::OpenKind::Netlink){Ok(d)=>{crate::netlink::reset(d);d},Err(e)=>return errno::neg(e)}
 }else{
  match crate::fd::alloc_file(crate::fd::OpenKind::Socket(id)){Ok(d)=>d,Err(e)=>{if domain==2{if ty as u32&0xf==crate::socket::SOCK_DGRAM{crate::net::udp_close(id)}else{crate::net::tcp_close(id)}}else{crate::socket::close(id)};return errno::neg(e)}}
 };
 let ty_flags=ty as u32;
 match crate::task::with_current_process(|p|p.fds.install(desc)){
  Some(Ok(fd))=>{
   if ty_flags&crate::socket::SOCK_NONBLOCK!=0{crate::fd::flags_set(desc,crate::fd::O_NONBLOCK,0);}
   if ty_flags&crate::socket::SOCK_CLOEXEC!=0{let _=crate::task::with_current_process(|p|p.fds.set_close_exec(fd as usize,true));}
   fd as i64
  }
  Some(Err(e))=>{crate::fd::release(desc);errno::neg(e)}
  None=>{crate::fd::release(desc);errno::neg(errno::ESRCH)}
 }
}
fn sys_socketpair(domain:i32,ty:i32,_proto:i32,sv:u64)->i64{
 /* The type argument carries SOCK_NONBLOCK/SOCK_CLOEXEC in its high bits
    (Python and glibc pass SOCK_CLOEXEC by default), so the socket kind is
    the low nibble and the flags apply to both descriptors, as in socket(2). */
 let kind=ty as u32&0xf;let flags=ty as u32&!0xf;
 if flags&!(crate::socket::SOCK_NONBLOCK|crate::socket::SOCK_CLOEXEC)!=0{return errno::neg(errno::EINVAL)}
 if domain!=1{return errno::neg(errno::EAFNOSUPPORT)}
 if kind!=crate::socket::SOCK_STREAM&&kind!=crate::socket::SOCK_DGRAM&&kind!=5{return errno::neg(errno::ESOCKTNOSUPPORT)}
 let (a,b)=match crate::socket::socketpair_kind(if kind==5{crate::socket::SOCK_STREAM}else{kind}){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let da=match crate::fd::alloc_file(crate::fd::OpenKind::Socket(a)){Ok(d)=>d,Err(e)=>{crate::socket::close(a);crate::socket::close(b);return errno::neg(e)}};
 let db=match crate::fd::alloc_file(crate::fd::OpenKind::Socket(b)){Ok(d)=>d,Err(e)=>{crate::fd::release(da);crate::socket::close(a);crate::socket::close(b);return errno::neg(e)}};
 let installed=match crate::task::with_current_process(|p|p.fds.install_pair(da,db)){Some(Ok(pair))=>pair,Some(Err(e))=>{crate::fd::release(da);crate::fd::release(db);crate::socket::close(a);crate::socket::close(b);return errno::neg(e)},None=>{crate::fd::release(da);crate::fd::release(db);crate::socket::close(a);crate::socket::close(b);return errno::neg(errno::ESRCH)}};
 if flags&crate::socket::SOCK_NONBLOCK!=0{crate::fd::flags_set(da,crate::fd::O_NONBLOCK,0);crate::fd::flags_set(db,crate::fd::O_NONBLOCK,0);}
 if flags&crate::socket::SOCK_CLOEXEC!=0{let _=crate::task::with_current_process(|p|{p.fds.set_close_exec(installed.0 as usize,true);p.fds.set_close_exec(installed.1 as usize,true);});}
 let pair=[installed.0 as u32,installed.1 as u32];
 let bytes=unsafe{core::slice::from_raw_parts(pair.as_ptr()as*const u8,8)};
 match crate::usercopy::copy_to_user(sv as usize,bytes){Ok(())=>0,Err(e)=>{let _=crate::fd::close(installed.0 as usize);let _=crate::fd::close(installed.1 as usize);errno::neg(e)}}
}
fn netlink_fd(fd:usize)->bool{
 crate::task::with_current_process(|p|p.fds.get(fd)).flatten().map(|id|matches!(crate::fd::kind(id),Some(crate::fd::OpenKind::Netlink))).unwrap_or(false)
}
fn sock_fd(fd:usize)->Result<u8,i64>{
 let r=match crate::task::with_current_process(|p|p.fds.get(fd)).flatten(){
  Some(id)=>match crate::fd::kind(id){Some(crate::fd::OpenKind::Socket(s))=>Ok(s),other=>{Err(errno::ENOTSOCK)}},
  None=>{Err(errno::EBADF)},
 };
 r
}
fn sys_bind(fd:usize,addr:u64,len:u64)->i64{
 if netlink_fd(fd){let _=(addr,len);return 0;}
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 if let Some(tcp)=crate::socket::inet_kind(sock){
  let (ip,port)=match sockaddr_in_of(addr,len){Ok(v)=>v,Err(e)=>return errno::neg(e)};
  let r=if tcp{crate::net::tcp_bind(sock-crate::socket::INET_TCP_BASE,ip,port)}else{crate::net::udp_bind(sock-crate::socket::INET_UDP_BASE,ip,port)};
  return match r{Ok(())=>0,Err(e)=>errno::neg(e)};
 }
  let (pb,pl)=match sockaddr_path(addr,len){Ok(v)=>v,Err(e)=>return errno::neg(e)};
  match crate::socket::bind_bytes(sock,&pb[..pl]){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_listen(fd:usize,_backlog:i32)->i64{
 if netlink_fd(fd){return errno::neg(errno::EOPNOTSUPP);}
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>{return errno::neg(e)}};
 if let Some(tcp)=crate::socket::inet_kind(sock){
  if !tcp{return errno::neg(errno::EOPNOTSUPP)}
  return match crate::net::tcp_listen(sock-crate::socket::INET_TCP_BASE){Ok(())=>0,Err(e)=>errno::neg(e)};
 }
 match crate::socket::listen(sock){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_accept(fd:usize,addr:u64,addrlen:u64)->i64{accept_impl(fd,addr,addrlen,0)}
fn accept_impl(fd:usize,addr:u64,addrlen:u64,extra:u32)->i64{
 if netlink_fd(fd){return errno::neg(errno::EOPNOTSUPP);}
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 if let Some(tcp)=crate::socket::inet_kind(sock){
  if !tcp{return errno::neg(errno::EOPNOTSUPP)}
  let nonblock=fd_id(fd as u64).map(crate::fd::is_nonblock).unwrap_or(false)||extra&crate::socket::SOCK_NONBLOCK!=0;
  let server=match crate::net::tcp_accept(sock-crate::socket::INET_TCP_BASE,nonblock){Ok(s)=>s,Err(e)=>return errno::neg(e)};
  let desc=match crate::fd::alloc_file(crate::fd::OpenKind::Socket(crate::socket::INET_TCP_BASE+server)){Ok(d)=>d,Err(e)=>return errno::neg(e)};
  if extra&crate::socket::SOCK_NONBLOCK!=0{crate::fd::flags_set(desc,crate::fd::O_NONBLOCK,0);}
  return match crate::task::with_current_process(|p|p.fds.install(desc)){
   Some(Ok(newfd))=>{
    if extra&crate::socket::SOCK_CLOEXEC!=0{let _=crate::task::with_current_process(|p|p.fds.set_close_exec(newfd as usize,true));}
    /* Report the peer address like Linux does. */
    if let Ok((ip,port))=crate::net::tcp_peername(server){
     if let Err(e)=write_sockaddr_in(addr,addrlen,ip,port){let _=crate::fd::close(newfd as usize);return errno::neg(e)}
    }
    newfd as i64
   }
   Some(Err(e))=>{crate::fd::release(desc);errno::neg(e)}
   None=>{crate::fd::release(desc);errno::neg(errno::ESRCH)}
  }
 }
 let nonblock=fd_id(fd as u64).map(crate::fd::is_nonblock).unwrap_or(false)||extra&crate::socket::SOCK_NONBLOCK!=0;
 let server=match crate::socket::accept(sock,nonblock){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 let desc=match crate::fd::alloc_file(crate::fd::OpenKind::Socket(server)){Ok(d)=>d,Err(e)=>{crate::socket::close(server);return errno::neg(e)}};
 if extra&crate::socket::SOCK_NONBLOCK!=0{crate::fd::flags_set(desc,crate::fd::O_NONBLOCK,0);}
 match crate::task::with_current_process(|p|p.fds.install(desc)){
  Some(Ok(newfd))=>{
   if extra&crate::socket::SOCK_CLOEXEC!=0{let _=crate::task::with_current_process(|p|p.fds.set_close_exec(newfd as usize,true));}
   if addr!=0&&addrlen!=0{
    /* Report the peer's bound path as the accepted address. */
    let p=crate::socket::path_of(server).unwrap_or([0;108]);
    let n=crate::socket::path_len_of(server);
    let mut sa=[0u8;110];
    sa[0..2].copy_from_slice(&1u16.to_ne_bytes());
    sa[2..2+n.min(108)].copy_from_slice(&p[..n.min(108)]);
    let want={let mut b=[0u8;4];if crate::usercopy::copy_from_user(&mut b,addrlen as usize).is_ok(){u32::from_ne_bytes(b)as usize}else{0}};
    let report=core::cmp::min(want.max(2),2+n.min(108));
    if report>0{if let Err(e)=crate::usercopy::copy_to_user(addr as usize,&sa[..report]){let _=crate::fd::close(newfd as usize);return errno::neg(e)}}
    if addrlen!=0{let len=report as u32;if let Err(e)=crate::usercopy::copy_to_user(addrlen as usize,&len.to_ne_bytes()){let _=crate::fd::close(newfd as usize);return errno::neg(e)}}
   }
   newfd as i64
  }
  Some(Err(e))=>{crate::fd::release(desc);errno::neg(e)}
  None=>{crate::fd::release(desc);errno::neg(errno::ESRCH)}
 }
}
fn sys_connect(fd:usize,addr:u64,len:u64)->i64{
 if netlink_fd(fd){let _=(addr,len);return 0;}
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 if let Some(tcp)=crate::socket::inet_kind(sock){
  let (ip,port)=match sockaddr_in_of(addr,len){Ok(v)=>v,Err(e)=>return errno::neg(e)};
  let r=if tcp{crate::net::tcp_connect(sock-crate::socket::INET_TCP_BASE,ip,port)}else{crate::net::udp_connect(sock-crate::socket::INET_UDP_BASE,ip,port)};
  return match r{Ok(())=>0,Err(e)=>errno::neg(e)};
 }
 let (pb,pl)=match sockaddr_path(addr,len){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 match crate::socket::connect_bytes(sock,&pb[..pl]){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_sendto(fd:usize,buf:u64,len:usize,_flags:u64,addr:u64,addrlen:u64)->i64{
 let nonblock=fd_id(fd as u64).map(crate::fd::is_nonblock).unwrap_or(false)||_flags&0x40!=0;
 if netlink_fd(fd){
  let oid=match fd_id(fd as u64){Some(v)=>v,None=>return errno::neg(errno::EBADF)};
  let n=core::cmp::min(len,512);let mut b=[0u8;512];
  if n>0{if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut b[..n],buf as usize)}{return errno::neg(e)}}
  return match crate::netlink::send(oid,&b[..n]){Ok(_)=>len as i64,Err(e)=>errno::neg(e)};
 }
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 if let Some(tcp)=crate::socket::inet_kind(sock){
  if tcp{
   let mut chunk=[0u8;512];let mut done=0usize;
   while done<len{
    let n=core::cmp::min(chunk.len(),len-done);
    if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut chunk[..n],buf as usize+done)}{return if done==0{errno::neg(e)}else{done as i64}}
    match crate::net::tcp_send(sock-crate::socket::INET_TCP_BASE,&chunk[..n]){Ok(g)=>{done+=g;if g<n{return done as i64}},Err(e)=>return if done==0{errno::neg(e)}else{done as i64}}
   }
   return done as i64;
  }
  let to=if addr!=0{Some(match sockaddr_in_of(addr,addrlen){Ok(v)=>v,Err(e)=>return errno::neg(e)})}else{None};
  if len>1472{return errno::neg(errno::EMSGSIZE)}
  let mut chunk=[0u8;1472];
  if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut chunk[..len],buf as usize)}{return errno::neg(e)}
  return match crate::net::udp_send(sock-crate::socket::INET_UDP_BASE,to,&chunk[..len]){Ok(g)=>g as i64,Err(e)=>errno::neg(e)};
 }
 if matches!(crate::socket::kind_of(sock),Some(crate::socket::SockKind::Dgram)){
  /* Datagram: one message per call, with an optional destination. */
  if len>crate::socket::DGRAM_DATA_MAX{return errno::neg(errno::EMSGSIZE)}
  let mut msg=[0u8;4096];
  if len>0{if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut msg[..len],buf as usize)}{return errno::neg(e)}}
  if addr!=0{
   let (pb,pl)=match sockaddr_path(addr,addrlen){Ok(v)=>v,Err(e)=>return errno::neg(e)};
   return match crate::socket::dgram_sendto(sock,&pb[..pl],&msg[..len],nonblock){Ok(n)=>n as i64,Err(e)=>errno::neg(e)};
  }else{
   return match crate::socket::send(sock,&msg[..len],nonblock){Ok(n)=>n as i64,Err(e)=>errno::neg(e)};
  }
 }
 /* A stream send must be one contiguous write (XCB/Wayland requests). */
 if len<=ATOMIC_WRITE_MAX{
  if len==0{return 0}
  let mut stack=[0u8;4096];
  let heap=if len>stack.len(){let p=crate::kheap::kzalloc(len);if p.is_null(){return errno::neg(errno::ENOMEM)}Some(p)}else{None};
  let data=if let Some(p)=heap{unsafe{core::slice::from_raw_parts_mut(p,len)}}else{&mut stack[..len]};
  if let Err(e)=unsafe{crate::usercopy::copy_from_user(data,buf as usize)}{if let Some(p)=heap{crate::kheap::kfree(p);}return errno::neg(e)}
  let r=crate::socket::send(sock,data,nonblock);
  if let Some(p)=heap{crate::kheap::kfree(p);}
  return match r{Ok(n)=>n as i64,Err(e)=>errno::neg(e)};
 }
 let mut chunk=[0u8;512];let mut done=0usize;
 while done<len{
  let n=core::cmp::min(chunk.len(),len-done);
  if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut chunk[..n],buf as usize+done)}{return if done==0{errno::neg(e)}else{done as i64}}
  match crate::socket::send(sock,&chunk[..n],nonblock){Ok(g)=>{done+=g;if g<n{return done as i64}},Err(e)=>return if done==0{errno::neg(e)}else{done as i64}}
 }
 done as i64
}
fn sys_recvfrom(fd:usize,buf:u64,len:usize,_flags:u64,addr:u64,addrlen:u64)->i64{
 let nonblock=fd_id(fd as u64).map(crate::fd::is_nonblock).unwrap_or(false)||_flags&0x40!=0;
 if len==0{return 0}
 if netlink_fd(fd){
  let oid=match fd_id(fd as u64){Some(v)=>v,None=>return errno::neg(errno::EBADF)};
  let n=core::cmp::min(len,512);let mut b=[0u8;512];
  let got=match crate::netlink::recv(oid,&mut b[..n],nonblock){Ok(g)=>g,Err(e)=>return errno::neg(e)};
  if got>0{if let Err(e)=unsafe{crate::usercopy::copy_to_user(buf as usize,&b[..got])}{return errno::neg(e)}}
  if addr!=0{
   let mut sa=[0u8;12];sa[0..2].copy_from_slice(&16u16.to_ne_bytes());
   if let Err(e)=unsafe{crate::usercopy::copy_to_user(addr as usize,&sa)}{return errno::neg(e)}
   if addrlen!=0{let l=12u32;let _=unsafe{crate::usercopy::copy_to_user(addrlen as usize,&l.to_ne_bytes())};}
  }
  return got as i64;
 }
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 if let Some(tcp)=crate::socket::inet_kind(sock){
  let n=core::cmp::min(len,1472);
  let mut chunk=[0u8;1472];
  if tcp{
   if nonblock && !crate::net::tcp_readable(sock-crate::socket::INET_TCP_BASE){return errno::neg(errno::EAGAIN)}
   let got=match crate::net::tcp_recv(sock-crate::socket::INET_TCP_BASE,&mut chunk[..n]){Ok(g)=>g,Err(e)=>return errno::neg(e)};
   if got==0{return 0}
   if let Err(e)=unsafe{crate::usercopy::copy_to_user(buf as usize,&chunk[..got])}{return errno::neg(e)}
   if let Ok((ip,port))=crate::net::tcp_peername(sock-crate::socket::INET_TCP_BASE){
    if let Err(e)=write_sockaddr_in(addr,addrlen,ip,port){return errno::neg(e)}
   }
   return got as i64;
  }
  if nonblock&&!crate::net::udp_readable(sock-crate::socket::INET_UDP_BASE){return errno::neg(errno::EAGAIN)}
  let(got,ip,port)=match crate::net::udp_recv(sock-crate::socket::INET_UDP_BASE,&mut chunk[..n]){Ok(v)=>v,Err(e)=>return errno::neg(e)};
  if let Err(e)=unsafe{crate::usercopy::copy_to_user(buf as usize,&chunk[..got])}{return errno::neg(e)}
  if let Err(e)=write_sockaddr_in(addr,addrlen,ip,port){return errno::neg(e)}
  return got as i64;
 }
 if matches!(crate::socket::kind_of(sock),Some(crate::socket::SockKind::Dgram)){
  let n=core::cmp::min(len,crate::socket::DGRAM_DATA_MAX);
  let mut chunk=[0u8;4096];
  let (got,src,srclen)=match crate::socket::dgram_recvfrom(sock,&mut chunk[..n],nonblock){Ok(v)=>v,Err(e)=>return errno::neg(e)};
  if got>0{if let Err(e)=unsafe{crate::usercopy::copy_to_user(buf as usize,&chunk[..got])}{return errno::neg(e)}}
  if let Err(e)=write_sockaddr_un(addr,addrlen,&src[..srclen]){return errno::neg(e)}
  return got as i64;
 }
 let mut chunk=[0u8;512];let mut done=0usize;
 while done<len{
  let n=core::cmp::min(chunk.len(),len-done);
  let got=match crate::socket::recv(sock,&mut chunk[..n],nonblock){Ok(g)=>g,Err(e)=>return if done==0{errno::neg(e)}else{done as i64}};
  if got==0{break}
  if let Err(e)=unsafe{crate::usercopy::copy_to_user(buf as usize+done,&chunk[..got])}{return if done==0{errno::neg(e)}else{done as i64}}
  done+=got;
 }
 done as i64
}
fn sys_shutdown(fd:usize,how:i32)->i64{
 if netlink_fd(fd){let _=how;return 0;}
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 if let Some(tcp)=crate::socket::inet_kind(sock){
  if tcp{return match crate::net::tcp_shutdown(sock-crate::socket::INET_TCP_BASE,how){Ok(())=>0,Err(e)=>errno::neg(e)}}
  return 0;
 }
 match crate::socket::shutdown(sock,how){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_getpeername(fd:usize,addr:u64,addrlen:u64)->i64{
 if netlink_fd(fd){return errno::neg(errno::ENOTCONN);}
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 if let Some(tcp)=crate::socket::inet_kind(sock){
  let peer=if tcp{crate::net::tcp_peername(sock-crate::socket::INET_TCP_BASE)}else{crate::net::udp_peername(sock-crate::socket::INET_UDP_BASE)};
  return match peer{
   Ok((ip,port))=>match write_sockaddr_in(addr,addrlen,ip,port){Ok(())=>0,Err(e)=>errno::neg(e)},
   Err(e)=>errno::neg(e),
  };
 }
 if matches!(crate::socket::kind_of(sock),Some(crate::socket::SockKind::Dgram)){
  return match crate::socket::dgram_peer_of(sock){
   Ok((p,n))=>match write_sockaddr_un(addr,addrlen,&p[..n]){Ok(())=>0,Err(e)=>errno::neg(e)},
   Err(e)=>errno::neg(e),
  };
 }
 /* Stream: report the connected peer's path if there is one. */
 let peer=crate::socket::peer_of(sock);
 match peer{
  Some(p)=>{
   let path=crate::socket::path_of(p).unwrap_or([0;108]);
   let n=crate::socket::path_len_of(p);
   match write_sockaddr_un(addr,addrlen,&path[..n]){Ok(())=>0,Err(e)=>errno::neg(e)}
  }
  None=>errno::neg(errno::ENOTCONN),
 }
}
fn sys_getsockname(fd:usize,addr:u64,addrlen:u64)->i64{
 if netlink_fd(fd){
  if addr!=0 && addrlen!=0{
   let mut sa=[0u8;12]; sa[0..2].copy_from_slice(&16u16.to_ne_bytes());
   let want={let mut b=[0u8;4];if crate::usercopy::copy_from_user(&mut b,addrlen as usize).is_ok(){u32::from_ne_bytes(b)as usize}else{0}};
   let report=core::cmp::min(want,12);
   if report>0{let _=crate::usercopy::copy_to_user(addr as usize,&sa[..report]);}
   let _=crate::usercopy::copy_to_user(addrlen as usize,&(12u32).to_ne_bytes());
  }
  return 0;
 }
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 if let Some(tcp)=crate::socket::inet_kind(sock){
  let local=if tcp{crate::net::tcp_local(sock-crate::socket::INET_TCP_BASE)}else{crate::net::udp_local(sock-crate::socket::INET_UDP_BASE)};
  return match local{
   Ok((ip,port))=>match write_sockaddr_in(addr,addrlen,ip,port){Ok(())=>0,Err(e)=>errno::neg(e)},
   Err(e)=>errno::neg(e),
  };
 }
 let p=crate::socket::path_of(sock).unwrap_or([0;108]);
 let n=crate::socket::path_len_of(sock);
 let mut sa=[0u8;110];
 sa[0..2].copy_from_slice(&1u16.to_ne_bytes());
 sa[2..2+n.min(108)].copy_from_slice(&p[..n.min(108)]);
 if addr!=0{
  let want={let mut b=[0u8;4];if crate::usercopy::copy_from_user(&mut b,addrlen as usize).is_ok(){u32::from_ne_bytes(b)as usize}else{0}};
  let report=core::cmp::min(want.max(2),2+n.min(108));
  if report>0{if let Err(e)=crate::usercopy::copy_to_user(addr as usize,&sa[..report]){return errno::neg(e)}}
  if addrlen!=0{let len=report as u32;if let Err(e)=crate::usercopy::copy_to_user(addrlen as usize,&len.to_ne_bytes()){return errno::neg(e)}}
 }
 0
}

fn resolve_str_follow(p:&str,follow:bool)->Result<([u8;128],usize),i64>{
 let (cwd,cwdlen,root,rootlen)=crate::task::with_current_process(|pr|(pr.cwd,pr.cwd_len,pr.root,pr.root_len)).unwrap_or(([0u8;128],1,[b'/' ;128],1));
 let mut input=[0u8;256];let mut ilen=0usize;
 if p.starts_with('/') && rootlen>1 {
  let rl=rootlen.min(120);
  input[..rl].copy_from_slice(&root[..rl]); ilen=rl;
  if ilen>0 && input[ilen-1]!=b'/'{input[ilen]=b'/';ilen+=1;}
  let pl=p.len().min(120-ilen);
  input[ilen..ilen+pl].copy_from_slice(&p.as_bytes()[..pl]); ilen+=pl;
  if follow{input[ilen]=0;}
 }
 let input_str=if ilen>0 && (follow && input[0]!=0 || !follow){core::str::from_utf8(&input[..ilen]).unwrap_or(p)} else {p};
 let cwd_slice=if cwdlen==0{&[b'/'][..]}else{&cwd[..cwdlen]};
 let mut out=[0u8;128];
  let n=crate::vfs::resolve_follow(cwd_slice,input_str,follow,&mut out).map_err(|e|errno::neg(e))?;
 Ok((out,n))
}
fn resolve_path_ptr(path_ptr:u64)->Result<([u8;128],usize),i64>{
 let mut b=[0u8;128];
 let p=copy_path(path_ptr,&mut b)?;
 resolve_str_follow(p,true)
}
fn resolve_path_ptr_nofollow(path_ptr:u64)->Result<([u8;128],usize),i64>{
 let mut b=[0u8;128];
 let p=copy_path(path_ptr,&mut b)?;
 resolve_str_follow(p,false)
}
/* Absolute path snapshot of an open file description (recorded at open). */
fn fd_abs_path(fd:usize)->Result<([u8;128],usize),i64>{
 let id=match fd_id(fd as u64){Some(id)=>id,None=>return Err(errno::neg(errno::EBADF))};
 match crate::fd::kind(id){
  Some(crate::fd::OpenKind::Inode(n))=>{
   let mut out=[0u8;128];
   let l=n.name_len.min(127);
   out[..l].copy_from_slice(&n.name[..l]);
   if l==0||out[0]!=b'/'{return Err(errno::neg(errno::ENOTDIR))}
   Ok((out,l))
  }
  Some(_)=>Err(errno::neg(errno::ENOTDIR)),
  None=>Err(errno::neg(errno::EBADF)),
 }
}
/* Absolute path of a directory fd for *at resolution. */
fn dirfd_abs_path(fd:usize)->Result<([u8;128],usize),i64>{
 let id=match fd_id(fd as u64){Some(id)=>id,None=>return Err(errno::neg(errno::EBADF))};
 match crate::fd::kind(id){
  Some(crate::fd::OpenKind::Inode(n))=>{
   if n.mode&0o170000!=crate::vfs::S_IFDIR{return Err(errno::neg(errno::ENOTDIR))}
   let mut out=[0u8;128];
   let l=n.name_len.min(127);
   out[..l].copy_from_slice(&n.name[..l]);
   if l==0||out[0]!=b'/'{return Err(errno::neg(errno::ENOTDIR))}
   Ok((out,l))
  }
  Some(_)=>Err(errno::neg(errno::ENOTDIR)),
  None=>Err(errno::neg(errno::EBADF)),
 }
}
/* Resolves an *at path: absolute paths ignore dirfd, AT_FDCWD uses the cwd,
   otherwise the path is joined onto the directory fd (snapshot at open).
   Empty paths are rejected here; AT_EMPTY_PATH callers handle them first. */
fn at_resolve(dirfd:i64,path_ptr:u64,follow:bool)->Result<([u8;128],usize),i64>{
 const AT_FDCWD:i64=-100;
 let mut b=[0u8;128];
 let p=copy_path(path_ptr,&mut b)?;
 if p.is_empty(){return Err(errno::neg(errno::ENOENT))}
 if p.starts_with('/')||dirfd==AT_FDCWD{
  return resolve_str_follow(p,follow);
 }
 if dirfd<0{return Err(errno::neg(errno::EBADF))}
 let (d,dl)=dirfd_abs_path(dirfd as usize)?;
 let dstr=core::str::from_utf8(&d[..dl]).map_err(|_|errno::neg(errno::EINVAL))?;
 let mut joined=[0u8;256];
 let (mut jl,dl2,pl)=(0usize,dstr.len(),p.len());
 if dl2+1+pl>127{return Err(errno::neg(errno::ENAMETOOLONG))}
 joined[..dl2].copy_from_slice(dstr.as_bytes());jl=dl2;
 if jl==0||joined[jl-1]!=b'/'{joined[jl]=b'/';jl+=1;}
 joined[jl..jl+pl].copy_from_slice(p.as_bytes());jl+=pl;
 let jstr=core::str::from_utf8(&joined[..jl]).map_err(|_|errno::neg(errno::EINVAL))?;
 resolve_str_follow(jstr,follow)
}
fn at_resolve_nofollow(dirfd:i64,path_ptr:u64)->Result<([u8;128],usize),i64>{at_resolve(dirfd,path_ptr,false)}
fn sys_chdir(path_ptr:u64)->i64{
 let (out,n)=match resolve_path_ptr(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 if !crate::vfs::is_dir(path){return errno::neg(errno::ENOTDIR)}
 let _=crate::task::with_current_process(|pr|{pr.set_cwd(path);});
 0
}
fn sys_fchdir(fd:usize)->i64{
 let id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 match crate::fd::kind(id){
  Some(crate::fd::OpenKind::Inode(n))=>{
   if n.mode & 0o170000 != crate::vfs::S_IFDIR as u32 {return errno::neg(errno::ENOTDIR)}
   let path=core::str::from_utf8(&n.name[..n.name_len]).unwrap_or("/");
   let _=crate::task::with_current_process(|pr|{pr.set_cwd(path);});
   0
  }
  _=>errno::neg(errno::ENOTDIR)
 }
}
fn sys_mkdir(path_ptr:u64,mode:u32)->i64{
 let (out,n)=match resolve_path_ptr(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::mkdir(path,mode&0o777){Ok(_)=>0,Err(e)=>errno::neg(e)}
}
fn sys_mkdirat(dirfd:i64,path_ptr:u64,mode:u32)->i64{
 let (out,n)=match at_resolve(dirfd,path_ptr,true){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::mkdir(path,mode&0o777){Ok(_)=>0,Err(e)=>errno::neg(e)}
}
fn sys_mknodat(dirfd:i64,path_ptr:u64,mode:u32,rdev:u64)->i64{
 let (out,n)=match at_resolve(dirfd,path_ptr,true){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::mknod(path,mode,rdev){Ok(_)=>0,Err(e)=>errno::neg(e)}
}
fn sys_rmdir(path_ptr:u64)->i64{
 let (out,n)=match resolve_path_ptr(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::rmdir(path){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_rename(old_ptr:u64,new_ptr:u64)->i64{
 let (o,on)=match resolve_path_ptr_nofollow(old_ptr){Ok(v)=>v,Err(e)=>return e};
 let (nw,nn)=match resolve_path_ptr_nofollow(new_ptr){Ok(v)=>v,Err(e)=>return e};
 let old=match core::str::from_utf8(&o[..on]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 let newp=match core::str::from_utf8(&nw[..nn]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::rename(old,newp){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_renameat(olddir:i64,old_ptr:u64,newdir:i64,new_ptr:u64)->i64{
 sys_renameat_flags(olddir,old_ptr,newdir,new_ptr,0)
}
fn sys_renameat_flags(olddir:i64,old_ptr:u64,newdir:i64,new_ptr:u64,flags:u64)->i64{
 const RENAME_NOREPLACE:u64=1;
 if flags&!RENAME_NOREPLACE!=0{return errno::neg(errno::EINVAL)}
 let (o,on)=match at_resolve(olddir,old_ptr,false){Ok(v)=>v,Err(e)=>return e};
 let (nw,nn)=match at_resolve(newdir,new_ptr,false){Ok(v)=>v,Err(e)=>return e};
 let old=match core::str::from_utf8(&o[..on]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 let newp=match core::str::from_utf8(&nw[..nn]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 if flags&RENAME_NOREPLACE!=0{
  match crate::vfs::lookup(newp){Ok(_)=>return errno::neg(errno::EEXIST),Err(_)=>{}}
 }
 match crate::vfs::rename(old,newp){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_chmod(path_ptr:u64,mode:u32)->i64{
 let (out,n)=match resolve_path_ptr(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::chmod_path(path,mode){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_fchmod(fd:usize,mode:u32)->i64{
 let id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 match crate::fd::kind(id){
  Some(crate::fd::OpenKind::Inode(n))=>match crate::vfs::chmod_ino(n.ino,mode){Ok(())=>0,Err(e)=>errno::neg(e)},
  _=>errno::neg(errno::EBADF)
 }
}
fn sys_fchmodat(dirfd:i64,path_ptr:u64,mode:u32,flags:u64)->i64{
  const AT_SYMLINK_NOFOLLOW:u64=0x100;const AT_EMPTY_PATH:u64=0x1000;
  if flags&!(AT_SYMLINK_NOFOLLOW|AT_EMPTY_PATH)!=0{return errno::neg(errno::EINVAL)}
  let follow=flags&AT_SYMLINK_NOFOLLOW==0;
  let mut b=[0u8;128];
  let raw=match copy_path(path_ptr,&mut b){Ok(v)=>v,Err(e)=>return e};
  if flags&AT_EMPTY_PATH!=0&&raw.is_empty(){return sys_fchmod(dirfd as usize,mode)}
  let (out,n)=match at_resolve(dirfd,path_ptr,follow){Ok(v)=>v,Err(e)=>return e};
  let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
  match crate::vfs::chmod_path(path,mode){Ok(())=>0,Err(e)=>errno::neg(e)}
 }
fn sys_truncate(path_ptr:u64,len:u64)->i64{
 let (out,n)=match resolve_path_ptr(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::truncate_path(path,len){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_ftruncate(fd:usize,len:u64)->i64{
 let id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 if crate::fd::access_mode(id)==Some(crate::fd::O_RDONLY){return errno::neg(errno::EINVAL)}
 match crate::fd::kind(id){
  Some(crate::fd::OpenKind::Inode(n))=>match crate::vfs::truncate_ino(n.ino,len){Ok(())=>0,Err(e)=>errno::neg(e)},
  _=>errno::neg(errno::EBADF)
 }
}
fn sys_dup(fd:usize)->i64{fd_result(crate::fd::dup_from(fd,0))}
fn owner_arg(v:u32)->Option<u32>{if v==u32::MAX{None}else{Some(v)}}
fn sys_chown(path_ptr:u64,uid:u32,gid:u32)->i64{
 let (out,n)=match resolve_path_ptr(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::chown_path(path,owner_arg(uid),owner_arg(gid)){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_lchown(path_ptr:u64,uid:u32,gid:u32)->i64{
 let (out,n)=match resolve_path_ptr_nofollow(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::chown_path(path,owner_arg(uid),owner_arg(gid)){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_fchown(fd:usize,uid:u32,gid:u32)->i64{
 let id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 match crate::fd::kind(id){
  Some(crate::fd::OpenKind::Inode(n))=>match crate::vfs::chown_ino(n.ino,owner_arg(uid),owner_arg(gid)){Ok(())=>0,Err(e)=>errno::neg(e)},
  _=>errno::neg(errno::EBADF)
 }
}
fn sys_fchownat(dirfd:i64,path_ptr:u64,uid:u32,gid:u32,flags:u64)->i64{
  const AT_SYMLINK_NOFOLLOW:u64=0x100;const AT_EMPTY_PATH:u64=0x1000;
  if flags&!(AT_SYMLINK_NOFOLLOW|AT_EMPTY_PATH)!=0{return errno::neg(errno::EINVAL)}
  let follow=flags&AT_SYMLINK_NOFOLLOW==0;
  let mut b=[0u8;128];
  let raw=match copy_path(path_ptr,&mut b){Ok(v)=>v,Err(e)=>return e};
  if flags&AT_EMPTY_PATH!=0&&raw.is_empty(){return sys_fchown(dirfd as usize,uid,gid)}
  let (out,n)=match at_resolve(dirfd,path_ptr,follow){Ok(v)=>v,Err(e)=>return e};
  let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
  match crate::vfs::chown_path(p,owner_arg(uid),owner_arg(gid)){Ok(())=>0,Err(e)=>errno::neg(e)}
 }
fn sys_gettimeofday(tv:u64,tz:u64)->i64{
 let ns=crate::time::realtime_ns();
 #[repr(C)] struct Timeval{tv_sec:i64,tv_usec:i64}
 let t=Timeval{tv_sec:(ns/1_000_000_000)as i64,tv_usec:((ns%1_000_000_000)/1000)as i64};
 if tv!=0{let r=copy_obj(tv,&t);if r<0{return r;}}
 if tz!=0{let zeros=[0u8;8];let _=crate::usercopy::copy_to_user(tz as usize,&zeros);}
 0
}
fn sys_getrlimit(resource:u64,rlim:u64)->i64{
 if rlim==0{return errno::neg(errno::EFAULT)}
 let idx=resource as usize; if idx>=16{return errno::neg(errno::EINVAL)}
 let cur=crate::task::with_current_process(|p|p.rlimit[idx]).unwrap_or(crate::process::RLIM_INFINITY);
 copy_obj(rlim,&Rlimit{cur,max:crate::process::RLIM_INFINITY})
}
fn sys_setrlimit(resource:u64,rlim:u64)->i64{let idx=resource as usize; if idx>=16{return errno::neg(errno::EINVAL)} let mut b=[0u8;16]; if crate::usercopy::copy_from_user(&mut b,rlim as usize).is_err(){return errno::neg(errno::EFAULT)} let cur=u64::from_ne_bytes(b[0..8].try_into().unwrap()); let max=u64::from_ne_bytes(b[8..16].try_into().unwrap()); if cur>max||max>crate::process::RLIM_INFINITY{return errno::neg(errno::EINVAL)} crate::task::with_current_process(|p|p.rlimit[idx]=cur); 0}
fn put_u64(b:&mut[u8;144],off:usize,v:u64){b[off..off+8].copy_from_slice(&v.to_le_bytes());}
fn rusage_buf(utime_ns:u64,stime_ns:u64,maxrss_kb:u64)->[u8;144]{
 let mut b=[0u8;144];
 /* The accounting counts the time the process spent on the processor, in
    nanoseconds, measured with the time stamp counter. */
 let ut=utime_ns;
 let st=stime_ns;
 put_u64(&mut b,0,ut/1_000_000_000);put_u64(&mut b,8,(ut%1_000_000_000)/1000);
 put_u64(&mut b,16,st/1_000_000_000);put_u64(&mut b,24,(st%1_000_000_000)/1000);
 put_u64(&mut b,32,maxrss_kb);
 b
}
fn sys_getrusage(who:u64,ru:u64)->i64{
 if ru==0{return errno::neg(errno::EFAULT)}
 let who_i=who as i32;
 let buf=if who_i==-1{
  let (ut,st)=crate::task::with_current_process(|p|(p.cutime_ns,p.cstime_ns)).unwrap_or((0,0));
  rusage_buf(ut,st,0)
 }else if who_i==0||who_i==1{
  match crate::task::with_current_vm(|p|(p.utime_ns,p.stime_ns,p.resident_pages()*4)){
   Some((ut,st,rss))=>rusage_buf(ut,st,rss),
   None=>return errno::neg(errno::ESRCH),
  }
 }else{return errno::neg(errno::EINVAL)};
 if let Err(e)=crate::usercopy::copy_to_user(ru as usize,&buf){return errno::neg(e)}
 0
}
fn sys_times(ptr:u64)->i64{
 if ptr!=0{
  let (ut,st,cut,cst)=crate::task::with_current_process(|p|(p.utime_ns,p.stime_ns,p.cutime_ns,p.cstime_ns)).unwrap_or((0,0,0,0));
  let mut b=[0u8;32];
  for(i,v)in[ut,st,cut,cst].iter().enumerate(){b[i*8..i*8+8].copy_from_slice(&(v/10).to_le_bytes());}
  if let Err(e)=crate::usercopy::copy_to_user(ptr as usize,&b){return errno::neg(e)}
 }
 (crate::time::monotonic_ns()/10_000_000)as i64
}
fn sys_clock_getres(clock:u64,ptr:u64)->i64{
 let ns=if clock_ns(clock).is_some(){1_000_000}else{return errno::neg(errno::EINVAL)};
 if ptr!=0{copy_obj(ptr,&Timespec{tv_sec:0,tv_nsec:ns as i64})}else{0}
}
fn sys_clock_nanosleep(clock:u64,flags:u64,req:u64,rem:u64)->i64{
 if flags&!1!=0{return errno::neg(errno::EINVAL)}
 if matches!(clock,2|3){return errno::neg(errno::EINVAL)}
 if clock_ns(clock).is_none(){return errno::neg(errno::EINVAL)}
 let mut ts=Timespec::default();
 let b=unsafe{core::slice::from_raw_parts_mut((&mut ts as*mut Timespec).cast::<u8>(),core::mem::size_of::<Timespec>())};
 if let Err(e)=crate::usercopy::copy_from_user(b,req as usize){return errno::neg(e)}
 if ts.tv_sec<0||ts.tv_nsec<0||ts.tv_nsec>=1_000_000_000{return errno::neg(errno::EINVAL)}
 let ns=(ts.tv_sec as u64).saturating_mul(1_000_000_000).saturating_add(ts.tv_nsec as u64);
 if flags&1!=0{
  let now=clock_ns(clock).unwrap_or(0);
  if ns<=now{return 0}
  crate::task::sleep_until(crate::time::ticks_after_ns(ns-now));
 }else{
  crate::task::sleep_until(crate::time::ticks_after_ns(ns));
 }
 if rem!=0{let zero=Timespec::default();let _=copy_obj(rem,&zero);}
 0
}
fn bit_get(ptr:u64,fd:i32)->bool{
 let byte=(fd/8) as usize;let bit=fd%8;
 let mut b=[0u8;1];
 if crate::usercopy::copy_from_user(&mut b,ptr as usize+byte).is_ok(){b[0]&(1<<bit)!=0}else{false}
}
fn bit_set(out:&mut [u8],fd:i32){let byte=(fd/8)as usize;let bit=fd%8;if byte<out.len(){out[byte]|=1<<bit;}}
fn select_impl(nfds:i32,rfds:u64,wfds:u64,efds:u64,mut to_ns:u64,has_timeout:bool)->i64{
 if nfds<0||nfds>1024{return errno::neg(errno::EINVAL)}
 let nwords=(nfds as usize+7)/8;
 let mut retries=0u32;
 loop{
  let mut r_out=[0u8;128];let mut w_out=[0u8;128];let mut e_out=[0u8;128];
  let mut ready=0i64;
  for fd in 0..nfds{
   let mut want_r=false;let mut want_w=false;
   if rfds!=0{want_r=bit_get(rfds,fd);}
   if wfds!=0{want_w=bit_get(wfds,fd);}
   if !want_r&&!want_w{continue;}
   match fd_id(fd as u64){
    Some(id)=>{
      let readable=match crate::fd::kind(id){Some(crate::fd::OpenKind::Console)=>true,Some(crate::fd::OpenKind::PipeRead(p))=>crate::pipe::poll_readable(p),Some(crate::fd::OpenKind::Inode(_))=>true,Some(crate::fd::OpenKind::Socket(sid))=>crate::socket::poll_readable(sid),Some(crate::fd::OpenKind::SignalFd(mask))=>crate::fd::signalfd_readable(mask),Some(crate::fd::OpenKind::PidFd(pid))=>crate::task::pid_exited(pid),Some(crate::fd::OpenKind::CharDevice(dev))=>crate::device::poll_readable((dev>>8) as u32,(dev&0xff) as u32),Some(crate::fd::OpenKind::PtyMaster(i))=>crate::pty::poll_master_readable(i),Some(crate::fd::OpenKind::PtySlave(i))=>crate::pty::poll_slave_readable(i),_=>false};
      let writable=match crate::fd::kind(id){Some(crate::fd::OpenKind::Console)=>true,Some(crate::fd::OpenKind::PipeWrite(p))=>crate::pipe::poll_writable(p),Some(crate::fd::OpenKind::Socket(sid))=>crate::socket::poll_writable(sid),Some(crate::fd::OpenKind::PtyMaster(i))=>crate::pty::poll_master_writable(i),Some(crate::fd::OpenKind::PtySlave(i))=>crate::pty::poll_slave_writable(i),_=>false};
     if want_r&&readable{bit_set(&mut r_out,fd);ready+=1;}
     if want_w&&writable{bit_set(&mut w_out,fd);ready+=1;}
    }
    None=>return errno::neg(errno::EBADF)
   }
  }
  if ready>0{
   if rfds!=0{if let Err(e)=crate::usercopy::copy_to_user(rfds as usize,&r_out[..nwords]){return errno::neg(e)}}
   if wfds!=0{if let Err(e)=crate::usercopy::copy_to_user(wfds as usize,&w_out[..nwords]){return errno::neg(e)}}
   if efds!=0{let z=[0u8;128];if let Err(e)=crate::usercopy::copy_to_user(efds as usize,&z[..nwords]){return errno::neg(e)}}
   return ready;
  }
  if has_timeout{
   if to_ns==0{return 0}
   let step=core::cmp::min(to_ns,20_000_000u64);
   crate::task::sleep_until(crate::time::ticks_after_ns(step));
   to_ns=to_ns.saturating_sub(step);
  } else {
   if retries>50{return 0}
   retries+=1;
   crate::task::sleep_until(crate::time::ticks_after_ns(20_000_000));
  }
 }
}
fn sys_select(nfds:i32,rfds:u64,wfds:u64,efds:u64,timeout:u64)->i64{
 let mut to_ns=0u64;let mut has_timeout=false;
 if timeout!=0{
  has_timeout=true;
  let mut b=[0u8;16];
  if let Err(e)=crate::usercopy::copy_from_user(&mut b,timeout as usize){return errno::neg(e)}
  let sec=i64::from_ne_bytes(b[0..8].try_into().unwrap());
  let usec=i64::from_ne_bytes(b[8..16].try_into().unwrap());
  if sec<0||usec<0||usec>=1_000_000{return errno::neg(errno::EINVAL)}
  to_ns=(sec as u64)*1_000_000_000+(usec as u64)*1000;
 }
 select_impl(nfds,rfds,wfds,efds,to_ns,has_timeout)
}
fn sys_pselect6(nfds:i32,rfds:u64,wfds:u64,efds:u64,sigmask_ptr:u64,timeout:u64)->i64{
 let _=sigmask_ptr;
 let mut to_ns=0u64;let mut has_timeout=false;
 if timeout!=0{
  has_timeout=true;
  let mut b=[0u8;16];
  if let Err(e)=crate::usercopy::copy_from_user(&mut b,timeout as usize){return errno::neg(e)}
  let sec=i64::from_ne_bytes(b[0..8].try_into().unwrap());
  let nsec=i64::from_ne_bytes(b[8..16].try_into().unwrap());
  if sec<0||nsec<0{return errno::neg(errno::EINVAL)}
  to_ns=(sec as u64)*1_000_000_000+(nsec as u64);
 }
 select_impl(nfds,rfds,wfds,efds,to_ns,has_timeout)
}
const UTIME_NOW:i64=1_073_741_823;
const UTIME_OMIT:i64=1_073_741_822;
fn time_ns(sec:i64,nsec:i64)->Result<i64,i64>{
 if nsec<0||nsec>=1_000_000_000{return Err(errno::EINVAL)}
 let value=(sec as i128)*1_000_000_000i128+nsec as i128;
 if value<i64::MIN as i128||value>i64::MAX as i128{return Err(errno::EOVERFLOW)}
 Ok(value as i64)
}
fn parse_utimens(times:u64)->Result<(Option<i64>,Option<i64>),i64>{
 if times==0{let now=crate::time::realtime_ns().min(i64::MAX as u64)as i64;return Ok((Some(now),Some(now)))}
 let mut b=[0u8;32];if let Err(e)=crate::usercopy::copy_from_user(&mut b,times as usize){return Err(e)}
 let now=crate::time::realtime_ns().min(i64::MAX as u64)as i64;
 let mut out=[None,None];
 for i in 0..2{
  let sec=i64::from_ne_bytes(b[i*16..i*16+8].try_into().unwrap());
  let nsec=i64::from_ne_bytes(b[i*16+8..i*16+16].try_into().unwrap());
  out[i]=if nsec==UTIME_OMIT{None}else if nsec==UTIME_NOW{Some(now)}else{Some(time_ns(sec,nsec)?)};
 }
 Ok((out[0],out[1]))
}
fn set_times_resolved(dirfd:i64,path_ptr:u64,follow:bool,atime:Option<i64>,mtime:Option<i64>)->i64{
 let (out,n)=match at_resolve(dirfd,path_ptr,follow){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::set_times_path(path,atime,mtime){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn set_times_fd(fd:i64,atime:Option<i64>,mtime:Option<i64>)->i64{
 if fd<0{return errno::neg(errno::EBADF)}
 match fd_id(fd as u64){Some(id)=>match crate::fd::kind(id){Some(crate::fd::OpenKind::Inode(n))=>match crate::vfs::set_inode_times_from(n,atime,mtime){Ok(())=>0,Err(e)=>errno::neg(e)},Some(_)=>errno::neg(errno::EINVAL),None=>errno::neg(errno::EBADF)},None=>errno::neg(errno::EBADF)}
}
fn parse_utimes(times:u64)->Result<(Option<i64>,Option<i64>),i64>{
 if times==0{let now=crate::time::realtime_ns().min(i64::MAX as u64)as i64;return Ok((Some(now),Some(now)))}
 let mut b=[0u8;32];if let Err(e)=crate::usercopy::copy_from_user(&mut b,times as usize){return Err(e)}
 let mut out=[0i64;2];for i in 0..2{let sec=i64::from_ne_bytes(b[i*16..i*16+8].try_into().unwrap());let usec=i64::from_ne_bytes(b[i*16+8..i*16+16].try_into().unwrap());if usec<0||usec>=1_000_000{return Err(errno::EINVAL)}out[i]=time_ns(sec,usec*1000)?;}
 Ok((Some(out[0]),Some(out[1])))
}
fn sys_utimensat(dirfd:i64,path_ptr:u64,times:u64,flags:u64)->i64{
 const AT_FDCWD:i64=-100;const AT_SYMLINK_NOFOLLOW:u64=0x100;const AT_EMPTY_PATH:u64=0x1000;
 if flags&!(AT_SYMLINK_NOFOLLOW|AT_EMPTY_PATH)!=0{return errno::neg(errno::EINVAL)}
 let (atime,mtime)=match parse_utimens(times){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let follow=flags&AT_SYMLINK_NOFOLLOW==0;
 if path_ptr==0{
  if dirfd==AT_FDCWD{return errno::neg(errno::EFAULT)}
  return set_times_fd(dirfd,atime,mtime)
 }
 if flags&AT_EMPTY_PATH!=0{
   let mut raw=[0u8;128];let raw_path=match copy_path(path_ptr,&mut raw){Ok(v)=>v,Err(e)=>return e};
   if raw_path.is_empty(){
    if dirfd==AT_FDCWD{
     let (cwd,cwdlen)=crate::task::with_current_process(|pr|(pr.cwd,pr.cwd_len)).unwrap_or(([b'/' ;128],1));
     let l=if cwdlen==0{1}else{cwdlen};let path=core::str::from_utf8(&cwd[..l.min(128)]).unwrap_or("/");
     return match crate::vfs::set_times_path(path,atime,mtime){Ok(())=>0,Err(e)=>errno::neg(e)}
    }
    return set_times_fd(dirfd,atime,mtime)
  }
 }
 set_times_resolved(dirfd,path_ptr,follow,atime,mtime)
}
fn sys_futimesat(dirfd:i64,path_ptr:u64,times:u64)->i64{
 let (atime,mtime)=match parse_utimes(times){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 if path_ptr==0{if dirfd==-100{return errno::neg(errno::EFAULT)}return set_times_fd(dirfd,atime,mtime)}
 set_times_resolved(dirfd,path_ptr,true,atime,mtime)
}
fn sys_utimes(path_ptr:u64,times:u64)->i64{sys_futimesat(-100,path_ptr,times)}
fn sys_utime(path_ptr:u64,times:u64)->i64{
 let mut out=[0i64;2];if times==0{let now=crate::time::realtime_ns().min(i64::MAX as u64)as i64;out=[now,now]}else{
  let mut b=[0u8;16];if let Err(e)=crate::usercopy::copy_from_user(&mut b,times as usize){return errno::neg(e)}
  for i in 0..2{let sec=i64::from_ne_bytes(b[i*8..i*8+8].try_into().unwrap());out[i]=match time_ns(sec,0){Ok(v)=>v,Err(e)=>return errno::neg(e)}}
 }
 set_times_resolved(-100,path_ptr,true,Some(out[0]),Some(out[1]))
}

fn sys_stat(path_ptr:u64,ptr:u64)->i64{
 let (out,n)=match resolve_path_ptr(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 let node=match crate::vfs::lookup(path){Ok(n)=>n,Err(e)=>return errno::neg(e)};
 let mut st=Stat::default();
  set_stat_node(&mut st,&node);
 copy_obj(ptr,&st)
}
fn sys_lstat(path_ptr:u64,ptr:u64)->i64{
 let (out,n)=match resolve_path_ptr_nofollow(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 let node=match crate::vfs::lookup(path){Ok(n)=>n,Err(e)=>return errno::neg(e)};
 let mut st=Stat::default();
  set_stat_node(&mut st,&node);
 copy_obj(ptr,&st)
}
fn sys_unlink(path_ptr:u64)->i64{
 let (out,n)=match resolve_path_ptr_nofollow(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let path=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::unlink(path){Ok(())=>0,Err(e)=>errno::neg(e)}
}

fn sys_setpgid(pid:u32,pgid:u32)->i64{match crate::task::setpgid(pid,pgid){Ok(())=>0,Err(e)=>errno::neg(e)}}
fn sys_getpgid(pid:u32)->i64{
 let p=if pid==0{crate::task::current_pid()}else{pid};
 if p!=crate::task::current_pid(){return errno::neg(errno::ESRCH)}
 crate::task::current_pgid() as i64
}
fn sys_setsid()->i64{match crate::task::setsid(){Ok(v)=>v as i64,Err(e)=>errno::neg(e)}}
fn sys_getsid(pid:u32)->i64{
 let p=if pid==0{crate::task::current_pid()}else{pid};
 if p!=crate::task::current_pid(){return errno::neg(errno::ESRCH)}
 crate::task::current_sid() as i64
}
fn sys_prctl(option:i32,arg2:u64,arg3:u64,arg4:u64,arg5:u64)->i64{
  match option{
  15=>{ // PR_SET_NAME
   let mut b=[0u8;16];
   if let Err(e)=crate::usercopy::copy_from_user(&mut b,arg2 as usize){return errno::neg(e)}
   let _=crate::task::with_current_process(|p|{p.name=b;});
   0
  }
  16=>{ // PR_GET_NAME
   let name=crate::task::with_current_process(|p|p.name).unwrap_or([0;16]);
   if let Err(e)=crate::usercopy::copy_to_user(arg2 as usize,&name){return errno::neg(e)}
   0
   }
   21=>crate::task::with_current_process(|p|p.seccomp_mode).unwrap_or(0) as i64, // PR_GET_SECCOMP
   22=>{ // PR_SET_SECCOMP
    if arg4!=0||arg5!=0{return errno::neg(errno::EINVAL)}
    if arg2==1{if arg3!=0{return errno::neg(errno::EINVAL)}sys_seccomp(0,0,0)}
    else if arg2==2{sys_seccomp(1,0,arg3)}
    else{errno::neg(errno::EINVAL)}
   }
   38=>{if arg2!=1||arg3!=0||arg4!=0||arg5!=0{return errno::neg(errno::EINVAL)}if crate::task::with_current_process(|p|{p.no_new_privs=true;}).is_some(){0}else{errno::neg(errno::ESRCH)}}
   39=>crate::task::with_current_process(|p|p.no_new_privs as i64).unwrap_or(errno::neg(errno::ESRCH)),
  8=>0,  // PR_SET_KEEPCAPS
  9=>0,  // PR_GET_KEEPCAPS
  _=>0
 }
}
fn sys_sysinfo(ptr:u64)->i64{
 if ptr==0{return errno::neg(errno::EFAULT)}
 // struct sysinfo is 112 bytes; fill zeros with uptime 1
 let mut b=[0u8;112];
 // uptime at offset 0 (long)
 b[0..8].copy_from_slice(&1i64.to_ne_bytes());
 if let Err(e)=crate::usercopy::copy_to_user(ptr as usize,&b){return errno::neg(e)}
 0
}

fn open_common(p:&str,flags:u64,mode:u64)->i64{
 const O_CREAT:u64=0o100;const O_CLOEXEC:u64=0o2000000;const O_APPEND:u64=0o2000;const O_NONBLOCK:u64=0o4000;
 const O_TRUNC:u64=0o1000;const O_EXCL:u64=0o200;
 /* Read-only mounts reject write-intent opens, like Linux (EROFS at
    open, not just at write). Access mode, CREAT and TRUNC all count. */
  if (flags&0o3==0o1||flags&0o3==0o2||flags&O_CREAT!=0||flags&O_TRUNC!=0)&&crate::vfs::path_readonly_in_namespace(p,crate::task::with_current_process(|p|p.ns_mnt).unwrap_or(1)){
   return errno::neg(errno::EROFS);
  }
 let mut status=0u32;
 if flags&O_APPEND!=0{status|=crate::fd::O_APPEND}
 if flags&O_NONBLOCK!=0{status|=crate::fd::O_NONBLOCK}
  let access=(flags&0o3)as u32;
  let create_mode={let umask=crate::task::with_current_process(|p|p.umask).unwrap_or(0);(mode as u32&0o7777)&!umask};
   let truncate=flags&O_TRUNC!=0;
   let opened=if flags&O_CREAT!=0{
    if flags&O_EXCL!=0{crate::fd::create_open_exclusive_flags_access_truncate(p,create_mode,status,access,truncate)}else{crate::fd::create_open_flags_access_truncate(p,create_mode,status,access,truncate)}
   }else{crate::fd::open_flags_access_truncate(p,status,access,truncate)};
   match opened{
    Ok(fd)=>{if flags&O_CLOEXEC!=0{let _=crate::task::with_current_process(|proc|proc.fds.set_close_exec(fd as usize,true));}fd as i64}
    Err(e)=>errno::neg(e),
  }
 }
fn sys_open(path_ptr:u64,flags:u64,mode:u64)->i64{
 const O_CREAT:u64=0o100;const O_EXCL:u64=0o200;
 let resolved=if flags&(O_CREAT|O_EXCL)==(O_CREAT|O_EXCL){resolve_path_ptr_nofollow(path_ptr)}else{resolve_path_ptr(path_ptr)};
 let (out,n)=match resolved{Ok(v)=>v,Err(e)=>return e};
 let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 open_common(p,flags,mode)
}
fn sys_creat(path_ptr:u64,mode:u64)->i64{sys_open(path_ptr,0o100|0o1,mode)}
fn sys_fsync(fd:usize)->i64{
 /* Real fsync (not a no-op): validate the descriptor, then flush volatile
    device caches to stable storage. All filesystem writes in this kernel
    are synchronous through to the device (no page cache), so durability
    reduces to a device flush; errors (bad fd, ENODEV, EIO) are reported
    honestly instead of masked. */
 let _id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 match crate::driver::blk::flush(){
  Ok(())=>0,
  Err(e)=>errno::neg(e),
 }
}
fn sys_sync()->i64{
 /* sync(2): flush all volatile device caches. No page cache exists, so this
    is a device flush; errors are reported, not masked. */
 match crate::driver::blk::flush(){
  Ok(())=>0,
  Err(e)=>errno::neg(e),
 }
}
fn sys_sync_file_range(fd:usize,off:u64,len:u64,flags:u64)->i64{
 /* Linux sync_file_range with WAIT_BEFORE|WRITE|AFTER. Writes here are
    already synchronous (BEFORE/WRITE trivially satisfied); AFTER needs a
    device flush. Validate fd and range. */
 let _id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 const WAIT_BEFORE:u64=1;const WRITE:u64=2;const WAIT_AFTER:u64=4;
 if flags & !(WAIT_BEFORE|WRITE|WAIT_AFTER) != 0 { return errno::neg(errno::EINVAL); }
 if flags & WAIT_AFTER != 0 {
  match crate::driver::blk::flush(){
   Ok(())=>{},
   Err(e)=>return errno::neg(e),
  }
 }
 0
}
fn sys_syncfs(fd:usize)->i64{
 /* syncfs(fd): flush the filesystem containing fd. Single-device kernel:
    validate fd, flush the block device. */
 let _id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 match crate::driver::blk::flush(){
  Ok(())=>0,
  Err(e)=>errno::neg(e),
 }
}
fn sys_epoll_create1(flags:u64)->i64{
 if flags&!0o2000000!=0{return errno::neg(errno::EINVAL)}
 let id=match crate::fd::alloc_file(crate::fd::OpenKind::Epoll){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 match crate::task::with_current_process(|p|p.fds.install(id)){Some(Ok(fd))=>fd as i64,Some(Err(e))=>{crate::fd::release(id);errno::neg(e)},None=>{crate::fd::release(id);errno::neg(errno::ESRCH)}}
}
fn sys_timerfd_settime(fd:usize,flags:u64,newptr:u64,oldptr:u64)->i64{
 if flags&!1!=0{return errno::neg(errno::EINVAL)}
 let id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 if !matches!(crate::fd::kind(id),Some(crate::fd::OpenKind::TimerFd(_,_))){return errno::neg(errno::EINVAL)}
 let mut buf=[0u8;32];
 if let Err(e)=crate::usercopy::copy_from_user(&mut buf,newptr as usize){return errno::neg(e)}
 let ival_sec=i64::from_ne_bytes(buf[0..8].try_into().unwrap());
 let ival_nsec=i64::from_ne_bytes(buf[8..16].try_into().unwrap());
 let val_sec=i64::from_ne_bytes(buf[16..24].try_into().unwrap());
 let val_nsec=i64::from_ne_bytes(buf[24..32].try_into().unwrap());
 if ival_sec<0||ival_nsec<0||val_sec<0||val_nsec<0||ival_nsec>=1_000_000_000||val_nsec>=1_000_000_000{return errno::neg(errno::EINVAL)}
 let now_ticks=crate::arch::x86_64::apic::ticks();
 let val_ns=(val_sec as u64).saturating_mul(1_000_000_000).saturating_add(val_nsec as u64);
 let clk=crate::fd::timerfd_clock(id);
 let now_ns=if clk==0{crate::time::realtime_ns()}else{crate::time::monotonic_ns()};
 let exp=if val_ns==0{u64::MAX}else if flags&1!=0{
  let delay=val_ns.saturating_sub(now_ns);
  if now_ns>=val_ns{now_ticks}else{now_ticks.saturating_add(crate::time::ns_to_ticks_ceil(delay))}
 }else{
  now_ticks.saturating_add(crate::time::ns_to_ticks_ceil(val_ns))
 };
 let ivl_ns=(ival_sec as u64).saturating_mul(1_000_000_000).saturating_add(ival_nsec as u64);
 let ivl_ticks=if ivl_ns==0{0}else{crate::time::ns_to_ticks_ceil(ivl_ns)};
 crate::fd::timerfd_set(id,exp,ivl_ticks);
 if oldptr!=0{
  let zeros=[0u8;32]; let _=crate::usercopy::copy_to_user(oldptr as usize,&zeros);
 }
 0
}
fn sys_timerfd_gettime(fd:usize,ptr:u64)->i64{
 let id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let (exp,ivl)=match crate::fd::timerfd_get(id){Some(v)=>v,_=>return errno::neg(errno::EBADF)};
 let now=crate::arch::x86_64::apic::ticks();
 let rem=exp.saturating_sub(now);
 let ivl_ns=if ivl==0{0}else{crate::time::ticks_to_ns(ivl)};
 let rem_ns=if exp==u64::MAX{0}else{crate::time::ticks_to_ns(rem)};
 let mut buf=[0u8;32];
 buf[0..8].copy_from_slice(&(ivl_ns/1_000_000_000).to_ne_bytes());
 buf[8..16].copy_from_slice(&(ivl_ns%1_000_000_000).to_ne_bytes());
 buf[16..24].copy_from_slice(&(rem_ns/1_000_000_000).to_ne_bytes());
 buf[24..32].copy_from_slice(&(rem_ns%1_000_000_000).to_ne_bytes());
 if let Err(e)=crate::usercopy::copy_to_user(ptr as usize,&buf){return errno::neg(e)}
 0
}

#[repr(C)]#[derive(Clone,Copy,Default)]struct ItimerSpec{iv_sec:i64,iv_nsec:i64,v_sec:i64,v_nsec:i64}
#[repr(C)]#[derive(Clone,Copy,Default)]struct ItimerVal{iv_sec:i64,iv_sec2:i64,v_sec:i64,v_sec2:i64}
fn read_itimer<T:Default+Copy>(ptr:u64)->Result<T,i64>{
 let mut v=T::default();
 let b=unsafe{core::slice::from_raw_parts_mut((&mut v as*mut T).cast::<u8>(),size_of::<T>())};
 crate::usercopy::copy_from_user(b,ptr as usize)?;
 Ok(v)
}
fn timer_ns(sec:i64,nsec:i64)->Result<u64,i64>{if sec<0||nsec<0||nsec>=1_000_000_000{return Err(errno::EINVAL)}Ok((sec as u64).saturating_mul(1_000_000_000).saturating_add(nsec as u64))}
/* struct itimerval uses timeval (seconds + MICROSECONDS), not timespec.
   Convert µs to ns (x1000); without this a 5ms timer fires every 5µs. */
fn timeval_ns(sec:i64,usec:i64)->Result<u64,i64>{if sec<0||usec<0||usec>=1_000_000{return Err(errno::EINVAL)}Ok((sec as u64).saturating_mul(1_000_000_000).saturating_add((usec as u64).saturating_mul(1000)))}
fn sys_timer_create(clock:i32,sevptr:u64,out:u64)->i64{
 let (notify,sig,value)=if sevptr==0{(0i32,crate::signal::SIGALRM,0u64)}else{
  let mut b=[0u8;24];
  if let Err(e)=crate::usercopy::copy_from_user(&mut b,sevptr as usize){return errno::neg(e)}
  let value=u64::from_ne_bytes(b[0..8].try_into().unwrap());
  let signo=i32::from_ne_bytes(b[8..12].try_into().unwrap());
  let n=i32::from_ne_bytes(b[12..16].try_into().unwrap());
  (n,signo,value)
 };
 let notify=match notify{
  0|4=>{if !crate::signal::valid(sig)||crate::signal::unblockable(sig){return errno::neg(errno::EINVAL)}crate::posix_timer::Notify::Signal{sig,value}},
  1=>crate::posix_timer::Notify::None,
  _=>return errno::neg(errno::EINVAL)
 };
 let pid=crate::task::current_pid();
 let id=match crate::posix_timer::create(pid,clock,notify){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let r=copy_obj(out,&id);
 if r!=0{crate::posix_timer::delete(id,pid).ok();}
 r
}
fn sys_timer_settime(id:u32,flags:u64,newptr:u64,oldptr:u64)->i64{
 if flags&!1!=0{return errno::neg(errno::EINVAL)}
 let pid=crate::task::current_pid();
 let now=crate::arch::x86_64::apic::ticks();
 let (old_rem,old_iv)=match crate::posix_timer::gettime(id,pid,now){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let spec=match read_itimer::<ItimerSpec>(newptr){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let iv_ns=match timer_ns(spec.iv_sec,spec.iv_nsec){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let v_ns=match timer_ns(spec.v_sec,spec.v_nsec){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let active=v_ns!=0;
 let interval=crate::time::ns_to_ticks_ceil(iv_ns);
 let next=if !active{0}else if flags&1!=0{let t=v_ns/1_000_000;if t<=now{now}else{t}}else{crate::time::ticks_after_ns(v_ns)};
 if let Err(e)=crate::posix_timer::settime(id,pid,active,next,interval){return errno::neg(e)}
 if oldptr!=0{
  let rem_ns=crate::time::ticks_to_ns(old_rem);let iv_ticks_ns=crate::time::ticks_to_ns(old_iv);
  let old=ItimerSpec{iv_sec:(iv_ticks_ns/1_000_000_000)as i64,iv_nsec:(iv_ticks_ns%1_000_000_000)as i64,v_sec:(rem_ns/1_000_000_000)as i64,v_nsec:(rem_ns%1_000_000_000)as i64};
  return copy_obj(oldptr,&old)
 }
 0
}
fn sys_timer_gettime(id:u32,ptr:u64)->i64{
 let now=crate::arch::x86_64::apic::ticks();
 let (rem,iv)=match crate::posix_timer::gettime(id,crate::task::current_pid(),now){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let rem_ns=crate::time::ticks_to_ns(rem);let iv_ns=crate::time::ticks_to_ns(iv);
 let spec=ItimerSpec{iv_sec:(iv_ns/1_000_000_000)as i64,iv_nsec:(iv_ns%1_000_000_000)as i64,v_sec:(rem_ns/1_000_000_000)as i64,v_nsec:(rem_ns%1_000_000_000)as i64};
 copy_obj(ptr,&spec)
}
fn sys_timer_getoverrun(id:u32)->i64{
 match crate::posix_timer::getoverrun(id,crate::task::current_pid()){Ok(v)=>v as i64,Err(e)=>errno::neg(e)}
}
fn sys_timer_delete(id:u32)->i64{match crate::posix_timer::delete(id,crate::task::current_pid()){Ok(())=>0,Err(e)=>errno::neg(e)}}
/* User-visible siginfo_t layout (matches the x86-64 kernel): for SI_TIMER
   si_timerid@16, si_overrun@20 and si_value@24. */
fn build_siginfo(sig:i32,code:i32,value:u64,overrun:u32)->[u8;128]{
 let mut b=[0u8;128];
 /* The published siginfo layout: signo, errno, code, then the union.
    si_overrun is at offset 20, si_value at offset 24. */
 b[0..4].copy_from_slice(&sig.to_ne_bytes());
 b[8..12].copy_from_slice(&code.to_ne_bytes());
 b[20..24].copy_from_slice(&(overrun as i32).to_ne_bytes());
 b[24..32].copy_from_slice(&value.to_ne_bytes());
 b
}
fn sys_rt_sigtimedwait(setptr:u64,infoptr:u64,timeoutptr:u64,setsize:u64)->i64{
 if setsize!=8{return errno::neg(errno::EINVAL)}
 let mut mb=[0u8;8];
 if let Err(e)=crate::usercopy::copy_from_user(&mut mb,setptr as usize){return errno::neg(e)}
 let mask=u64::from_ne_bytes(mb);
 let deadline=if timeoutptr!=0{
  let ts=match read_itimer::<Timespec>(timeoutptr){Ok(v)=>v,Err(e)=>return errno::neg(e)};
  if ts.tv_sec<0||ts.tv_nsec<0||ts.tv_nsec>=1_000_000_000{return errno::neg(errno::EINVAL)}
  let ns=(ts.tv_sec as u64).saturating_mul(1_000_000_000).saturating_add(ts.tv_nsec as u64);
  Some(crate::time::ticks_after_ns(ns))
 }else{None};
  loop{
   let found=crate::task::with_current_process(|p|{
    let m=p.pending&mask&!(crate::signal::unblockable_mask());
    if m==0{return None}
    let sig=(m.trailing_zeros()as i32)+1;
    /* SIGCHLD carries the coalesced child status, not the generic slots. */
    if sig==crate::signal::SIGCHLD{
     let code=p.sch_code;let pid=p.sch_pid;let uid=p.sch_uid;let status=p.sch_status;
     p.pending&=!crate::signal::bit(sig);
     p.sch_code=0;p.sch_pid=0;p.sch_uid=0;p.sch_status=0;
     let combined=(pid as u64)|((uid as u64)<<32);
     return Some((sig,code,combined,status as u32))
    }
    /* The value comes from the process's stored value for this signal.
       Real-time signals keep a queue; the standard signals keep one. */
    let value=if crate::signal::is_rt(sig){
     let i=crate::signal::rt_index(sig);
     if p.rt_len[i]>0{p.rt_value[i][0]}else{0}
    }else{p.si_value[sig as usize]};
    if crate::signal::is_rt(sig){
     let i=crate::signal::rt_index(sig);
     if p.rt_len[i]>0{
      p.rt_len[i]-=1;
      let n=p.rt_len[i] as usize;
      let mut k=0;while k<n{p.rt_value[i][k]=p.rt_value[i][k+1];k+=1;}
      if p.rt_len[i]>0{p.pending|=crate::signal::bit(sig);}
     }
    }else{
     p.pending&=!crate::signal::bit(sig);
    }
    Some((sig,p.si_code[sig as usize],value,p.si_overrun[sig as usize]))
   }).flatten();
   if let Some((sig,code,value,overrun))=found{
    if infoptr!=0{
     /* SIGCHLD packs pid/uid into value and the status into overrun. */
     let b=if sig==crate::signal::SIGCHLD{
      let pid=(value&0xffffffff) as u32;let uid=(value>>32) as u32;
      let status=overrun;
      let mut s=[0u8;128];
      s[0..4].copy_from_slice(&(sig as i32).to_ne_bytes());
      s[8..12].copy_from_slice(&code.to_ne_bytes());
      s[12..16].copy_from_slice(&pid.to_ne_bytes());
      s[16..20].copy_from_slice(&uid.to_ne_bytes());
      s[20..24].copy_from_slice(&status.to_ne_bytes());
      s
     }else{build_siginfo(sig,code,value,overrun)};
     if let Err(e)=crate::usercopy::copy_to_user(infoptr as usize,&b){return errno::neg(e)}
     /* Read back to verify. */
     let mut rb=[0u8;4];
     let _=crate::usercopy::copy_from_user(&mut rb,(infoptr+20) as usize);
    }
    return sig as i64
   }
  if let Some(d)=deadline{
   /* The deadline is an absolute time, so the wait uses the clock. */
   if crate::time::monotonic_ns()>=crate::time::ticks_to_ns(d){return errno::neg(errno::EAGAIN)}
   crate::task::sleep_until(d);
  }else{
   crate::task::block_current();
  }
 }
}
fn sys_rt_sigpending(ptr:u64,setsize:u64)->i64{
 if setsize!=8{return errno::neg(errno::EINVAL)}
 let m=crate::task::with_current_process(|p|p.pending).unwrap_or(0);
 copy_obj(ptr,&m)
}
fn sys_pause()->i64{
 loop{
  if crate::task::has_deliverable_signal(){return errno::neg(errno::EINTR)}
  crate::task::block_current();
 }
}
fn write_itimer_val(ptr:u64,rem_ticks:u64,iv_ticks:u64)->i64{
 let rem_us=crate::time::ticks_to_ns(rem_ticks)/1000;let iv_us=crate::time::ticks_to_ns(iv_ticks)/1000;
 let val=ItimerVal{iv_sec:(iv_us/1_000_000)as i64,iv_sec2:(iv_us%1_000_000)as i64,v_sec:(rem_us/1_000_000)as i64,v_sec2:(rem_us%1_000_000)as i64};
 copy_obj(ptr,&val)
}
fn sys_alarm(sec:u64)->i64{
 let pid=crate::task::current_pid();let now=crate::arch::x86_64::apic::ticks();
 let active=sec!=0;
 /* The deadline is a number of ticks, and the length of a tick is measured
    at boot, so the seconds are turned into ticks with the measured rate. */
 let next=if active{crate::time::ticks_after_ns_floor(sec.saturating_mul(1_000_000_000))}else{0};
 /* Remaining time comes from the monotonic deadline (robust against
    per-tick rate recalibration); read it before alarm_set deactivates. */
 let rem_ns=crate::posix_timer::alarm_remaining_ns(pid,0);
 let deadline_ns=if active{crate::time::monotonic_ns().saturating_add(sec.saturating_mul(1_000_000_000))}else{0};
 match crate::posix_timer::alarm_set(pid,0,active,next,0,now,deadline_ns){Ok(_)=>{
  /* The remaining time is reported in whole seconds, rounded up. */
  ((rem_ns+999_999_999)/1_000_000_000)as i64},Err(e)=>errno::neg(e)}
}
fn sys_setitimer(which:u64,newptr:u64,oldptr:u64)->i64{
 if which>2{return errno::neg(errno::EINVAL)}
 let val=match read_itimer::<ItimerVal>(newptr){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let iv_ns=match timeval_ns(val.iv_sec,val.iv_sec2){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let v_ns=match timeval_ns(val.v_sec,val.v_sec2){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let pid=crate::task::current_pid();let now=crate::arch::x86_64::apic::ticks();
 let active=v_ns!=0;
 /* REAL counts wall ticks (absolute deadline); VIRTUAL/PROF count down the
    process's own CPU ticks. */
 /* The wall clock timer rounds the deadline down, so the time that is left
    never reaches the time that was asked for, which is what Linux reports
    when the timer is cancelled. */
 let next=if active{if which==0{crate::time::ticks_after_ns_floor(v_ns)}else{crate::time::ns_to_ticks_ceil(v_ns)}}else{0};
 let interval=crate::time::ns_to_ticks_ceil(iv_ns);
 let deadline_ns=if active&&which==0{crate::time::monotonic_ns().saturating_add(v_ns)}else{0};
 let (old_rem,old_iv)=match crate::posix_timer::alarm_set(pid,which as u8,active,next,interval,now,deadline_ns){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 if oldptr!=0{return write_itimer_val(oldptr,old_rem,old_iv)}
 0
}
fn sys_getitimer(which:u64,ptr:u64)->i64{
 if which>2{return errno::neg(errno::EINVAL)}
 let (rem,iv)=crate::posix_timer::alarm_get(crate::task::current_pid(),which as u8,crate::arch::x86_64::apic::ticks());
 write_itimer_val(ptr,rem,iv)
}
fn sys_set_robust_list(head:u64,len:u64)->i64{
 if len!=24{return errno::neg(errno::EINVAL)}
 if head!=0{
  let end=match head.checked_add(24){Some(v)=>v,None=>return errno::neg(errno::EFAULT)};
  if end>crate::usercopy::USER_MAX as u64{return errno::neg(errno::EFAULT)}
 }
 match crate::task::with_current_process(|p|{p.robust_list_head=head;p.robust_list_len=len;}){Some(())=>0,None=>errno::neg(errno::ESRCH)}
}
fn sys_get_robust_list(pid:u32,headptr:u64,lenptr:u64)->i64{
 let target=if pid==0{crate::task::current_pid()}else{pid};
 let head=match crate::task::with_process_pid(target,|p|p.robust_list_head){Some(v)=>v,None=>return errno::neg(errno::ESRCH)};
 if headptr!=0{let r=copy_obj(headptr,&head);if r!=0{return r}}
 if lenptr!=0{let r=copy_obj(lenptr,&24u64);if r!=0{return r}}
 0
}

fn sys_timerfd_create(clock:i32,flags:u64)->i64{
 const TFD_NONBLOCK:u64=0x800;const TFD_CLOEXEC:u64=0x80000;
 if clock!=0 && clock!=1{return errno::neg(errno::EINVAL)}
 if flags&!(TFD_NONBLOCK|TFD_CLOEXEC)!=0{return errno::neg(errno::EINVAL)}
 let status=if flags&TFD_NONBLOCK!=0{crate::fd::O_NONBLOCK}else{0};
 let id=match crate::fd::alloc_file_flags(crate::fd::OpenKind::TimerFd(u64::MAX,0),status){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 crate::fd::timerfd_set_clock(id,clock as u8);
 match crate::task::with_current_process(|p|p.fds.install(id)){Some(Ok(fd))=>{if flags&TFD_CLOEXEC!=0{let _=crate::task::with_current_process(|q|q.fds.set_close_exec(fd as usize,true));}fd as i64},Some(Err(e))=>{crate::fd::release(id);errno::neg(e)},None=>{crate::fd::release(id);errno::neg(errno::ESRCH)}}
}
fn sys_eventfd2(init:u64,flags:u64)->i64{
 const EFD_SEMAPHORE:u64=1;const EFD_NONBLOCK:u64=0x800;const EFD_CLOEXEC:u64=0x80000;
 if flags&!(EFD_SEMAPHORE|EFD_NONBLOCK|EFD_CLOEXEC)!=0{return errno::neg(errno::EINVAL)}
 let id=match crate::fd::alloc_file(crate::fd::OpenKind::EventFd(init, (flags&EFD_SEMAPHORE) as u8)){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 // install
 match crate::task::with_current_process(|p|p.fds.install(id)){Some(Ok(fd))=>{if flags&EFD_CLOEXEC!=0{let _=crate::task::with_current_process(|q|q.fds.set_close_exec(fd as usize,true));}fd as i64},Some(Err(e))=>{crate::fd::release(id);errno::neg(e)},None=>{crate::fd::release(id);errno::neg(errno::ESRCH)}}
}
fn sys_time(ptr:u64)->i64{
 let sec=(crate::time::realtime_ns()/1_000_000_000) as i64;
 if ptr!=0{let _=copy_obj(ptr,&sec);}
 sec
}
fn sys_tgkill(tgid:u32,pid:u32,sig:i32)->i64{
 if sig==0{return 0}
 match crate::task::signal_task(tgid,pid,sig){Ok(())=>{
  /* A fatal signal aimed at the caller ends the caller before the syscall
     returns, exactly like Linux. A signal with a handler is delivered
     normally, so the check only applies to the default disposition. */
  let blocked=crate::task::with_current_process(|p|p.sigmask&crate::signal::bit(sig)!=0).unwrap_or(false);
  if pid==crate::task::current_pid()&&!blocked&&crate::signal::default_terminates(sig)&&crate::signal::action_get(sig).map(|a|a.handler==crate::signal::SIG_DFL).unwrap_or(true){crate::task::exit_signal(sig);}
  0
 } Err(e)=>errno::neg(e)}
}

#[repr(C)] struct StatFs{f_type:i64,f_bsize:i64,f_blocks:u64,f_bfree:u64,f_bavail:u64,f_files:u64,f_ffree:u64,f_fsid:i64,f_namelen:i64,f_frsize:i64,f_flags:i64,f_spare:[i64;4]}
fn sys_statfs(path_ptr:u64,buf:u64)->i64{
 let (out,n)=match resolve_path_ptr(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let _=core::str::from_utf8(&out[..n]).ok();
 let st=StatFs{f_type:0x01021997,f_bsize:4096,f_blocks:4096,f_bfree:4096,f_bavail:4096,f_files:32 as u64,f_ffree:(32 as u64).saturating_sub(8),f_fsid:0,f_namelen:255,f_frsize:4096,f_flags:0,f_spare:[0;4]};
 copy_obj(buf,&st)
}
fn sys_fstatfs(fd:usize,buf:u64)->i64{
 let _=fd;
 let st=StatFs{f_type:0x01021997,f_bsize:4096,f_blocks:4096,f_bfree:4096,f_bavail:4096,f_files:32 as u64,f_ffree:(32 as u64).saturating_sub(8),f_fsid:0,f_namelen:255,f_frsize:4096,f_flags:0,f_spare:[0;4]};
 copy_obj(buf,&st)
}
fn sys_symlink(target_ptr:u64,path_ptr:u64)->i64{
 let mut tb=[0u8;4096];let mut pb=[0u8;128];
 let t=match copy_path(target_ptr,&mut tb){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let (out,n)=match resolve_path_ptr_nofollow(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::symlink(t,p){Ok(_)=>0,Err(e)=>errno::neg(e)}
}
fn sys_link(old_ptr:u64,new_ptr:u64)->i64{
 let (o,on)=match resolve_path_ptr_nofollow(old_ptr){Ok(v)=>v,Err(e)=>return e};
 let (nw,nn)=match resolve_path_ptr_nofollow(new_ptr){Ok(v)=>v,Err(e)=>return e};
 let old=match core::str::from_utf8(&o[..on]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 let newp=match core::str::from_utf8(&nw[..nn]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::link(old,newp){Ok(_)=>0,Err(e)=>errno::neg(e)}
}
fn sys_linkat(olddir:i64,old_ptr:u64,newdir:i64,new_ptr:u64,flags:u64)->i64{
 const AT_FDCWD:i64=-100;const AT_SYMLINK_FOLLOW:u64=0x400;const AT_EMPTY_PATH:u64=0x1000;
 if flags&!(AT_SYMLINK_FOLLOW|AT_EMPTY_PATH)!=0{return errno::neg(errno::EINVAL)}
 let (o,on)=match (||->Result<([u8;128],usize),i64>{
  let mut b=[0u8;128];
  let raw=copy_path(old_ptr,&mut b)?;
  if flags&AT_EMPTY_PATH!=0&&raw.is_empty(){
   if olddir==AT_FDCWD{return Err(errno::neg(errno::ENOENT))}
   return fd_abs_path(olddir as usize);
  }
  at_resolve(olddir,old_ptr,flags&AT_SYMLINK_FOLLOW!=0)
 })(){Ok(v)=>v,Err(e)=>return e};
 let (nw,nn)=match at_resolve(newdir,new_ptr,false){Ok(v)=>v,Err(e)=>return e};
 let old=match core::str::from_utf8(&o[..on]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 let newp=match core::str::from_utf8(&nw[..nn]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::link(old,newp){Ok(_)=>0,Err(e)=>errno::neg(e)}
}
fn sys_symlinkat(target_ptr:u64,newdir:i64,path_ptr:u64)->i64{
 let mut tb=[0u8;4096];
 let t=match copy_path(target_ptr,&mut tb){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let (out,n)=match at_resolve(newdir,path_ptr,false){Ok(v)=>v,Err(e)=>return e};
 let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 match crate::vfs::symlink(t,p){Ok(_)=>0,Err(e)=>errno::neg(e)}
}
fn sys_readlink(path_ptr:u64,buf:u64,bufsiz:u64)->i64{
 let (out,n)=match resolve_path_ptr_nofollow(path_ptr){Ok(v)=>v,Err(e)=>return e};
 let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 let node=match crate::vfs::lookup(p){Ok(n)=>n,Err(e)=>return errno::neg(e)};
 if node.mode & 0o170000 != 0o120000 {return errno::neg(errno::EINVAL)}
 let mut tb=[0u8;4096];
 let len=match crate::vfs::readlink_content(&node,&mut tb){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let m=core::cmp::min(len,bufsiz as usize);
 if let Err(e)=crate::usercopy::copy_to_user(buf as usize,&tb[..m]){return errno::neg(e)}
 return m as i64;
}
fn sys_close_range(first:usize,last:usize,flags:u64)->i64{
 if flags!=0{return errno::neg(errno::EINVAL)}
 let mut fd=first;
  while fd<=last && fd<32{
   let _=crate::fd::close(fd);
   fd+=1;
  }
 0
}
fn sys_getcpu(cpu:u64,node:u64)->i64{
 let c=crate::smp::current_cpu() as u32;
 if cpu!=0{let b=c.to_ne_bytes();if crate::usercopy::copy_to_user(cpu as usize,&b).is_err(){return errno::neg(errno::EFAULT)}}
 if node!=0{let z=0u32.to_ne_bytes();if crate::usercopy::copy_to_user(node as usize,&z).is_err(){return errno::neg(errno::EFAULT)}}
 0
}
fn sys_mincore(addr:u64,len:u64,vec:u64)->i64{
 if vec==0{return errno::neg(errno::EFAULT)}
 if len==0{return 0}
 if addr&4095!=0{return errno::neg(errno::EINVAL)}
 let end=match addr.checked_add(len){Some(v)=>v,None=>return errno::neg(errno::ENOMEM)};
 let mapped=crate::task::with_current_vm(|p|{
  let mut va=addr;
  while va<end{
   let in_stack=va>=p.stack_base&&va<p.stack_top;
   let in_seg=p.segs[..p.nsegs].iter().any(|s|va>=s.start&&va<s.end);
   if !in_stack&&!in_seg&&p.vm.find_vma(va as usize).is_none(){return false}
   va+=4096;
  }
  true
 }).unwrap_or(false);
 if !mapped{return errno::neg(errno::ENOMEM)}
 let pages=((len as usize)+4095)/4096;
 let mut done=0usize;let mut buf=[0u8;64];
 while done<pages{
  let n=core::cmp::min(buf.len(),pages-done);
  let present=crate::task::with_current_process(|p|{
   let root=p.root();let phys=crate::arch::x86_64::phys::Identity;let mut v=[0u8;64];
   for i in 0..n{
    let resident=root.query(&phys,addr+((done+i)*4096)as u64).map(|(_,f)|f&crate::arch::x86_64::paging::PRESENT!=0).unwrap_or(false);
    v[i]=if resident{1}else{0};
   }
   v
  }).unwrap_or([0u8;64]);
  if let Err(e)=crate::usercopy::copy_to_user(vec as usize+done,&present[..n]){return errno::neg(e)}
  done+=n;
 }
 0
}

fn sys_fallocate(fd:usize,mode:u64,offset:u64,len:u64)->i64{
 const FALLOC_FL_KEEP_SIZE:u64=1;const FALLOC_FL_PUNCH_HOLE:u64=2;
 if mode&!(FALLOC_FL_KEEP_SIZE|FALLOC_FL_PUNCH_HOLE)!=0{return errno::neg(errno::EOPNOTSUPP)}
 if mode&FALLOC_FL_PUNCH_HOLE!=0&&mode&FALLOC_FL_KEEP_SIZE==0{return errno::neg(errno::EOPNOTSUPP)}
 let id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let ino=match crate::fd::kind(id){Some(crate::fd::OpenKind::Inode(n))=>n.ino,_=>return errno::neg(errno::ENODEV)};
 if len==0{return errno::neg(errno::EINVAL)}
 let end=match offset.checked_add(len){Some(v)=>v,None=>return errno::neg(errno::EINVAL)};
 if mode&FALLOC_FL_PUNCH_HOLE!=0{
  /* Deallocate: zero the range intersected with the live size. */
  let size=crate::vfs::inode_size(ino).unwrap_or(0);
  if offset>=size{return 0}
  let end=core::cmp::min(end,size);
  let zero=[0u8;512];
  let mut off=offset;
  let inode=match crate::vfs::inode_by_ino(ino){Some(n)=>n,None=>return errno::neg(errno::EBADF)};
  while off<end{
   let n=core::cmp::min(zero.len() as u64,end-off) as usize;
   if let Err(e)=crate::vfs::write_off(inode,off,&zero[..n]){return errno::neg(e)}
   off+=n as u64;
  }
  return 0;
 }
 if let Err(e)=crate::vfs::reserve_ino(ino,end){return errno::neg(e)}
 if mode&FALLOC_FL_KEEP_SIZE!=0{return 0}
 if let Err(e)=crate::vfs::truncate_ino(ino,end){return errno::neg(e)}
 0
}
fn sys_sendfile(out_fd:usize,in_fd:usize,off:u64,count:usize)->i64{
 if count==0{return 0}
 let in_id=match fd_id(in_fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let out_id=match fd_id(out_fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let mut buf=[0u8;512];
 let mut done=0usize;
 while done<count{
  let n=core::cmp::min(buf.len(),count-done);
  let got=match crate::fd::read(in_id,&mut buf[..n]){Ok(g)=>g,Err(e)=>return if done==0{errno::neg(e)}else{done as i64}};
  if got==0{break}
  match crate::fd::write(out_id,&buf[..got]){Ok(m)=>done+=m,Err(e)=>return if done==0{errno::neg(e)}else{done as i64}}
 }
 done as i64
}
/* True for a regular-file description; directories report EISDIR and
   anything else (pipes, sockets, devices, ... ) reports EINVAL. */
fn regular_ino(id:u32)->Result<crate::vfs::Inode,i64>{
 match crate::fd::kind(id){
  Some(crate::fd::OpenKind::Inode(n))=>{
   if n.mode&0o170000==crate::vfs::S_IFDIR{return Err(errno::EISDIR)}
   if n.mode&0o170000!=crate::vfs::S_IFREG{return Err(errno::EINVAL)}
   Ok(n)
  }
  _=>Err(errno::EINVAL),
 }
}
fn user_off(ptr:u64)->Result<Option<u64>,i64>{
 if ptr==0{return Ok(None)}
 let mut b=[0u8;8];
 crate::usercopy::copy_from_user(&mut b,ptr as usize)?;
 Ok(Some(u64::from_ne_bytes(b)))
}
fn store_off(ptr:u64,v:u64)->Result<(),i64>{
 if ptr==0{return Ok(())}
 crate::usercopy::copy_to_user(ptr as usize,&v.to_ne_bytes())?;
 Ok(())
}
/* copy_file_range(2): file-to-file copy with explicit or current offsets.
   Pipes, sockets and other non-regular files report EINVAL, directories
   EISDIR, and any flag reports EINVAL, matching native Linux. */
fn sys_copy_file_range(fd_in:usize,off_in:u64,fd_out:usize,off_out:u64,len:usize,flags:u64)->i64{
 if flags!=0{return errno::neg(errno::EINVAL)}
 if len==0{return 0}
 let in_id=match fd_id(fd_in as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let out_id=match fd_id(fd_out as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 match regular_ino(in_id){Ok(_)=>{},Err(e)=>return errno::neg(e)}
 match regular_ino(out_id){Ok(_)=>{},Err(e)=>return errno::neg(e)}
 let mut rin=match user_off(off_in){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let mut rout=match user_off(off_out){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let mut buf=[0u8;512];
 let mut done=0usize;
 while done<len{
  let n=core::cmp::min(buf.len(),len-done);
  let got=match (rin,rout){
   (Some(o),_)=>crate::fd::read_at(in_id,o+done as u64,&mut buf[..n]),
   (None,_)=>crate::fd::read(in_id,&mut buf[..n]),
  };
  let got=match got{Ok(g)=>g,Err(e)=>return if done==0{errno::neg(e)}else{done as i64}};
  if got==0{break}
  match rout{
   Some(o)=>{if let Err(e)=crate::fd::write_at(out_id,o+done as u64,&buf[..got]){return if done==0{errno::neg(e)}else{done as i64}}},
   None=>{if let Err(e)=crate::fd::write(out_id,&buf[..got]){return if done==0{errno::neg(e)}else{done as i64}}},
  }
  done+=got;
  if got<n{break}
 }
 if let Some(o)=rin{rin=Some(o+done as u64);if let Err(e)=store_off(off_in,rin.unwrap()){return errno::neg(e)}}
 if let Some(o)=rout{rout=Some(o+done as u64);if let Err(e)=store_off(off_out,rout.unwrap()){return errno::neg(e)}}
 done as i64
}
/* splice(2): one side must be a pipe. A pipe side with a non-null offset
   reports ESPIPE; two non-pipes report EINVAL, as does an unknown flag. */
fn sys_splice(fd_in:usize,off_in:u64,fd_out:usize,off_out:u64,len:usize,flags:u64)->i64{
 const MOVE:u64=1;const NONBLOCK:u64=2;const MORE:u64=4;const GIFT:u64=8;
 if flags&!(MOVE|NONBLOCK|MORE|GIFT)!=0{return errno::neg(errno::EINVAL)}
 if len==0{return 0}
 let in_id=match fd_id(fd_in as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let out_id=match fd_id(fd_out as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let in_pipe=matches!(crate::fd::kind(in_id),Some(crate::fd::OpenKind::PipeRead(_)));
 let out_pipe=matches!(crate::fd::kind(out_id),Some(crate::fd::OpenKind::PipeWrite(_)));
 if !in_pipe&&!out_pipe{return errno::neg(errno::EINVAL)}
 if in_pipe&&off_in!=0{return errno::neg(errno::ESPIPE)}
 if out_pipe&&off_out!=0{return errno::neg(errno::ESPIPE)}
 /* Directories on the file side report EINVAL, like native Linux. */
 if !in_pipe{match crate::fd::kind(in_id){Some(crate::fd::OpenKind::Inode(n)) if n.mode&0o170000==crate::vfs::S_IFDIR=>return errno::neg(errno::EINVAL),_=>{}}}
 if !out_pipe{match crate::fd::kind(out_id){Some(crate::fd::OpenKind::Inode(n)) if n.mode&0o170000==crate::vfs::S_IFDIR=>return errno::neg(errno::EINVAL),_=>{}}}
 let nb=flags&NONBLOCK!=0||(crate::fd::is_nonblock(in_id)&&in_pipe)||(crate::fd::is_nonblock(out_id)&&out_pipe);
 let rin=if !in_pipe{match user_off(off_in){Ok(v)=>v,Err(e)=>return errno::neg(e)}}else{None};
 let rout=if !out_pipe{match user_off(off_out){Ok(v)=>v,Err(e)=>return errno::neg(e)}}else{None};
 /* A null file offset means the current file position, advanced by the move. */
 let mut cur_in=match rin{Some(o)=>o,None=>crate::fd::offset_get(in_id)};
 let mut cur_out=match rout{Some(o)=>o,None=>crate::fd::offset_get(out_id)};
 let mut buf=[0u8;512];
 let mut done=0usize;
 while done<len{
  let n=core::cmp::min(buf.len(),len-done);
  let got=if in_pipe{
   match crate::fd::read(in_id,&mut buf[..n]){Ok(g)=>g,Err(e)=>{
    if e==errno::EAGAIN&&nb{return if done==0{errno::neg(e)}else{done as i64}}
    return if done==0{errno::neg(e)}else{done as i64}
   }}
  }else{
   let o=cur_in+done as u64;
   match crate::fd::read_at(in_id,o,&mut buf[..n]){Ok(g)=>g,Err(e)=>return if done==0{errno::neg(e)}else{done as i64}}
  };
  if got==0{break}
  if out_pipe{
   match crate::fd::write(out_id,&buf[..got]){
    Ok(m)=>done+=m,
    Err(e)=>{
     if e==errno::EAGAIN&&nb{return if done==0{errno::neg(e)}else{done as i64}}
     return if done==0{errno::neg(e)}else{done as i64}
    }
   }
  }else{
   let o=cur_out+done as u64;
   match crate::fd::write_at(out_id,o,&buf[..got]){Ok(m)=>done+=m,Err(e)=>return if done==0{errno::neg(e)}else{done as i64}}
  }
  if got<n{break}
 }
 if rin.is_some(){if let Err(e)=store_off(off_in,cur_in+done as u64){return errno::neg(e)}}else if !in_pipe{crate::fd::offset_set(in_id,cur_in+done as u64);}
 if rout.is_some(){if let Err(e)=store_off(off_out,cur_out+done as u64){return errno::neg(e)}}else if !out_pipe{crate::fd::offset_set(out_id,cur_out+done as u64);}
 done as i64
}
/* tee(2): duplicates pipe content to a second pipe without consuming it.
   Both sides must be pipes; flags are ignored like native Linux. */
fn sys_tee(fd_in:usize,fd_out:usize,len:usize,_flags:u64)->i64{
 if len==0{return 0}
 let in_id=match fd_id(fd_in as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let out_id=match fd_id(fd_out as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let in_pipe=match crate::fd::kind(in_id){Some(crate::fd::OpenKind::PipeRead(p))=>p,_=>return errno::neg(errno::EINVAL)};
 let out_pipe=match crate::fd::kind(out_id){Some(crate::fd::OpenKind::PipeWrite(p))=>p,_=>return errno::neg(errno::EINVAL)};
 let nb=crate::fd::is_nonblock(in_id)||crate::fd::is_nonblock(out_id);
 let mut buf=[0u8;512];
 let mut done=0usize;
 while done<len{
  let n=core::cmp::min(buf.len(),len-done);
  let got=match crate::pipe::peek(in_pipe,&mut buf[..n],nb){Ok(g)=>g,Err(e)=>return if done==0{errno::neg(e)}else{done as i64}};
  if got==0{break}
  match crate::pipe::write(out_pipe,&buf[..got],nb){Ok(m)=>done+=m,Err(e)=>return if done==0{errno::neg(e)}else{done as i64}}
  if got<n{break}
 }
 done as i64
}

static mut EPOLL_COUNT:[u8;crate::fd::MAX_OPEN]=[0;crate::fd::MAX_OPEN];
const EPOLL_MAX:usize=64;
static mut EPOLL_FDS:[[u32;EPOLL_MAX];crate::fd::MAX_OPEN]=[[0;EPOLL_MAX];crate::fd::MAX_OPEN];
static mut EPOLL_IDS:[[u32;EPOLL_MAX];crate::fd::MAX_OPEN]=[[0;EPOLL_MAX];crate::fd::MAX_OPEN];
static mut EPOLL_EVENTS:[[u32;EPOLL_MAX];crate::fd::MAX_OPEN]=[[0;EPOLL_MAX];crate::fd::MAX_OPEN];
static mut EPOLL_DATA:[[u64;EPOLL_MAX];crate::fd::MAX_OPEN]=[[0;EPOLL_MAX];crate::fd::MAX_OPEN];
static EPOLL_LOCK:crate::sync::SpinLock<()>=crate::sync::SpinLock::new(());

pub fn epoll_destroy(id:usize){
 if id>=crate::fd::MAX_OPEN{return}
 let _guard=EPOLL_LOCK.lock();
 unsafe{EPOLL_COUNT[id]=0;}
}
pub fn epoll_remove_id(id:u32){
 let _guard=EPOLL_LOCK.lock();
 for ep in 0..crate::fd::MAX_OPEN{
  let mut i=0;
  loop{
   let c=unsafe{EPOLL_COUNT[ep]} as usize;
   if i>=c{break}
   if unsafe{EPOLL_IDS[ep][i]}==id{
    for j in i..c.saturating_sub(1){
     unsafe{EPOLL_FDS[ep][j]=EPOLL_FDS[ep][j+1];EPOLL_IDS[ep][j]=EPOLL_IDS[ep][j+1];EPOLL_EVENTS[ep][j]=EPOLL_EVENTS[ep][j+1];EPOLL_DATA[ep][j]=EPOLL_DATA[ep][j+1];}
    }
    unsafe{EPOLL_COUNT[ep]-=1;}
   }else{i+=1;}
  }
 }
}
fn epoll_find(epfd:usize,fd:usize,id:u32)->Option<usize>{
 if epfd>=crate::fd::MAX_OPEN{return None}
 let c=unsafe{EPOLL_COUNT[epfd]} as usize;
 for i in 0..c{ if unsafe{EPOLL_FDS[epfd][i]} as usize==fd&&unsafe{EPOLL_IDS[epfd][i]}==id {return Some(i)} }
 None
}
fn epoll_snapshot(id:usize)->([(u32,u32,u64);EPOLL_MAX],usize){
 let _guard=EPOLL_LOCK.lock();
 let c=unsafe{EPOLL_COUNT[id]} as usize;
 let mut out=[(0u32,0u32,0u64);EPOLL_MAX];
 for i in 0..c{out[i]=(unsafe{EPOLL_IDS[id][i]},unsafe{EPOLL_EVENTS[id][i]},unsafe{EPOLL_DATA[id][i]});}
 (out,c)
}
fn sys_epoll_ctl(epfd:usize,op:i32,fd:usize,event_ptr:u64)->i64{
 let ep_id=match fd_id(epfd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 if !matches!(crate::fd::kind(ep_id),Some(crate::fd::OpenKind::Epoll)){return errno::neg(errno::EINVAL)}
 if fd>=crate::fd::MAX_FDS{return errno::neg(errno::EBADF)}
 let target_id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let ep_idx=ep_id as usize;
 let mut ev=[0u8;12];
 if op==1||op==3{
  if event_ptr==0{return errno::neg(errno::EFAULT)}
  if let Err(e)=crate::usercopy::copy_from_user(&mut ev,event_ptr as usize){return errno::neg(e)}
 }
 let events=u32::from_ne_bytes(ev[0..4].try_into().unwrap());
 let data=u64::from_ne_bytes(ev[4..12].try_into().unwrap());
 let _guard=EPOLL_LOCK.lock();
 match op{
  1=>{
   if epoll_find(ep_idx,fd,target_id).is_some(){return errno::neg(errno::EEXIST)}
    let c=unsafe{EPOLL_COUNT[ep_idx]} as usize;
    if c>=EPOLL_MAX{return errno::neg(errno::ENOMEM)}
    unsafe{EPOLL_FDS[ep_idx][c]=fd as u32;EPOLL_IDS[ep_idx][c]=target_id;EPOLL_EVENTS[ep_idx][c]=events;EPOLL_DATA[ep_idx][c]=data;EPOLL_COUNT[ep_idx]+=1;}
   0
  }
  2=>{ // EPOLL_CTL_DEL
   if let Some(i)=epoll_find(ep_idx,fd,target_id){
    let c=unsafe{EPOLL_COUNT[ep_idx]} as usize;
    for j in i..c.saturating_sub(1){
     unsafe{EPOLL_FDS[ep_idx][j]=EPOLL_FDS[ep_idx][j+1];EPOLL_IDS[ep_idx][j]=EPOLL_IDS[ep_idx][j+1];EPOLL_EVENTS[ep_idx][j]=EPOLL_EVENTS[ep_idx][j+1];EPOLL_DATA[ep_idx][j]=EPOLL_DATA[ep_idx][j+1];}
    }
    unsafe{EPOLL_COUNT[ep_idx]-=1;}
    0
   }else{errno::neg(errno::ENOENT)}
  }
  3=>{ // EPOLL_CTL_MOD
   if let Some(i)=epoll_find(ep_idx,fd,target_id){
    unsafe{EPOLL_EVENTS[ep_idx][i]=events;EPOLL_DATA[ep_idx][i]=data;}
    0
   }else{errno::neg(errno::ENOENT)}
  }
  _=>errno::neg(errno::EINVAL)
 }
}
fn epoll_revents(events:u32,id:u32)->u32{
 let kind=match crate::fd::kind(id){Some(x)=>x,_=>return 0};
 let readable=match kind{
  crate::fd::OpenKind::Console=>true,
  crate::fd::OpenKind::PipeRead(p)=>crate::pipe::has_data(p),
  crate::fd::OpenKind::Inode(_)=>true,
  crate::fd::OpenKind::Socket(sid)=>crate::socket::poll_readable(sid),
  crate::fd::OpenKind::CharDevice(_)=>true,
  crate::fd::OpenKind::EventFd(c,_)=>c!=0,
  crate::fd::OpenKind::SignalFd(mask)=>crate::fd::signalfd_readable(mask),
  crate::fd::OpenKind::TimerFd(_,_)=>crate::fd::timerfd_readable(id),
 crate::fd::OpenKind::PidFd(pid)=>crate::task::pid_exited(pid),
 crate::fd::OpenKind::Drm(d)=>crate::drm::has_event(d),
 crate::fd::OpenKind::PtyMaster(i)=>crate::pty::poll_master_readable(i),
 crate::fd::OpenKind::PtySlave(i)=>crate::pty::poll_slave_readable(i),
 _=>false,
};
 let writable=match kind{
 crate::fd::OpenKind::Console=>true,
 crate::fd::OpenKind::PipeWrite(p)=>crate::pipe::poll_writable(p),
 crate::fd::OpenKind::Socket(sid)=>crate::socket::poll_writable(sid),
 crate::fd::OpenKind::CharDevice(_)=>true,
 crate::fd::OpenKind::EventFd(_,_)=>true,
 crate::fd::OpenKind::PtyMaster(i)=>crate::pty::poll_master_writable(i),
 crate::fd::OpenKind::PtySlave(i)=>crate::pty::poll_slave_writable(i),
 _=>false,
};
 let error=match kind{crate::fd::OpenKind::PipeWrite(p)=>crate::pipe::poll_error(p),_=>false};
 let hangup=match kind{crate::fd::OpenKind::PipeRead(p)=>crate::pipe::poll_hangup(p),_=>false};
 let mut rev=0u32;
 if events&0x1!=0&&readable{rev|=0x1;}
 if events&0x4!=0&&writable{rev|=0x4;}
 if error{rev|=0x8;}
 if hangup{rev|=0x10;}
 rev
}
fn sys_epoll_wait(epfd:usize,events_ptr:u64,maxevents:i32,timeout:i32)->i64{
 if maxevents<=0{return errno::neg(errno::EINVAL)}
 let id=match fd_id(epfd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 if !matches!(crate::fd::kind(id),Some(crate::fd::OpenKind::Epoll)){return errno::neg(errno::EINVAL)}
 let c=unsafe{EPOLL_COUNT[id as usize]} as usize;
 let mut ready_count=0i64;
 loop{
   let (registrations,c)=epoll_snapshot(id as usize);
   for i in 0..c{
    let (target_id,evmask,data)=registrations[i];
    let rev=epoll_revents(evmask,target_id);
    if rev==0{continue}
    let mut buf=[0u8;12];
    buf[0..4].copy_from_slice(&rev.to_ne_bytes());
    buf[4..12].copy_from_slice(&data.to_ne_bytes());
    let off=(ready_count as usize)*12;
    if let Err(e)=crate::usercopy::copy_to_user(events_ptr as usize+off,&buf){return errno::neg(e)}
    ready_count+=1;
    if ready_count>=maxevents as i64{break}
   }
  if ready_count>0{return ready_count}
  if crate::task::has_deliverable_signal(){return errno::neg(errno::EINTR)}
  if timeout==0{return 0}
   if timeout>0{
    let end=crate::arch::x86_64::apic::ticks()+crate::time::ns_to_ticks_ceil((timeout as u64).saturating_mul(1_000_000));
    loop{
     let poll_end=core::cmp::min(end,crate::time::ticks_after_ns(20_000_000));
     crate::task::sleep_until(poll_end);
     let (registrations,c)=epoll_snapshot(id as usize);
     for i in 0..c{
      let (target_id,evmask,data)=registrations[i];
      let rev=epoll_revents(evmask,target_id);
      if rev==0{continue}
      let mut buf=[0u8;12];
      buf[0..4].copy_from_slice(&rev.to_ne_bytes());
      buf[4..12].copy_from_slice(&data.to_ne_bytes());
      let off=(ready_count as usize)*12;
      if let Err(e)=crate::usercopy::copy_to_user(events_ptr as usize+off,&buf){return errno::neg(e)}
      ready_count+=1;
      if ready_count>=maxevents as i64{break}
     }
     if ready_count>0{return ready_count}
     if crate::arch::x86_64::apic::ticks()>=end{return 0}
    }
  } else {
   crate::task::sleep_until(crate::time::ticks_after_ns(20_000_000));
  }
 }
}
const CAP_SETGID:u32=6;const CAP_SETUID:u32=7;const CAP_SYS_CHROOT:u32=18;const CAP_SYS_ADMIN:u32=21;
fn current_has_cap(cap:u32)->bool{crate::task::with_current_process(|p|p.cap_eff&(1u64<<cap)!=0).unwrap_or(false)}
fn current_has_initial_cap(cap:u32)->bool{crate::task::with_current_process(|p|p.ns_user==1&&p.cap_eff&(1u64<<cap)!=0).unwrap_or(false)}
fn current_has_mount_cap()->bool{crate::task::with_current_process(|p|p.cap_eff&(1u64<<CAP_SYS_ADMIN)!=0&&(p.ns_user==1||p.ns_mnt!=1)).unwrap_or(false)}
fn current_has_uts_cap()->bool{crate::task::with_current_process(|p|p.cap_eff&(1u64<<CAP_SYS_ADMIN)!=0&&(p.ns_user==1||p.ns_uts!=1)).unwrap_or(false)}
fn sys_getuid()->i64{crate::task::with_current_process(|p|p.uid).unwrap_or(0) as i64}
fn sys_getgid()->i64{crate::task::with_current_process(|p|p.gid).unwrap_or(0) as i64}
fn sys_geteuid()->i64{crate::task::with_current_process(|p|p.euid).unwrap_or(0) as i64}
fn sys_getegid()->i64{crate::task::with_current_process(|p|p.egid).unwrap_or(0) as i64}
fn sys_setuid(uid:u32)->i64{
  let r=crate::task::with_current_process(|p|{
   if p.cap_eff&(1u64<<CAP_SETUID)!=0{p.uid=uid;p.suid=uid;p.euid=uid;p.fsuid=uid;if uid!=0{p.cap_eff=0;p.cap_prm=0;}}
   else if uid==p.uid||uid==p.suid{let old_euid=p.euid;p.euid=uid;p.fsuid=uid;if old_euid==0&&uid!=0{p.cap_eff=0;p.cap_prm=0;}}
   else{return Err(crate::errno::EPERM)}
  Ok(())
 });
 match r{Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}
}
fn sys_setgid(gid:u32)->i64{
  let r=crate::task::with_current_process(|p|{
   if p.cap_eff&(1u64<<CAP_SETGID)!=0{p.gid=gid;p.sgid=gid;p.egid=gid;p.fsgid=gid;}
  else if gid==p.gid||gid==p.sgid{p.egid=gid;p.fsgid=gid;}
  else{return Err(crate::errno::EPERM)}
  Ok(())
 });
 match r{Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}
}
fn sys_setreuid(ruid:u32,euid:u32)->i64{
  let r=crate::task::with_current_process(|p|{
   let privileged=p.cap_eff&(1u64<<CAP_SETUID)!=0;let old_euid=p.euid;
   if ruid!=u32::MAX{
    if !privileged&&ruid!=p.uid&&ruid!=p.suid{return Err(crate::errno::EPERM)}
   }
   if euid!=u32::MAX{
    if !privileged&&euid!=p.uid&&euid!=p.suid&&euid!=p.euid{return Err(crate::errno::EPERM)}
   }
   if ruid!=u32::MAX{p.uid=ruid;}
   if euid!=u32::MAX{p.euid=euid;p.fsuid=euid;}
   if ruid!=u32::MAX||euid!=u32::MAX{p.suid=p.euid;}
   if old_euid==0&&p.euid!=0{p.cap_eff=0;p.cap_prm=0;}
   Ok(())
 });
 match r{Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}
}
fn sys_setregid(rgid:u32, egid:u32)->i64{
  let r=crate::task::with_current_process(|p|{
   let privileged=p.cap_eff&(1u64<<CAP_SETGID)!=0;
   if rgid!=u32::MAX{
    if !privileged&&rgid!=p.gid&&rgid!=p.sgid{return Err(crate::errno::EPERM)}
   }
   if egid!=u32::MAX{
    if !privileged&&egid!=p.gid&&egid!=p.sgid&&egid!=p.egid{return Err(crate::errno::EPERM)}
   }
   if rgid!=u32::MAX{p.gid=rgid;}
   if egid!=u32::MAX{p.egid=egid;p.fsgid=egid;}
   if rgid!=u32::MAX||egid!=u32::MAX{p.sgid=p.egid;}
  Ok(())
 });
 match r{Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}
}
fn sys_getgroups(size:i32,ptr:u64)->i64{
 let ng=crate::task::with_current_process(|p|p.ngroups).unwrap_or(0);
 if size==0{return ng as i64}
 if size<ng as i32{return errno::neg(errno::EINVAL)}
 let groups=crate::task::with_current_process(|p|p.groups).unwrap_or([0;32]);
 if ptr!=0{
  let mut buf=[0u8;32*4];
  for i in 0..ng{buf[i*4..i*4+4].copy_from_slice(&groups[i].to_ne_bytes());}
  if let Err(e)=crate::usercopy::copy_to_user(ptr as usize,&buf[..ng*4]){return errno::neg(e)}
 }
 ng as i64
}
fn sys_setgroups(size:usize,ptr:u64)->i64{
  let r=crate::task::with_current_process(|p|{
   if p.cap_eff&(1u64<<CAP_SETGID)==0{return Err(crate::errno::EPERM)}
  if size>32{return Err(crate::errno::EINVAL)}
  let mut groups=[0u32;32];
  if size>0{
   let mut buf=[0u8;32*4];
   if let Err(e)=crate::usercopy::copy_from_user(&mut buf,ptr as usize){return Err(e)}
   for i in 0..size{groups[i]=u32::from_ne_bytes(buf[i*4..i*4+4].try_into().unwrap());}
  }
  p.groups=groups;p.ngroups=size;
  Ok(())
 });
 match r{Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}
}
fn sys_setresuid(ruid:u32,euid:u32,suid:u32)->i64{
  let r=crate::task::with_current_process(|p|{
   let privileged=p.cap_eff&(1u64<<CAP_SETUID)!=0;let old_euid=p.euid;
   if ruid!=u32::MAX && !(privileged||ruid==p.uid||ruid==p.euid||ruid==p.suid){return Err(crate::errno::EPERM)}
   if euid!=u32::MAX && !(privileged||euid==p.uid||euid==p.euid||euid==p.suid){return Err(crate::errno::EPERM)}
   if suid!=u32::MAX && !(privileged||suid==p.uid||suid==p.euid||suid==p.suid){return Err(crate::errno::EPERM)}
   if ruid!=u32::MAX{p.uid=ruid;}
   if euid!=u32::MAX{p.euid=euid;p.fsuid=euid;}
   if suid!=u32::MAX{p.suid=suid;}
   if old_euid==0&&p.euid!=0{p.cap_eff=0;p.cap_prm=0;}
  Ok(())
 });
 match r{Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}
}
fn sys_getresuid(ruid:u64,euid:u64,suid:u64)->i64{
 if let Some(p)=crate::task::with_current_process(|p|(p.uid,p.euid,p.suid)){
  if ruid!=0{let _=crate::usercopy::copy_to_user(ruid as usize,&p.0.to_ne_bytes());}
  if euid!=0{let _=crate::usercopy::copy_to_user(euid as usize,&p.1.to_ne_bytes());}
  if suid!=0{let _=crate::usercopy::copy_to_user(suid as usize,&p.2.to_ne_bytes());}
  0
 }else{errno::neg(errno::ESRCH)}
}
fn sys_setresgid(rgid:u32,egid:u32,sgid:u32)->i64{
  let r=crate::task::with_current_process(|p|{
   let privileged=p.cap_eff&(1u64<<CAP_SETGID)!=0;
   if rgid!=u32::MAX && !(privileged||rgid==p.gid||rgid==p.egid||rgid==p.sgid){return Err(crate::errno::EPERM)}
   if egid!=u32::MAX && !(privileged||egid==p.gid||egid==p.egid||egid==p.sgid){return Err(crate::errno::EPERM)}
   if sgid!=u32::MAX && !(privileged||sgid==p.gid||sgid==p.egid||sgid==p.sgid){return Err(crate::errno::EPERM)}
  if rgid!=u32::MAX{p.gid=rgid;}
  if egid!=u32::MAX{p.egid=egid;p.fsgid=egid;}
  if sgid!=u32::MAX{p.sgid=sgid;}
  Ok(())
 });
 match r{Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}
}
fn sys_getresgid(rgid:u64,egid:u64,sgid:u64)->i64{
 if let Some(p)=crate::task::with_current_process(|p|(p.gid,p.egid,p.sgid)){
  if rgid!=0{let _=crate::usercopy::copy_to_user(rgid as usize,&p.0.to_ne_bytes());}
  if egid!=0{let _=crate::usercopy::copy_to_user(egid as usize,&p.1.to_ne_bytes());}
  if sgid!=0{let _=crate::usercopy::copy_to_user(sgid as usize,&p.2.to_ne_bytes());}
  0
 }else{errno::neg(errno::ESRCH)}
}
fn sys_umask(mask:u32)->i64{
 let old=crate::task::with_current_process(|p|{let o=p.umask;p.umask=mask&0o777;o}).unwrap_or(0);
 old as i64
}
fn sys_unshare(flags:u64)->i64{
 const CLONE_NEWUTS:u64=0x04000000; const CLONE_NEWIPC:u64=0x08000000; const CLONE_NEWUSER:u64=0x10000000; const CLONE_NEWPID:u64=0x20000000; const CLONE_NEWNET:u64=0x40000000; const CLONE_NEWCGROUP:u64=0x02000000; const CLONE_NEWTIME:u64=0x00000080; const CLONE_NEWNS:u64=0x00020000;
 if flags & !(CLONE_NEWUTS|CLONE_NEWIPC|CLONE_NEWUSER|CLONE_NEWPID|CLONE_NEWNET|CLONE_NEWCGROUP|CLONE_NEWTIME|CLONE_NEWNS)!=0{return errno::neg(errno::EINVAL)}
 let privileged_flags=CLONE_NEWUTS|CLONE_NEWIPC|CLONE_NEWPID|CLONE_NEWNET|CLONE_NEWCGROUP|CLONE_NEWTIME|CLONE_NEWNS;
  if flags&privileged_flags!=0&&flags&CLONE_NEWUSER==0&&!current_has_cap(CAP_SYS_ADMIN){return errno::neg(errno::EPERM)}
  let cloned_ns=if flags&CLONE_NEWNS!=0{let source=crate::task::with_current_process(|p|p.ns_mnt).unwrap_or(1);let ns=crate::task::alloc_ns();if let Err(e)=crate::vfs::clone_mount_namespace(source,ns){return errno::neg(e)}Some(ns)}else{None};
  let r=crate::task::with_current_process(|p|{
   if flags&CLONE_NEWUTS!=0{p.ns_uts=crate::task::alloc_ns();}
   if flags&CLONE_NEWIPC!=0{p.ns_ipc=crate::task::alloc_ns();}
    if let Some(ns)=cloned_ns{p.ns_mnt=ns;}
  if flags&CLONE_NEWPID!=0{p.ns_pid=crate::task::alloc_ns();}
  if flags&CLONE_NEWNET!=0{p.ns_net=crate::task::alloc_ns();}
  if flags&CLONE_NEWUSER!=0{p.ns_user=crate::task::alloc_ns();p.uid=0;p.gid=0;p.euid=0;p.egid=0;p.suid=0;p.sgid=0;p.cap_eff=u64::MAX;p.cap_prm=u64::MAX;}
  if flags&CLONE_NEWCGROUP!=0{p.ns_cgroup=crate::task::alloc_ns();}
  if flags&CLONE_NEWTIME!=0{p.ns_time=crate::task::alloc_ns();}
  Ok(())
 });
 match r{Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}
}
fn sys_setns(fd:i32,nstype:i32)->i64{
 let _=(fd,nstype);
 0
}
fn sys_seccomp(op:u32,flags:u32,uargs:u64)->i64{
  match op{
   0=>{ // SECCOMP_SET_MODE_STRICT
    if flags!=0{return errno::neg(errno::EINVAL)}
    match crate::task::with_current_process(|p|{if p.seccomp_mode!=0{return Err(errno::EINVAL)}p.seccomp_mode=1;Ok(())}){Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}
   }
   1=>{ // SECCOMP_SET_MODE_FILTER
    if flags!=0{return errno::neg(errno::EOPNOTSUPP)}
    let permitted=crate::task::with_current_process(|p|p.no_new_privs||p.cap_eff&(1<<21)!=0).unwrap_or(false);
    if !permitted{return errno::neg(errno::EPERM)}
    if crate::task::with_current_process(|p|p.seccomp_mode==1||p.seccomp_filter!=0).unwrap_or(true){return errno::neg(errno::EOPNOTSUPP)}
    if uargs==0{return errno::neg(errno::EFAULT)}
   let mut hdr=[0u8;16];
   if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,uargs as usize){return errno::neg(e)}
   let len=u16::from_ne_bytes(hdr[0..2].try_into().unwrap()) as usize;
   let fptr=u64::from_ne_bytes(hdr[8..16].try_into().unwrap());
   if len==0 || len>512 || fptr==0{return errno::neg(errno::EINVAL)}
   let frame=match crate::memory::alloc_frame(){Some(f)=>f,None=>return errno::neg(errno::ENOMEM)};
   let size=len*8;
   let mut buf=[0u8;4096];
   if let Err(e)=crate::usercopy::copy_from_user(&mut buf[..size],fptr as usize){let _=crate::memory::free_frame(frame);return errno::neg(e)}
   unsafe{core::slice::from_raw_parts_mut(crate::arch::x86_64::phys::phys_to_virt(frame)as *mut u8,size).copy_from_slice(&buf[..size]);}
     let filter=crate::arch::x86_64::phys::phys_to_virt(frame)as *const SockFilter;
     if !seccomp_validate(filter,len){let _=crate::memory::free_frame(frame);return errno::neg(errno::EINVAL)}
     if let Err(e)=crate::process::seccomp_filter_register(frame){let _=crate::memory::free_frame(frame);return errno::neg(e)}
    let r=crate::task::with_current_process(|p|{
     p.seccomp_filter=frame as usize;
     p.seccomp_filter_len=len as u16;
     p.seccomp_mode=2;
   });
     if r.is_none(){let _=crate::process::seccomp_filter_release(frame);return errno::neg(errno::ESRCH)}
    0
   }
   2=>{
    if flags!=0{return errno::neg(errno::EINVAL)}if uargs==0{return errno::neg(errno::EFAULT)}
    let mut action=[0u8;4];if let Err(e)=crate::usercopy::copy_from_user(&mut action,uargs as usize){return errno::neg(e)}
    let available=matches!(u32::from_ne_bytes(action)&0xffff0000,0x80000000|0x00000000|0x00030000|0x00050000|0x7ffc0000|0x7fff0000);
    if available{0}else{errno::neg(errno::EOPNOTSUPP)}
   }
   _=>errno::neg(errno::EINVAL),
  }
}
fn sys_inotify_init()->i64{sys_inotify_init1(0)}
fn sys_inotify_init1(flags:u64)->i64{
  if flags&!(crate::inotify::IN_NONBLOCK|crate::inotify::IN_CLOEXEC)!=0{return errno::neg(errno::EINVAL)}
  let _=flags;
 let id=match crate::fd::alloc_file(crate::fd::OpenKind::Inotify){Ok(d)=>d,Err(e)=>return errno::neg(e)};
 match crate::task::with_current_process(|p|p.fds.install(id)){Some(Ok(fd))=>fd as i64,Some(Err(e))=>{crate::fd::release(id);errno::neg(e)},None=>{crate::fd::release(id);errno::neg(errno::ESRCH)}}
}
fn sys_inotify_add_watch(fd:usize,path:u64,mask:u64)->i64{
  let mask=mask as u32;
  let (out,n)=match if mask&crate::inotify::IN_DONT_FOLLOW!=0{resolve_path_ptr_nofollow(path)}else{resolve_path_ptr(path)}{Ok(v)=>v,Err(e)=>return e};
  let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
  let fdid=match crate::task::with_current_process(|pr|pr.fds.get(fd)).flatten(){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
  if !matches!(crate::fd::kind(fdid),Some(crate::fd::OpenKind::Inotify)){return errno::neg(errno::EINVAL)}
  let inode=match crate::vfs::lookup(p){Ok(n)=>n,Err(e)=>return errno::neg(e)};
  if mask&crate::inotify::IN_ONLYDIR!=0&&inode.mode&0o170000!=crate::vfs::S_IFDIR{return errno::neg(errno::ENOTDIR)}
  match crate::inotify::add_watch(fdid,p,mask){Ok(wd)=>wd as i64,Err(e)=>errno::neg(e)}
}
fn sys_inotify_rm_watch(fd:usize,wd:i32)->i64{
  let fdid=match crate::task::with_current_process(|pr|pr.fds.get(fd)).flatten(){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
  if !matches!(crate::fd::kind(fdid),Some(crate::fd::OpenKind::Inotify)){return errno::neg(errno::EINVAL)}
  match crate::inotify::rm_watch(fdid,wd){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_signalfd4(fd:i32,mask_ptr:u64,flags:u64,sizemask:u64)->i64{
 /* Linux order is (fd, mask_ptr, sizemask, flags); the dispatcher passes
    (a0, a1, a2, a3), so a2 is the size and a3 the flags here. The old code
    read the pointer as the mask and swapped the last two arguments. */
 let (size, fl) = (flags, sizemask);
 if size!=8{
  /* musl passes 8; a zero size with a null mask means "keep". */
  if !(size==0&&mask_ptr==0){return errno::neg(errno::EINVAL)}
 }
 const SFD_NONBLOCK:u64=0o4000;const SFD_CLOEXEC:u64=0x80000;
 if fl&!(SFD_NONBLOCK|SFD_CLOEXEC)!=0{return errno::neg(errno::EINVAL)}
 let mut mask:u64=0;
 if mask_ptr!=0{
  let mut b=[0u8;8];
  if let Err(e)=crate::usercopy::copy_from_user(&mut b,mask_ptr as usize){return errno::neg(e)}
  mask=u64::from_ne_bytes(b);
 }else if fd==-1{
  return errno::neg(errno::EINVAL)
 }
 if fd!=-1{
  /* Reprogram the mask of an existing signalfd, like Linux. */
  if mask_ptr==0{return fd as i64}
  let id=match fd_id(fd as u64){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
  match crate::fd::kind(id){
   Some(crate::fd::OpenKind::SignalFd(_))=>{},
   _=>return errno::neg(errno::EINVAL),
  }
  crate::fd::signalfd_set_mask(id,mask);
  if fl&SFD_NONBLOCK!=0{crate::fd::flags_set(id,crate::fd::O_NONBLOCK,0);}
  return fd as i64
 }
 let status=if fl&SFD_NONBLOCK!=0{crate::fd::O_NONBLOCK}else{0};
 let id=match crate::fd::alloc_file_flags(crate::fd::OpenKind::SignalFd(mask),status){Ok(d)=>d,Err(e)=>return errno::neg(e)};
 let newfd=match crate::task::with_current_process(|p|p.fds.install(id)){Some(Ok(newfd))=>newfd,Some(Err(e))=>{crate::fd::release(id);return errno::neg(e)},None=>{crate::fd::release(id);return errno::neg(errno::ESRCH)}};
 if fl&SFD_CLOEXEC!=0{let _=crate::task::with_current_process(|p|p.fds.set_close_exec(newfd as usize,true));}
 newfd as i64
}

fn sys_mount(source:u64,target:u64,fstype:u64,flags:u64,data:u64)->i64{
  let _=data;
   if !current_has_mount_cap(){return errno::neg(errno::EPERM)}
  let mut sb=[0u8;128];let mut fb=[0u8;32];
  let sp=if source==0{""}else{match copy_path(source,&mut sb){Ok(v)=>v,Err(e)=>return errno::neg(e)}};
  if fstype==0{return errno::neg(errno::EINVAL)}
  let fs=match copy_path(fstype,&mut fb){Ok(v)=>v,Err(e)=>return errno::neg(e)};
  let(out,n)=match resolve_path_ptr(target){Ok(v)=>v,Err(e)=>return e};
  let tp=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
   let ns=crate::task::with_current_process(|p|p.ns_mnt).unwrap_or(1);
   if fs=="ext2"&&!current_has_initial_cap(CAP_SYS_ADMIN){return errno::neg(errno::EPERM)}
  match crate::vfs::mount_filesystem(sp,tp,fs,flags,ns){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_umount2(target:u64,flags:u64)->i64{
   if !current_has_mount_cap(){return errno::neg(errno::EPERM)}
  let(out,n)=match resolve_path_ptr(target){Ok(v)=>v,Err(e)=>return e};
  let tp=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
  let ns=crate::task::with_current_process(|p|p.ns_mnt).unwrap_or(1);
  match crate::vfs::unmount_filesystem(tp,flags,ns){Ok(())=>0,Err(e)=>errno::neg(e)}
}
fn sys_pivot_root(new_root:u64,put_old:u64)->i64{
  if !current_has_cap(CAP_SYS_ADMIN){return errno::neg(errno::EPERM)}
 let (out,n)=match resolve_path_ptr(new_root){Ok(v)=>v,Err(e)=>return e};
 let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 if !crate::vfs::is_dir(p){return errno::neg(errno::ENOTDIR)}
 let _=crate::task::with_current_process(|pr|{pr.set_root(p);});
 let _=put_old;
 0
}
fn sys_chroot(path:u64)->i64{
  if !current_has_cap(CAP_SYS_CHROOT){return errno::neg(errno::EPERM)}
  let (out,n)=match resolve_path_ptr(path){Ok(v)=>v,Err(e)=>return e};
 let p=match core::str::from_utf8(&out[..n]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 if !crate::vfs::is_dir(p){return errno::neg(errno::ENOTDIR)}
 let _=crate::task::with_current_process(|pr|{pr.set_root(p);});
 0
}
fn sys_sethostname(name:u64,len:u64)->i64{
  if !current_has_uts_cap(){return errno::neg(errno::EPERM)}
 if len>64{return errno::neg(errno::EINVAL)}
 let mut buf=[0u8;64];
 if let Err(e)=crate::usercopy::copy_from_user(&mut buf,name as usize){return errno::neg(e)}
 let ns=crate::task::with_current_process(|p|p.ns_uts).unwrap_or(1);
 crate::task::set_uts_hostname(ns,&buf[..len as usize]);
 0
}
fn sys_setdomainname(name:u64,len:u64)->i64{
  if !current_has_uts_cap(){return errno::neg(errno::EPERM)}
 let _=(name,len);
 0
}

fn sys_capget(header:u64,data:u64)->i64{
  if header==0{return errno::neg(errno::EFAULT)}
  const V1:u32=0x19980330;const V2:u32=0x20071026;const V3:u32=0x20080522;
  let mut hdr=[0u8;8];if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,header as usize){return errno::neg(e)}
  let version=u32::from_ne_bytes(hdr[..4].try_into().unwrap());let pid=i32::from_ne_bytes(hdr[4..8].try_into().unwrap());
  if !matches!(version,V1|V2|V3){let _=crate::usercopy::copy_to_user(header as usize,&V3.to_ne_bytes());return errno::neg(errno::EINVAL)}
  if pid!=0&&pid as u32!=crate::task::current_pid(){return errno::neg(errno::ESRCH)}
  if data!=0{
   let(effective,permitted,inheritable)=crate::task::with_current_process(|p|(p.cap_eff,p.cap_prm,p.cap_inh)).unwrap_or((0,0,0));let words=if version==V1{1}else{2};
   let mut buf=[0u8;24];
   for i in 0..words{let shift=i*32;let off=i*12;buf[off..off+4].copy_from_slice(&((effective>>shift)as u32).to_ne_bytes());buf[off+4..off+8].copy_from_slice(&((permitted>>shift)as u32).to_ne_bytes());buf[off+8..off+12].copy_from_slice(&((inheritable>>shift)as u32).to_ne_bytes());}
   if let Err(e)=crate::usercopy::copy_to_user(data as usize,&buf[..words*12]){return errno::neg(e)}
  }
  0
}
fn sys_capset(header:u64,data:u64)->i64{
  const V1:u32=0x19980330;const V2:u32=0x20071026;const V3:u32=0x20080522;
  if header==0||data==0{return errno::neg(errno::EFAULT)}
  let mut hdr=[0u8;8];if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,header as usize){return errno::neg(e)}
  let version=u32::from_ne_bytes(hdr[..4].try_into().unwrap());let pid=i32::from_ne_bytes(hdr[4..8].try_into().unwrap());
  if !matches!(version,V1|V2|V3){let _=crate::usercopy::copy_to_user(header as usize,&V3.to_ne_bytes());return errno::neg(errno::EINVAL)}
  if pid!=0&&pid as u32!=crate::task::current_pid(){return errno::neg(errno::EPERM)}
  let words=if version==V1{1}else{2};let mut raw=[0u8;24];if let Err(e)=crate::usercopy::copy_from_user(&mut raw[..words*12],data as usize){return errno::neg(e)}
  let mut effective=0u64;let mut permitted=0u64;let mut inheritable=0u64;
  for i in 0..words{let shift=i*32;let off=i*12;effective|=(u32::from_ne_bytes(raw[off..off+4].try_into().unwrap())as u64)<<shift;permitted|=(u32::from_ne_bytes(raw[off+4..off+8].try_into().unwrap())as u64)<<shift;inheritable|=(u32::from_ne_bytes(raw[off+8..off+12].try_into().unwrap())as u64)<<shift;}
  let r=crate::task::with_current_process(|p|{
   if effective&!permitted!=0||permitted&!p.cap_prm!=0||inheritable&!(p.cap_inh|p.cap_prm)!=0{return Err(errno::EPERM)}
   p.cap_eff=effective;p.cap_prm=permitted;p.cap_inh=inheritable;Ok(())
  });
  match r{Some(Ok(()))=>0,Some(Err(e))=>errno::neg(e),None=>errno::neg(errno::ESRCH)}
}

fn sys_io_uring_setup(entries:u32,params:u64)->i64{
  const MAX_ENTRIES:u32=64;const PARAMS_SIZE:usize=120;
  if params==0{return errno::neg(errno::EFAULT)}
  if entries==0||entries>MAX_ENTRIES{return errno::neg(errno::EINVAL)}
  let count=match entries.checked_next_power_of_two(){Some(v)if v<=MAX_ENTRIES=>v,_=>return errno::neg(errno::EINVAL)};
  let mut input=[0u8;PARAMS_SIZE];if let Err(e)=crate::usercopy::copy_from_user(&mut input,params as usize){return errno::neg(e)}
  let setup_flags=u32::from_ne_bytes(input[8..12].try_into().unwrap());
  let thread_cpu=u32::from_ne_bytes(input[12..16].try_into().unwrap());let thread_idle=u32::from_ne_bytes(input[16..20].try_into().unwrap());let wq_fd=u32::from_ne_bytes(input[24..28].try_into().unwrap());
  if setup_flags!=0||thread_cpu!=0||thread_idle!=0||wq_fd!=0||input[28..40].iter().any(|b|*b!=0){return errno::neg(errno::EOPNOTSUPP)}
  let id=match crate::fd::alloc_file(crate::fd::OpenKind::IoUring){Ok(d)=>d,Err(e)=>return errno::neg(e)};
  let mut frames=[0u64;3];
  for i in 0..frames.len(){match crate::memory::alloc_frame(){Some(frame)=>frames[i]=frame,None=>{for frame in frames.iter().copied().filter(|p|*p!=0){let _=crate::memory::free_frame(frame);}crate::fd::release(id);return errno::neg(errno::ENOMEM)}}}
  let sq=unsafe{crate::arch::x86_64::phys::Identity.bytes(frames[0],4096)};
  let cq=unsafe{crate::arch::x86_64::phys::Identity.bytes(frames[1],4096)};
  let sqes=unsafe{crate::arch::x86_64::phys::Identity.bytes(frames[2],4096)};
  sq.fill(0);cq.fill(0);sqes.fill(0);
  sq[8..12].copy_from_slice(&(count-1).to_ne_bytes());sq[12..16].copy_from_slice(&count.to_ne_bytes());
  for i in 0..count as usize{let off=24+i*4;sq[off..off+4].copy_from_slice(&(i as u32).to_ne_bytes());}
  cq[8..12].copy_from_slice(&(count-1).to_ne_bytes());cq[12..16].copy_from_slice(&count.to_ne_bytes());
  crate::fd::iouring_set(id,frames[0],frames[1],frames[2],count);
  let mut output=[0u8;PARAMS_SIZE];
  output[0..4].copy_from_slice(&count.to_ne_bytes());output[4..8].copy_from_slice(&count.to_ne_bytes());
  // SQ offsets: head, tail, mask, entries, flags, dropped, array.
  output[40..44].copy_from_slice(&0u32.to_ne_bytes());output[44..48].copy_from_slice(&4u32.to_ne_bytes());output[48..52].copy_from_slice(&8u32.to_ne_bytes());output[52..56].copy_from_slice(&12u32.to_ne_bytes());output[56..60].copy_from_slice(&16u32.to_ne_bytes());output[60..64].copy_from_slice(&20u32.to_ne_bytes());output[64..68].copy_from_slice(&24u32.to_ne_bytes());
  // CQ offsets: head, tail, mask, entries, overflow, CQEs.
  output[80..84].copy_from_slice(&0u32.to_ne_bytes());output[84..88].copy_from_slice(&4u32.to_ne_bytes());output[88..92].copy_from_slice(&8u32.to_ne_bytes());output[92..96].copy_from_slice(&12u32.to_ne_bytes());output[96..100].copy_from_slice(&16u32.to_ne_bytes());output[100..104].copy_from_slice(&20u32.to_ne_bytes());
  if let Err(e)=crate::usercopy::copy_to_user(params as usize,&output){crate::fd::iouring_clear(id);for frame in frames{let _=crate::memory::free_frame(frame);}crate::fd::release(id);return errno::neg(e)}
  match crate::task::with_current_process(|p|p.fds.install(id)){Some(Ok(fd))=>fd as i64,Some(Err(e))=>{crate::fd::iouring_clear(id);for frame in frames{let _=crate::memory::free_frame(frame);}crate::fd::release(id);errno::neg(e)},None=>{crate::fd::iouring_clear(id);for frame in frames{let _=crate::memory::free_frame(frame);}crate::fd::release(id);errno::neg(errno::ESRCH)}}
}
fn io_uring_rw(fd:i32,offset:u64,address:u64,len:usize,read:bool)->i32{
 if fd<0{return -(errno::EBADF as i32)}if len>65_536{return -(errno::EINVAL as i32)}if len>0&&address==0{return -(errno::EFAULT as i32)}
 let id=match crate::task::with_current_process(|p|p.fds.get(fd as usize)).flatten(){Some(id)=>id,None=>return -(errno::EBADF as i32)};
 let mut done=0usize;let mut buffer=[0u8;512];
 while done<len{
  let count=core::cmp::min(buffer.len(),len-done);let off=match offset.checked_add(done as u64){Some(v)=>v,None=>return if done==0{-(errno::EINVAL as i32)}else{done as i32}};
  let result=if read{crate::fd::read_at(id,off,&mut buffer[..count])}else{
   let pointer=match (address as usize).checked_add(done){Some(v)=>v,None=>return if done==0{-(errno::EFAULT as i32)}else{done as i32}};
   if let Err(e)=crate::usercopy::copy_from_user(&mut buffer[..count],pointer){return if done==0{-(e as i32)}else{done as i32}}
   crate::fd::write_at(id,off,&buffer[..count])
  };
  let n=match result{Ok(n)=>n,Err(e)=>return if done==0{-(e as i32)}else{done as i32}};if n>count{return if done==0{-(errno::EIO as i32)}else{done as i32}}
  if n==0{break}
  if read{let pointer=match (address as usize).checked_add(done){Some(v)=>v,None=>return if done==0{-(errno::EFAULT as i32)}else{done as i32}};if let Err(e)=crate::usercopy::copy_to_user(pointer,&buffer[..n]){return if done==0{-(e as i32)}else{done as i32}}}
  done+=n;
 }
 done as i32
}
fn sys_io_uring_enter(fd:usize,to_submit:u32,min_complete:u32,flags:u32,sig:u64,sigsetsize:u64)->i64{
  if flags!=0{return errno::neg(errno::EOPNOTSUPP)}if sig!=0||sigsetsize!=0{return errno::neg(errno::EINVAL)}if min_complete!=0{return errno::neg(errno::EOPNOTSUPP)}
  let id=match crate::task::with_current_process(|p|p.fds.get(fd)).flatten(){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
  if !matches!(crate::fd::kind(id),Some(crate::fd::OpenKind::IoUring)){return errno::neg(errno::EINVAL)}
  let entries=crate::fd::iouring_entries(id);if entries==0||entries>64||!entries.is_power_of_two(){return errno::neg(errno::EINVAL)}
  let sq_frame=crate::fd::iouring_sq_ring(id);let cq_frame=crate::fd::iouring_cq_ring(id);let sqes_frame=crate::fd::iouring_sqes(id);
  if sq_frame==0||cq_frame==0||sqes_frame==0{return errno::neg(errno::EINVAL)}
  let sq=unsafe{crate::arch::x86_64::phys::Identity.bytes(sq_frame,4096)};let cq=unsafe{crate::arch::x86_64::phys::Identity.bytes(cq_frame,4096)};let sqes=unsafe{crate::arch::x86_64::phys::Identity.bytes(sqes_frame,4096)};
  let mut sq_head=crate::fd::iouring_sq_head(id);let sq_tail=u32::from_ne_bytes(sq[4..8].try_into().unwrap());let pending=sq_tail.wrapping_sub(sq_head);
  if pending>entries{return errno::neg(errno::EINVAL)}
  let mut cq_tail=crate::fd::iouring_cq_tail(id);let cq_head=u32::from_ne_bytes(cq[..4].try_into().unwrap());let occupied=cq_tail.wrapping_sub(cq_head);
  if occupied>entries{return errno::neg(errno::EINVAL)}
  let space=entries-occupied;if space==0&&to_submit!=0{return errno::neg(errno::EAGAIN)}
  let count=to_submit.min(pending).min(space).min(16);let mask=entries-1;let mut processed=0u32;
  while processed<count{
   let array_off=24+((sq_head&mask)as usize)*4;let sqe_index=u32::from_ne_bytes(sq[array_off..array_off+4].try_into().unwrap());
   let(index_valid,sqe_index)=(sqe_index<entries,sqe_index as usize);
   let(mut user_data,mut result)=(0u64,0i32);
   if index_valid{
    let off=sqe_index*64;let sqe=&sqes[off..off+64];let opcode=sqe[0];let file_fd=i32::from_ne_bytes(sqe[4..8].try_into().unwrap());let file_off=u64::from_ne_bytes(sqe[8..16].try_into().unwrap());let address=u64::from_ne_bytes(sqe[16..24].try_into().unwrap());let len=u32::from_ne_bytes(sqe[24..28].try_into().unwrap())as usize;user_data=u64::from_ne_bytes(sqe[32..40].try_into().unwrap());
    result=match opcode{0=>0,22=>io_uring_rw(file_fd,file_off,address,len,true),23=>io_uring_rw(file_fd,file_off,address,len,false),_=>-(errno::ENOSYS as i32)};
   }else{result=-(errno::EINVAL as i32)}
   let cqe_off=20+((cq_tail&mask)as usize)*16;cq[cqe_off..cqe_off+8].copy_from_slice(&user_data.to_ne_bytes());cq[cqe_off+8..cqe_off+12].copy_from_slice(&result.to_ne_bytes());cq[cqe_off+12..cqe_off+16].copy_from_slice(&0u32.to_ne_bytes());
   sq_head=sq_head.wrapping_add(1);cq_tail=cq_tail.wrapping_add(1);processed+=1;
  }
  sq[..4].copy_from_slice(&sq_head.to_ne_bytes());cq[4..8].copy_from_slice(&cq_tail.to_ne_bytes());crate::fd::iouring_set_sq_head(id,sq_head);crate::fd::iouring_set_cq_tail(id,cq_tail);processed as i64
}
fn sys_io_uring_register(fd:usize,opcode:u32,arg:u64,nr_args:u32)->i64{
  let _=(opcode,arg,nr_args);
  let id=match crate::task::with_current_process(|p|p.fds.get(fd)).flatten(){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
  if !matches!(crate::fd::kind(id),Some(crate::fd::OpenKind::IoUring)){return errno::neg(errno::EINVAL)}
  errno::neg(errno::EOPNOTSUPP)
}

fn sys_setsockopt(fd:usize,_level:i32,_optname:i32,optval:u64,_optlen:u64)->i64{
 if netlink_fd(fd){return 0}
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 /* SO_PASSCRED (level SOL_SOCKET=1, optname 16) enables SCM_CREDENTIALS
    delivery on recvmsg for AF_UNIX sockets. Other options are accepted as
    no-ops (documented gap: no real socket options modeled). */
 if _level==1&&_optname==16&&crate::socket::inet_kind(sock).is_none(){
  let mut v=[0u8;4];
  if optval!=0{
   if crate::usercopy::copy_from_user(&mut v,optval as usize).is_err(){return errno::neg(errno::EFAULT)}
  }
  let on=i32::from_ne_bytes(v)!=0;
  return match crate::socket::set_passcred(sock,on){Ok(())=>0,Err(e)=>errno::neg(e)};
 }
 0
}
fn sys_getsockopt(fd:usize,_level:i32,_optname:i32,optval:u64,optlen:u64)->i64{
 if netlink_fd(fd){
  if optval!=0 && optlen!=0{let v=0i32;let _=crate::usercopy::copy_to_user(optval as usize,&v.to_ne_bytes());let _=crate::usercopy::copy_to_user(optlen as usize,&4u32.to_ne_bytes());}
  return 0
 }
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 /* SO_TYPE (level SOL_SOCKET=1, optname 3): SOCK_STREAM=1, SOCK_DGRAM=2.
    Python ssl and others gate on this; report the real socket kind.
    AF_INET sockets live in net.rs id ranges, AF_UNIX in the SOCKS table. */
 if _level==1&&_optname==3{
  if optval!=0&&optlen!=0{
   let v=match crate::socket::inet_kind(sock){
    Some(true)=>1i32,
    Some(false)=>2i32,
    None=>match crate::socket::kind_of(sock){Some(crate::socket::SockKind::Stream)=>1i32,Some(crate::socket::SockKind::Dgram)=>2i32,None=>0i32},
   };
   let _=crate::usercopy::copy_to_user(optval as usize,&v.to_ne_bytes());
   let _=crate::usercopy::copy_to_user(optlen as usize,&4u32.to_ne_bytes());
  }
  return 0
 }
 /* SO_SNDBUF=7 / SO_RCVBUF=8: Firefox IPC checks that SO_SNDBUF is > 0
    when it creates a socketpair channel; report the real stream capacity. */
 if _level==1&&(_optname==7||_optname==8){
  if optval!=0 && optlen!=0{
   let v=crate::socket::CAPACITY as i32;
   let _=crate::usercopy::copy_to_user(optval as usize,&v.to_ne_bytes());
   let _=crate::usercopy::copy_to_user(optlen as usize,&4u32.to_ne_bytes());
  }
  return 0
 }
 /* SO_PASSCRED (level SOL_SOCKET=1, optname 16) on AF_UNIX sockets. */
 if _level==1&&_optname==16&&crate::socket::inet_kind(sock).is_none(){
  if optval!=0 && optlen!=0{
   let v=match crate::socket::get_passcred(sock){Ok(on)=>if on{1i32}else{0i32},Err(_)=>0i32};
   let _=crate::usercopy::copy_to_user(optval as usize,&v.to_ne_bytes());
   let _=crate::usercopy::copy_to_user(optlen as usize,&4u32.to_ne_bytes());
  }
  return 0
 }
 /* SO_PEERCRED (level SOL_SOCKET=1, optname 17): struct ucred{pid,uid,gid}
    of the process that created the peer, captured at socket creation. */
 if _level==1&&_optname==17&&crate::socket::inet_kind(sock).is_none(){
  if optval!=0 {
   let (pid,uid,gid)=match crate::socket::creds_of(sock){Some(v)=>v,None=>return errno::neg(errno::ENOTSOCK)};
   let mut buf=[0u8;12];
   buf[0..4].copy_from_slice(&(pid as i32).to_ne_bytes());
   buf[4..8].copy_from_slice(&uid.to_ne_bytes());
   buf[8..12].copy_from_slice(&gid.to_ne_bytes());
   if crate::usercopy::copy_to_user(optval as usize,&buf).is_err(){return errno::neg(errno::EFAULT)}
   if optlen!=0{let l=12u32;let _=crate::usercopy::copy_to_user(optlen as usize,&l.to_ne_bytes());}
  }
  return 0
 }
 if optval!=0 && optlen!=0{
  let v=0i32;
  let _=crate::usercopy::copy_to_user(optval as usize,&v.to_ne_bytes());
  let _=crate::usercopy::copy_to_user(optlen as usize,&4u32.to_ne_bytes());
 }
 0
}
/* SCM_RIGHTS / SCM_CREDENTIALS over AF_UNIX (honest subset).
   - RIGHTS transfers open file *descriptions*: sender fd numbers resolve to
     global ids (incref'd at send); the receiver installs them as new fds.
     This is real passing, not fd-number copying.
   - CREDENTIALS carries kernel-verified pid/uid/gid (sender bytes ignored).
   - At most 8 descriptors per message (SCM_MAX_FD on Linux is 253; larger
     control messages are rejected with EINVAL and documented as a gap).
   - msghdr layout: control ptr @32, controllen @40, flags @48. */
const SOL_SOCKET_I32:i32=1;const SCM_RIGHTS_I32:i32=1;const SCM_CREDENTIALS_I32:i32=2;
const MSG_CTRUNC_I32:i32=0x20;const MSG_CMSG_CLOEXEC_I32:i32=0x40000000;
fn cmsg_align(n:usize)->usize{(n+7)&!7}
fn parse_send_anc(msg:u64)->Result<crate::socket::AncData,i64>{
 let mut hdr=[0u8;56];
 if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,msg as usize){return Err(e)}
 let ctl=u64::from_ne_bytes(hdr[32..40].try_into().unwrap());
 let mut ctl_len=u64::from_ne_bytes(hdr[40..48].try_into().unwrap()) as usize;
 if ctl==0||ctl_len==0{return Ok(crate::socket::AncData::empty())}
 /* Cap the kernel-side copy; 8 fds need only 48 bytes. */
 ctl_len=core::cmp::min(ctl_len,1024);
 let mut buf=[0u8;1024];
 if let Err(e)=crate::usercopy::copy_from_user(&mut buf[..ctl_len],ctl as usize){return Err(e)}
 let mut out=crate::socket::AncData::empty();
 let mut off=0usize;
 while ctl_len-off>=16{
  let clen=u64::from_ne_bytes(buf[off..off+8].try_into().unwrap()) as usize;
  if clen<16||clen>ctl_len-off{return Err(errno::EINVAL)}
  let level=i32::from_ne_bytes(buf[off+8..off+12].try_into().unwrap());
  let ctype=i32::from_ne_bytes(buf[off+12..off+16].try_into().unwrap());
  if level==SOL_SOCKET_I32{
   if ctype==SCM_RIGHTS_I32{
    let mut p=16usize;
    while p+4<=clen{
     if out.nfds>=crate::socket::ANC_FDS_MAX{
      for j in 0..out.nfds{crate::fd::release(out.fds[j]);}
      return Err(errno::EINVAL);
     }
     let fdnum=i32::from_ne_bytes(buf[off+p..off+p+4].try_into().unwrap());
     if fdnum<0{for j in 0..out.nfds{crate::fd::release(out.fds[j]);}return Err(errno::EBADF)}
     let id=match crate::task::with_current_process(|pr|pr.fds.get(fdnum as usize)){Some(Some(id))=>id,Some(None)=>{for j in 0..out.nfds{crate::fd::release(out.fds[j]);}return Err(errno::EBADF)},None=>{for j in 0..out.nfds{crate::fd::release(out.fds[j]);}return Err(errno::ESRCH)}};
     crate::fd::incref(id);
     out.fds[out.nfds]=id;out.nfds+=1;
     p+=4;
    }
   }else if ctype==SCM_CREDENTIALS_I32{
    /* Sender bytes (struct ucred) are ignored; the socket layer stamps the
       real pid/uid/gid. Presence alone requests credential delivery. */
    out.cred=true;
   }
   /* Unknown types are ignored (Linux does the same for most). */
  }
  off+=cmsg_align(clen);
  if off>=ctl_len{break}
 }
 Ok(out)
}
/* Installs received SCM_RIGHTS ids as new fds in the caller's table and
   describes them (+ credentials) in the msghdr control buffer (CMSG format).
   - cloexec (MSG_CMSG_CLOEXEC on recvmsg) marks received fds close-on-exec.
   - If the user control buffer is too small, only what fits is described;
     excess fds are closed (no leak) and MSG_CTRUNC is set on msg_flags.
   - anc_trunc (stream merge overflow, already released) also sets CTRUNC. */
fn recv_build_cmsg(msg:u64,anc:crate::socket::AncData,anc_trunc:bool,cloexec:bool)->Result<(),i64>{
 let mut hdr=[0u8;56];
 if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,msg as usize){crate::socket::anc_release(&anc);return Err(e)}
 let ctl=u64::from_ne_bytes(hdr[32..40].try_into().unwrap());
 let ctl_cap=u64::from_ne_bytes(hdr[40..48].try_into().unwrap()) as usize;
 /* Install first: new fd numbers for every received id. The AncData ids
    each carry one ref (sender-side incref, now owned by this function);
    install() consumes that ref into the table slot. On install failure the
    ref is released; already-installed fds are closed. */
 let mut newfds=[0i32;crate::socket::ANC_FDS_MAX];
 for i in 0..anc.nfds{
  let fd=crate::task::with_current_process(|pr|{
   let id=anc.fds[i];
   match pr.fds.install(id){Ok(f)=>{if cloexec{pr.fds.set_close_exec(f as usize,true);}Ok(f)}Err(e)=>Err(e)}
  });
  match fd{
   Some(Ok(f))=>{newfds[i]=f;},
   _=>{
    for j in 0..i{let _=crate::fd::close(newfds[j] as usize);}
    for j in i..anc.nfds{crate::fd::release(anc.fds[j]);}
    return Err(errno::EMFILE);
   },
  }
 }
 let mut off=0usize;
 let mut truncated=anc_trunc;
 /* SCM_RIGHTS cmsg. */
 if anc.nfds>0{
  let need=16+4*anc.nfds;
  if ctl!=0&&off+cmsg_align(need)<=ctl_cap{
   let mut cmsg=[0u8;16+4*crate::socket::ANC_FDS_MAX];
   cmsg[0..8].copy_from_slice(&(need as u64).to_ne_bytes());
   cmsg[8..12].copy_from_slice(&SOL_SOCKET_I32.to_ne_bytes());
   cmsg[12..16].copy_from_slice(&SCM_RIGHTS_I32.to_ne_bytes());
   for i in 0..anc.nfds{
    cmsg[16+4*i..16+4*i+4].copy_from_slice(&newfds[i].to_ne_bytes());
   }
   let total=cmsg_align(need);
   for b in cmsg.iter_mut().take(total).skip(need){*b=0;}
   if crate::usercopy::copy_to_user(ctl as usize+off,&cmsg[..total]).is_err(){
    for j in 0..anc.nfds{let _=crate::fd::close(newfds[j] as usize);}
    return Err(errno::EFAULT);
   }
   off+=total;
  }else{
   /* No room: close ALL received fds (Linux drops undescribed ones). */
   for j in 0..anc.nfds{let _=crate::fd::close(newfds[j] as usize);}
   truncated=true;
  }
 }
 /* SCM_CREDENTIALS cmsg (struct ucred: pid/i32, uid/u32, gid/u32 = 12 bytes). */
 if anc.cred{
  let need=16+12;
  if ctl!=0&&off+cmsg_align(need)<=ctl_cap{
   let mut cmsg=[0u8;32];
   cmsg[0..8].copy_from_slice(&(need as u64).to_ne_bytes());
   cmsg[8..12].copy_from_slice(&SOL_SOCKET_I32.to_ne_bytes());
   cmsg[12..16].copy_from_slice(&SCM_CREDENTIALS_I32.to_ne_bytes());
   cmsg[16..20].copy_from_slice(&(anc.cred_pid as i32).to_ne_bytes());
   cmsg[20..24].copy_from_slice(&anc.cred_uid.to_ne_bytes());
   cmsg[24..28].copy_from_slice(&anc.cred_gid.to_ne_bytes());
   let total=cmsg_align(need);
   if crate::usercopy::copy_to_user(ctl as usize+off,&cmsg[..total]).is_err(){return Err(errno::EFAULT)}
   off+=total;
  }else{
   truncated=true;
  }
 }
 /* Write back controllen + flags (OR in MSG_CTRUNC, keep other bits). */
 {
  let mut back=[0u8;16];
  if crate::usercopy::copy_from_user(&mut back,msg as usize+40).is_err(){return Err(errno::EFAULT)}
  let mut flags=u32::from_ne_bytes(back[8..12].try_into().unwrap());
  back[0..8].copy_from_slice(&(off as u64).to_ne_bytes());
  if truncated{flags|=MSG_CTRUNC_I32 as u32;}
  back[8..12].copy_from_slice(&flags.to_ne_bytes());
  if crate::usercopy::copy_to_user(msg as usize+40,&back).is_err(){return Err(errno::EFAULT)}
 }
 Ok(())
}
fn parse_msghdr_iov(msg:u64)->Result<(u64,u64,u64,usize,i32),i64>{
 // returns (msg_name, msg_namelen, iov_base, iov_count, flags)
 if msg==0{return Err(errno::EFAULT)}
 let mut hdr=[0u8;56];
 if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,msg as usize){return Err(e)}
 let name=u64::from_ne_bytes(hdr[0..8].try_into().unwrap());
 let namelen=u32::from_ne_bytes(hdr[8..12].try_into().unwrap()) as u64;
 let iov=u64::from_ne_bytes(hdr[16..24].try_into().unwrap());
 let iovlen=usize::from_ne_bytes(hdr[24..32].try_into().unwrap());
 let flags=i32::from_ne_bytes(hdr[48..52].try_into().unwrap()) as usize;
 Ok((name,namelen,iov,iovlen as usize,flags as i32))
}
fn sys_sendmsg(fd:usize,msg:u64,_flags:i32)->i64{
 let nonblock=fd_id(fd as u64).map(crate::fd::is_nonblock).unwrap_or(false)||(_flags as u64)&0x40!=0;
 if netlink_fd(fd){
  let oid=match fd_id(fd as u64){Some(v)=>v,None=>return errno::neg(errno::EBADF)};
  let (iov,iovlen)=match parse_msghdr_iov(msg){Ok(v)=>(v.2,v.3),Err(e)=>return errno::neg(e)};
  let mut total=0usize;
  for i in 0..iovlen.min(1024){
   let mut hdr=[0u8;16];
   if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,iov as usize + i*16){return errno::neg(e)}
   total = match total.checked_add(usize::from_ne_bytes(hdr[8..16].try_into().unwrap())){Some(v)=>v,None=>return errno::neg(errno::EINVAL)};
   if total>512{return errno::neg(errno::EMSGSIZE)}
  }
  let mut b=[0u8;512];let mut off=0usize;
  for i in 0..iovlen.min(1024){
   let mut hdr=[0u8;16];
   if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,iov as usize + i*16){return errno::neg(e)}
   let base=u64::from_ne_bytes(hdr[0..8].try_into().unwrap()) as usize;
   let l=usize::from_ne_bytes(hdr[8..16].try_into().unwrap());
   if l==0{continue}
   if let Err(e)=unsafe{crate::usercopy::copy_from_user(&mut b[off..off+l],base)}{return errno::neg(e)}
   off+=l;
  }
  return match crate::netlink::send(oid,&b[..off]){Ok(_)=>total as i64,Err(e)=>errno::neg(e)};
 }
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 let (name,namelen,iov,iovlen,_flags)=match parse_msghdr_iov(msg){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let mut total=0usize;
 for i in 0..iovlen.min(1024){
  let mut hdr=[0u8;16];
  if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,iov as usize + i*16){return errno::neg(e)}
  total = match total.checked_add(usize::from_ne_bytes(hdr[8..16].try_into().unwrap())){Some(v)=>v,None=>return errno::neg(errno::EINVAL)};
  if total>ATOMIC_WRITE_MAX{return errno::neg(errno::EMSGSIZE)}
 }
 let mut stack=[0u8;4096];
 let heap=if total>stack.len(){let p=crate::kheap::kzalloc(total);if p.is_null(){return errno::neg(errno::ENOMEM)}Some(p)}else{None};
 let buf=if let Some(p)=heap{unsafe{core::slice::from_raw_parts_mut(p,total)}}else{&mut stack[..total]};
 let mut off=0usize;
 for i in 0..iovlen.min(1024){
  let mut hdr=[0u8;16];
  if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,iov as usize + i*16){if let Some(p)=heap{crate::kheap::kfree(p);}return errno::neg(e)}
  let base=u64::from_ne_bytes(hdr[0..8].try_into().unwrap()) as usize;
  let len=usize::from_ne_bytes(hdr[8..16].try_into().unwrap());
  if len==0{continue}
  if let Err(e)=crate::usercopy::copy_from_user(&mut buf[off..off+len],base){if let Some(p)=heap{crate::kheap::kfree(p);}return errno::neg(e)}
  off+=len;
 }
 // unix (always via send_anc so SO_PASSCRED auto-attaches even for plain sends).
 // Anc is parsed once here; zero-byte data with no anc is a no-op like before.
 let anc=match parse_send_anc(msg){Ok(a)=>a,Err(e)=>{if let Some(p)=heap{crate::kheap::kfree(p);}return errno::neg(e)}};
 if total==0&&(anc.nfds==0&&!anc.cred){crate::socket::anc_release(&anc);if let Some(p)=heap{crate::kheap::kfree(p);}return 0}
 let result=if crate::socket::inet_kind(sock).is_some(){
  if anc.nfds>0||anc.cred{
   crate::socket::anc_release(&anc);errno::neg(errno::EINVAL)
  }else{
   crate::socket::anc_release(&anc);
   if let Some(tcp)=crate::socket::inet_kind(sock){
    if tcp{match crate::net::tcp_send(sock-crate::socket::INET_TCP_BASE,buf){Ok(n)=>n as i64,Err(e)=>errno::neg(e)}}
    else{
     let mut ip=0u32;let mut port=0u16;
     if name!=0 && namelen>=16{if let Ok((i,p))=sockaddr_in_of(name,namelen as u64){ip=i;port=p;}}
     match crate::net::udp_send(sock-crate::socket::INET_UDP_BASE,if name!=0{Some((ip,port))}else{None},buf){Ok(n)=>n as i64,Err(e)=>errno::neg(e)}
    }
   }else{0}
  }
 }else{
  match crate::socket::send_anc(sock,buf,nonblock,anc){Ok(n)=>n as i64,Err(e)=>errno::neg(e)}
 };
 if let Some(p)=heap{crate::kheap::kfree(p);}
 result
}
fn sys_recvmsg(fd:usize,msg:u64,flags:i32)->i64{
 let nonblock=fd_id(fd as u64).map(crate::fd::is_nonblock).unwrap_or(false)||(flags as u64)&0x40!=0;
 if netlink_fd(fd){
  let oid=match fd_id(fd as u64){Some(v)=>v,None=>return errno::neg(errno::EBADF)};
  let (name,namelen,iov,iovlen,_mf)=match parse_msghdr_iov(msg){Ok(v)=>v,Err(e)=>return errno::neg(e)};
  let mut cap=0usize;
  for i in 0..iovlen.min(1024){
   let mut hdr=[0u8;16];
   if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,iov as usize+i*16){return errno::neg(e)}
   cap=match cap.checked_add(usize::from_ne_bytes(hdr[8..16].try_into().unwrap())){Some(v)=>v,None=>return errno::neg(errno::EINVAL)};
  }
  if cap==0{return 0}
  let n=core::cmp::min(cap,512);let mut b=[0u8;512];
  let got=match crate::netlink::recv(oid,&mut b[..n],nonblock){Ok(g)=>g,Err(e)=>return errno::neg(e)};
  let mut off=0usize;
  for i in 0..iovlen.min(1024){
   let mut hdr=[0u8;16];
   if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,iov as usize+i*16){return errno::neg(e)}
   let base=u64::from_ne_bytes(hdr[0..8].try_into().unwrap()) as usize;
   let l=usize::from_ne_bytes(hdr[8..16].try_into().unwrap());
   if l==0{continue}
   let chunk=core::cmp::min(l,got.saturating_sub(off));
   if chunk>0{if let Err(e)=unsafe{crate::usercopy::copy_to_user(base,&b[off..off+chunk])}{return errno::neg(e)}off+=chunk;}
  }
  if name!=0{
   let mut sa=[0u8;12];sa[0..2].copy_from_slice(&16u16.to_ne_bytes());
   let want=core::cmp::min(namelen as usize,12);
   if want>0{let _=unsafe{crate::usercopy::copy_to_user(name as usize,&sa[..want])};}
   let _=unsafe{crate::usercopy::copy_to_user(msg as usize+8,&(12u32).to_ne_bytes())};
  }
  let _=unsafe{crate::usercopy::copy_to_user(msg as usize+40,&0u64.to_ne_bytes())};
  let _=unsafe{crate::usercopy::copy_to_user(msg as usize+48,&0i32.to_ne_bytes())};
  return got as i64;
 }
 let sock=match sock_fd(fd){Ok(s)=>s,Err(e)=>return errno::neg(e)};
 let (name,namelen,iov,iovlen,_msgflags)=match parse_msghdr_iov(msg){Ok(v)=>v,Err(e)=>return errno::neg(e)};
 let mut total_cap=0usize;
 for i in 0..iovlen.min(1024){
  let mut hdr=[0u8;16];
  if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,iov as usize + i*16){return errno::neg(e)}
  total_cap = match total_cap.checked_add(usize::from_ne_bytes(hdr[8..16].try_into().unwrap())){Some(v)=>v,None=>return errno::neg(errno::EINVAL)};
 }
 if total_cap==0{return 0}
 let n=total_cap.min(ATOMIC_WRITE_MAX);
 let mut stack=[0u8;4096];
 let heap=if n>stack.len(){let p=crate::kheap::kzalloc(n);if p.is_null(){return errno::neg(errno::ENOMEM)}Some(p)}else{None};
 let buf=if let Some(p)=heap{unsafe{core::slice::from_raw_parts_mut(p,n)}}else{&mut stack[..n]};
 macro_rules! fail {($e:expr)=>{{if let Some(p)=heap{crate::kheap::kfree(p);}return errno::neg($e);}}}
 let nb=fd_id(fd as u64).map(crate::fd::is_nonblock).unwrap_or(false)||(flags as u32)&0x40!=0;
 let mut src_ip=0u32;let mut src_port=0u16;let mut have_src=false;
 let got=if let Some(tcp)=crate::socket::inet_kind(sock){
  if tcp{
   let idx=sock-crate::socket::INET_TCP_BASE;
   if nb&&!crate::net::tcp_readable(idx){fail!(errno::EAGAIN)}
   let g=match crate::net::tcp_recv(idx,buf){Ok(g)=>g,Err(e)=>fail!(e)};
   if let Ok((ip,port))=crate::net::tcp_peername(idx){src_ip=ip;src_port=port;have_src=true;}
   g
  }else{
   let idx=sock-crate::socket::INET_UDP_BASE;
   if nb&&!crate::net::udp_readable(idx){fail!(errno::EAGAIN)}
   match crate::net::udp_recv(idx,buf){Ok((g,ip,port))=>{src_ip=ip;src_port=port;have_src=true;g},Err(e)=>fail!(e)}
  }
 }else{
   let (g,anc,anc_trunc)=match crate::socket::recv_anc(sock,buf,nonblock){Ok(v)=>v,Err(e)=>fail!(e)};
   if anc.nfds>0||anc.cred||anc_trunc{
    let r=recv_build_cmsg(msg,anc,anc_trunc,(flags as u32)&0x40000000!=0);
    if let Err(e)=r{fail!(e)}
   } else {
    let mut back=[0u8;16];
    if crate::usercopy::copy_from_user(&mut back,msg as usize+40).is_err(){crate::socket::anc_release(&anc);fail!(errno::EFAULT)}
    back[0..8].copy_from_slice(&0u64.to_ne_bytes());
    if crate::usercopy::copy_to_user(msg as usize+40,&back).is_err(){crate::socket::anc_release(&anc);fail!(errno::EFAULT)}
    crate::socket::anc_release(&anc);
   }
   g
 };
 // write iov
 let mut off=0usize;
 for i in 0..iovlen.min(1024){
  let mut hdr=[0u8;16];
  if let Err(e)=crate::usercopy::copy_from_user(&mut hdr,iov as usize + i*16){fail!(e)}
  let base=u64::from_ne_bytes(hdr[0..8].try_into().unwrap());
  let len=usize::from_ne_bytes(hdr[8..16].try_into().unwrap());
  if len==0{continue}
  let chunk=core::cmp::min(len,got.saturating_sub(off));
  if chunk>0{
   if let Err(e)=crate::usercopy::copy_to_user(base as usize,&buf[off..off+chunk]){fail!(e)}
   off+=chunk;
  }
 }
 if name!=0&&have_src&&crate::socket::inet_kind(sock).is_some(){
  let mut sa=[0u8;16];
  sa[0..2].copy_from_slice(&2u16.to_ne_bytes());
  sa[2..4].copy_from_slice(&src_port.to_be_bytes());
  sa[4..8].copy_from_slice(&src_ip.to_be_bytes());
  let want=core::cmp::min(namelen as usize,16);
  if want>0{if let Err(e)=crate::usercopy::copy_to_user(name as usize,&sa[..want]){fail!(e)}}
  let actual=16u32;
  if let Err(e)=crate::usercopy::copy_to_user(msg as usize+8,&actual.to_ne_bytes()){fail!(e)}
 }
 {let z=0i32;let _=crate::usercopy::copy_to_user(msg as usize+48,&z.to_ne_bytes());}
 if let Some(p)=heap{crate::kheap::kfree(p);}
 got as i64
}
fn sys_accept4(fd:usize,addr:u64,addrlen:u64,flags:i32)->i64{
 if flags & !0x80800 !=0{return errno::neg(errno::EINVAL)}
 accept_impl(fd,addr,addrlen,flags as u32)
}

static MEMFD_COUNTER:core::sync::atomic::AtomicU64=core::sync::atomic::AtomicU64::new(1);
fn sys_memfd_create(name:u64,flags:u64)->i64{
 let _=name;
 if flags&!3!=0{return errno::neg(errno::EINVAL)}
 let n=MEMFD_COUNTER.fetch_add(1,core::sync::atomic::Ordering::Relaxed);
 let mut path=[0u8;64];
 let prefix=b"/memfd:";
 path[..prefix.len()].copy_from_slice(prefix);
 // append number
 let mut off=prefix.len();
 let mut v=n; let mut tmp=[0u8;20]; let mut i=0;
 if v==0{tmp[0]=b'0';i=1}else{while v>0{tmp[i]=b'0'+(v%10)as u8;v/=10;i+=1}for j in 0..i/2{tmp.swap(j,i-1-j)}}
 path[off..off+i].copy_from_slice(&tmp[..i]); off+=i; path[off]=0;
 let p=match core::str::from_utf8(&path[..off]){Ok(v)=>v,Err(_)=>return errno::neg(errno::EINVAL)};
 let _=crate::vfs::create(p,0o666);
 match crate::fd::create_open(p,0o666){Ok(fd)=>{if flags&1!=0{let _=crate::task::with_current_process(|pr|pr.fds.set_close_exec(fd as usize,true));}fd as i64},Err(e)=>errno::neg(e)}
}

fn sys_sendmmsg(fd:usize,msgvec:u64,vlen:u32,flags:i32)->i64{
 let mut sent=0i64;
 for i in 0..vlen.min(16){
  let r=sys_sendmsg(fd,msgvec+i as u64*56,flags);
  if r<0{return if sent>0{sent}else{r}}
  sent+=1;
  let off=msgvec as usize+i as usize*56+52;
  let _=crate::usercopy::copy_to_user(off,&(r as u32).to_ne_bytes());
 }
 sent
}
fn sys_recvmmsg(fd:usize,msgvec:u64,vlen:u32,flags:i32,_timeout:u64)->i64{
 let mut recvd=0i64;
 for i in 0..vlen.min(16){
  let r=sys_recvmsg(fd,msgvec+i as u64*56,flags);
  if r<0{return if recvd>0{recvd}else{r}}
  if r==0{break}
  let off=msgvec as usize+i as usize*56+52;
  let _=crate::usercopy::copy_to_user(off,&(r as u32).to_ne_bytes());
  recvd+=1;
 }
 recvd
}

fn sys_pidfd_open(pid:u32,flags:u64)->i64{
 if flags!=0{return errno::neg(errno::EINVAL)}
 if !crate::task::sched_pids().iter().any(|&p|p==pid){return errno::neg(errno::ESRCH)}
 let id=match crate::fd::alloc_file(crate::fd::OpenKind::PidFd(pid)){Ok(d)=>d,Err(e)=>return errno::neg(e)};
 match crate::task::with_current_process(|p|p.fds.install(id)){Some(Ok(fd))=>fd as i64,Some(Err(e))=>{crate::fd::release(id);errno::neg(e)},None=>{crate::fd::release(id);errno::neg(errno::ESRCH)}}
}
fn sys_pidfd_send_signal(fd:usize,sig:i32,info:u64,flags:u64)->i64{
 if flags!=0{return errno::neg(errno::EINVAL)}
 let id=match crate::task::with_current_process(|p|p.fds.get(fd)).flatten(){Some(id)=>id,None=>return errno::neg(errno::EBADF)};
 let pid=match crate::fd::kind(id){Some(crate::fd::OpenKind::PidFd(p))=>p,_=>return errno::neg(errno::EBADF)};
 if sig==0{return 0}
 match crate::signal::send(pid,sig){Ok(())=>{
  /* A fatal signal aimed at the caller ends the caller before the syscall
     returns, exactly like Linux. A signal with a handler is delivered
     normally, so the check only applies to the default disposition. */
  let blocked=crate::task::with_current_process(|p|p.sigmask&crate::signal::bit(sig)!=0).unwrap_or(false);
  if pid==crate::task::current_pid()&&!blocked&&crate::signal::default_terminates(sig)&&crate::signal::action_get(sig).map(|a|a.handler==crate::signal::SIG_DFL).unwrap_or(true){crate::task::exit_signal(sig);}
  0
 } Err(e)=>errno::neg(e)}
}

#[repr(C)] #[derive(Clone,Copy)] struct SockFilter{code:u16,jt:u8,jf:u8,k:u32}
#[repr(C)] #[derive(Clone,Copy)] struct SeccompData{nr:i32,arch:u32,ip:u64,args:[u64;6]}

fn seccomp_load_abs(data:&SeccompData,off:usize,size:usize)->u32{
 // build a 64-byte view
 let mut buf=[0u8;64];
 unsafe{core::ptr::copy_nonoverlapping(data as *const SeccompData as *const u8,buf.as_mut_ptr(),64)}
 if off+size>64{return 0}
 let mut v=0u32;
 for i in 0..size{v |= (buf[off+i] as u32) << (i*8); }
 v
}
fn seccomp_eval(filter:*const SockFilter,len:usize,data:&SeccompData)->u32{
 if filter.is_null() || len==0 {return 0x80000000}
 let mut a=0u32;let mut x=0u32;let mut mem=[0u32;16];
 let mut pc=0usize;
 let mut steps=0usize;
 while pc < len && steps < 4096 {
  steps+=1;
  let insn=unsafe{filter.add(pc).read()};
  let class=insn.code & 0x07;
  match class {
   0 => { // LD
     let mode=insn.code & 0xe0;
     match mode {
      0x00 => { a=insn.k; }
      0x20 => { a=seccomp_load_abs(data,insn.k as usize,4); }
      0x40 => { a=seccomp_load_abs(data,(insn.k as usize).wrapping_add(x as usize),4); }
      0x60 => { let idx=(insn.k as usize)&15; a=mem[idx]; }
      0x80 => { a=64; } // LEN
      _ => { return 0x80000000; }
     }
     pc+=1;
   }
   1 => { // LDX
     let mode=insn.code & 0xe0;
     match mode {
      0x00 => { x=insn.k; }
      0x20 => { x=seccomp_load_abs(data,insn.k as usize,4); }
       0x40 => { x=seccomp_load_abs(data,(insn.k as usize).wrapping_add(x as usize),4); }
       0x60 => { let idx=(insn.k as usize)&15; x=mem[idx]; }
       0x80 => { x=64; }
       0xa0 => { // MSH: x = (data byte at k & 0xf)<<2
       let b=seccomp_load_abs(data,insn.k as usize,1) as u8;
       x=((b & 0x0f) as u32)<<2;
      }
      _ => { return 0x80000000; }
     }
     pc+=1;
   }
   2 => { // ST
     let idx=(insn.k as usize)&15; mem[idx]=a; pc+=1;
   }
   3 => { // STX
     let idx=(insn.k as usize)&15; mem[idx]=x; pc+=1;
   }
   4 => { // ALU
     let op=insn.code & 0xf0;
     let src=if insn.code & 0x08 !=0 {x}else{insn.k};
     match op {
      0x00 => a=a.wrapping_add(src),
      0x10 => a=a.wrapping_sub(src),
      0x20 => a=a.wrapping_mul(src),
      0x30 => a=if src==0{0}else{a/src},
      0x90 => a=if src==0{0}else{a%src},
      0x40 => a |= src,
      0x50 => a &= src,
       0x60 => a=if src>=32{0}else{a<<src},
       0x70 => a=if src>=32{0}else{a>>src},
      0x80 => a = (!a).wrapping_add(1), // NEG (two's complement)
      0xa0 => a ^= src,
      _ => { return 0x80000000; }
     }
     pc+=1;
   }
   5 => { // JMP
     let op=insn.code & 0xf0;
     let src=if insn.code & 0x08 !=0 {x}else{insn.k};
     match op {
       0x00 => { pc += insn.k as usize+1; }
      0x10 => { if a==src { pc += insn.jt as usize + 1 } else { pc += insn.jf as usize + 1 } }
      0x20 => { if a>src { pc += insn.jt as usize + 1 } else { pc += insn.jf as usize + 1 } }
      0x30 => { if a>=src { pc += insn.jt as usize + 1 } else { pc += insn.jf as usize + 1 } }
      0x40 => { if a & src !=0 { pc += insn.jt as usize + 1 } else { pc += insn.jf as usize + 1 } }
      _ => { return 0x80000000; }
     }
     if op==0x00 { continue; }
     // for conditional we already advanced pc
     continue;
    }
    6 => { // RET
      let v=if insn.code==0x16{a}else{insn.k};
     return v;
   }
   7 => { // MISC
      match insn.code {
       0x07=>{x=a;}
       0x87=>{a=x;}
       _=>{return 0x80000000;}
     }
     pc+=1;
   }
   _ => { return 0x80000000; }
  }
 }
 0x80000000
}

fn seccomp_validate(filter:*const SockFilter,len:usize)->bool{
 if filter.is_null() || len==0 || len>512 {return false}
 let last=unsafe{filter.add(len-1).read()};
 if last.code!=0x06&&last.code!=0x16{return false}
 for i in 0..len {
  let insn=unsafe{filter.add(i).read()};
  if insn.code&0xff00!=0{return false}
  let class=insn.code&0x07;
  match class {
   0=>match insn.code{0x00|0x20|0x40|0x80=>{},0x60 if insn.k<16=>{},_=>return false},
   1=>match insn.code{0x01|0x21|0x41|0x81=>{},0x61 if insn.k<16=>{},0xb1=>{},_=>return false},
   2|3=>if insn.code!=class||insn.k>=16{return false},
   4=>{let op=insn.code&0xf0;let src_x=insn.code&0x08!=0;if !matches!(op,0x00|0x10|0x20|0x30|0x40|0x50|0x60|0x70|0x80|0x90|0xa0)||op==0x80&&src_x{return false}},
   5 => {
      let op=insn.code & 0xf0;
      if op==0x00 {
        if insn.code!=0x05||i+(insn.k as usize)+1>=len{return false}
      } else {
        if !matches!(op,0x10|0x20|0x30|0x40){return false}
        let t=i + (insn.jt as usize) + 1;
        let f=i + (insn.jf as usize) + 1;
        if t>=len||f>=len{return false}
      }
   }
   6=>if insn.code!=0x06&&insn.code!=0x16{return false},
   7=>if insn.code!=0x07&&insn.code!=0x87{return false},
   _=>return false,
  }
 }
 true
}
