//! Where the coils, the frames and the sounds of the game go: to the plugin, or to the simulated table of the tests.
use common::{
    Level,
    host::{CHARACTERS, COILS, Dots, GI, HOST, LAMPS},
    wire,
};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    sync::{Mutex, OnceLock},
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
