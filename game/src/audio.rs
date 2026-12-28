//! The sound of the game: what `pygame.mixer` does, mixed here and sent to the plugin as one stream.
use std::{
    collections::HashMap,
    io::{Cursor, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use crate::{host::HOST, out};
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    formats::{FormatOptions, TrackType, probe::Hint},
    io::{MediaSource, MediaSourceStream},
    meta::MetadataOptions,
};

fn trace(what: &str, path: &Path, volume: f32) {
    if *common::host::TRACE {
        crate::log(crate::Level::Info, &format!("{:8.3} {what} {} at {volume:.2}", HOST.time(), path.display()));
    }
}

/// A sound file, decoded while it plays.
pub struct Clip {
    samples: Mutex<Vec<[i16; 2]>>,
    rate: Mutex<f64>,
    done: AtomicBool,
}

impl Clip {
    /// Starts to read a file, in its own thread.
    fn open(path: &Path) -> Arc<Self> {
        let clip = Arc::new(Self { samples: Mutex::default(), rate: Mutex::new(44100.0), done: AtomicBool::new(false) });
        let (path, out) = (path.to_owned(), clip.clone());
        let work = move || {
            if let Err(e) = decode(&path, |rate, frames| {
                *out.rate.lock().unwrap() = rate;
                out.samples.lock().unwrap().extend_from_slice(frames);
                Arc::strong_count(&out) > 1 // Nobody listens anymore
            }) {
                crate::log(crate::Level::Warning, &format!("sound {}: {e}", path.display()));
            }
            out.done.store(true, Ordering::Release);
        };
        if std::thread::Builder::new().name("sound".into()).spawn(work).is_err() {
            clip.done.store(true, Ordering::Release);
        }
        clip
    }
    fn size(&self) -> usize {
        self.samples.lock().unwrap().len() * 4
    }
}

/// Opens a sound file. Some programs wrote more than the format in the header of their WAV files: symphonia refuses them.
fn open(path: &Path) -> std::io::Result<Box<dyn MediaSource>> {
    if !crate::guard::may_read(path) {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let mut file = std::fs::File::open(path)?;
    let mut head = Vec::new();
    file.by_ref().take(36).read_to_end(&mut head)?;
    if head.len() == 36 && head.starts_with(b"RIFF") && &head[8..16] == b"WAVEfmt " && head[20..22] == [1, 0] {
        let size = u32::from_le_bytes([head[16], head[17], head[18], head[19]]);
        if size > 18 {
            let mut rest = Vec::new();
            file.seek(SeekFrom::Start(20 + u64::from(size)))?;
            file.read_to_end(&mut rest)?;
            head[16..20].copy_from_slice(&16u32.to_le_bytes());
            head.extend(rest);
            let all = (head.len() - 8) as u32;
            head[4..8].copy_from_slice(&all.to_le_bytes());
            return Ok(Box::new(Cursor::new(head)));
        }
    }
    file.rewind()?;
    Ok(Box::new(file))
}

/// Decodes a file, giving its frames bit by bit until `each` says no.
fn decode(path: &Path, mut each: impl FnMut(f64, &[[i16; 2]]) -> bool) -> Result<(), Box<dyn std::error::Error>> {
    let source = MediaSourceStream::new(open(path)?, Default::default());
    let mut format = symphonia::default::get_probe().probe(&Hint::new(), source, FormatOptions::default(), MetadataOptions::default())?;
    let track = format.default_track(TrackType::Audio).ok_or("no sound in it")?;
    let id = track.id;
    let parameters = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("no sound in it")?;
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(parameters, &AudioDecoderOptions::default())?;
    let (mut interleaved, mut frames) = (Vec::<i16>::new(), Vec::new());
    // A file cut short plays up to where it is cut
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != id {
            continue;
        }
        let Ok(audio) = decoder.decode(&packet) else { continue };
        let (channels, rate) = (audio.spec().channels().count().max(1), f64::from(audio.spec().rate()));
        interleaved.clear();
        audio.copy_to_vec_interleaved(&mut interleaved);
        frames.clear();
        frames.extend(interleaved.chunks_exact(channels).map(|f| [f[0], f[(channels > 1) as usize]]));
        if !each(rate, &frames) {
            break;
        }
    }
    Ok(())
}

/// Length of a file in seconds.
pub fn length(path: &Path) -> Option<f64> {
    let source = MediaSourceStream::new(open(path).ok()?, Default::default());
    let format = symphonia::default::get_probe().probe(&Hint::new(), source, FormatOptions::default(), MetadataOptions::default()).ok()?;
    let track = format.default_track(TrackType::Audio)?;
    let known = track.num_frames.zip(track.codec_params.as_ref().and_then(|p| p.audio()).and_then(|p| p.sample_rate));
    if let Some((n, rate)) = known {
        return Some(n as f64 / f64::from(rate));
    }
    let mut seconds = 0.0;
    decode(path, |rate, frames| {
        seconds += frames.len() as f64 / rate;
        true
    })
    .ok()?;
    Some(seconds)
}

struct Voice {
    path: PathBuf,
    clip: Arc<Clip>,
    at: f64,
    volume: f32,
    /// Times to play again; negative: for ever.
    loops: i64,
    /// Seconds left, when the length was limited.
    left: Option<f64>,
    fade: f32,
    fade_step: f32,
}

impl Voice {
    fn new(path: &Path, clip: Arc<Clip>, volume: f32, loops: i64, fade_ms: u64, rate: f64) -> Self {
        let fade_step = if fade_ms > 0 { (1000.0 / (fade_ms as f64 * rate)) as f32 } else { 0.0 };
        Self { path: path.to_owned(), clip, at: 0.0, volume, loops, left: None, fade: if fade_ms > 0 { 0.0 } else { 1.0 }, fade_step }
    }
    fn fade_out(&mut self, ms: u64, rate: f64) {
        self.fade_step = -((1000.0 / (ms.max(1) as f64 * rate)) as f32) * self.fade.max(0.01);
    }

    /// Adds the voice to a block; false when it is over.
    fn mix(&mut self, out: &mut [[f32; 2]], rate: f64, gain: f32) -> bool {
        let step = *self.clip.rate.lock().unwrap() / rate;
        let done = self.clip.done.load(Ordering::Acquire);
        let samples = self.clip.samples.lock().unwrap();
        let end = samples.len() as f64;
        for o in out {
            if self.at + 2.0 >= end && !done {
                return true; // Not decoded yet: wait
            }
            if self.at >= end {
                if self.loops == 0 || samples.is_empty() {
                    return false;
                }
                self.loops -= (self.loops > 0) as i64;
                self.at %= end;
            }
            self.fade += self.fade_step;
            if self.fade >= 1.0 {
                (self.fade, self.fade_step) = (1.0, 0.0);
            } else if self.fade <= 0.0 && self.fade_step < 0.0 {
                return false;
            }
            if let Some(left) = &mut self.left {
                *left -= 1.0 / rate;
                if *left <= 0.0 {
                    return false;
                }
            }
            let (i, t) = (self.at as usize, self.at.fract() as f32);
            let g = gain * self.volume * self.fade.max(0.0) / 32768.0;
            if t == 0.0 && step == 1.0 {
                for (o, v) in o.iter_mut().zip(samples[i]) {
                    *o += f32::from(v) * g;
                }
            } else {
                // Four points around the position (Catmull-Rom)
                let p = |d: isize| samples[(i as isize + d).clamp(0, samples.len() as isize - 1) as usize];
                let (a, b, c, d) = (p(-1), p(0), p(1), p(2));
                for (k, o) in o.iter_mut().enumerate() {
                    let [a, b, c, d] = [a[k], b[k], c[k], d[k]].map(f32::from);
                    *o += (b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))) * g;
                }
            }
            self.at += step;
        }
        true
    }
}

const CACHE: usize = 200 << 20;

/// Eight channels and a music, like `pygame.mixer`.
pub struct Mixer {
    rate: f64,
    clips: HashMap<PathBuf, (Arc<Clip>, u64)>,
    uses: u64,
    channels: Vec<Option<Voice>>,
    music: Option<Voice>,
    music_volume: f32,
    paused: bool,
    music_paused: bool,
    /// Gain of the limiter
    limit: f32,
}

impl Default for Mixer {
    fn default() -> Self {
        Self { rate: 48000.0, clips: HashMap::new(), uses: 0, channels: (0..8).map(|_| None).collect(), music: None, music_volume: 1.0, paused: false, music_paused: false, limit: 1.0 }
    }
}

impl Mixer {
    /// Forgets everything, for a game at this sample rate.
    pub fn reset(&mut self, rate: f64) {
        *self = Self { rate, ..Self::default() };
    }
    pub fn rate(&self) -> f64 {
        self.rate
    }
    fn clip(&mut self, path: &Path) -> Arc<Clip> {
        self.uses += 1;
        if let Some((clip, used)) = self.clips.get_mut(path) {
            *used = self.uses;
            return clip.clone();
        }
        let mut size: usize = self.clips.values().map(|(c, _)| c.size()).sum();
        while size > CACHE {
            let Some(oldest) = self.clips.iter().filter(|(_, (c, _))| Arc::strong_count(c) == 1).min_by_key(|(_, (_, u))| *u).map(|(p, _)| p.clone()) else { break };
            size -= self.clips.remove(&oldest).map_or(0, |(c, _)| c.size());
        }
        let clip = Clip::open(path);
        self.clips.insert(path.to_owned(), (clip.clone(), self.uses));
        clip
    }

    pub fn set_channels(&mut self, n: usize) {
        self.channels.resize_with(n.clamp(1, 256), || None);
    }
    /// Plays on a free channel, or on the given one; None when they are all busy.
    pub fn play(&mut self, path: &Path, volume: f32, loops: i64, max_ms: u64, fade_ms: u64, channel: Option<usize>) -> Option<usize> {
        trace("sound", path, volume);
        let n = channel.or_else(|| self.channels.iter().position(Option::is_none)).filter(|n| *n < self.channels.len())?;
        let mut voice = Voice::new(path, self.clip(path), volume, loops, fade_ms, self.rate);
        voice.left = (max_ms > 0).then_some(max_ms as f64 / 1000.0);
        self.channels[n] = Some(voice);
        Some(n)
    }
    pub fn stop(&mut self, path: &Path, fade_ms: u64) {
        for n in 0..self.channels.len() {
            if self.channels[n].as_ref().is_some_and(|v| v.path == path) {
                self.stop_channel(n, fade_ms);
            }
        }
    }
    pub fn stop_channel(&mut self, n: usize, fade_ms: u64) {
        let rate = self.rate;
        if let Some(c) = self.channels.get_mut(n) {
            match c {
                Some(v) if fade_ms > 0 => v.fade_out(fade_ms, rate),
                _ => *c = None,
            }
        }
    }
    pub fn stop_all(&mut self, fade_ms: u64) {
        (0..self.channels.len()).for_each(|n| self.stop_channel(n, fade_ms));
    }
    pub fn set_volume(&mut self, path: &Path, volume: f32) {
        self.channels.iter_mut().flatten().filter(|v| v.path == path).for_each(|v| v.volume = volume);
    }
    pub fn set_channel_volume(&mut self, n: usize, volume: f32) {
        if let Some(Some(v)) = self.channels.get_mut(n) {
            v.volume = volume;
        }
    }
    pub fn channel_busy(&self, n: usize) -> bool {
        self.channels.get(n).is_some_and(Option::is_some)
    }
    /// Channels playing this file.
    pub fn playing(&self, path: &Path) -> usize {
        self.channels.iter().flatten().filter(|v| v.path == path).count()
    }
    pub fn busy(&self) -> bool {
        self.channels.iter().any(Option::is_some)
    }
    /// Something to hear now.
    pub fn sounding(&self) -> bool {
        (!self.paused && self.busy()) || (!self.music_paused && self.music.is_some())
    }
    pub fn pause(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Gets a music ready, so that it starts at once.
    pub fn music_load(&mut self, path: &Path) {
        self.music = None;
        self.clip(path);
    }
    pub fn music_play(&mut self, path: &Path, loops: i64, start: f64, fade_ms: u64) {
        trace("music", path, self.music_volume);
        let clip = self.clip(path);
        let mut voice = Voice::new(path, clip, 1.0, loops, fade_ms, self.rate);
        voice.at = start.max(0.0) * *voice.clip.rate.lock().unwrap();
        self.music = Some(voice);
        self.music_paused = false;
    }
    pub fn music_stop(&mut self, fade_ms: u64) {
        if let Some(v) = &self.music {
            trace("music stops", &v.path, self.music_volume);
        }
        let rate = self.rate;
        match &mut self.music {
            Some(v) if fade_ms > 0 => v.fade_out(fade_ms, rate),
            m => *m = None,
        }
    }
    pub fn music_pause(&mut self, paused: bool) {
        self.music_paused = paused;
    }
    pub fn music_volume(&mut self, volume: f32) {
        self.music_volume = volume.clamp(0.0, 1.0);
    }
    pub fn music_busy(&self) -> bool {
        self.music.is_some()
    }
    pub fn music_position(&self) -> Option<f64> {
        self.music.as_ref().map(|v| v.at / *v.clip.rate.lock().unwrap())
    }

    /// Fills the next block; false when there is nothing to hear.
    pub fn mix(&mut self, out: &mut [[f32; 2]]) -> bool {
        out.fill([0.0; 2]);
        let mut heard = false;
        if !self.paused {
            for c in &mut self.channels {
                if let Some(v) = c {
                    heard = true;
                    if !v.mix(out, self.rate, 1.0) {
                        *c = None;
                    }
                }
            }
        }
        if let Some(v) = &mut self.music
            && !self.music_paused
        {
            heard = true;
            if !v.mix(out, self.rate, self.music_volume) {
                self.music = None;
            }
        }
        // Several loud sounds at once would saturate: go down at once, come back slowly
        for f in out {
            let peak = f[0].abs().max(f[1].abs()) * self.limit;
            self.limit = if peak > 0.98 { self.limit * 0.98 / peak } else { (self.limit + 0.000_02).min(1.0) };
            f[0] *= self.limit;
            f[1] *= self.limit;
        }
        heard
    }
}

pub static MIXER: LazyLock<Mutex<Mixer>> = LazyLock::new(Mutex::default);

/// Mixes ahead of what is heard, until the game stops.
pub fn play(recorded: bool) {
    const BLOCK: f64 = 0.01;
    /// VPX takes the blocks once per frame: this is what it needs not to run dry
    const AHEAD: f64 = 0.05;
    let stopped = || HOST.stop.load(Ordering::Acquire);
    let rate = MIXER.lock().unwrap().rate();
    let block = || vec![[0.0; 2]; (rate * BLOCK) as usize];
    if recorded {
        // At the pace of the game: the plugin writes it in a file
        let mut written = 0.0;
        while !stopped() {
            while written < HOST.time() {
                let mut block = block();
                MIXER.lock().unwrap().mix(&mut block);
                out::sound(Some(&block));
                written += BLOCK;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        return;
    }
    let (mut start, mut sent, mut silent) = (Instant::now(), 0.0, 1.0);
    while !stopped() {
        if silent >= 1.0 {
            // Nothing to hear for a while: sends nothing, then starts afresh, as the clock of the sound card is not ours
            if HOST.paused() || !MIXER.lock().unwrap().sounding() {
                std::thread::sleep(Duration::from_millis(4));
                continue;
            }
            (start, sent, silent) = (Instant::now(), 0.0, 0.0);
        }
        while sent < start.elapsed().as_secs_f64() + AHEAD {
            let mut block = block();
            let heard = !HOST.paused() && MIXER.lock().unwrap().mix(&mut block);
            silent = if heard { 0.0 } else { silent + BLOCK };
            sent += BLOCK;
            out::sound(Some(&block));
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    out::sound(None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(name: &str, rate: u32, channels: u16, samples: &[i16]) -> PathBuf {
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut b = b"RIFF".to_vec();
        b.extend((36 + data.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt \x10\0\0\0\x01\0");
        b.extend(channels.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * u32::from(channels) * 2).to_le_bytes());
        b.extend((channels * 2).to_le_bytes());
        b.extend(b"\x10\0data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        let p = std::env::temp_dir().join(format!("{}-{name}.wav", std::process::id()));
        std::fs::write(&p, b).unwrap();
        p
    }
    /// Mixes until the end, waiting for the decoder.
    fn render(m: &mut Mixer, seconds: f64) -> Vec<[f32; 2]> {
        for (c, _) in m.clips.values() {
            while !c.done.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
        }
        let mut out = vec![[0.0; 2]; (seconds * m.rate) as usize];
        m.mix(&mut out);
        out
    }
    fn mixer(rate: f64) -> Mixer {
        let mut m = Mixer::default();
        m.reset(rate);
        m
    }

    #[test]
    fn plays_mono_on_both_sides_and_ends() {
        let p = wav("mono", 8000, 1, &[16384; 800]);
        let mut m = mixer(8000.0);
        assert_eq!(m.play(&p, 0.5, 0, 0, 0, None), Some(0));
        let out = render(&mut m, 0.2);
        assert_eq!(out[10], [0.25, 0.25]);
        assert_eq!(out[900], [0.0, 0.0]);
        assert!(!m.busy());
        assert!((length(&p).unwrap() - 0.1).abs() < 1e-6);
    }

    #[test]
    fn accepts_a_header_with_more_than_the_format() {
        let p = wav("long-header", 8000, 1, &[16384; 800]);
        let mut b = std::fs::read(&p).unwrap();
        b[16] = 26;
        b.splice(36..36, [8, 0, 8, 7, 9, 32, 49, 18, 1, 32]);
        std::fs::write(&p, b).unwrap();
        let mut m = mixer(8000.0);
        m.play(&p, 1.0, 0, 0, 0, None);
        assert_eq!(render(&mut m, 0.2)[799..801], [[0.5, 0.5], [0.0, 0.0]]);
        assert!((length(&p).unwrap() - 0.1).abs() < 1e-6);
    }

    #[test]
    fn keeps_the_pitch_at_another_rate() {
        let tone: Vec<i16> = (0..22050).map(|i| ((f64::from(i) * 440.0 * std::f64::consts::TAU / 22050.0).sin() * 8000.0) as i16).collect();
        let p = wav("tone", 22050, 1, &tone);
        let mut m = mixer(48000.0);
        m.play(&p, 1.0, 0, 0, 0, None);
        let out = render(&mut m, 1.0);
        let crossings = out.windows(2).filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0).count();
        assert!((438..=441).contains(&crossings), "{crossings}");
        // And the wave stays clean between the points
        let worst = out[100..40000].iter().enumerate().map(|(i, f)| (f64::from(f[0]) - (f64::from(i as u32 + 100) * 440.0 * std::f64::consts::TAU / 48000.0).sin() * 8000.0 / 32768.0).abs()).fold(0.0, f64::max);
        assert!(worst < 0.002, "{worst}");
    }

    #[test]
    fn loops_music_fades_and_limits() {
        let p = wav("loop", 8000, 2, &[32000; 1600]);
        let mut m = mixer(8000.0);
        m.music_play(&p, -1, 0.0, 0);
        m.music_volume(0.5);
        assert!((render(&mut m, 0.5)[3999][0] - 0.488).abs() < 0.01 && m.music_busy());
        m.music_stop(100);
        render(&mut m, 0.2);
        assert!(!m.music_busy());
        for _ in 0..8 {
            assert!(m.play(&p, 1.0, 0, 0, 0, None).is_some());
        }
        assert_eq!(m.play(&p, 1.0, 0, 0, 0, None), None, "all the channels are busy");
        assert!(render(&mut m, 0.05).iter().all(|f| f[0].abs() <= 0.99));
        m.stop(&p, 0);
        assert!(!m.busy());
    }
}
