//! Starts the program of a game, with as little as possible: its two pipes, a few variables, its folders.
use std::{
    ffi::OsString,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

/// What to start.
pub struct Order {
    pub program: PathBuf,
    /// Folder of the game: the program starts there
    pub folder: PathBuf,
    /// What else it reads. It changes nothing: the plugin writes its files (common/src/files.rs)
    pub read: Vec<PathBuf>,
    /// What it may take of the memory, in bytes
    pub memory: u64,
    /// Variables more (tests)
    pub more: Vec<(&'static str, String)>,
}

/// The memory of a game. Measured on eleven of them: 138 MB at most, 40 for most.
pub const MEMORY: u64 = 256 << 20;

/// A program that runs.
pub struct Program {
    pub input: Option<Box<dyn Write + Send>>,
    pub output: Option<Box<dyn Read + Send>>,
    pub errors: Option<Box<dyn Read + Send>>,
    pub process: Process,
}

pub use system::Process;

/// The variables a game needs. The others may hold secrets.
fn variables(order: &Order) -> Vec<(OsString, OsString)> {
    const KEPT: &[&str] = &["HOME", "LANG", "PYPROCGAME_TRACE", "PYPROCGAME_SEED", "USERPROFILE", "LOCALAPPDATA", "TEMP", "TMP", "SystemRoot", "SystemDrive", "WINDIR"];
    let kept = KEPT.iter().filter_map(|k| Some((OsString::from(k), std::env::var_os(k)?)));
    kept.chain([("PYPROCGAME_MEMORY".into(), order.memory.to_string().into())]).chain(order.more.iter().map(|(k, v)| (k.into(), v.into()))).collect()
}

pub fn launch(order: &Order) -> io::Result<Program> {
    if !order.program.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} is missing: unpack the whole plugin again", order.program.display())));
    }
    system::launch(order, variables(order))
}

/// The program of the games, in the folder of the plugin.
pub fn program(plugin: &Path) -> PathBuf {
    plugin.join(if cfg!(windows) { "pyprocgame-game.exe" } else { "pyprocgame-game" })
}

/// For the thread that writes to a game. When a program is gone, writing in its pipe is an error, but also a signal that
/// ends the one who writes: VPX. Here only the error is left.
#[cfg(unix)]
pub fn survive_closed_pipes() {
    // SAFETY: a set of signals, for this thread only
    unsafe {
        let mut set = std::mem::zeroed::<libc::sigset_t>();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGPIPE);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
    }
}
#[cfg(windows)]
pub fn survive_closed_pipes() {}

#[cfg(unix)]
mod system {
    use super::{Order, Program};
    use std::{
        ffi::OsString,
        io,
        os::unix::fs::PermissionsExt,
        process::{Child, Command, Stdio},
    };

    /// The program closes the files of VPX it inherits, and locks itself (game/src/cage.rs).
    pub struct Process(Child);
    impl Process {
        pub fn kill(&mut self) {
            let _ = self.0.kill();
        }
        /// None while it runs, then its code, None when it was killed.
        pub fn ended(&mut self) -> Option<Option<i32>> {
            self.0.try_wait().map_or(Some(None), |s| s.map(|s| s.code()))
        }
        /// What it takes of the memory, in bytes.
        pub fn memory(&self) -> u64 {
            memory(self.0.id()).unwrap_or(0)
        }
    }

    #[cfg(target_os = "linux")]
    fn memory(id: u32) -> Option<u64> {
        let text = std::fs::read_to_string(format!("/proc/{id}/status")).ok()?;
        Some(text.lines().find_map(|l| l.strip_prefix("VmRSS:"))?.split_whitespace().next()?.parse::<u64>().ok()? * 1024)
    }
    #[cfg(target_os = "macos")]
    fn memory(id: u32) -> Option<u64> {
        /// rusage_info_v2 (sys/resource.h)
        #[repr(C)]
        #[derive(Default)]
        struct Usage {
            uuid: [u8; 16],
            /// ... this one is the footprint in memory
            values: [u64; 18],
        }
        unsafe extern "C" {
            fn proc_pid_rusage(id: i32, flavor: i32, to: *mut Usage) -> i32;
        }
        let mut u = Usage::default();
        // SAFETY: room for the version 2 of this structure
        (unsafe { proc_pid_rusage(id as i32, 2, &mut u) } == 0).then_some(u.values[7])
    }

    pub fn launch(order: &Order, variables: Vec<(OsString, OsString)>) -> io::Result<Program> {
        // Some programs unpack a ZIP without this right
        let rights = std::fs::metadata(&order.program)?.permissions();
        if rights.mode() & 0o100 == 0 {
            let _ = std::fs::set_permissions(&order.program, PermissionsExt::from_mode(rights.mode() | 0o755));
        }
        let mut child = Command::new(&order.program).env_clear().envs(variables).current_dir(&order.folder).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        // See survive_closed_pipes: macOS warns the whole program and not only the thread that writes
        #[cfg(target_os = "macos")]
        if let Some(input) = &child.stdin {
            // SAFETY: a file of ours
            unsafe { libc::fcntl(std::os::fd::AsRawFd::as_raw_fd(input), libc::F_SETNOSIGPIPE, 1) };
        }
        Ok(Program {
            input: child.stdin.take().map(|p| Box::new(p) as _),
            output: child.stdout.take().map(|p| Box::new(p) as _),
            errors: child.stderr.take().map(|p| Box::new(p) as _),
            process: Process(child),
        })
    }
}
#[cfg(windows)]
#[path = "launch_windows.rs"]
mod system;
