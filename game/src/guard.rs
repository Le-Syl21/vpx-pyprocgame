//! What the Python of a game may do, watched from inside: every file it opens, every program it would like to run.
//!
//! The system already refuses all of that (cage.rs). This is a second lock, for the systems too old to have the first
//! one, and the one that explains: the game gets an ordinary error, and the log of VPX says what was refused.
//! Python calls the audit hooks before it acts, and gives no way to remove one that was added from here.
use crate::{Level, log};
use common::wire::Start;
use pyo3::{exceptions::PyPermissionError, ffi, prelude::*, types::PyTuple};
use std::{
    collections::HashSet,
    ffi::{CStr, c_char, c_int, c_void},
    path::{Path, PathBuf},
    sync::{
        LazyLock, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

/// The folders a game may use.
#[derive(Debug, Default, PartialEq)]
pub struct Folders {
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
    /// Native modules are only loaded from there
    pub plugin: PathBuf,
    /// Folders to write where the plugin keeps the Python of the game, once converted
    pub python: Vec<PathBuf>,
}

/// Where the fonts of the computer are: the HD games look for theirs by name.
fn fonts() -> Vec<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    let own: &[&str] = if cfg!(target_os = "macos") { &["Library/Fonts"] } else if cfg!(windows) { &[] } else { &[".fonts", ".local/share/fonts"] };
    let mut all: Vec<PathBuf> = own.iter().filter_map(|f| Some(home.as_ref()?.join(f))).collect();
    all.extend(["/System/Library/Fonts", "/Library/Fonts", "/usr/share/fonts", "/usr/local/share/fonts"].map(PathBuf::from));
    all.extend(std::env::var_os("WINDIR").map(|w| PathBuf::from(w).join("Fonts")));
    all
}

/// The path as the system sees it, without links. What does not exist yet is in a folder that does.
fn real(path: &Path) -> PathBuf {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let mut rest = vec![];
    let mut at = path.as_path();
    loop {
        if let Ok(found) = at.canonicalize() {
            return rest.iter().rev().fold(found, |p: PathBuf, r| p.join(r));
        }
        let (Some(parent), Some(name)) = (at.parent(), at.file_name()) else { return path };
        rest.push(name.to_owned());
        at = parent;
    }
}

impl Folders {
    pub fn of(start: &Start) -> Self {
        let write: Vec<PathBuf> = [Some(&start.folder), start.cache.as_ref(), start.python3.as_ref()].into_iter().flatten().map(|p| real(p)).collect();
        let mut read = write.clone();
        read.push(real(&start.plugin));
        // A game that is a Python package is imported from the folder above
        if start.folder.join("__init__.py").is_file() {
            read.extend(start.folder.parent().map(real));
        }
        read.extend(fonts().iter().filter(|p| p.is_dir()).map(|p| real(p)));
        Self { read, write, plugin: real(&start.plugin), python: [&start.cache, &start.python3].into_iter().flatten().map(|p| real(p)).collect() }
    }
    pub fn may_read(&self, path: &Path) -> bool {
        let path = real(path);
        self.read.iter().any(|f| path.starts_with(f))
    }
    pub fn may_write(&self, path: &Path) -> bool {
        let path = real(path);
        self.write.iter().any(|f| path.starts_with(f))
    }
    /// What a file of the game may be.
    fn may_make(&self, path: &Path) -> bool {
        // The converted modules: `name.py`, or a number followed by the one of this program
        let is_python = || path.extension().is_some_and(|e| e == "py" || e.to_string_lossy().bytes().all(|b| b.is_ascii_digit()));
        is_data(path) || (is_python() && self.python.iter().any(|f| real(path).starts_with(f)))
    }
}

static FOLDERS: OnceLock<Folders> = OnceLock::new();

/// Gives the folders of the game. Nothing is watched without them (tests of the converter).
pub fn allow(start: &Start) {
    let _ = FOLDERS.set(Folders::of(start));
}

/// For what reads files outside Python: the sounds and the fonts.
pub fn may_read(path: &Path) -> bool {
    FOLDERS.get().is_none_or(|f| !path.exists() || f.may_read(path) || refuse("read", &path.display().to_string()))
}

/// Writes it in the log, once. Always false.
fn refuse(what: &str, which: &str) -> bool {
    static SAID: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);
    let which: String = which.chars().take(300).collect();
    let text = format!("Refused: the game wanted to {what} {which}");
    let mut said = SAID.lock().unwrap();
    if said.len() < 100 && said.insert(text.clone()) {
        log(Level::Warning, &text);
    }
    false
}

/// What is refused whatever its arguments: the beginning of the name of the event, and what it does.
const NEVER: &[(&str, &str)] = &[
    ("subprocess.", "run the program"),
    ("os.system", "run the command"),
    ("os.exec", "run the program"),
    ("os.posix_spawn", "run the program"),
    ("os.spawn", "run the program"),
    ("os.startfile", "open"),
    ("os.fork", "start another program"),
    ("pty.spawn", "run the program"),
    // Not all of _winapi: `shutil.copy` is made with it
    ("_winapi.CreateProcess", "run the program"),
    ("_winapi.OpenProcess", "enter the program"),
    ("_winapi.TerminateProcess", "stop the program"),
    ("_winapi.CreateNamedPipe", "talk to another program"),
    ("_winapi.CreateJunction", "make a link"),
    ("msvcrt.open_osfhandle", "take an open file"),
    ("os.kill", "stop the program"),
    ("signal.pthread_kill", "stop a program"),
    ("socket.", "use the network"),
    ("urllib.Request", "use the network"),
    ("webbrowser.open", "open the web page"),
    ("ctypes.", "call the system"),
    ("winreg.", "use the registry"),
    ("sys.remote_exec", "enter the program"),
    ("os.setxattr", "mark a file"),
    ("os.chown", "give a file"),
    ("sqlite3.enable_load_extension", "load a native module"),
    ("sqlite3.load_extension", "load a native module"),
];
/// Events that carry the paths of files that change: how many.
const CHANGES: &[(&str, usize)] = &[("os.remove", 1), ("os.mkdir", 1), ("os.rmdir", 1), ("os.rename", 2), ("os.link", 2), ("os.symlink", 2), ("os.truncate", 1), ("os.chmod", 1), ("os.utime", 1), ("os.chflags", 1)];

/// What a game writes: its settings, its scores, its counts, its log. Seen in eleven games: a few kilobytes of YAML with
/// their copies, two small databases, texts. Anything else is refused, even in its own folder: nobody will ever find
/// there a program, a script or a page that a game has left to be clicked.
const DATA: &[&str] = &["yaml", "yml", "json", "cfg", "ini", "conf", "xml", "csv", "txt", "log", "db", "sqlite", "sqlite3", "dat", "bin", "nv", "nvram", "pickle", "pkl", "bak", "old", "new", "tmp", "dmd"];
fn is_data(path: &Path) -> bool {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_lowercase()) else { return false };
    // Windows forgets the points and the spaces at the end of a name, and hides in a file what follows a `:`
    if name.ends_with(['.', ' ']) || name.contains(':') {
        return false;
    }
    name.rsplit_once('.').is_none_or(|(_, end)| DATA.contains(&end))
}

/// New files in one game. The largest ones keep a few hundred pictures.
const MAX_FILES: u32 = 20_000;

/// A path given to Python: text, bytes or an object that has a path. None for the number of an open file.
fn path(arg: &Bound<'_, PyAny>) -> Option<PathBuf> {
    if let Ok(p) = arg.extract::<PathBuf>() {
        return Some(p);
    }
    let bytes = arg.extract::<Vec<u8>>().ok().filter(|b| !b.is_empty())?;
    Some(PathBuf::from(String::from_utf8_lossy(&bytes).into_owned()))
}

/// What to refuse, and to say.
fn judge(folders: &Folders, event: &str, args: &Bound<'_, PyTuple>) -> Option<(&'static str, String)> {
    let arg = |n: usize| args.get_item(n).ok();
    let shown = |n: usize| arg(n).and_then(|a| a.str().ok()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    match event {
        "open" => {
            let path = path(&arg(0)?)?;
            // The flags of the system, or the mode of Python
            let mode = arg(1).and_then(|m| m.extract::<String>().ok()).unwrap_or_default();
            let flags = arg(2).and_then(|f| f.extract::<i64>().ok()).unwrap_or(0);
            const WRITE: i64 = if cfg!(target_os = "macos") { 0x1 | 0x2 | 0x8 | 0x200 | 0x400 } else if cfg!(windows) { 0x1 | 0x2 | 0x8 | 0x100 | 0x200 } else { 0o1 | 0o2 | 0o100 | 0o1000 | 0o2000 };
            if flags & WRITE != 0 || mode.contains(['w', 'a', 'x', '+']) {
                // A disk has a limited number of files too, even empty
                static MADE: AtomicU32 = AtomicU32::new(0);
                if !path.exists() && MADE.fetch_add(1, Ordering::Relaxed) >= MAX_FILES {
                    return Some(("make so many", "files".into()));
                }
                return (!folders.may_write(&path) || !folders.may_make(&path)).then(|| ("write", path.display().to_string()));
            }
            // What does not exist gives the error the game expects
            (path.exists() && !folders.may_read(&path)).then(|| ("read", path.display().to_string()))
        }
        // It opens its files itself, without the functions of Python
        "sqlite3.connect" => {
            let name = shown(0);
            let path = path(&arg(0)?)?;
            (name != ":memory:" && !(folders.may_write(&path) && is_data(&path))).then_some(("write", name))
        }
        "os.listdir" | "os.scandir" | "os.chdir" => {
            let path = path(&arg(0)?)?;
            (path.exists() && !folders.may_read(&path)).then(|| ("look in", path.display().to_string()))
        }
        "import" => {
            let native = arg(1).filter(|p| !p.is_none()).and_then(|p| path(&p)).filter(|p| p.extension().is_some_and(|e| ["so", "pyd", "dylib", "dll"].iter().any(|x| e.eq_ignore_ascii_case(x))));
            match native {
                Some(p) if !real(&p).starts_with(&folders.plugin) => Some(("load the native module", p.display().to_string())),
                _ => (shown(0) == "_ctypes").then(|| ("call the system", String::new())),
            }
        }
        _ => {
            if let Some((_, n)) = CHANGES.iter().find(|(e, _)| *e == event) {
                let mut paths = (0..*n).filter_map(|i| path(&arg(i)?));
                return paths.find(|p| !folders.may_write(p) || (*n == 2 && !folders.may_make(p))).map(|p| ("change", p.display().to_string()));
            }
            // A socket that is only a number is made by `import asyncio`...: none can be created anyway
            NEVER.iter().find(|(e, _)| event.starts_with(e)).map(|(_, what)| (*what, shown(0)))
        }
    }
}

static WATCHING: AtomicBool = AtomicBool::new(false);

unsafe extern "C" fn hook(event: *const c_char, args: *mut ffi::PyObject, _: *mut c_void) -> c_int {
    let Some(folders) = FOLDERS.get().filter(|_| WATCHING.load(Ordering::Acquire)) else { return 0 };
    // SAFETY: a string of Python
    let Ok(event) = unsafe { CStr::from_ptr(event) }.to_str() else { return 0 };
    let known = matches!(event, "open" | "import" | "os.listdir" | "os.scandir" | "os.chdir" | "sqlite3.connect") || CHANGES.iter().any(|(e, _)| *e == event) || NEVER.iter().any(|(e, _)| event.starts_with(e));
    if !known {
        return 0;
    }
    // SAFETY: Python calls its hooks attached to the interpreter, with a tuple
    let py = unsafe { Python::assume_attached() };
    let args = unsafe { Bound::from_borrowed_ptr(py, args) };
    let Ok(args) = args.cast_into::<PyTuple>() else { return 0 };
    match judge(folders, event, &args) {
        None => 0,
        Some((what, which)) => {
            refuse(what, &which);
            PyPermissionError::new_err((13, format!("the plugin does not let a game {what}"), which)).restore(py);
            -1
        }
    }
}

/// Missing in pyo3.
type Hook = unsafe extern "C" fn(*const c_char, *mut ffi::PyObject, *mut c_void) -> c_int;
#[cfg_attr(windows, link(name = "python315", kind = "raw-dylib"))]
unsafe extern "C" {
    fn PySys_AddAuditHook(hook: Hook, data: *mut c_void) -> c_int;
}

/// Adds the hook, before Python starts.
pub fn watch() {
    // SAFETY: allowed before the start of the interpreter
    unsafe { PySys_AddAuditHook(hook, std::ptr::null_mut()) };
}
/// Python is ready: from now on it runs the game.
pub fn lock() {
    // Tests: is the system enough? Only the plugin gives variables to this program
    WATCHING.store(std::env::var_os("PYPROCGAME_WITHOUT_GUARD").is_none(), Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_writes_data_only() {
        for p in ["config/game_data.yaml", "game_data.yaml.bak", "var/audits_store.db", "SCORES.TXT", "highscores", "switch-record-1.txt"] {
            assert!(is_data(Path::new(p)), "{p}");
        }
        for p in ["a.exe", "b.DLL", "c.vbs", "d.exe.", "e.bat ", "f.txt:hidden", "g.txt.lnk", "h.html", "game.py", "i.sh", ".desktop"] {
            assert!(!is_data(Path::new(p)), "{p}");
        }
    }

    #[test]
    fn a_game_has_its_own_folder_only() {
        let base = real(&std::env::temp_dir()).join(format!("guard-{}", std::process::id()));
        let (game, plugin, other) = (base.join("table/pyprocgame"), base.join("plugin"), base.join("private"));
        for d in [&game, &plugin, &other] {
            std::fs::create_dir_all(d).unwrap();
        }
        let f = Folders::of(&Start { folder: game.clone(), plugin: plugin.clone(), ..Start::default() });
        assert!(f.may_write(&game.join("new/scores.yaml")) && f.may_read(&game.join("a.wav")));
        assert!(f.may_read(&plugin.join("python/x.py")) && !f.may_write(&plugin.join("python/x.py")));
        assert!(!f.may_read(&other.join("key")) && !f.may_write(&other.join("key")));
        assert!(!f.may_write(&game.join("../../private/key")), "a path that goes up");
        assert!(!f.may_write(&base.join("table/pyprocgame-2/x")), "a name that begins the same way");
        assert!(!f.may_read(&base.join("table/My table.vpx")));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&other, game.join("link")).unwrap();
            assert!(!f.may_write(&game.join("link/key")), "a link to another folder");
        }
        std::fs::write(game.join("__init__.py"), "").unwrap();
        let f = Folders::of(&Start { folder: game, plugin, ..Start::default() });
        assert!(f.may_read(&base.join("table/x")) && !f.may_write(&base.join("table/x")), "a game that is a package");
        std::fs::remove_dir_all(base).unwrap();
    }
}
