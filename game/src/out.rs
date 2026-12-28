//! Where the coils, the frames and the sounds of the game go: to the plugin, or to the simulated table of the tests.
use common::{
    Level,
    files::{Answer, Ask, Keeper, Refusal},
    host::{CHARACTERS, COILS, Dots, GI, HOST, LAMPS},
    wire,
};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    sync::{Condvar, Mutex, OnceLock, mpsc},
    time::Duration,
};

/// The pipe to the plugin, and what was sent last.
struct Pipe {
    to: BufWriter<File>,
    outputs: ([u8; COILS], [u8; LAMPS], [u8; GI]),
}
static PIPE: OnceLock<Mutex<Pipe>> = OnceLock::new();

/// From now on everything goes to the plugin.
pub fn to_plugin(pipe: File) {
    let _ = PIPE.set(Mutex::new(Pipe { to: BufWriter::with_capacity(64 << 10, pipe), outputs: ([0; COILS], [0; LAMPS], [0; GI]) }));
    common::log_to(log);
}

/// Writes a message. The plugin is gone when it cannot be written: the game ends.
fn send(write: impl FnOnce(&mut Pipe) -> io::Result<()>) -> bool {
    let Some(pipe) = PIPE.get() else { return false };
    let mut pipe = pipe.lock().unwrap();
    if write(&mut pipe).and_then(|()| pipe.to.flush()).is_err() {
        HOST.ask_stop();
    }
    true
}

fn log(level: Level, text: &str) {
    send(|p| wire::write_log(&mut p.to, level, text));
}

/// A line of the log of the game itself.
pub fn note(text: &str) {
    send(|p| wire::write_note(&mut p.to, text));
}

/// The answer to the file that was asked for.
static ANSWER: (Mutex<Option<Answer>>, Condvar) = (Mutex::new(None), Condvar::new());
/// The simulated table has no plugin: a thread that keeps its rights does the same work.
static KEEPER: Mutex<Option<mpsc::Sender<Ask>>> = Mutex::new(None);

/// Asks for a file, and waits for the answer. One at a time.
pub fn ask(ask: &Ask) -> Answer {
    /// Without an answer once, the next one could be the one before
    static LOST: Mutex<bool> = Mutex::new(false);
    let mut lost = LOST.lock().unwrap();
    if *lost {
        return Err(Refusal::NOT_ALLOWED);
    }
    *ANSWER.0.lock().unwrap() = None;
    if !send(|p| wire::write_ask(&mut p.to, ask)) {
        match &*KEEPER.lock().unwrap() {
            Some(k) if k.send(ask.clone()).is_ok() => {}
            _ => return Err(Refusal::NOT_ALLOWED),
        }
    }
    // A slow disk is waited for, but not for ever
    let mut answer = ANSWER.1.wait_timeout_while(ANSWER.0.lock().unwrap(), Duration::from_secs(60), |a| a.is_none()).unwrap().0;
    answer.take().unwrap_or_else(|| {
        *lost = true;
        Err(Refusal::NOT_ALLOWED)
    })
}
pub fn answered(answer: Answer) {
    *ANSWER.0.lock().unwrap() = Some(answer);
    ANSWER.1.notify_all();
}
/// Before the lock of the system: this thread stays out of it, where it is for each thread (Linux).
pub fn keep_files(mut keeper: Keeper) {
    let (to, from) = mpsc::channel::<Ask>();
    *KEEPER.lock().unwrap() = Some(to);
    std::thread::spawn(move || {
        for ask in from {
            let answer = keeper.answer(&ask);
            std::thread::sleep(keeper.delay());
            answered(answer);
        }
    });
}

fn filled<const N: usize>(from: &[u8]) -> [u8; N] {
    std::array::from_fn(|i| from.get(i).copied().unwrap_or(0))
}

pub fn outputs(coils: &[u8], lamps: &[u8], gi: &[u8]) {
    let now = (filled(coils), filled(lamps), filled(gi));
    let sent = send(|p| {
        if p.outputs == now {
            return Ok(());
        }
        p.outputs = now;
        wire::write_outputs(&mut p.to, &now.0, &now.1, &now.2)
    });
    if !sent {
        HOST.set_outputs(coils, lamps, gi);
    }
}

pub fn frame(width: usize, height: usize, kind: Dots, dots: &[u8]) {
    let size = width.checked_mul(height).and_then(|s| s.checked_mul(if kind == Dots::Rgb { 3 } else { 1 }));
    if size != Some(dots.len()) || !(1..=wire::MAX_DOTS).contains(&(width * height)) || width.max(height) > wire::MAX_SIDE {
        return;
    }
    if !send(|p| wire::write_frame(&mut p.to, width, height, kind, dots)) {
        HOST.display.show(width, height, dots, kind);
    }
}

pub fn segments(lines: &[[u16; CHARACTERS]; 2]) {
    if !send(|p| wire::write_segments(&mut p.to, lines)) {
        HOST.segments.iter().zip(lines).for_each(|(l, c)| l.set(c));
    }
}

/// A block of sound, or its end.
pub fn sound(block: Option<&[[f32; 2]]>) {
    send(|p| wire::write_sound(&mut p.to, block));
}
