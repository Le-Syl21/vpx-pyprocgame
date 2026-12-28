//! What a game says of itself: its `print` and its log files. The plugin writes them, in one file per game, so that a
//! game neither fills the disk nor slows the table: a regular pace, a size, and an end when it runs away.
use std::{
    collections::VecDeque,
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

/// The numbers of a log.
#[derive(Clone, Copy)]
pub struct Pace {
    /// Written each time, in bytes, and how often
    pub batch: usize,
    pub every: Duration,
    /// Size of the file
    pub size: usize,
    /// What may wait to be written
    pub waiting: usize,
    /// A game that says too much for so long is ended
    pub patience: Duration,
}
impl Default for Pace {
    /// 256 kB per second is more than any game says, even when its author looks for a mistake.
    fn default() -> Self {
        Self { batch: 64 << 10, every: Duration::from_millis(250), size: 8 << 20, waiting: 4 << 20, patience: Duration::from_secs(10) }
    }
}

#[derive(Default)]
struct Queue {
    lines: VecDeque<String>,
    bytes: usize,
    written: usize,
    /// Since when lines are lost, and how many
    lost: Option<(Instant, u128)>,
    closed: bool,
    over: bool,
}

/// The log of the game that plays.
pub struct Journal {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    pace: Pace,
    writer: Option<std::thread::JoinHandle<()>>,
}

/// What became of a line.
#[derive(Debug, PartialEq, Eq)]
pub enum Said {
    Kept,
    /// The log has just been closed: say it, once
    Closed,
    Lost,
    /// The game goes on after its log is closed, as fast as it can: end it
    RunAway,
}

impl Journal {
    /// Starts a new log; the one of the last time is kept beside, as NAME.old.log.
    pub fn new(path: &Path, pace: Pace) -> std::io::Result<Self> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let _ = std::fs::rename(path, path.with_extension("old.log"));
        let file = File::create(path)?;
        let queue: Arc<(Mutex<Queue>, Condvar)> = Arc::default();
        let of_writer = queue.clone();
        let writer = std::thread::Builder::new().name("P-ROC game log".into()).spawn(move || write(file, &of_writer, pace))?;
        Ok(Self { queue, pace, writer: Some(writer) })
    }

    /// Never waits.
    pub fn say(&self, line: &str) -> Said {
        let mut q = self.queue.0.lock().unwrap();
        let fits = q.bytes + line.len() < self.pace.waiting && q.written + q.bytes + line.len() < self.pace.size;
        if fits && !q.closed {
            q.bytes += line.len() + 1;
            q.lines.push_back(line.to_owned());
            return Said::Kept;
        }
        if !std::mem::replace(&mut q.closed, true) {
            q.lines.push_back("(the game says too much: the rest is left out)".into());
            q.lost = Some((Instant::now(), 0));
            return Said::Closed;
        }
        let Some((since, lost)) = &mut q.lost else { return Said::Lost };
        *lost += 1;
        // A line per millisecond all along is no longer a log
        if since.elapsed() > self.pace.patience && *lost > self.pace.patience.as_millis() { Said::RunAway } else { Said::Lost }
    }
}

impl Drop for Journal {
    /// What waits is written, up to a point: VPX does not wait for a game.
    fn drop(&mut self) {
        self.queue.0.lock().unwrap().over = true;
        self.queue.1.notify_all();
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
    }
}

fn write(mut file: File, queue: &(Mutex<Queue>, Condvar), pace: Pace) {
    loop {
        let q = queue.0.lock().unwrap();
        let mut q = queue.1.wait_timeout_while(q, pace.every, |q| !q.over).unwrap().0;
        let over = q.over;
        let mut batch = String::new();
        while batch.len() < if over { pace.batch * 4 } else { pace.batch } {
            let Some(line) = q.lines.pop_front() else { break };
            q.bytes = q.bytes.saturating_sub(line.len() + 1);
            batch.push_str(&line);
            batch.push('\n');
        }
        q.written += batch.len();
        drop(q);
        // A full disk: nothing to do, and nobody to tell
        let _ = file.write_all(batch.as_bytes());
        if over {
            return;
        }
    }
}

/// Where the log of a game is.
pub fn path(folder: &Path, game: &str) -> PathBuf {
    folder.join("logs").join(format!("{game}.log"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_has_a_pace_a_size_and_an_end() {
        let folder = std::env::temp_dir().join(format!("journal-{}", std::process::id()));
        let file = path(&folder, "game");
        let pace = Pace { batch: 100, every: Duration::from_millis(20), size: 1000, waiting: 600, patience: Duration::from_millis(100) };
        let j = Journal::new(&file, pace).unwrap();
        assert_eq!(j.say("the first line"), Said::Kept);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "the first line\n");
        // More than it takes: closed once, then lost, then too much is too much
        let all: Vec<Said> = (0..100).map(|n| j.say(&format!("line {n:03}"))).collect();
        assert_eq!(all.iter().filter(|s| **s == Said::Closed).count(), 1);
        assert!(all[0] == Said::Kept && all[99] == Said::Lost);
        std::thread::sleep(Duration::from_millis(120));
        assert!((0..200).any(|_| j.say("again") == Said::RunAway));
        drop(j);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.len() <= 1000 && text.lines().any(|l| l.starts_with("(the game says too much")), "{text}");
        // The next game
        drop(Journal::new(&file, pace).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
        assert!(std::fs::read_to_string(file.with_extension("old.log")).unwrap().starts_with("the first line"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_calm_game_is_never_cut() {
        let folder = std::env::temp_dir().join(format!("calm-{}", std::process::id()));
        let j = Journal::new(&path(&folder, "game"), Pace { batch: 1000, every: Duration::from_millis(5), size: 1 << 20, waiting: 2000, ..Pace::default() }).unwrap();
        for n in 0..300 {
            assert_eq!(j.say(&format!("line {n}")), Said::Kept);
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(j);
        assert_eq!(std::fs::read_to_string(path(&folder, "game")).unwrap().lines().count(), 300);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
