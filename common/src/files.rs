//! The files a game writes. The game itself cannot: the system gives it its folder to read only. It asks, and the
//! plugin opens the file, writes what comes through the pipe, or says no. What is allowed is decided here, in the
//! plugin, where the game has no hand.
use crate::{Level, log};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

/// What a game asks. It waits for the answer before it asks anything else.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Open { path: String, how: How },
    Write { file: u32, at: u64, bytes: Vec<u8> },
    Cut { file: u32, size: u64 },
    Close { file: u32 },
    Remove { path: String },
    MakeFolder { path: String },
    RemoveFolder { path: String },
    Rename { from: String, to: String },
    /// The Python 3 version of the game is written, and the game is about to start: nobody writes a module there any more
    Converted,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Empty, made when it is not there
    New = 0,
    /// As it is, made when it is not there
    Keep = 1,
    /// Must be there
    Old = 2,
    /// Must not be there
    First = 3,
}

/// The number of the file that was opened, 0 for the rest; or why not.
pub type Answer = Result<u32, Refusal>;

/// The errors a game may get, with the number that the three systems share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal(pub u8);
impl Refusal {
    pub const NOT_ALLOWED: Self = Self(13);
    pub const FULL: Self = Self(28);
    const MISSING: Self = Self(2);
    const FAILED: Self = Self(5);
    const THERE: Self = Self(17);
    const NOT_A_FOLDER: Self = Self(20);
    const A_FOLDER: Self = Self(21);
}
impl From<io::Error> for Refusal {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            ErrorKind::NotFound => Self::MISSING,
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => Self::NOT_ALLOWED,
            ErrorKind::AlreadyExists | ErrorKind::DirectoryNotEmpty => Self::THERE,
            ErrorKind::NotADirectory => Self::NOT_A_FOLDER,
            ErrorKind::IsADirectory => Self::A_FOLDER,
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Self::FULL,
            _ => Self::FAILED,
        }
    }
}

/// What a game writes: its settings, its scores, its counts, its log. Seen in eleven games: a few kilobytes of YAML with
/// their copies, two small databases, texts. Anything else is refused: nobody will ever find in the folder of a game a
/// program, a script or a page that it has left to be clicked.
const DATA: &[&str] = &["yaml", "yml", "json", "cfg", "ini", "conf", "xml", "csv", "txt", "log", "db", "sqlite", "sqlite3", "dat", "bin", "nv", "nvram", "pickle", "pkl", "bak", "old", "new", "tmp", "dmd"];

/// A folder where the plugin writes for the game, and what.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    /// The game: its data
    Data,
    /// Its modules once converted: names of 32 letters and digits, that only this program reads
    Converted,
    /// Its Python 3 version, for who wants to change it
    Python,
}
impl Holds {
    fn allows(self, name: &str, deep: bool) -> bool {
        let end = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
        match self {
            Self::Data => end.is_none_or(|e| DATA.contains(&&*e)) && !name.eq_ignore_ascii_case("desktop.ini"),
            Self::Converted => !deep && name.len() == 32 && name.bytes().all(|b| b.is_ascii_hexdigit()),
            Self::Python => end.is_some_and(|e| e == "py"),
        }
    }
}

/// A name that means the same thing on every system. Windows forgets the points and the spaces at the end, hides in a
/// file what follows a `:`, has names that are devices, and folders that are not what they seem (`x.{...}`).
fn is_plain(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let device = matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || (stem.chars().count() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    !device && !name.ends_with(['.', ' ']) && !name.chars().any(|c| c.is_control() || r#"<>:"/\|?*{}"#.contains(c))
}

/// The path without links, whose end may not exist yet. None when something on the way is a link that leads nowhere.
fn real(path: &Path) -> Option<PathBuf> {
    let (mut rest, mut at) = (vec![], path);
    loop {
        if let Ok(found) = at.canonicalize() {
            return Some(rest.iter().rev().fold(found, |p: PathBuf, r| p.join(r)));
        }
        if at.symlink_metadata().is_ok() {
            return None;
        }
        rest.push(at.file_name()?);
        at = at.parent()?;
    }
}

/// What a game may add to its data in one evening, whatever it asks.
const MOST: i64 = 256 << 20;
/// How fast: as much as a log, after a first piece. The games seen write 8 kB.
const PER_MINUTE: f64 = (1 << 20) as f64;
const AT_ONCE: f64 = (4 << 20) as f64;
/// New files and folders of data: the games seen make two.
const MOST_FILES: i64 = 100;
/// The converted modules come from this program and not from the game: 4 MB and 181 files for the largest one.
const MOST_CONVERTED: i64 = 64 << 20;
const MOST_MODULES: i64 = 1_000;
const MOST_OPEN: usize = 64;

/// What was added in the folders of a kind since the start: what is replaced or deleted does not count any more.
#[derive(Default)]
struct Added {
    bytes: i64,
    files: i64,
}

/// Writes the files of one game.
pub struct Keeper {
    folders: Vec<(PathBuf, Holds)>,
    open: HashMap<u32, (File, PathBuf, Holds)>,
    last: u32,
    data: Added,
    converted: Added,
    /// What the game may write now without waiting, in bytes, and since when
    left: f64,
    since: Instant,
    slow: bool,
    said: HashSet<String>,
}
impl Keeper {
    pub fn new(folders: impl IntoIterator<Item = (PathBuf, Holds)>) -> Self {
        let folders = folders.into_iter().filter_map(|(p, h)| Some((p.canonicalize().ok()?, h))).collect();
        Self { folders, open: HashMap::new(), last: 0, data: Added::default(), converted: Added::default(), left: AT_ONCE, since: Instant::now(), slow: false, said: HashSet::new() }
    }

    /// How long the game must wait for its answer: it writes no faster than a log. The caller waits, and not the plugin.
    pub fn delay(&mut self) -> Duration {
        self.left = (self.left + self.since.elapsed().as_secs_f64() * PER_MINUTE / 60.0).min(AT_ONCE);
        self.since = Instant::now();
        if self.left >= 0.0 {
            return Duration::ZERO;
        }
        if !std::mem::replace(&mut self.slow, true) {
            log(Level::Warning, "The game writes too much: from now on 1 MB per minute");
        }
        Duration::from_secs_f64(-self.left * 60.0 / PER_MINUTE)
    }

    fn added(&mut self, holds: Holds) -> &mut Added {
        if holds == Holds::Data { &mut self.data } else { &mut self.converted }
    }
    /// Is there room for so many bytes and files more?
    fn room(&mut self, holds: Holds, bytes: i64, files: i64) -> Result<(), Refusal> {
        let (most_bytes, most_files) = if holds == Holds::Data { (MOST, MOST_FILES) } else { (MOST_CONVERTED, MOST_MODULES) };
        let a = self.added(holds);
        if (bytes > 0 && a.bytes.saturating_add(bytes) > most_bytes) || (files > 0 && a.files + files > most_files) { Err(Refusal::FULL) } else { Ok(()) }
    }

    /// Does what the game asks, if it may.
    pub fn answer(&mut self, ask: &Ask) -> Answer {
        let answer = self.act(ask);
        if let Err(why @ (Refusal::NOT_ALLOWED | Refusal::FULL)) = answer {
            let (what, path) = match ask {
                Ask::Open { path, .. } => ("write", path.clone()),
                Ask::Write { file, .. } | Ask::Cut { file, .. } | Ask::Close { file } => ("write", self.open.get(file).map(|f| f.1.display().to_string()).unwrap_or_default()),
                Ask::Remove { path } | Ask::RemoveFolder { path } => ("delete", path.clone()),
                Ask::MakeFolder { path } => ("make the folder", path.clone()),
                Ask::Rename { from, to } => ("rename", format!("{from} to {to}")),
                Ask::Converted => ("close", String::new()),
            };
            let path: String = path.chars().filter(|c| !c.is_control()).take(300).collect();
            let why = if why == Refusal::FULL { ": it has written too much" } else { "" };
            let text = format!("Refused: the game wanted to {what} {path}{why}");
            if self.said.len() < 100 && self.said.insert(text.clone()) {
                log(Level::Warning, &text);
            }
        }
        answer
    }

    fn act(&mut self, ask: &Ask) -> Answer {
        match ask {
            Ask::Open { path, how } => self.open(path, *how),
            Ask::Write { file, at, bytes } => {
                let (f, _, holds) = self.open.get(file).ok_or(Refusal::FAILED)?;
                let holds = *holds;
                let end = at.checked_add(bytes.len() as u64).filter(|e| *e <= i64::MAX as u64).ok_or(Refusal::FULL)?;
                let more = (end as i64 - f.metadata()?.len() as i64).max(0);
                self.room(holds, more, 0)?;
                let mut f = &self.open[file].0;
                f.seek(SeekFrom::Start(*at))?;
                f.write_all(bytes)?;
                self.added(holds).bytes += more;
                if holds == Holds::Data {
                    self.left -= (bytes.len() as i64).max(more) as f64;
                }
                Ok(0)
            }
            Ask::Cut { file, size } => {
                let (f, _, holds) = self.open.get(file).ok_or(Refusal::FAILED)?;
                let holds = *holds;
                let more = i64::try_from(*size).map_err(|_| Refusal::FULL)? - f.metadata()?.len() as i64;
                self.room(holds, more, 0)?;
                self.open[file].0.set_len(*size)?;
                self.added(holds).bytes += more;
                if holds == Holds::Data {
                    self.left -= more.max(0) as f64;
                }
                Ok(0)
            }
            Ask::Close { file } => self.open.remove(file).map(|_| 0).ok_or(Refusal::FAILED),
            Ask::Remove { path } => {
                let (path, holds) = self.file(path)?;
                let size = fs::symlink_metadata(&path)?.len() as i64;
                fs::remove_file(path)?;
                let a = self.added(holds);
                (a.bytes, a.files) = (a.bytes - size, a.files - 1);
                Ok(0)
            }
            Ask::MakeFolder { path } => {
                let (path, holds) = self.inside(path)?;
                self.room(holds, 0, 1)?;
                fs::create_dir(path)?;
                self.added(holds).files += 1;
                Ok(0)
            }
            Ask::RemoveFolder { path } => {
                let (path, holds) = self.inside(path)?;
                fs::remove_dir(path)?; // Only an empty one
                self.added(holds).files -= 1;
                Ok(0)
            }
            Ask::Rename { from, to } => {
                let ((from, holds), (to, same)) = (self.file(from)?, self.file(to)?);
                if holds != same {
                    return Err(Refusal::NOT_ALLOWED);
                }
                fs::symlink_metadata(&from)?;
                let lost = if from == to { None } else { fs::symlink_metadata(&to).ok() };
                fs::rename(from, to)?;
                if let Some(lost) = lost {
                    let a = self.added(holds);
                    (a.bytes, a.files) = (a.bytes - lost.len() as i64, a.files - 1);
                }
                Ok(0)
            }
            Ask::Converted => {
                self.folders.retain(|(_, h)| *h != Holds::Python);
                self.open.retain(|_, f| f.2 != Holds::Python);
                Ok(0)
            }
        }
    }

    fn open(&mut self, path: &str, how: How) -> Answer {
        let (path, holds) = self.file(path)?;
        let old = fs::symlink_metadata(&path).ok().map(|m| m.len() as i64);
        if self.open.len() >= MOST_OPEN {
            return Err(Refusal::FAILED);
        }
        if old.is_none() && how != How::Old {
            self.room(holds, 0, 1)?;
        }
        let mut options = OpenOptions::new();
        options.write(true);
        match how {
            How::New => options.create(true).truncate(true),
            How::Keep => options.create(true).truncate(false),
            How::Old => &mut options,
            How::First => options.create_new(true),
        };
        let file = options.open(&path)?;
        match old {
            None => self.added(holds).files += 1,
            Some(size) if how == How::New => self.added(holds).bytes -= size,
            Some(_) => {}
        }
        self.last = self.last.wrapping_add(1).max(1);
        self.open.insert(self.last, (file, path, holds));
        Ok(self.last)
    }

    /// The path of a file that the game may write: an ordinary one, or none yet, with a name that is allowed.
    fn file(&self, path: &str) -> Result<(PathBuf, Holds), Refusal> {
        let (path, holds) = self.inside(path)?;
        let deep = path.parent().is_none_or(|p| self.folders.iter().all(|(f, _)| f != p));
        if !path.file_name().and_then(|n| n.to_str()).is_some_and(|n| holds.allows(n, deep)) {
            return Err(Refusal::NOT_ALLOWED);
        }
        match fs::symlink_metadata(&path) {
            Ok(m) if m.is_dir() => Err(Refusal::A_FOLDER),
            Ok(m) if !m.is_file() => Err(Refusal::NOT_ALLOWED),
            _ => Ok((path, holds)),
        }
    }

    /// The real path of something in one of the folders of the game, below it, with plain names all the way.
    fn inside(&self, path: &str) -> Result<(PathBuf, Holds), Refusal> {
        let path = Path::new(path);
        if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
            return Err(Refusal::NOT_ALLOWED);
        }
        let path = real(path).ok_or(Refusal::NOT_ALLOWED)?;
        let (rest, holds) = self.folders.iter().find_map(|(f, h)| Some((path.strip_prefix(f).ok()?, *h))).ok_or(Refusal::NOT_ALLOWED)?;
        let plain = rest.components().all(|c| matches!(c, Component::Normal(n) if n.to_str().is_some_and(is_plain)));
        if rest.as_os_str().is_empty() || !plain { Err(Refusal::NOT_ALLOWED) } else { Ok((path, holds)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Place(PathBuf);
    impl Place {
        fn new(name: &str) -> Self {
            let base = std::env::temp_dir().join(format!("keeper-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            for d in ["game", "cache", "python3", "private"] {
                fs::create_dir_all(base.join(d)).unwrap();
            }
            Self(base)
        }
        fn keeper(&self) -> Keeper {
            Keeper::new([(self.0.join("game"), Holds::Data), (self.0.join("cache"), Holds::Converted), (self.0.join("python3"), Holds::Python)])
        }
        /// A path, written as this system does.
        fn at(&self, path: &str) -> String {
            path.split('/').fold(self.0.clone(), |p, c| p.join(c)).to_str().unwrap().to_owned()
        }
    }
    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn write(k: &mut Keeper, path: String, how: How, at: u64, bytes: &[u8]) -> Answer {
        let file = k.answer(&Ask::Open { path, how })?;
        let done = k.answer(&Ask::Write { file, at, bytes: bytes.to_vec() });
        k.answer(&Ask::Close { file })?;
        done
    }
    const NO: Answer = Err(Refusal::NOT_ALLOWED);

    #[test]
    fn a_game_saves_its_data() {
        let p = Place::new("saves");
        let mut k = p.keeper();
        assert_eq!(k.answer(&Ask::MakeFolder { path: p.at("game/config") }), Ok(0));
        assert_eq!(k.answer(&Ask::MakeFolder { path: p.at("game/config") }), Err(Refusal::THERE));
        assert_eq!(write(&mut k, p.at("game/config/scores.yaml"), How::New, 0, b"one"), Ok(0));
        assert_eq!(write(&mut k, p.at("game/config/scores.yaml"), How::Keep, 3, b" two"), Ok(0));
        assert_eq!(k.answer(&Ask::Rename { from: p.at("game/config/scores.yaml"), to: p.at("game/config/scores.yaml.bak") }), Ok(0));
        assert_eq!(fs::read(p.at("game/config/scores.yaml.bak")).unwrap(), b"one two");
        assert_eq!(write(&mut k, p.at("game/config/scores.yaml"), How::Old, 0, b"x"), Err(Refusal::MISSING));
        assert_eq!(write(&mut k, p.at("game/no/scores.yaml"), How::New, 0, b"x"), Err(Refusal::MISSING));
        assert_eq!(k.answer(&Ask::RemoveFolder { path: p.at("game/config") }), Err(Refusal::THERE));
        assert_eq!(k.answer(&Ask::Remove { path: p.at("game/config/scores.yaml.bak") }), Ok(0));
        assert_eq!(k.answer(&Ask::RemoveFolder { path: p.at("game/config") }), Ok(0));
        assert_eq!((k.data.bytes, k.data.files), (0, 0));
        for name in ["game_data.yaml.bak", "audits_store.db", "SCORES.TXT", "highscores", "switch-record-1.txt"] {
            assert_eq!(write(&mut k, p.at(&format!("game/{name}")), How::New, 0, b"x"), Ok(0), "{name}");
        }
        assert_eq!(write(&mut k, p.at("cache/0123456789abcdef0123456789abcdef"), How::New, 0, b"x"), Ok(0));
        // The Python 3 version, before the game starts, and never after
        let open = k.answer(&Ask::Open { path: p.at("python3/open.py"), how: How::New }).unwrap();
        assert_eq!(write(&mut k, p.at("python3/game.py"), How::New, 0, b"x"), Ok(0));
        assert_eq!(k.answer(&Ask::Converted), Ok(0));
        assert_eq!(write(&mut k, p.at("python3/game.py"), How::New, 0, b"bad"), NO);
        assert_eq!(k.answer(&Ask::Write { file: open, at: 0, bytes: b"bad".to_vec() }), Err(Refusal::FAILED));
        assert_eq!(fs::read(p.at("python3/game.py")).unwrap(), b"x");
        assert_eq!(write(&mut k, p.at("game/highscores"), How::New, 0, b"y"), Ok(0));
        assert_eq!(k.delay(), Duration::ZERO);
    }

    #[test]
    fn nothing_else_and_nowhere_else() {
        let p = Place::new("else");
        let mut k = p.keeper();
        fs::write(p.at("game/game.py"), "rules").unwrap();
        fs::write(p.at("game/scores.yaml"), "scores").unwrap();
        fs::write(p.at("private/secret.txt"), "secret").unwrap();
        let bad = ["game.py", "a.exe", "b.DLL", "c.vbs", "d.exe.", "e.bat ", "f.txt:hidden", "g.txt.lnk", "h.html", "i.sh", ".desktop", "desktop.ini", "NUL.txt", "com1", "j.txt\n", "k{1}.txt"];
        for path in bad.iter().map(|n| p.at(&format!("game/{n}"))) {
            assert_eq!(write(&mut k, path.clone(), How::New, 0, b"x"), NO, "{path:?}");
            assert_eq!(k.answer(&Ask::Rename { from: p.at("game/scores.yaml"), to: path.clone() }), NO, "{path:?}");
            assert_eq!(k.answer(&Ask::Remove { path }), NO);
        }
        let elsewhere = ["private/new.txt", "private/secret.txt", "game/../private/secret.txt", "game-2.txt", "game", "cache/scores.yaml", "cache/x/0123456789abcdef0123456789abcdef", "python3/a.txt"];
        for path in elsewhere.iter().map(|n| p.at(n)).chain(["scores.yaml".into(), String::new(), "/etc/x.txt".into(), r"C:\x.txt".into(), r"\\server\x.txt".into()]) {
            assert!(write(&mut k, path.clone(), How::New, 0, b"x").is_err(), "{path:?}");
            assert!(k.answer(&Ask::Rename { from: p.at("game/scores.yaml"), to: path.clone() }).is_err(), "{path:?}");
        }
        assert_eq!(k.answer(&Ask::MakeFolder { path: p.at("private/x") }), NO);
        assert_eq!(k.answer(&Ask::RemoveFolder { path: p.at("private") }), NO);
        assert_eq!(k.answer(&Ask::Rename { from: p.at("private/secret.txt"), to: p.at("game/taken.txt") }), NO);
        assert_eq!(k.answer(&Ask::Write { file: 9, at: 0, bytes: vec![1] }), Err(Refusal::FAILED), "a file that is not open");
        assert_eq!((&*fs::read(p.at("game/game.py")).unwrap(), &*fs::read(p.at("private/secret.txt")).unwrap()), (&b"rules"[..], &b"secret"[..]));
        assert_eq!(fs::read_dir(p.at("game")).unwrap().count(), 2);
        assert_eq!(fs::read_dir(p.at("private")).unwrap().count(), 1);
    }

    /// An archive may hold links.
    #[cfg(unix)]
    #[test]
    fn a_link_leads_nowhere() {
        use std::os::unix::fs::symlink;
        let p = Place::new("links");
        fs::write(p.at("private/secret.txt"), "secret").unwrap();
        symlink(p.at("private/secret.txt"), p.at("game/a.txt")).unwrap();
        symlink(p.at("private/new.txt"), p.at("game/b.txt")).unwrap();
        symlink(p.at("private"), p.at("game/c")).unwrap();
        let mut k = p.keeper();
        for path in ["game/a.txt", "game/b.txt", "game/c/new.txt", "game/c/secret.txt"] {
            assert_eq!(write(&mut k, p.at(path), How::New, 0, b"x"), NO, "{path}");
        }
        assert_eq!(fs::read(p.at("private/secret.txt")).unwrap(), b"secret");
        assert_eq!(fs::read_dir(p.at("private")).unwrap().count(), 1);
    }

    /// A database is written again every two seconds, a whole evening long: a new file each time, that takes the place
    /// of the one before.
    #[test]
    fn a_file_that_is_replaced_is_not_a_new_one() {
        let p = Place::new("replaced");
        let mut k = p.keeper();
        for turn in 0..5_000 {
            assert_eq!(write(&mut k, p.at("game/counts.db.new"), How::New, 0, b"x"), Ok(0), "turn {turn}");
            assert_eq!(k.answer(&Ask::Rename { from: p.at("game/counts.db.new"), to: p.at("game/counts.db") }), Ok(0));
        }
        for turn in 0..5_000 {
            assert_eq!(write(&mut k, p.at("game/once.txt"), How::New, 0, b"x"), Ok(0), "turn {turn}");
            assert_eq!(k.answer(&Ask::Remove { path: p.at("game/once.txt") }), Ok(0));
        }
    }

    #[test]
    fn a_game_writes_no_faster_than_a_log() {
        let p = Place::new("pace");
        let mut k = p.keeper();
        let (piece, seconds) = (vec![0; 1 << 20], |d: Duration| d.as_secs_f64().round());
        for _ in 0..20 {
            assert_eq!(write(&mut k, p.at("cache/0123456789abcdef0123456789abcdef"), How::New, 0, &piece), Ok(0));
        }
        for _ in 0..4 {
            assert_eq!(write(&mut k, p.at("game/a.dat"), How::New, 0, &piece), Ok(0));
        }
        assert!(k.delay() < Duration::from_secs(1), "the first 4 MB, and the converted modules, do not wait");
        assert_eq!(write(&mut k, p.at("game/a.dat"), How::New, 0, &piece), Ok(0));
        assert!((58.0..=60.0).contains(&seconds(k.delay())), "then 1 MB per minute");
        k.since -= Duration::from_secs(30);
        assert!((28.0..=30.0).contains(&seconds(k.delay())));
        k.since -= Duration::from_secs(3600);
        assert_eq!((k.delay(), k.left), (Duration::ZERO, AT_ONCE), "what was not used is not kept beyond the first piece");
        assert_eq!(write(&mut k, p.at("game/a.dat"), How::New, 10 << 20, b"x"), Ok(0));
        assert!(k.delay() > Duration::from_secs(300), "a hole counts");
    }

    #[test]
    fn a_game_does_not_fill_the_disk() {
        let p = Place::new("full");
        let mut k = p.keeper();
        // Without writing them: a file may have holes
        assert_eq!(write(&mut k, p.at("game/a.bin"), How::New, MOST as u64 - 1, b"x"), Ok(0));
        assert_eq!(write(&mut k, p.at("game/b.bin"), How::New, 0, b"x"), Err(Refusal::FULL));
        assert_eq!(write(&mut k, p.at("game/b.bin"), How::New, u64::MAX, b"x"), Err(Refusal::FULL));
        assert_eq!(write(&mut k, p.at("game/a.bin"), How::New, 0, b"x"), Ok(0), "the same file, smaller");
        let file = k.answer(&Ask::Open { path: p.at("game/a.bin"), how: How::Keep }).unwrap();
        assert_eq!(k.answer(&Ask::Cut { file, size: u64::MAX }), Err(Refusal::FULL));
        assert_eq!(k.answer(&Ask::Cut { file, size: MOST as u64 + 9 }), Err(Refusal::FULL));
        let open = (0..100).filter(|n| k.answer(&Ask::Open { path: p.at(&format!("game/{n}.txt")), how: How::New }).is_ok()).count();
        assert_eq!(open, MOST_OPEN - 1);
        k.open.clear();
        k.data.files = MOST_FILES;
        assert_eq!(write(&mut k, p.at("game/more.txt"), How::New, 0, b"x"), Err(Refusal::FULL));
        assert_eq!(k.answer(&Ask::MakeFolder { path: p.at("game/more") }), Err(Refusal::FULL));
    }
}
