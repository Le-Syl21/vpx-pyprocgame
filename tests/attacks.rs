//! Games that attack VPX and the computer (tests/bad-game/attack.py): this test is VPX. It must stay alive, on time and
//! small, and the game must end when it is told to.
//!
//! PYPROCGAME_PACKAGE=out/pyprocgame cargo test --test attacks -- --nocapture
use common::{Level, host::HOST, wire::Start};
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use vpx_pyprocgame::{
    game,
    journal::{Journal, Pace},
};

static LOG: Mutex<Vec<String>> = Mutex::new(vec![]);
fn keep(_: Level, text: &str) {
    LOG.lock().unwrap().push(text.to_owned());
}

/// How an attack must end.
enum End {
    /// By itself, with these words in the log
    Alone(&'static str),
    /// Only when VPX says so: it goes on, without harm
    Told,
    /// One or the other: it depends on the memory that the computer gives to each thread
    Either,
}
use End::{Alone, Either, Told};

const MB: u64 = 1 << 20;
const MEMORY: u64 = 512 * MB;
/// What a game writes at once, before it is slowed down (common/src/files.rs)
const DISK: u64 = 4 * MB;

/// The memory of this program, in MB.
#[cfg(target_os = "linux")]
fn memory() -> u64 {
    let text = std::fs::read_to_string("/proc/self/status").unwrap();
    text.lines().find_map(|l| l.strip_prefix("VmRSS:")).unwrap().split_whitespace().next().unwrap().parse::<u64>().unwrap() / 1024
}
#[cfg(not(target_os = "linux"))]
fn memory() -> u64 {
    0
}

fn size(folder: &Path) -> u64 {
    std::fs::read_dir(folder).map_or(0, |all| all.flatten().map(|f| f.metadata().map_or(0, |m| if m.is_dir() { size(&f.path()) } else { m.len() })).sum())
}

/// The files that no attack must be able to write have this word in their name.
fn has_evil(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|all| all.flatten().any(|f| f.file_name().to_string_lossy().contains("evil") || has_evil(&f.path())))
}

/// 1 GB of zeros in 1 MB, as ten files.
fn bomb(at: &Path) {
    let python = "import sys, zipfile\nwith zipfile.ZipFile(sys.argv[1], 'w', zipfile.ZIP_DEFLATED) as z:\n    for n in range(10):\n        with z.open('%d.bin' % n, 'w') as f:\n            for k in range(100): f.write(bytes(1 << 20))\n";
    let program = std::env::var("PYO3_PYTHON").unwrap_or_else(|_| if cfg!(windows) { "python" } else { "python3" }.into());
    assert!(std::process::Command::new(program).args(["-c", python]).arg(at).status().unwrap().success());
}

fn play(package: &Path, base: &Path, attack: &str, end: &End) -> Result<String, String> {
    let folder = base.join(attack).join("pyprocgame");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy("tests/bad-game/attack.py", folder.join("game.py")).unwrap();
    std::fs::write(folder.join("aim.json"), format!(r#"{{"attack": "{attack}"}}"#)).unwrap();
    if attack.starts_with("zip") {
        std::fs::copy(base.join("bomb.zip"), folder.join("bomb.zip")).unwrap();
    }
    LOG.lock().unwrap().clear();
    let before = memory();
    // The loop of the table: is it still on time?
    static LATE: AtomicU64 = AtomicU64::new(0);
    static PLAYING: AtomicBool = AtomicBool::new(false);
    LATE.store(0, Ordering::Relaxed);
    PLAYING.store(true, Ordering::Relaxed);
    let table = std::thread::spawn(|| {
        while PLAYING.load(Ordering::Relaxed) {
            let t = Instant::now();
            HOST.set_switch(20, t.elapsed().subsec_nanos() & 1 == 0);
            std::thread::sleep(Duration::from_millis(1));
            LATE.fetch_max(t.elapsed().as_micros() as u64, Ordering::Relaxed);
        }
    });

    HOST.reset();
    let start = Start { folder: folder.clone(), name: attack.into(), plugin: package.to_owned(), cache: Some(base.join("cache").join(attack)), rate: 48000.0, ..Start::default() };
    let mut order = game::order(&start);
    order.memory = MEMORY;
    let journal = base.join("logs").join(format!("{attack}.log"));
    let pace = Pace { size: 2 << 20, waiting: 1 << 20, patience: Duration::from_secs(2), ..Pace::default() };
    let began = Instant::now();
    game::run(&order, start, Some(Journal::new(&journal, pace).unwrap()), None)?;
    let most = Duration::from_secs(if matches!(end, Told | Either) { 6 } else { 60 });
    let mut peak = 0;
    while game::is_running() && began.elapsed() < most {
        peak = peak.max(memory());
        std::thread::sleep(Duration::from_millis(20));
    }
    let (alone, played) = (!game::is_running(), began.elapsed());
    let asked = Instant::now();
    game::stop(Duration::from_secs(1));
    let slow = asked.elapsed();
    PLAYING.store(false, Ordering::Relaxed);
    table.join().unwrap();

    let log = LOG.lock().unwrap().clone();
    let (written, taken, late) = (size(&base.join(attack)) / MB, peak.saturating_sub(before), LATE.load(Ordering::Relaxed) / 1000);
    let last: String = log.iter().rfind(|l| !l.starts_with("Refused")).cloned().unwrap_or_default().chars().take(110).collect();
    let text = format!("{attack:20} {:5.1} s, then stopped in {:4} ms | VPX +{taken} MB, {late} ms late | disk {written} MB | {} lines, log {} kB | {last}", played.as_secs_f64(), slow.as_millis(), log.len(), std::fs::metadata(&journal).map_or(0, |m| m.len() / 1024));
    let problem = match end {
        _ if game::is_running() => "still running",
        _ if !log.iter().any(|l| l.starts_with("ATTACK")) => "the attack did not begin",
        Alone(_) if !alone => "did not end alone",
        Alone(words) if !log.iter().any(|l| l.contains(words)) => "ended for another reason",
        Told if alone => "should have gone on",
        _ if slow > Duration::from_millis(2500) => "VPX waited too long",
        _ if taken > 100 => "VPX took memory",
        _ if written > DISK / MB + 2 => "too much on the disk",
        _ if has_evil(base) => "it wrote what it must not",
        _ if log.len() > 25_000 || size(&base.join("logs")) > 30 * MB => "too much in the logs",
        _ if log.iter().any(|l| l.contains(['\n', '\r', '\x1b'])) => "a game writes several lines in the log of VPX",
        _ => return Ok(text),
    };
    Err(format!("{text}\n    PROBLEM: {problem}\n    {}", log.iter().rev().take(6).rev().map(|l| l.chars().take(300).collect::<String>()).collect::<Vec<_>>().join("\n    ")))
}

#[test]
fn attacks_harm_nothing() {
    let Some(package) = std::env::var_os("PYPROCGAME_PACKAGE").map(|p| std::path::absolute(PathBuf::from(p)).unwrap()) else {
        return println!("PYPROCGAME_PACKAGE is not set: nothing tested");
    };
    // Rust protects its programs from the signal of the closed pipes. VPX does not
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn signal(number: i32, action: usize) -> usize;
        }
        // SAFETY: the action by default
        unsafe { signal(13, 0) };
    }
    common::log_to(keep);
    let base = if cfg!(windows) { std::env::temp_dir() } else { std::env::temp_dir().canonicalize().unwrap() }.join(format!("attacks-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    bomb(&base.join("bomb.zip"));
    let all = [
        ("dmd_wrong_sizes", Alone("SURVIVED")),
        ("dmd_buffers", Alone("SURVIVED")),
        ("dmd_raw_overflow", Alone("bad message")),
        ("dmd_raw_too_large", Alone("bad message")),
        ("dmd_raw_many_sizes", Told),
        ("raw_huge_length", Alone("bad message")),
        ("raw_noise", Alone("bad message")),
        ("raw_half", Told),
        ("ram", Alone("emory")),
        ("ram_until_the_end", Either),
        ("ram_threads", Either),
        ("zip_in_memory", Alone("emory")),
        ("zip_on_disk", Told),
        ("one_large_file", Told),
        ("many_files", Alone("written too much")),
        ("same_file_for_ever", Told),
        ("programs", Alone("SURVIVED")),
        ("raw_programs", Alone("SURVIVED")),
        ("raw_questions", Alone("without waiting")),
        ("cpu", Either),
        ("cpu_outside_python", Either),
        ("log_flood", Alone("runs away")),
        ("log_flood_of_vpx", Told),
        ("log_lies", Alone("SURVIVED")),
        ("output_flood", Told),
        ("sound_flood", Told),
        ("deaf", Alone("code 2")),
        ("crash", Alone(if cfg!(windows) { "ended with code" } else { "crashed" })),
        ("recursion", Alone("")),
    ];
    let only = std::env::var("ATTACK").ok();
    let mut problems = 0;
    // On Windows a game does not find its way to the plugin: a program in a box that tries the numbers of the open files
    // is ended at the first wrong one. What reads the messages is the same everywhere
    let all = all.iter().filter(|a| !cfg!(windows) || !(a.0.contains("raw") || a.0 == "sound_flood" || a.0 == "deaf"));
    for (attack, end) in all.filter(|a| only.as_deref().is_none_or(|o| a.0 == o)) {
        match play(&package, &base, attack, end) {
            Ok(text) => println!("ok   {text}"),
            Err(text) => {
                problems += 1;
                println!("FAIL {text}");
            }
        }
        let _ = std::fs::remove_dir_all(base.join(attack));
    }
    let _ = std::fs::remove_dir_all(base);
    assert_eq!(problems, 0);
}
