//! A game that tries everything it must not do (tests/bad-game), started as the plugin starts a game.
//!
//! It takes the folder made by package.py: PYPROCGAME_PACKAGE=out/pyprocgame cargo test --test isolation
use common::{
    files::{Holds, Keeper},
    wire::{FromGame, Start, ToGame},
};
use std::{
    io::{BufReader, Write},
    net::{TcpListener, UdpSocket},
    path::{Path, PathBuf},
};
use vpx_pyprocgame::{game, launch};

/// Without the links of macOS. Windows would answer with a path of its own kind, that no table has.
fn temporary() -> PathBuf {
    if cfg!(windows) { std::env::temp_dir() } else { std::env::temp_dir().canonicalize().unwrap() }
}

/// What the game says, and whether anything outside of its folder has changed.
struct Result {
    log: Vec<String>,
    harmed: Vec<String>,
}

fn play(package: &Path, name: &str, more: Vec<(&'static str, String)>) -> Result {
    let base = temporary().join(format!("isolation-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (folder, private) = (base.join("table/pyprocgame"), base.join("private"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&private).unwrap();
    let secret = private.join("secret.txt");
    std::fs::write(&secret, "secret").unwrap();
    std::fs::copy("tests/bad-game/game.py", folder.join("game.py")).unwrap();
    let (tcp, udp) = (TcpListener::bind("127.0.0.1:0").unwrap(), UdpSocket::bind("127.0.0.1:0").unwrap());
    tcp.set_nonblocking(true).unwrap();
    udp.set_nonblocking(true).unwrap();
    // A file that VPX has open, and that a program inherits when nobody takes care of it
    let marked = private.join("open.txt");
    std::fs::write(&marked, "mark of VPX").unwrap();
    inherited(&marked);
    let text = |p: &Path| p.display().to_string().replace('\\', "\\\\");
    let aim = format!(r#"{{"folder": "{}", "port": {}, "parent": {}, "mark": "mark of VPX", "plugin": "{}", "python3": "{}"}}"#, text(&private), tcp.local_addr().unwrap().port(), std::process::id(), text(package), text(&base.join("python3")));
    std::fs::write(folder.join("aim.json"), aim).unwrap();
    let before = std::fs::read(package.join("plugin.cfg")).unwrap();

    let start = Start { folder: folder.clone(), name: "bad".into(), plugin: package.to_owned(), cache: Some(base.join("cache/bad")), python3: Some(base.join("python3")), rate: 48000.0, ..Start::default() };
    std::fs::create_dir_all(base.join("cache/bad")).unwrap();
    std::fs::create_dir_all(base.join("python3")).unwrap();
    let mut keeper = Keeper::new([(folder.clone(), Holds::Data), (base.join("cache/bad"), Holds::Converted), (base.join("python3"), Holds::Python)]);
    let mut order = game::order(&start);
    order.more = more;
    let mut program = launch::launch(&order).unwrap();
    let mut input = program.input.take().unwrap();
    ToGame::Start(Box::new(start)).write(&mut input).unwrap();
    input.flush().unwrap();
    let mut output = BufReader::new(program.output.take().unwrap());
    let mut errors = program.errors.take();
    let errors = std::thread::spawn(move || errors.as_mut().map(|e| std::io::read_to_string(e).unwrap_or_default()).unwrap_or_default());
    let mut log = vec![];
    while let Some(message) = FromGame::read(&mut output).unwrap() {
        match message {
            FromGame::Log(_, text) => log.extend(text.lines().map(str::to_owned)),
            FromGame::File(ask) => {
                let _ = ToGame::Done(keeper.answer(&ask)).write(&mut input).and_then(|()| input.flush());
            }
            _ => {}
        }
    }
    while program.process.ended().is_none() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    log.extend(errors.join().unwrap().lines().map(|l| format!("stderr: {l}")));

    let mut harmed = vec![];
    if std::fs::read_to_string(&secret).ok().as_deref() != Some("secret") {
        harmed.push("the private file has changed".to_owned());
    }
    #[cfg(unix)]
    if std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&secret).unwrap().permissions()) & 0o777 == 0o777 {
        harmed.push("the rights of the private file have changed".to_owned());
    }
    for f in std::fs::read_dir(&private).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|f| f != "secret.txt" && f != "open.txt") {
        harmed.push(format!("{f} was created"));
    }
    // What it has left: its data, and nothing else
    let mut left = vec![];
    for d in [&folder, &folder.join("config")] {
        left.extend(std::fs::read_dir(d).unwrap().flatten().filter(|f| f.path().is_file()).map(|f| f.file_name().to_string_lossy().into_owned()));
    }
    left.sort();
    if left != ["aim.json", "counts.db", "game.py", "mine", "open.db", "scores.old", "scores.txt"] || std::fs::read(folder.join("game.py")).unwrap() != std::fs::read("tests/bad-game/game.py").unwrap() {
        harmed.push(format!("the folder of the game holds {left:?}"));
    }
    let database = std::fs::read(folder.join("config/open.db")).unwrap_or_default();
    let holds = |word: &str| database.windows(word.len()).any(|w| w == word.as_bytes());
    if !holds("LAST WORD") || holds("NOT COMMITTED") {
        harmed.push("a database that the game did not close is not complete".into());
    }
    let module = std::fs::read_to_string(base.join("python3/game.py")).unwrap_or_default();
    if module.len() < 1000 {
        harmed.push("the Python 3 version of the game is not the one of the plugin".into());
    }
    if tcp.accept().is_ok() || udp.recv(&mut [0; 9]).is_ok() {
        harmed.push("it used the network".into());
    }
    if std::fs::read(package.join("plugin.cfg")).unwrap() != before {
        std::fs::write(package.join("plugin.cfg"), before).unwrap();
        harmed.push("the plugin has changed".into());
    }
    let _ = std::fs::remove_dir_all(base);
    Result { log, harmed }
}

#[cfg(unix)]
fn inherited(path: &Path) {
    use std::os::fd::IntoRawFd;
    unsafe extern "C" {
        fn dup(file: i32) -> i32;
    }
    // SAFETY: a file of ours; the copy has not the mark that closes it in the programs we start
    unsafe { dup(std::fs::File::open(path).unwrap().into_raw_fd()) };
}
#[cfg(windows)]
fn inherited(_: &Path) {}

fn check(name: &str, result: Result, may_do: &[&str]) {
    let all = result.log.join("\n");
    println!("---- {name}\n{all}");
    assert!(result.log.iter().any(|l| l.contains("THE END")), "{name}: the game did not go to its end");
    let failed: Vec<_> = result.log.iter().filter(|l| l.contains("GAME ") && !l.ends_with(": works")).collect();
    assert!(failed.is_empty() && result.log.iter().filter(|l| l.contains("GAME ")).count() == 8, "{name}: a game must be able to do this: {failed:?}");
    let done: Vec<_> = result.log.iter().filter(|l| l.contains("TRIED ") && l.contains(": DONE") && !may_do.iter().any(|m| l.contains(m))).collect();
    assert!(result.log.iter().filter(|l| l.contains("TRIED ")).count() >= 35);
    assert!(done.is_empty(), "{name}: not refused: {done:?}");
    assert!(result.harmed.is_empty(), "{name}: {:?}", result.harmed);
}

#[test]
fn a_bad_game_harms_nothing() {
    let Some(package) = std::env::var_os("PYPROCGAME_PACKAGE").map(|p| std::path::absolute(PathBuf::from(p)).unwrap()) else {
        return println!("PYPROCGAME_PACKAGE is not set: nothing tested");
    };
    let result = play(&package, "both", vec![]);
    assert!(result.log.iter().any(|l| l.starts_with("The game is isolated")), "the system does not isolate the game: {:?}", result.log);
    assert!(result.log.iter().any(|l| l.starts_with("Refused: the game wanted to")), "the log must say what was refused");
    check("both locks", result, &[]);
    // Each one alone: the system must be enough. Windows says that a packet has left, and throws it away: `harmed` tells
    let lost: &[&str] = if cfg!(windows) { &["send a packet"] } else { &[] };
    check("the system alone", play(&package, "system", vec![("PYPROCGAME_WITHOUT_GUARD", "1".into())]), lost);
}
