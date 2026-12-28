//! This program gives up its rights before the game starts, and cannot take them back: the system itself then refuses
//! what a game has no reason to do. It reads its folders and those of the system, writes nowhere, and has neither the
//! network, nor other programs, nor what the other programs of the user hold. The files of the game are written by the
//! plugin, that is asked through the pipe (common/src/files.rs).
//!
//! Linux: Landlock (5.13) and seccomp. macOS: the sandbox of the system. Windows: the plugin starts this program in an
//! AppContainer (src/launch_windows.rs).
use crate::guard::Folders;

/// What the system refuses to the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cage {
    /// Everything above
    Closed,
    /// Not all of it: the system is too old
    Partial,
    /// Nothing: only the lock inside Python (guard.rs) is there
    Open,
}

impl Cage {
    pub fn text(self) -> &'static str {
        match self {
            Self::Closed => "The game is isolated: it reads its own folder only, writes through the plugin, and has no network",
            Self::Partial => "The game is partly isolated: this system is too old to do more. Play only the games you trust",
            Self::Open => "The game is NOT isolated by this system, only by the plugin. Play only the games you trust",
        }
    }
}

/// Locks this process. Before any thread is started: under Linux, those that already run would stay free.
pub fn enter(folders: &Folders) -> Cage {
    // Before the lock, that refuses to change them
    #[cfg(unix)]
    limit();
    if std::env::var_os("PYPROCGAME_WITHOUT_CAGE").is_some() {
        return Cage::Open; // Tests: what does the lock of Python do alone?
    }
    system::enter(folders).unwrap_or_else(|e| {
        crate::log(crate::Level::Warning, &format!("Isolation: {e}"));
        Cage::Open
    })
}

/// The table comes first: a game leaves it the processor, and takes no more memory than a game needs. The plugin gives
/// the number, and watches it too (src/game.rs). It writes no file at all, even where the system has no better lock.
#[cfg(unix)]
fn limit() {
    const FILE: i32 = 1;
    const DATA: i32 = 2;
    const CORE: i32 = 4;
    const TOO_LONG: i32 = 25;
    unsafe extern "C" {
        fn setpriority(which: i32, who: u32, priority: i32) -> i32;
        fn setrlimit(resource: i32, limit: *const [u64; 2]) -> i32;
        fn signal(number: i32, action: usize) -> usize;
    }
    // Not for the simulated table, that writes its files itself
    let Some(memory) = std::env::var("PYPROCGAME_MEMORY").ok().and_then(|v| v.parse::<u64>().ok()) else { return };
    // SAFETY: plain numbers; 1 is "ignore this signal": writing too long a file is then an ordinary error
    unsafe {
        setpriority(0, 0, 10);
        signal(TOO_LONG, 1);
        for (what, most) in [(CORE, 0), (FILE, 0), (DATA, memory)] {
            // macOS refuses the last one: the plugin watches
            if !(what == DATA && cfg!(target_os = "macos")) && setrlimit(what, &[most, most]) != 0 {
                crate::log(crate::Level::Warning, &format!("Limit {what}: {}", std::io::Error::last_os_error()));
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::{Cage, Folders};
    use landlock::{ABI, Access, AccessFs, AccessNet, BitFlags, CompatLevel, Compatible, PathBeneath, PathFd, Ruleset, RulesetAttr, RulesetCreated, RulesetCreatedAttr, RulesetStatus, Scope};
    use seccompiler::{BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter, SeccompRule};
    use std::{collections::BTreeMap, path::Path};

    type Error = Box<dyn std::error::Error>;

    /// The libraries, the time zone, the random numbers: what a program needs to run.
    const SYSTEM: [&str; 13] = ["/usr", "/lib", "/lib64", "/bin", "/nix/store", "/gnu/store", "/etc/ld.so.cache", "/etc/localtime", "/etc/fonts", "/dev/urandom", "/dev/random", "/dev/null", "/dev/zero"];

    /// One processor out of two, and two at least: whatever the game does, the others are for the table.
    fn half_of_the_processors() {
        // SAFETY: a set of bits, filled then given back by the system for this process
        unsafe {
            let (mut all, mut half) = (std::mem::zeroed::<libc::cpu_set_t>(), std::mem::zeroed::<libc::cpu_set_t>());
            if libc::sched_getaffinity(0, size_of::<libc::cpu_set_t>(), &mut all) != 0 {
                return;
            }
            let ours: Vec<usize> = (0..libc::CPU_SETSIZE as usize).filter(|n| libc::CPU_ISSET(*n, &all)).collect();
            if ours.len() > 2 {
                ours.iter().step_by(2).for_each(|n| libc::CPU_SET(*n, &mut half));
                libc::sched_setaffinity(0, size_of::<libc::cpu_set_t>(), &half);
            }
        }
    }

    pub fn enter(folders: &Folders) -> Result<Cage, Error> {
        half_of_the_processors();
        let files = lock_files(folders);
        lock_calls()?;
        match files? {
            RulesetStatus::FullyEnforced => Ok(Cage::Closed),
            RulesetStatus::PartiallyEnforced => Ok(Cage::Partial),
            RulesetStatus::NotEnforced => Ok(Cage::Open),
        }
    }

    fn allow(rules: RulesetCreated, path: &Path, access: BitFlags<AccessFs>) -> Result<RulesetCreated, Error> {
        let Ok(fd) = PathFd::new(path) else { return Ok(rules) }; // Not on this computer
        let access = if path.is_dir() { access } else { access & AccessFs::from_file(ABI::V6) };
        Ok(rules.add_rule(PathBeneath::new(fd, access))?)
    }

    fn lock_files(folders: &Folders) -> Result<RulesetStatus, Error> {
        const NEWEST: ABI = ABI::V6;
        // Running a program is a right of its own: nobody has it
        let read = AccessFs::ReadFile | AccessFs::ReadDir;
        // What protects the files must be there; the network and the signals came later, and seccomp refuses them too
        let rules = Ruleset::default().set_compatibility(CompatLevel::HardRequirement).handle_access(AccessFs::from_all(ABI::V1))?;
        let mut rules = rules.set_compatibility(CompatLevel::BestEffort).handle_access(AccessFs::from_all(NEWEST))?.handle_access(AccessNet::from_all(NEWEST))?.scope(Scope::from_all(NEWEST))?.create()?.set_compatibility(CompatLevel::BestEffort);
        for p in SYSTEM {
            rules = allow(rules, Path::new(p), read)?;
        }
        for p in &folders.read {
            rules = allow(rules, p, read)?;
        }
        rules = allow(rules, Path::new("/dev/null"), read | AccessFs::WriteFile)?;
        let status = rules.restrict_self()?;
        // The rights that this kernel does not know are about devices, the network and signals: seccomp has them
        Ok(if status.ruleset == RulesetStatus::NotEnforced { RulesetStatus::NotEnforced } else { RulesetStatus::FullyEnforced })
    }

    /// Too recent for the libc crate; the same number everywhere.
    const SYS_FCHMODAT2: i64 = 452;

    /// The calls that no game needs: other programs, the network, the inside of other programs, the kernel.
    fn lock_calls() -> Result<(), Error> {
        let mut never = vec![
            libc::SYS_execve, libc::SYS_execveat, libc::SYS_socket, libc::SYS_socketpair, libc::SYS_connect, libc::SYS_bind, libc::SYS_listen, libc::SYS_sendto, libc::SYS_sendmsg, libc::SYS_ptrace, libc::SYS_process_vm_readv,
            libc::SYS_process_vm_writev, libc::SYS_kill, libc::SYS_tkill, libc::SYS_rt_sigqueueinfo, libc::SYS_rt_tgsigqueueinfo, libc::SYS_pidfd_open, libc::SYS_pidfd_send_signal, libc::SYS_pidfd_getfd, libc::SYS_mount, libc::SYS_umount2, libc::SYS_pivot_root,
            libc::SYS_chroot, libc::SYS_unshare, libc::SYS_setns, libc::SYS_bpf, libc::SYS_perf_event_open, libc::SYS_userfaultfd, libc::SYS_keyctl, libc::SYS_add_key, libc::SYS_request_key, libc::SYS_io_uring_setup, libc::SYS_io_uring_enter, libc::SYS_io_uring_register,
            libc::SYS_open_by_handle_at, libc::SYS_name_to_handle_at, libc::SYS_init_module, libc::SYS_finit_module, libc::SYS_delete_module, libc::SYS_kexec_load, libc::SYS_reboot, libc::SYS_swapon, libc::SYS_swapoff, libc::SYS_acct, libc::SYS_quotactl, libc::SYS_personality,
            libc::SYS_mq_open, libc::SYS_shmget, libc::SYS_msgget, libc::SYS_semget, libc::SYS_mknodat, libc::SYS_setxattr, libc::SYS_lsetxattr, libc::SYS_fsetxattr, libc::SYS_memfd_secret, libc::SYS_process_madvise, libc::SYS_kcmp, libc::SYS_syslog, libc::SYS_sched_setaffinity, libc::SYS_sched_setscheduler, libc::SYS_sched_setattr,
            libc::SYS_prlimit64,
        ];
        // Landlock says nothing of the rights, the owner and the dates of a file, wherever it is. Some libraries change
        // them after a copy: they are told that it is done
        let mut ignored = vec![libc::SYS_fchmodat, libc::SYS_fchownat, libc::SYS_utimensat, SYS_FCHMODAT2];
        never.push(libc::SYS_truncate); // Landlock had it later. The one that takes an open file is enough
        #[cfg(target_arch = "x86_64")]
        ignored.extend([libc::SYS_chmod, libc::SYS_chown, libc::SYS_lchown, libc::SYS_utime, libc::SYS_utimes, libc::SYS_futimesat]);
        #[cfg(target_arch = "x86_64")]
        never.extend([libc::SYS_fork, libc::SYS_vfork, libc::SYS_mknod, libc::SYS_kexec_file_load, libc::SYS_iopl, libc::SYS_ioperm, libc::SYS_modify_ldt]);
        // A thread is made by the same call as a program: only the first is allowed
        let is_not_a_thread = SeccompCondition::new(0, SeccompCmpArgLen::Qword, SeccompCmpOp::MaskedEq(libc::CLONE_THREAD as u64), 0)?;
        let mut rules: BTreeMap<i64, Vec<SeccompRule>> = never.into_iter().map(|n| (n, vec![])).collect();
        rules.insert(libc::SYS_clone, vec![SeccompRule::new(vec![is_not_a_thread])?]);
        apply(rules, libc::EPERM)?;
        apply(ignored.into_iter().map(|n| (n, vec![])).collect(), 0)?;
        no_other_numbers()?;
        // This one hides its arguments: the C library then uses the call above
        apply(BTreeMap::from([(libc::SYS_clone3, vec![])]), libc::ENOSYS)
    }

    /// The same calls have other numbers for the programs called x32, that some kernels still accept: they would go
    /// around the list above.
    #[cfg(target_arch = "x86_64")]
    fn no_other_numbers() -> Result<(), Error> {
        use seccompiler::sock_filter;
        const LOAD: u16 = 0x20;
        const AT_LEAST: u16 = 0x35;
        const RETURN: u16 = 0x06;
        const X32: u32 = 0x4000_0000;
        let filter = [
            sock_filter { code: LOAD, jt: 0, jf: 0, k: 0 }, // The number of the call
            sock_filter { code: AT_LEAST, jt: 0, jf: 1, k: X32 },
            sock_filter { code: RETURN, jt: 0, jf: 0, k: 0x0005_0000 | libc::ENOSYS as u32 },
            sock_filter { code: RETURN, jt: 0, jf: 0, k: 0x7fff_0000 }, // Allowed
        ];
        Ok(seccompiler::apply_filter(&filter)?)
    }
    #[cfg(not(target_arch = "x86_64"))]
    fn no_other_numbers() -> Result<(), Error> {
        Ok(())
    }

    fn apply(rules: BTreeMap<i64, Vec<SeccompRule>>, error: i32) -> Result<(), Error> {
        let program: BpfProgram = SeccompFilter::new(rules, SeccompAction::Allow, SeccompAction::Errno(error as u32), std::env::consts::ARCH.try_into()?)?.try_into()?;
        Ok(seccompiler::apply_filter(&program)?)
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::{Cage, Folders};
    use std::{
        ffi::{CStr, CString, c_char, c_int},
        path::Path,
    };

    unsafe extern "C" {
        /// Said to be deprecated since 2016, and used by every browser: there is nothing else for a program without a bundle
        fn sandbox_init(profile: *const c_char, flags: u64, error: *mut *mut c_char) -> c_int;
        fn sandbox_free_error(error: *mut c_char);
    }

    fn paths(all: &[std::path::PathBuf]) -> String {
        let quoted = |p: &Path| p.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
        all.iter().map(|p| format!(" (subpath \"{}\")", quoted(p))).collect()
    }

    pub fn enter(folders: &Folders) -> Result<Cage, Box<dyn std::error::Error>> {
        let profile = format!(
            "(version 1)\n(deny default)\n\
             (allow file-read-metadata)\n\
             (allow file-read* (literal \"/\") (subpath \"/System\") (subpath \"/usr/lib\") (subpath \"/usr/share\") (subpath \"/private/var/db/timezone\") (subpath \"/private/etc/localtime\") (literal \"/dev/urandom\") (literal \"/dev/random\") (literal \"/dev/null\") (literal \"/dev/zero\"){})\n\
             {}\
             (allow file-write-data (literal \"/dev/null\"))\n\
             (allow file-map-executable (subpath \"/System\") (subpath \"/usr/lib\"){})\n\
             (allow sysctl-read)\n(allow process-info* (target self))\n(allow signal (target self))\n",
            paths(&folders.read),
            // Without a folder, this rule would allow everything
            if folders.write.is_empty() { String::new() } else { format!("(allow file-write*{})\n", paths(&folders.write)) },
            paths(std::slice::from_ref(&folders.plugin)),
        );
        let profile = CString::new(profile)?;
        let mut error = std::ptr::null_mut();
        // SAFETY: a text, and a place for the error, freed below
        unsafe {
            if sandbox_init(profile.as_ptr(), 0, &mut error) == 0 {
                return Ok(Cage::Closed);
            }
            let text = if error.is_null() { String::new() } else { CStr::from_ptr(error).to_string_lossy().into_owned() };
            if !error.is_null() {
                sandbox_free_error(error);
            }
            Err(format!("the sandbox of macOS did not start: {text}").into())
        }
    }
}

#[cfg(windows)]
mod system {
    use super::{Cage, Folders};
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
        fn GetTokenInformation(token: *mut c_void, class: i32, to: *mut c_void, size: u32, needed: *mut u32) -> i32;
    }

    /// The plugin did the work when it started this program: what does Windows say of it?
    pub fn enter(_: &Folders) -> Result<Cage, Box<dyn std::error::Error>> {
        const TOKEN_QUERY: u32 = 8;
        const TOKEN_IS_APP_CONTAINER: i32 = 29;
        let (mut token, mut inside, mut size) = (std::ptr::null_mut(), 0u32, 0);
        // SAFETY: the token of this process, and a number to fill
        let known = unsafe {
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) != 0 && {
                let ok = GetTokenInformation(token, TOKEN_IS_APP_CONTAINER, (&raw mut inside).cast(), 4, &mut size) != 0;
                CloseHandle(token);
                ok
            }
        };
        Ok(if known && inside != 0 { Cage::Closed } else { Cage::Open })
    }
}
