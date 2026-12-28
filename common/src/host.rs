//! The state of the machine: switches one way, coils, lamps and frames the other way.
//!
//! The script of the table runs on the thread of VPX and never waits for the game: it reads and writes the values kept
//! here. The program of the game has its own copy, that follows the messages of the plugin (see wire.rs).
use crate::{
    api::{DISPLAY_LUM32F, DISPLAY_SRGB888, DisplayFrame, SegDisplayFrame},
    files::Answer,
    mech::Mechs,
};
use std::{
    cell::UnsafeCell,
    ffi::c_void,
    sync::{
        Condvar, LazyLock, Mutex,
        atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicU32, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

pub const SWITCHES: usize = 128;
pub const COILS: usize = 64;
pub const LAMPS: usize = 128;
pub const GI: usize = 8;

#[derive(Default)]
struct Switches {
    values: Vec<bool>,
    changes: Vec<(usize, bool)>,
    /// What else changed, for the game
    paused: Option<bool>,
    fence: Option<f64>,
    /// How the script numbers its switches, seen from the numbers it uses
    numbering: Numbering,
    /// About the files the game asked for
    answers: Vec<Answer>,
}

/// The two ways to number the switches of a Williams machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Numbering {
    #[default]
    Unknown,
    /// Column and row: 11 to 18, 21 to 28...
    Matrix,
    /// From 1 to 64, like the manual of a System 11
    Plain,
}

/// Time of the game: stops while VPX is paused.
struct Clock {
    /// Since when it runs, if it runs
    from: Option<Instant>,
    before: Duration,
    /// Time of the table, when the script gives it: the game then follows the table, even if VPX is slow or records a video
    fence: Option<Fence>,
}
struct Fence {
    /// What to add to the time of the table to get the time of the game
    offset: f64,
    /// Time of the game
    now: f64,
    at: Instant,
}
impl Clock {
    const NEW: Self = Self { from: None, before: Duration::ZERO, fence: None };

    fn real(&self) -> f64 {
        (self.before + self.from.map_or(Duration::ZERO, |f| f.elapsed())).as_secs_f64()
    }
}

pub struct Host {
    switches: Mutex<Switches>,
    changed: Condvar,
    pub coils: [AtomicU8; COILS],
    pub lamps: [AtomicU8; LAMPS],
    pub gi: [AtomicU8; GI],
    pub stop: AtomicBool,
    clock: Mutex<Clock>,
    pub mechs: Mutex<Mechs>,
    pub display: Display,
    /// The two lines of 16 characters of the machines without a dot matrix
    pub segments: [Line; 2],
    /// Tests: a simulated table, called at each turn of the game, that then lasts 5 ms whatever the real time
    pub table: Mutex<Option<Table>>,
    virtual_us: AtomicU32,
}
pub type Table = Box<dyn FnMut(f64) + Send>;

/// What the program of a game must know.
#[derive(Default, Debug, PartialEq)]
pub struct News {
    pub paused: Option<bool>,
    pub fence: Option<f64>,
    pub numbering: Numbering,
    pub switches: Vec<(usize, bool)>,
    pub answers: Vec<Answer>,
}

/// PYPROCGAME_TRACE=1 writes every switch, every coil and every sound in the log.
pub static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("PYPROCGAME_TRACE").is_some());

/// Set by the program of a game: the plugin already writes the switches.
pub static IN_GAME: LazyLock<bool> = LazyLock::new(|| std::env::var_os("PYPROCGAME_IN_GAME").is_some());

pub static HOST: LazyLock<Host> = LazyLock::new(|| Host {
    switches: Mutex::default(),
    changed: Condvar::new(),
    coils: [const { AtomicU8::new(0) }; COILS],
    lamps: [const { AtomicU8::new(0) }; LAMPS],
    gi: [const { AtomicU8::new(0) }; GI],
    stop: AtomicBool::new(false),
    clock: Mutex::new(Clock::NEW),
    mechs: Mutex::default(),
    display: Display { current: AtomicPtr::new(std::ptr::null_mut()), kinds: Mutex::new(vec![]) },
    segments: [const { Line::new() }; 2],
    table: Mutex::new(None),
    virtual_us: AtomicU32::new(0),
});

impl Host {
    /// Back to the start, before a game.
    pub fn reset(&self) {
        let mut s = self.switches.lock().unwrap();
        s.changes.clear();
        (s.paused, s.fence) = (None, None);
        s.answers.clear();
        drop(s);
        for v in self.coils.iter().chain(&self.lamps).chain(&self.gi) {
            v.store(0, Ordering::Relaxed);
        }
        self.segments.iter().for_each(|l| l.set(&[0; CHARACTERS]));
        self.stop.store(false, Ordering::Release);
        *self.clock.lock().unwrap() = Clock { from: Some(Instant::now()), ..Clock::NEW };
    }

    pub fn switch(&self, n: usize) -> bool {
        self.switches.lock().unwrap().values.get(n).copied().unwrap_or(false)
    }
    pub fn set_switch(&self, n: usize, on: bool) {
        if n >= SWITCHES {
            return;
        }
        let mut s = self.switches.lock().unwrap();
        s.values.resize(SWITCHES, false);
        match n {
            // There is no row 0 nor 9 in a matrix
            9..=64 if matches!(n % 10, 0 | 9) => s.numbering = Numbering::Plain,
            65..=81 | 83 | 85..=88 | 111..=118 if s.numbering == Numbering::Unknown => s.numbering = Numbering::Matrix,
            _ => {}
        }
        if s.values[n] != on {
            if *TRACE && !*IN_GAME {
                crate::log(crate::Level::Info, &format!("{:8.3} switch {n} {}", self.time(), if on { "on" } else { "off" }));
            }
            s.values[n] = on;
            s.changes.push((n, on));
            self.changed.notify_all();
        }
    }
    pub fn set_numbering(&self, numbering: Numbering) {
        self.switches.lock().unwrap().numbering = numbering;
    }
    pub fn numbering(&self) -> Numbering {
        self.switches.lock().unwrap().numbering
    }
    pub fn clear_switches(&self) {
        *self.switches.lock().unwrap() = Switches::default();
    }
    /// Every switch as it is now; the changes that led there are forgotten.
    pub fn all_switches(&self) -> Vec<bool> {
        let mut s = self.switches.lock().unwrap();
        s.changes.clear();
        s.values.resize(SWITCHES, false);
        s.values.clone()
    }
    /// The changes since the last call. Waits for one, a little, and as long as the game is paused.
    pub fn wait(&self, wait: Duration) -> Vec<(usize, bool)> {
        self.mechs.lock().unwrap().run(self.time(), self);
        if let Some(table) = &mut *self.table.lock().unwrap() {
            self.virtual_us.fetch_add(5000, Ordering::Relaxed);
            table(self.time());
            return std::mem::take(&mut self.switches.lock().unwrap().changes);
        }
        let mut s = self.switches.lock().unwrap();
        while self.paused() && !self.stop.load(Ordering::Acquire) {
            s = self.changed.wait_timeout(s, Duration::from_millis(50)).unwrap().0;
        }
        if s.changes.is_empty() {
            s = self.changed.wait_timeout(s, wait).unwrap().0;
        }
        std::mem::take(&mut s.changes)
    }

    /// For the plugin: moves the motors and gives what the game must be told. Waits a little when there is nothing.
    pub fn news(&self, wait: Duration) -> News {
        let motors = {
            let mut mechs = self.mechs.lock().unwrap();
            mechs.run(self.time(), self);
            mechs.any()
        };
        let mut s = self.switches.lock().unwrap();
        if s.changes.is_empty() && s.paused.is_none() && s.fence.is_none() && s.answers.is_empty() && !self.stop.load(Ordering::Acquire) {
            s = self.changed.wait_timeout(s, if motors { Duration::from_millis(1) } else { wait }).unwrap().0;
        }
        News { paused: s.paused.take(), fence: s.fence.take(), numbering: s.numbering, switches: std::mem::take(&mut s.changes), answers: std::mem::take(&mut s.answers) }
    }
    /// What the game waits for before it goes on. False when it does not read the answers it asks for.
    pub fn answer(&self, answer: Answer) -> bool {
        let mut s = self.switches.lock().unwrap();
        s.answers.push(answer);
        self.changed.notify_all();
        s.answers.len() < 4
    }
    /// The answers alone: a game that ends still saves its scores.
    pub fn answers(&self, wait: Duration) -> Vec<Answer> {
        let mut s = self.changed.wait_timeout_while(self.switches.lock().unwrap(), wait, |s| s.answers.is_empty()).unwrap().0;
        std::mem::take(&mut s.answers)
    }

    /// What the game drives, by number of VPinMAME.
    pub fn set_outputs(&self, coils: &[u8], lamps: &[u8], gi: &[u8]) {
        if *TRACE {
            for (n, (old, new)) in self.coils.iter().zip(coils).enumerate() {
                if old.load(Ordering::Relaxed) != *new {
                    crate::log(crate::Level::Info, &format!("{:8.3} coil {n} {}", self.time(), if *new != 0 { "on" } else { "off" }));
                }
            }
        }
        for (to, from) in [(&self.coils[..], coils), (&self.lamps[..], lamps), (&self.gi[..], gi)] {
            to.iter().zip(from).for_each(|(t, f)| t.store(*f, Ordering::Relaxed));
        }
    }

    pub fn paused(&self) -> bool {
        self.clock.lock().unwrap().from.is_none()
    }
    pub fn pause(&self, paused: bool) {
        let mut c = self.clock.lock().unwrap();
        match (c.from, paused) {
            (Some(from), true) => {
                c.before += from.elapsed();
                c.from = None;
            }
            (None, false) => c.from = Some(Instant::now()),
            _ => {}
        }
        drop(c);
        self.switches.lock().unwrap().paused = Some(paused);
        self.changed.notify_all();
    }
    /// Seconds played.
    pub fn time(&self) -> f64 {
        if self.virtual_us.load(Ordering::Relaxed) > 0 {
            // A game that waits for a time to come must see it come
            return f64::from(self.virtual_us.fetch_add(10, Ordering::Relaxed)) / 1e6;
        }
        let c = self.clock.lock().unwrap();
        match &c.fence {
            // The table no longer runs, but a game that waits before it ends must see the time pass
            Some(f) if self.stop.load(Ordering::Acquire) => f.now + f.at.elapsed().as_secs_f64(),
            Some(f) => f.now,
            None => c.real(),
        }
    }
    /// The time of the table, in seconds; 0 to come back to the time of the computer.
    pub fn set_fence(&self, table: f64) {
        let mut c = self.clock.lock().unwrap();
        c.fence = (table > 0.0).then(|| {
            let offset = c.fence.as_ref().map_or_else(|| c.real() - table, |f| f.offset);
            Fence { offset, now: (table + offset).max(c.fence.as_ref().map_or(0.0, |f| f.now)), at: Instant::now() }
        });
        drop(c);
        self.switches.lock().unwrap().fence = Some(table);
        self.changed.notify_all();
    }
    pub fn ask_stop(&self) {
        self.stop.store(true, Ordering::Release);
        self.changed.notify_all();
    }
}

// ---- Display ----------------------------------------------------------------------------------------

/// The 16 colors of the display of Cactus Canyon Continued (high nibble of a dot), then the default one.
pub const PALETTE: [[u8; 3]; 17] = [
    [255, 255, 255], [150, 150, 150], [85, 85, 85], [0, 110, 0], [235, 180, 140], [150, 50, 220], [140, 0, 0], [150, 90, 30], [90, 50, 15],
    [255, 0, 0], [0, 230, 0], [255, 235, 30], [40, 80, 255], [255, 140, 0], [0, 225, 225], [255, 0, 230], [255, 255, 255],
];

/// Enough for the reader to finish; the frames of the HD games are fifty times larger, and shown less often.
const fn ring(size: usize) -> usize {
    if size > 256 << 10 { 6 } else { 16 }
}
/// All the frames of all the sizes: two sizes of the largest display. Never freed, so never more.
const MAX_MEMORY: usize = 96 << 20;

/// A size and a format of display, with its last frames. Never freed: VPX may still be reading one.
pub struct Frames {
    pub width: usize,
    pub height: usize,
    pub format: u32,
    ring: Box<[UnsafeCell<Box<[u8]>>]>,
    /// Position in the ring of the last frame, and its number
    last: AtomicUsize,
    number: AtomicU32,
}
// SAFETY: one thread writes, always in the oldest buffer; a reader has the time of all the others to read its own
unsafe impl Sync for Frames {}

pub struct Display {
    current: AtomicPtr<Frames>,
    kinds: Mutex<Vec<&'static Frames>>,
}

/// How the dots given by the game are coded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dots {
    /// Brightness in the low nibble
    Mono,
    /// Brightness in the low nibble, color in the high one
    Palette,
    /// Three bytes per dot
    Rgb,
}

impl Display {
    pub fn current(&self) -> Option<&'static Frames> {
        // SAFETY: null or a leaked Frames
        unsafe { self.current.load(Ordering::Acquire).as_ref() }
    }
    pub fn clear(&self) {
        self.current.store(std::ptr::null_mut(), Ordering::Release);
    }
    /// Shows a frame. True when the size or the format is not the one of the previous frame.
    pub fn show(&self, width: usize, height: usize, dots: &[u8], kind: Dots) -> bool {
        let format = if kind == Dots::Mono { DISPLAY_LUM32F } else { DISPLAY_SRGB888 };
        if dots.len() != width * height * if kind == Dots::Rgb { 3 } else { 1 } {
            return false;
        }
        let same = |f: &&'static Frames| (f.width, f.height, f.format) == (width, height, format);
        let before = self.current();
        let frames = match before.filter(same) {
            Some(f) => f,
            None => {
                let mut kinds = self.kinds.lock().unwrap();
                match kinds.iter().copied().find(same) {
                    Some(f) => f,
                    // A game that changes the size of its display all the time is no longer followed
                    None => {
                        let size = width * height * if format == DISPLAY_LUM32F { 4 } else { 3 };
                        let used: usize = kinds.iter().map(|f| f.ring.len() * f.last().len()).sum();
                        if kinds.len() >= 32 || used + ring(size) * size > MAX_MEMORY {
                            return false;
                        }
                        let ring = (0..ring(size)).map(|_| UnsafeCell::new(vec![0; size].into_boxed_slice())).collect();
                        let f: &'static Frames = Box::leak(Box::new(Frames { width, height, format, ring, last: AtomicUsize::new(0), number: AtomicU32::new(0) }));
                        kinds.push(f);
                        f
                    }
                }
            }
        };
        let next = (frames.last.load(Ordering::Relaxed) + 1) % frames.ring.len();
        // SAFETY: see Frames
        let out = unsafe { &mut *frames.ring[next].get() };
        match kind {
            Dots::Mono => out.as_chunks_mut::<4>().0.iter_mut().zip(dots).for_each(|(o, d)| *o = (f32::from(d & 15) / 15.0).to_ne_bytes()),
            Dots::Palette => out.as_chunks_mut::<3>().0.iter_mut().zip(dots).for_each(|(o, d)| {
                let color = PALETTE[if d >> 4 == 0 { 16 } else { (d >> 4) as usize }];
                o.iter_mut().zip(color).for_each(|(o, c)| *o = (u32::from(c) * u32::from(d & 15) / 15) as u8);
            }),
            Dots::Rgb => out.copy_from_slice(dots),
        }
        frames.last.store(next, Ordering::Release);
        frames.number.fetch_add(1, Ordering::Release);
        self.current.store(std::ptr::from_ref(frames).cast_mut(), Ordering::Release);
        !before.is_some_and(|b| std::ptr::eq(b, frames))
    }
}

impl Frames {
    pub fn last(&self) -> &[u8] {
        // SAFETY: see Frames
        unsafe { &*self.ring[self.last.load(Ordering::Acquire)].get() }
    }
    pub fn number(&self) -> u32 {
        self.number.load(Ordering::Acquire)
    }
}

// ---- Segments ---------------------------------------------------------------------------------------

pub const CHARACTERS: usize = 16;
type Light = [f32; CHARACTERS * 16];

/// A line of characters: the light of the 16 segments of each one.
pub struct Line {
    ring: UnsafeCell<[Light; 4]>,
    last: AtomicUsize,
    number: AtomicU32,
}
// SAFETY: as Frames
unsafe impl Sync for Line {}

impl Line {
    const fn new() -> Self {
        Self { ring: UnsafeCell::new([[0.0; CHARACTERS * 16]; 4]), last: AtomicUsize::new(0), number: AtomicU32::new(0) }
    }
    /// One bit per segment, in the order of the hardware, which is the one of VPX.
    pub fn set(&self, characters: &[u16; CHARACTERS]) {
        let next = (self.last.load(Ordering::Relaxed) + 1) % 4;
        // SAFETY: see Frames
        let light = unsafe { &mut (*self.ring.get())[next] };
        light.iter_mut().enumerate().for_each(|(i, l)| *l = f32::from(characters[i / 16] >> (i % 16) & 1));
        self.last.store(next, Ordering::Release);
        self.number.fetch_add(1, Ordering::Release);
    }
    /// The same, read back.
    pub fn characters(&self) -> [u16; CHARACTERS] {
        let light = self.light();
        std::array::from_fn(|c| (0..16).filter(|s| light[c * 16 + s] > 0.0).fold(0, |all, s| all | 1 << s))
    }
    pub fn light(&self) -> &Light {
        // SAFETY: see Frames
        unsafe { &(*self.ring.get())[self.last.load(Ordering::Acquire)] }
    }
}

/// Called by VPX, from any thread.
///
/// # Safety
/// The context is a line of HOST.
pub unsafe extern "C" fn segment_state(context: *mut c_void) -> SegDisplayFrame {
    // SAFETY: the context is a line of HOST, given with the display
    let line = unsafe { &*context.cast::<Line>() };
    SegDisplayFrame { frameId: line.number.load(Ordering::Acquire), frame: line.light().as_ptr() }
}

/// Called by VPX, from any thread.
///
/// # Safety
/// The context is a leaked Frames.
pub unsafe extern "C" fn render_frame(context: *mut c_void) -> DisplayFrame {
    // SAFETY: the context is the leaked Frames given with the display
    let frames = unsafe { &*context.cast::<Frames>() };
    DisplayFrame { frameId: frames.number(), frame: frames.last().as_ptr().cast() }
}

/// The tests that use the only HOST take turns.
#[doc(hidden)]
pub fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames() {
        let d = Display { current: AtomicPtr::default(), kinds: Mutex::default() };
        assert!(d.show(2, 1, &[15, 0], Dots::Mono));
        assert!(!d.show(2, 1, &[0, 15], Dots::Mono));
        let f = d.current().unwrap();
        assert_eq!((f.last(), f.number()), (&[0, 0, 0, 0, 0, 0, 128, 63][..], 2));
        assert!(d.show(2, 1, &[0x9f, 0x05], Dots::Palette), "another format");
        assert_eq!(d.current().unwrap().last(), [255, 0, 0, 85, 85, 85]);
        assert!(!d.show(2, 1, &[1], Dots::Palette), "a frame of the wrong size is refused");
        (3..100).for_each(|w| {
            d.show(w, 1, &vec![0; w], Dots::Mono);
        });
        assert_eq!(d.kinds.lock().unwrap().len(), 32, "the memory of VPX is not for a game to fill");
    }

    #[test]
    fn switches_and_clock() {
        let _one = one_at_a_time();
        let h = &*HOST;
        h.reset();
        h.set_switch(16, true);
        h.set_switch(16, true);
        h.set_switch(500, true);
        assert_eq!(h.wait(Duration::ZERO), [(16, true)]);
        assert!(h.switch(16) && !h.switch(17) && !h.switch(500));
        assert!(h.numbering() == Numbering::Unknown);
        h.set_switch(114, true);
        assert!(h.numbering() == Numbering::Matrix);
        h.set_switch(20, true);
        assert!(h.numbering() == Numbering::Plain);
        h.clear_switches();
        h.reset();
        h.set_fence(100.0);
        let start = h.time();
        assert!(start < 1.0);
        std::thread::sleep(Duration::from_millis(5));
        assert!(h.time() == start);
        h.set_fence(100.5);
        assert!((h.time() - start - 0.5).abs() < 1e-9);
        h.set_fence(0.0);
        h.pause(true);
        let t = h.time();
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(h.time(), t);
        h.pause(false);
        std::thread::sleep(Duration::from_millis(5));
        assert!(h.time() > t);
    }
}
