//! The game that runs: its program, and the threads that talk to it. The script of the table never waits for it.
use crate::{
    journal::{Journal, Said},
    launch::{self, Order, Process},
    plugin,
};
use common::{
    Level,
    files::{Ask, Holds, Keeper},
    host::{HOST, Numbering, SWITCHES},
    log,
    wire::{FromGame, Start, ToGame},
};
use std::{
    io::{BufRead, BufReader, BufWriter, Read, Write},
    sync::{Arc, Condvar, Mutex, atomic::Ordering, mpsc},
    time::{Duration, Instant},
};

/// A game that writes more than this in the log has nothing more to say.
const MAX_LINES: u32 = 20_000;
const MAX_LOG: usize = 4 << 20;

struct Running {
    process: Arc<Mutex<Process>>,
    threads: Vec<std::thread::JoinHandle<()>>,
}
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
static ALIVE: Mutex<bool> = Mutex::new(false);
static ENDED: Condvar = Condvar::new();

pub fn is_running() -> bool {
    *ALIVE.lock().unwrap()
}

/// Where the plugin writes for a game, and what.
fn keeper(start: &Start) -> Keeper {
    let folders = [(Some(&start.folder), Holds::Data), (start.cache.as_ref(), Holds::Converted), (start.python3.as_ref(), Holds::Python)];
    Keeper::new(folders.into_iter().filter_map(|(p, h)| Some((p?.clone(), h))).inspect(|(p, _)| {
        let _ = std::fs::create_dir_all(p);
    }))
}

/// What a game may use: it reads its folders and the one of the plugin.
pub fn order(start: &Start) -> Order {
    let mut read: Vec<_> = [Some(&start.plugin), start.cache.as_ref(), start.python3.as_ref()].into_iter().flatten().cloned().collect();
    // A game that is a Python package is imported from the folder above
    if start.folder.join("__init__.py").is_file() {
        read.extend(start.folder.parent().map(Into::into));
    }
    Order { program: launch::program(&start.plugin), folder: start.folder.clone(), read, memory: launch::MEMORY, more: vec![] }
}

/// Starts a game. `HOST` must be ready.
pub fn start(start: Start, journal: Option<Journal>, record: Option<std::fs::File>) -> Result<(), String> {
    run(&order(&start), start, journal, record)
}
pub fn run(order: &Order, start: Start, journal: Option<Journal>, record: Option<std::fs::File>) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("The program of the game did not start: {e}");
    let mut keeper = keeper(&start); // First: the system opens to the game the folders that are there
    let mut program = launch::launch(order).map_err(failed)?;
    let (Some(input), Some(output), errors) = (program.input.take(), program.output.take(), program.errors.take()) else { return Err("The program of the game has no pipe".into()) };
    *ALIVE.lock().unwrap() = true;
    let process = Arc::new(Mutex::new(program.process));
    let (of_reader, of_watcher, memory) = (process.clone(), process.clone(), order.memory);
    // A game waits for the answer before it asks again: there is never more than one question
    let (ask, asked) = mpsc::sync_channel(1);
    let rate = start.rate;
    let mut threads = vec![];
    let mut thread = |name: &str, work: Box<dyn FnOnce() + Send>| {
        if let Ok(t) = std::thread::Builder::new().name(format!("P-ROC game {name}")).spawn(work) {
            threads.push(t);
        }
    };
    thread("input", Box::new(move || tell(input, start)));
    thread("output", Box::new(move || {
        listen(output, rate, journal, record, &ask);
        drop(ask);
        end(&of_reader);
    }));
    thread("files", Box::new(move || {
        for ask in asked {
            let answer = keeper.answer(&ask);
            // The game waits, not VPX: neither while it plays, nor when it ends the game
            let until = Instant::now() + keeper.delay();
            while is_running() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            if !HOST.answer(answer) {
                break; // It does not read the answers: the next question ends it
            }
        }
    }));
    thread("limits", Box::new(move || watch(&of_watcher, memory)));
    if let Some(errors) = errors {
        thread("errors", Box::new(move || BufReader::new(errors.take(256 << 10)).lines().map_while(Result::ok).for_each(|l| log(Level::Warning, &one_line(&l)))));
    }
    *RUNNING.lock().unwrap() = Some(Running { process, threads });
    Ok(())
}

/// The output is closed: the program has ended, or is about to. Nobody waits for one that does not.
fn end(process: &Mutex<Process>) {
    let mut code = None;
    for turn in 0..100 {
        if let Some(c) = process.lock().unwrap().ended() {
            code = c;
            break;
        }
        if turn == 60 {
            process.lock().unwrap().kill();
        }
        std::thread::sleep(Duration::from_millis(if turn < 10 { 5 } else { 50 }));
    }
    match code {
        Some(0 | 1) => {} // 1: the game has said why
        Some(c) => log(Level::Error, &format!("The program of the game ended with code {c} (0x{c:x})")),
        None if HOST.stop.load(Ordering::Acquire) => {}
        None => log(Level::Error, "The program of the game crashed"),
    }
    *ALIVE.lock().unwrap() = false;
    ENDED.notify_all();
}

/// Stops the game: it has a few seconds to save its scores.
pub fn stop(wait: Duration) {
    HOST.ask_stop();
    let Some(running) = RUNNING.lock().unwrap().take() else { return };
    let slow = *ENDED.wait_timeout_while(ALIVE.lock().unwrap(), wait, |alive| *alive).unwrap().0;
    if slow {
        log(Level::Warning, "The P-ROC game was slow to stop: it was ended");
        running.process.lock().unwrap().kill();
    }
    for t in running.threads {
        let _ = t.join();
    }
}

/// Ends a game that takes too much memory, where the system does not refuse it.
fn watch(process: &Mutex<Process>, most: u64) {
    loop {
        let alive = ENDED.wait_timeout_while(ALIVE.lock().unwrap(), Duration::from_millis(50), |alive| *alive).unwrap();
        if !*alive.0 {
            return;
        }
        drop(alive);
        let mut process = process.lock().unwrap();
        let taken = process.memory();
        if taken > most {
            log(Level::Error, &format!("The game was stopped: it takes too much of the memory ({} MB)", taken >> 20));
            HOST.ask_stop();
            process.kill();
            return;
        }
    }
}

/// How much a game may send in a hundredth of a second. Far above what the largest ones do: beyond, it waits.
struct Pace {
    since: Instant,
    messages: u32,
    bytes: usize,
}
impl Pace {
    const MESSAGES: u32 = 200;
    const BYTES: usize = 8 << 20;
    const TURN: Duration = Duration::from_millis(10);

    fn new() -> Self {
        Self { since: Instant::now(), messages: 0, bytes: 0 }
    }
    fn count(&mut self, bytes: usize) {
        self.messages += 1;
        self.bytes += bytes;
        if self.messages >= Self::MESSAGES || self.bytes >= Self::BYTES {
            std::thread::sleep(Self::TURN.saturating_sub(self.since.elapsed()));
            *self = Self::new();
        }
    }
}

/// A game writes one line at a time, without the codes of a terminal: it cannot make a line that looks like one of VPX.
fn one_line(text: &str) -> String {
    text.trim_end().chars().map(|c| if c.is_control() && c != '\t' { ' ' } else { c }).collect()
}

/// Counts what is read.
struct Counted<R>(R, usize);
impl<R: Read> Read for Counted<R> {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(to)?;
        self.1 += n;
        Ok(n)
    }
}

/// Tells the game what changes on the table.
fn tell(input: Box<dyn Write + Send>, start: Start) {
    launch::survive_closed_pipes();
    let mut to = BufWriter::new(input);
    let mut numbering = HOST.numbering();
    let mut first = vec![ToGame::Start(Box::new(start)), ToGame::Switches((0..SWITCHES).map(|n| HOST.switch(n)).collect()), ToGame::Numbering(numbering), ToGame::Pause(HOST.paused())];
    loop {
        let news = HOST.news(Duration::from_millis(50));
        let mut all = std::mem::take(&mut first);
        all.extend(news.paused.map(ToGame::Pause));
        all.extend(news.fence.map(ToGame::Fence));
        all.extend(news.answers.into_iter().map(ToGame::Done));
        all.extend(news.switches.into_iter().map(|(n, on)| ToGame::Switch(n, on)));
        if news.numbering != numbering && news.numbering != Numbering::Unknown {
            numbering = news.numbering;
            all.push(ToGame::Numbering(numbering));
        }
        let stop = HOST.stop.load(Ordering::Acquire);
        if stop {
            all.push(ToGame::Stop);
        }
        if all.is_empty() {
            if is_running() { continue } else { return }
        }
        if all.iter().try_for_each(|m| m.write(&mut to)).and_then(|()| to.flush()).is_err() || stop {
            break;
        }
    }
    // It saves its scores. The pipe stays open until it has ended: closed, it would mean that VPX is gone
    while is_running() {
        for a in HOST.answers(Duration::from_millis(20)) {
            let _ = ToGame::Done(a).write(&mut to).and_then(|()| to.flush());
        }
    }
}

/// Does what the game asks, until it ends. Nothing it sends may harm VPX: neither its content, nor its quantity.
fn listen(output: Box<dyn Read + Send>, rate: f64, journal: Option<Journal>, mut record: Option<std::fs::File>, files: &mpsc::SyncSender<Ask>) {
    let mut from = Counted(BufReader::with_capacity(64 << 10, output), 0);
    let (began, mut lines, mut written, mut heard) = (Instant::now(), 0, 0, 0.0);
    let (mut pace, mut second, mut sizes, mut silent) = (Pace::new(), Instant::now(), 0, false);
    loop {
        let message = match FromGame::read(&mut from) {
            Ok(Some(message)) => message,
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                log(Level::Error, &format!("The game was stopped: {e}"));
                HOST.ask_stop();
                return;
            }
            Ok(None) | Err(_) => return,
        };
        pace.count(std::mem::take(&mut from.1));
        if second.elapsed() > Duration::from_secs(1) {
            (second, sizes) = (Instant::now(), 0);
        }
        match message {
            FromGame::Log(level, text) => {
                if silent {
                    continue;
                }
                (lines, written) = (lines + 1, written + text.len());
                silent = lines > MAX_LINES || written > MAX_LOG;
                log(level, &if silent { "The game writes too much: the rest is left out".into() } else { one_line(&text) });
            }
            FromGame::Note(line) => match journal.as_ref().map(|j| j.say(&one_line(&line))) {
                Some(Said::Closed) => log(Level::Warning, "The game says too much: its own log is closed"),
                Some(Said::RunAway) => {
                    log(Level::Error, "The game was stopped: it runs away, thousands of lines per second in its log");
                    HOST.ask_stop();
                    return;
                }
                _ => {}
            },
            FromGame::Outputs { coils, lamps, gi } => HOST.set_outputs(&coils, &lamps, &gi),
            FromGame::Frame { width, height, kind, dots } => {
                // Each new size makes VPX and the other plugins look for the display again
                let same = HOST.display.current().is_some_and(|f| (f.width, f.height) == (width, height));
                if (same || sizes < 10) && HOST.display.show(width, height, &dots, kind) {
                    sizes += 1;
                    plugin::display_changed();
                }
            }
            FromGame::Segments(all) => {
                HOST.segments.iter().zip(&all).for_each(|(l, c)| l.set(c));
                plugin::segments_used();
            }
            FromGame::Sound(Some(block)) => {
                if let Some(file) = &mut record {
                    // For the videos made by VPX, that have no sound: 32 bit floats, stereo
                    let bytes: Vec<u8> = block.iter().flatten().flat_map(|v| v.to_ne_bytes()).collect();
                    let _ = file.write_all(&bytes);
                    continue;
                }
                // VPX keeps what it has not played yet: no more than the time that passes, in blocks of a decent size
                heard += block.len() as f64 / rate;
                if block.len() >= 32 && heard < began.elapsed().as_secs_f64() * 1.05 + 2.0 {
                    plugin::send_sound(rate, Some(block));
                }
            }
            FromGame::Sound(None) => plugin::send_sound(rate, None),
            FromGame::File(ask) => {
                if files.try_send(ask).is_err() {
                    log(Level::Error, "The game was stopped: it asks for files without waiting for the answers");
                    HOST.ask_stop();
                    return;
                }
            }
        }
    }
}
