//! Plays a game without VPX: simulate FOLDER PLUGIN_FOLDER SECONDS [SEED] [OUT_FOLDER t1,t2,...]
//!
//! A crude table: a trough, a shooter lane, and targets hit at random. It finds the switches and the coils by their
//! names in the machine file of the game.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::Ordering},
};
use common::{
    files::{Holds, Keeper},
    wire::Start,
};
use game::{
    host::{Frames, HOST},
    python,
};

/// Name -> number of VPinMAME of the items of a section.
fn section(yaml: &str, name: &str, sys11: bool) -> Vec<(String, usize)> {
    let mut items: Vec<(String, usize)> = vec![];
    let mut key = String::new();
    let lines = yaml.lines().skip_while(|l| !l.starts_with(name)).skip(1).take_while(|l| l.is_empty() || l.starts_with([' ', '\t', '#']));
    for l in lines {
        let l = l.split('#').next().unwrap_or("").trim_end();
        let Some((k, v)) = l.trim().split_once(':') else { continue };
        let v = v.trim().trim_matches(['\'', '"']).to_uppercase();
        // name: {number: S11, ...}
        let v = if let Some(i) = v.find("NUMBER:") { v[i + 7..].split([',', '}']).next().unwrap_or("").trim().trim_matches(['\'', '"']).to_owned() } else if k == "number" { v } else { key = k.to_owned(); continue };
        if k != "number" {
            key = k.to_owned();
        }
        let digits: usize = v.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(usize::MAX);
        let n = match v.as_str() {
            "FURM" => 33,
            "FURH" => 34,
            "FULM" => 35,
            "FULH" => 36,
            "FLRM" => 45,
            "FLRH" => 46,
            "FLLM" => 47,
            "FLLH" => 48,
            v if v.starts_with("SF") && sys11 => 80 + 2 * digits,
            v if v.starts_with("SF") => 110 + digits,
            v if v.starts_with('S') && !v.starts_with("SD") && sys11 => (digits / 10 - 1) * 8 + digits % 10,
            _ => digits,
        };
        if n < 128 {
            items.push((key.clone(), n));
        }
    }
    items
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next() * n as f64) as usize % n.max(1)
    }
}

#[derive(Default)]
struct Ball {
    trough: Vec<usize>,
    lane: Option<usize>,
    start: Option<usize>,
    coins: Vec<usize>,
    outlanes: Vec<usize>,
    hits: Vec<usize>,
    /// Switch that holds a ball -> coil that frees it
    holders: HashMap<usize, usize>,
    eject: Vec<usize>,
    launch: Vec<usize>,
    in_trough: usize,
    moving: usize,
    held: Vec<usize>,
    later: Vec<(f64, usize, bool)>,
    arrive: Vec<(f64, bool)>,
    coils: Vec<bool>,
    next: f64,
    count: usize,
    starts: usize,
    fired: HashMap<usize, usize>,
}

impl Ball {
    fn new(yaml: &str) -> Self {
        let sys11 = yaml.to_lowercase().contains("wpcalphanumeric");
        let (switches, coils) = (section(yaml, "PRSwitches", sys11), section(yaml, "PRCoils", sys11));
        let find = |l: &[(String, usize)], words: &[&str]| -> Vec<usize> { l.iter().filter(|(n, _)| words.iter().any(|w| n.to_lowercase().contains(w))).map(|(_, n)| *n).collect() };
        let mut b = Self { trough: find(&switches, &["trough"]), lane: find(&switches, &["shooter", "plunger"]).first().copied(), start: find(&switches, &["start"]).first().copied(), coins: find(&switches, &["coin"]), outlanes: find(&switches, &["outlane"]), eject: find(&coils, &["trough", "ballrelease", "release", "feed"]), launch: find(&coils, &["plunger", "launch"]), coils: vec![false; 64], ..Self::default() };
        let eject = find(&switches, &["trougheject", "troughjam", "outhole"]);
        b.trough.retain(|n| !eject.contains(n));
        let no = ["trough", "coin", "tilt", "door", "exit", "enter", "down", "up", "flipper", "always", "service", "volume", "phantom", "start", "home", "encoder", "opto", "buyin", "buy", "slam", "launch", "fire", "shooter", "plunger", "outhole", "ticket"];
        for (n, i) in &switches {
            let l = n.to_lowercase();
            if no.iter().any(|w| l.contains(w)) && !l.contains("popper") {
                continue;
            }
            let coil = coils.iter().find(|(c, _)| c == n || c.to_lowercase().trim_end_matches("eject") == l);
            match coil {
                Some((_, c)) if ["popper", "eject", "lock", "scoop", "hole", "saucer", "kick"].iter().any(|w| l.contains(w)) => {
                    b.holders.insert(*i, *c);
                }
                _ => b.hits.push(*i),
            }
        }
        b.in_trough = b.trough.len();
        b
    }
    fn trough(&self) {
        for (i, n) in self.trough.iter().enumerate() {
            HOST.set_switch(*n, i < self.in_trough);
        }
    }
    fn pulse(&mut self, n: usize, now: f64, d: f64) {
        HOST.set_switch(n, true);
        self.later.push((now + d, n, false));
        self.count += 1;
    }
    fn in_play(&self) -> usize {
        let lane = self.lane.is_some_and(|l| HOST.switch(l)) as usize;
        self.trough.len().saturating_sub(self.in_trough + self.moving + self.held.len() + lane)
    }
    fn turn(&mut self, now: f64, rng: &mut Rng) {
        for (_, n, on) in self.later.extract_if(.., |l| l.0 <= now) {
            HOST.set_switch(n, on);
        }
        let arrived: Vec<_> = self.arrive.extract_if(.., |a| a.0 <= now).collect();
        for (_, to_lane) in arrived {
            if to_lane && self.lane.is_some_and(|l| HOST.switch(l)) {
                self.arrive.push((now + 0.3, true));
                continue;
            }
            self.moving -= 1;
            match self.lane {
                Some(l) if to_lane => HOST.set_switch(l, true),
                _ if !to_lane => {
                    self.in_trough += 1;
                    self.trough();
                }
                _ => {}
            }
        }
        for n in 1..64 {
            let on = HOST.coils[n].load(Ordering::Relaxed) != 0;
            if on && !self.coils[n] {
                *self.fired.entry(n).or_default() += 1;
                if self.eject.contains(&n) && self.in_trough > 0 {
                    self.in_trough -= 1;
                    self.moving += 1;
                    self.arrive.push((now + 0.4, true));
                    self.trough();
                }
                if self.launch.contains(&n) {
                    self.shoot();
                }
                let freed: Vec<usize> = self.held.iter().copied().filter(|h| self.holders[h] == n).collect();
                for h in freed {
                    self.held.retain(|x| *x != h);
                    self.later.push((now + 0.1, h, false));
                }
            }
            self.coils[n] = on;
        }
        if now < self.next {
            return;
        }
        if self.in_trough == self.trough.len() && self.moving == 0 {
            // No game: a coin, then the start button
            self.next = now + 4.0;
            if let Some(c) = self.coins.first().copied() {
                self.pulse(c, now, 0.1);
            }
            if let Some(s) = self.start {
                self.later.push((now + 1.0, s, true));
                self.later.push((now + 1.2, s, false));
                self.starts += 1;
            }
            // And the last ball of the trough moves a little
            if let Some(l) = self.trough.last().copied() {
                HOST.set_switch(l, false);
                self.later.push((now + 0.1, l, true));
            }
            return;
        }
        if self.lane.is_some_and(|l| HOST.switch(l)) {
            self.next = now + 1.0;
            return self.shoot();
        }
        self.next = now + [0.1, 0.3, 0.6, 1.2][rng.pick(4)];
        if self.in_play() == 0 {
            return;
        }
        let r = rng.next();
        if r < 0.03 {
            if !self.outlanes.is_empty() {
                let n = self.outlanes[rng.pick(self.outlanes.len())];
                self.pulse(n, now, 0.05);
            }
            self.moving += 1;
            self.arrive.push((now + 0.6, false));
        } else if r < 0.12 && !self.holders.is_empty() {
            let mut l: Vec<usize> = self.holders.keys().copied().collect();
            l.sort_unstable();
            let n = l[rng.pick(l.len())];
            if !self.held.contains(&n) {
                self.held.push(n);
                HOST.set_switch(n, true);
                self.count += 1;
            }
        } else if !self.hits.is_empty() {
            let n = self.hits[rng.pick(self.hits.len())];
            self.pulse(n, now, 0.05);
        }
    }
    fn shoot(&self) {
        if let Some(l) = self.lane {
            HOST.set_switch(l, false);
        }
    }
}

fn save(path: &Path, f: &Frames) {
    const Z: usize = 6;
    let (w, h) = (f.width * Z, f.height * Z);
    let mut out = format!("P6 {w} {h} 255\n").into_bytes();
    let dot = |i: usize| -> [u8; 3] {
        if f.format == 1 {
            let v = f32::from_ne_bytes(f.last()[i * 4..i * 4 + 4].try_into().unwrap());
            [(255.0 * v) as u8, (110.0 * v) as u8, 0]
        } else {
            f.last()[i * 3..i * 3 + 3].try_into().unwrap()
        }
    };
    for y in 0..h {
        for x in 0..w {
            out.extend(if x % Z == 0 || y % Z == 0 { [0; 3] } else { dot(y / Z * f.width + x / Z) });
        }
    }
    std::fs::write(path, out).unwrap();
}

fn find_machine(folder: &Path) -> Option<String> {
    if let Some(p) = std::env::var_os("MACHINE") {
        return std::fs::read(p).ok().map(|t| String::from_utf8_lossy(&t).into_owned());
    }
    [".", "config", "shared/config"].iter().flat_map(|d| std::fs::read_dir(folder.join(d)).into_iter().flatten().flatten()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "yaml")).find_map(|p| {
        let t = String::from_utf8_lossy(&std::fs::read(p).ok()?).into_owned();
        t.lines().any(|l| l.starts_with("PRGame")).then_some(t)
    })
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (folder, plugin, seconds) = (PathBuf::from(&a[1]), PathBuf::from(&a[2]), a[3].parse::<f64>().unwrap());
    let given = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let start = Start { folder: folder.clone(), name: "test".into(), plugin, cache: given("CACHE"), python3: given("PYTHON3"), ..Start::default() };
    game::guard::allow(&start);
    // What the plugin does for a game: its folders, and a thread that writes its files
    let folders = [Some((start.folder.clone(), Holds::Data)), start.cache.clone().map(|p| (p, Holds::Converted)), start.python3.clone().map(|p| (p, Holds::Python))];
    let folders: Vec<_> = folders.into_iter().flatten().collect();
    folders.iter().for_each(|(p, _)| std::fs::create_dir_all(p).unwrap());
    game::out::keep_files(Keeper::new(folders.clone()));
    // The same locks as with the plugin, but for the pictures: they go out of the folder of the game
    if a.len() < 6 {
        let mut all = game::guard::Folders::of(&start);
        if cfg!(target_os = "macos") {
            all.write = folders.into_iter().map(|(p, _)| p.canonicalize().unwrap()).collect();
        }
        println!("{}", game::cage::enter(&all).text());
    }
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15 ^ a.get(4).map_or(1, |s| s.parse::<u64>().unwrap()).wrapping_mul(0x2545_f491_4f6c_dd1d));
    let shots: Vec<f64> = a.get(6).map_or(vec![], |s| s.split(',').map(|v| v.parse().unwrap()).collect());
    let out = a.get(5).map(PathBuf::from);
    let table = Arc::new(Mutex::new(Ball::new(&find_machine(&folder).unwrap_or_default())));
    {
        let t = table.lock().unwrap();
        println!("trough {:?} lane {:?} start {:?} eject {:?} launch {:?} holders {:?} targets {}", t.trough, t.lane, t.start, t.eject, t.launch, t.holders, t.hits.len());
        HOST.reset();
        t.trough();
    }
    let me = table.clone();
    let mut left = shots;
    left.reverse();
    let mut speed = std::time::Instant::now();
    let mut turns = 0u32;
    *HOST.table.lock().unwrap() = Some(Box::new(move |now| {
        if turns == 0 {
            speed = std::time::Instant::now();
        }
        turns += 1;
        me.lock().unwrap().turn(now, &mut rng);
        if let Some(t) = left.last().copied().filter(|t| now >= *t) {
            left.pop();
            if let (Some(out), Some(f)) = (&out, HOST.display.current()) {
                save(&out.join(format!("{t:07.1}.ppm")), f);
            }
        }
        if now >= seconds {
            println!("{now:.0} s played, {:.2} ms per turn", speed.elapsed().as_secs_f64() * 1000.0 / f64::from(turns));
            HOST.ask_stop();
        }
    }));
    game::audio::MIXER.lock().unwrap().reset(48000.0);
    let ended = match python::deep(move || python::run(&start)) {
        Some(Ok(())) => true,
        Some(Err(e)) => {
            println!("The game stopped: {e}");
            false
        }
        None => false,
    };
    let t = table.lock().unwrap();
    let frames = HOST.display.current().map_or((0, 0, 0), |f| (f.width, f.height, f.number()));
    println!("ended {ended}; starts {}, hits {}, display {frames:?}, coils fired {:?}", t.starts, t.count, t.fired.iter().collect::<std::collections::BTreeMap<_, _>>());
}
