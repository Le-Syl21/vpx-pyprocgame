//! How the plugin and the program of a game talk: messages through the two pipes of the program.
//!
//! A message is its length (4 bytes), its kind (1 byte) and its content. The plugin trusts nothing of what a game sends:
//! a message that is too long or badly made ends the game.
use crate::{
    Level,
    files::{Answer, Ask, How, Refusal},
    host::{CHARACTERS, COILS, Dots, GI, LAMPS, Numbering, SWITCHES},
};
use std::{
    ffi::OsString,
    io::{self, Read, Write},
    path::PathBuf,
};

/// The largest frame of a game, in dots.
pub const MAX_SIDE: usize = 4096;
pub const MAX_DOTS: usize = 1920 * 1200;
/// Sound: 10 ms at 96 kHz, with room to spare.
pub const MAX_BLOCK: usize = 4096;
const MAX_TEXT: usize = 64 << 10;
/// A piece of a file.
pub const MAX_PIECE: usize = 1 << 20;
const MAX_FROM_GAME: usize = MAX_DOTS * 3 + 16;
const MAX_TO_GAME: usize = 1 << 20;

/// The game to play: the first message.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Start {
    /// Folder of the game, the only one it may change
    pub folder: PathBuf,
    /// Name given by the table (`cGameName`)
    pub name: String,
    /// Folder of the plugin
    pub plugin: PathBuf,
    /// Where the converted sources of this game are kept
    pub cache: Option<PathBuf>,
    /// Where the Python 3 version of the game is left, for who wants to change it
    pub python3: Option<PathBuf>,
    /// The table numbers its switches and lamps like the manual of a System 11
    pub sys11: bool,
    /// Rate of the sound
    pub rate: f64,
    /// The sound is written at the pace of the game, faster or slower than the clock (for the videos made by VPX)
    pub recorded: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToGame {
    Start(Box<Start>),
    /// All the switches, before the first change
    Switches(Vec<bool>),
    Switch(usize, bool),
    Numbering(Numbering),
    Pause(bool),
    Fence(f64),
    Stop,
    /// About the file the game has just asked for
    Done(Answer),
}

#[derive(Debug, PartialEq)]
pub enum FromGame {
    /// For the log of VPX
    Log(Level, String),
    /// For the log of the game itself, that the plugin writes
    Note(String),
    Outputs { coils: Vec<u8>, lamps: Vec<u8>, gi: Vec<u8> },
    Frame { width: usize, height: usize, kind: Dots, dots: Vec<u8> },
    Segments([[u16; CHARACTERS]; 2]),
    /// A block of sound, or its end
    Sound(Option<Vec<[f32; 2]>>),
    /// A file to write
    File(Ask),
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("bad message: {what}"))
}

/// Reads a message: its kind and its content. None at the end.
fn read_raw(from: &mut impl Read, max: usize) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut head = [0; 5];
    match from.read_exact(&mut head[..1]) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        r => r?,
    }
    from.read_exact(&mut head[1..])?;
    let [a, b, c, d, kind] = head;
    let size = u32::from_le_bytes([a, b, c, d]) as usize;
    if size > max {
        return Err(bad("too long"));
    }
    let mut content = vec![0; size];
    from.read_exact(&mut content)?;
    Ok(Some((kind, content)))
}

fn write_raw(to: &mut impl Write, kind: u8, parts: &[&[u8]]) -> io::Result<()> {
    let size: usize = parts.iter().map(|p| p.len()).sum();
    let size = u32::try_from(size).map_err(|_| bad("too long"))?;
    let [a, b, c, d] = size.to_le_bytes();
    to.write_all(&[a, b, c, d, kind])?;
    parts.iter().try_for_each(|p| to.write_all(p))
}

/// Takes a message apart.
struct Parts<'a>(&'a [u8]);
impl<'a> Parts<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n).ok_or_else(|| bad("too short"))?;
        self.0 = b;
        Ok(a)
    }
    fn byte(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn number(&mut self) -> io::Result<usize> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize)
    }
    fn long(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn text(&mut self) -> io::Result<String> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|_| bad("not a text"))
    }
    fn float(&mut self) -> io::Result<f64> {
        let f = f64::from_le_bytes(self.take(8)?.try_into().unwrap());
        if f.is_finite() { Ok(f) } else { Err(bad("not a number")) }
    }
    fn bytes(&mut self) -> io::Result<&'a [u8]> {
        let n = self.number()?;
        self.take(n)
    }
    /// A path, written by `add_path`.
    fn path(&mut self) -> io::Result<Option<PathBuf>> {
        let bytes = self.bytes()?.to_vec();
        // SAFETY: only read by the program of the game, from the plugin built with it, that writes as_encoded_bytes
        Ok((!bytes.is_empty()).then(|| unsafe { OsString::from_encoded_bytes_unchecked(bytes) }.into()))
    }
    fn end(self) -> io::Result<()> {
        if self.0.is_empty() { Ok(()) } else { Err(bad("too long")) }
    }
}

fn add_bytes(to: &mut Vec<u8>, bytes: &[u8]) {
    to.extend((bytes.len() as u32).to_le_bytes());
    to.extend(bytes);
}
fn add_path(to: &mut Vec<u8>, path: Option<&PathBuf>) {
    add_bytes(to, path.map_or(&[][..], |p| p.as_os_str().as_encoded_bytes()));
}

fn numbering(n: u8) -> Numbering {
    [Numbering::Unknown, Numbering::Matrix, Numbering::Plain][n.min(2) as usize]
}

impl ToGame {
    pub fn write(&self, to: &mut impl Write) -> io::Result<()> {
        match self {
            Self::Start(s) => {
                let mut b = vec![u8::from(s.sys11), u8::from(s.recorded)];
                b.extend(s.rate.to_le_bytes());
                add_bytes(&mut b, s.name.as_bytes());
                for p in [Some(&s.folder), Some(&s.plugin), s.cache.as_ref(), s.python3.as_ref()] {
                    add_path(&mut b, p);
                }
                write_raw(to, 0, &[&b])
            }
            Self::Switches(all) => write_raw(to, 1, &[&all.iter().map(|s| u8::from(*s)).collect::<Vec<_>>()]),
            Self::Switch(n, on) => write_raw(to, 2, &[&[*n as u8, u8::from(*on)]]),
            Self::Numbering(n) => write_raw(to, 3, &[&[*n as u8]]),
            Self::Pause(p) => write_raw(to, 4, &[&[u8::from(*p)]]),
            Self::Fence(t) => write_raw(to, 5, &[&t.to_le_bytes()]),
            Self::Stop => write_raw(to, 6, &[]),
            Self::Done(Ok(file)) => write_raw(to, 7, &[&[0], &file.to_le_bytes()]),
            Self::Done(Err(Refusal(why))) => write_raw(to, 7, &[&[*why], &[0; 4]]),
        }
    }
    pub fn read(from: &mut impl Read) -> io::Result<Option<Self>> {
        let Some((kind, content)) = read_raw(from, MAX_TO_GAME)? else { return Ok(None) };
        let mut p = Parts(&content);
        let message = match kind {
            0 => {
                let (sys11, recorded, rate) = (p.byte()? != 0, p.byte()? != 0, p.float()?);
                let name = String::from_utf8_lossy(p.bytes()?).into_owned();
                let (folder, plugin) = (p.path()?.ok_or_else(|| bad("no folder"))?, p.path()?.ok_or_else(|| bad("no folder"))?);
                Self::Start(Box::new(Start { folder, name, plugin, cache: p.path()?, python3: p.path()?, sys11, rate, recorded }))
            }
            1 => Self::Switches(p.take(SWITCHES)?.iter().map(|s| *s != 0).collect()),
            2 => Self::Switch(p.byte()? as usize, p.byte()? != 0),
            3 => Self::Numbering(numbering(p.byte()?)),
            4 => Self::Pause(p.byte()? != 0),
            5 => Self::Fence(p.float()?),
            6 => Self::Stop,
            7 => {
                let (why, file) = (p.byte()?, p.number()? as u32);
                Self::Done(if why == 0 { Ok(file) } else { Err(Refusal(why)) })
            }
            _ => return Err(bad("unknown")),
        };
        p.end()?;
        Ok(Some(message))
    }
}

/// The messages of a game are written without a copy: some come a thousand times per second.
pub fn write_log(to: &mut impl Write, level: Level, text: &str) -> io::Result<()> {
    write_raw(to, 0, &[&[level as u8], cut(text)])
}
pub fn write_note(to: &mut impl Write, text: &str) -> io::Result<()> {
    write_raw(to, 5, &[cut(text)])
}
fn cut(text: &str) -> &[u8] {
    &text.as_bytes()[..text.floor_char_boundary(MAX_TEXT - 1)]
}
pub fn write_outputs(to: &mut impl Write, coils: &[u8; COILS], lamps: &[u8; LAMPS], gi: &[u8; GI]) -> io::Result<()> {
    write_raw(to, 1, &[coils, lamps, gi])
}
pub fn write_frame(to: &mut impl Write, width: usize, height: usize, kind: Dots, dots: &[u8]) -> io::Result<()> {
    write_raw(to, 2, &[&(width as u32).to_le_bytes(), &(height as u32).to_le_bytes(), &[kind as u8], dots])
}
pub fn write_segments(to: &mut impl Write, lines: &[[u16; CHARACTERS]; 2]) -> io::Result<()> {
    write_raw(to, 3, &[&lines.iter().flatten().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>()])
}
pub fn write_sound(to: &mut impl Write, block: Option<&[[f32; 2]]>) -> io::Result<()> {
    write_raw(to, 4, &[&block.unwrap_or_default().iter().flatten().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()])
}

pub fn write_ask(to: &mut impl Write, ask: &Ask) -> io::Result<()> {
    let mut b = vec![];
    let mut path = |p: &str| add_bytes(&mut b, p.as_bytes());
    let kind = match ask {
        Ask::Open { path: p, how } => {
            path(p);
            b.push(*how as u8);
            0
        }
        Ask::Write { file, at, bytes } => return write_raw(to, 6, &[&[1], &file.to_le_bytes(), &at.to_le_bytes(), bytes]),
        Ask::Cut { file, size } => return write_raw(to, 6, &[&[2], &file.to_le_bytes(), &size.to_le_bytes()]),
        Ask::Close { file } => return write_raw(to, 6, &[&[3], &file.to_le_bytes()]),
        Ask::Remove { path: p } => {
            path(p);
            4
        }
        Ask::MakeFolder { path: p } => {
            path(p);
            5
        }
        Ask::RemoveFolder { path: p } => {
            path(p);
            6
        }
        Ask::Rename { from, to } => {
            path(from);
            path(to);
            7
        }
        Ask::Converted => 8,
    };
    write_raw(to, 6, &[&[kind], &b])
}
fn read_ask(p: &mut Parts) -> io::Result<Ask> {
    Ok(match p.byte()? {
        0 => Ask::Open { path: p.text()?, how: [How::New, How::Keep, How::Old, How::First].into_iter().nth(p.byte()? as usize).ok_or_else(|| bad("unknown"))? },
        1 => Ask::Write { file: p.number()? as u32, at: p.long()?, bytes: std::mem::take(&mut p.0).to_vec() },
        2 => Ask::Cut { file: p.number()? as u32, size: p.long()? },
        3 => Ask::Close { file: p.number()? as u32 },
        4 => Ask::Remove { path: p.text()? },
        5 => Ask::MakeFolder { path: p.text()? },
        6 => Ask::RemoveFolder { path: p.text()? },
        7 => Ask::Rename { from: p.text()?, to: p.text()? },
        8 => Ask::Converted,
        _ => return Err(bad("unknown")),
    })
}

impl FromGame {
    pub fn read(from: &mut impl Read) -> io::Result<Option<Self>> {
        let Some((kind, content)) = read_raw(from, MAX_FROM_GAME)? else { return Ok(None) };
        let mut p = Parts(&content);
        let message = match kind {
            0 if content.len() <= MAX_TEXT => {
                let level = p.byte()?.into();
                Self::Log(level, String::from_utf8_lossy(std::mem::take(&mut p.0)).into_owned())
            }
            1 => Self::Outputs { coils: p.take(COILS)?.to_vec(), lamps: p.take(LAMPS)?.to_vec(), gi: p.take(GI)?.to_vec() },
            2 => {
                let (width, height) = (p.number()?, p.number()?);
                let kind = match p.byte()? {
                    0 => Dots::Mono,
                    1 => Dots::Palette,
                    2 => Dots::Rgb,
                    _ => return Err(bad("unknown dots")),
                };
                if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) || width * height > MAX_DOTS {
                    return Err(bad("size of a frame"));
                }
                Self::Frame { width, height, kind, dots: p.take(width * height * if kind == Dots::Rgb { 3 } else { 1 })?.to_vec() }
            }
            3 => {
                let mut lines = [[0; CHARACTERS]; 2];
                for c in lines.iter_mut().flatten() {
                    *c = u16::from_le_bytes(p.take(2)?.try_into().unwrap());
                }
                Self::Segments(lines)
            }
            4 if content.is_empty() => Self::Sound(None),
            4 if content.len() <= MAX_BLOCK * 8 => {
                let value = |b: &[u8]| {
                    let v = f32::from_le_bytes(b.try_into().unwrap());
                    if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }
                };
                let (frames, rest) = std::mem::take(&mut p.0).as_chunks::<8>();
                p.0 = rest;
                Self::Sound(Some(frames.iter().map(|f| [value(&f[..4]), value(&f[4..])]).collect()))
            }
            5 if content.len() <= MAX_TEXT => Self::Note(String::from_utf8_lossy(std::mem::take(&mut p.0)).into_owned()),
            6 if content.len() <= MAX_PIECE + 13 => Self::File(read_ask(&mut p)?),
            _ => return Err(bad("unknown")),
        };
        p.end()?;
        Ok(Some(message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_to_a_game_is_read_back() {
        let start = Start { folder: "/tables/Été/pyprocgame".into(), name: "ccc".into(), plugin: "p".into(), cache: None, python3: Some("x".into()), sys11: true, rate: 48000.0, recorded: false };
        let mut all = vec![ToGame::Start(Box::new(start)), ToGame::Switches((0..SWITCHES).map(|n| n % 3 == 0).collect()), ToGame::Switch(127, true)];
        all.extend([ToGame::Numbering(Numbering::Plain), ToGame::Pause(true), ToGame::Fence(12.5), ToGame::Done(Ok(7)), ToGame::Done(Err(Refusal::FULL)), ToGame::Stop]);
        let mut pipe = vec![];
        all.iter().for_each(|m| m.write(&mut pipe).unwrap());
        let mut from = &pipe[..];
        for m in all {
            assert_eq!(ToGame::read(&mut from).unwrap(), Some(m));
        }
        assert_eq!(ToGame::read(&mut from).unwrap(), None);
    }

    #[test]
    fn what_a_game_writes_is_read_back() {
        let mut pipe = vec![];
        write_log(&mut pipe, Level::Warning, "é").unwrap();
        write_note(&mut pipe, &"é".repeat(MAX_TEXT)).unwrap();
        write_outputs(&mut pipe, &[1; COILS], &[2; LAMPS], &[3; GI]).unwrap();
        write_frame(&mut pipe, 2, 1, Dots::Rgb, &[1, 2, 3, 4, 5, 6]).unwrap();
        write_segments(&mut pipe, &[[0x1234; CHARACTERS], [5; CHARACTERS]]).unwrap();
        write_sound(&mut pipe, Some(&[[0.5, -0.5], [f32::NAN, 9.0]])).unwrap();
        write_sound(&mut pipe, None).unwrap();
        let mut from = &pipe[..];
        let mut next = || FromGame::read(&mut from).unwrap();
        assert_eq!(next(), Some(FromGame::Log(Level::Warning, "é".into())));
        assert_eq!(next(), Some(FromGame::Note("é".repeat(MAX_TEXT / 2 - 1))), "a line that is too long is cut between two letters");
        assert_eq!(next(), Some(FromGame::Outputs { coils: vec![1; COILS], lamps: vec![2; LAMPS], gi: vec![3; GI] }));
        assert_eq!(next(), Some(FromGame::Frame { width: 2, height: 1, kind: Dots::Rgb, dots: vec![1, 2, 3, 4, 5, 6] }));
        assert_eq!(next(), Some(FromGame::Segments([[0x1234; CHARACTERS], [5; CHARACTERS]])));
        assert_eq!(next(), Some(FromGame::Sound(Some(vec![[0.5, -0.5], [0.0, 1.0]]))), "a sound that would hurt is made harmless");
        assert_eq!(next(), Some(FromGame::Sound(None)));
        assert_eq!(next(), None);
    }

    #[test]
    fn what_a_game_asks_is_read_back() {
        let path = || "/tables/Été/scores.yaml".to_owned();
        let all = [
            Ask::Open { path: path(), how: How::Old },
            Ask::Write { file: 3, at: 1 << 40, bytes: vec![1; MAX_PIECE] },
            Ask::Cut { file: 3, size: 5 },
            Ask::Close { file: 3 },
            Ask::Remove { path: path() },
            Ask::MakeFolder { path: path() },
            Ask::RemoveFolder { path: path() },
            Ask::Rename { from: path(), to: "x".into() },
            Ask::Converted,
        ];
        for ask in all {
            let mut pipe = vec![];
            write_ask(&mut pipe, &ask).unwrap();
            assert_eq!(FromGame::read(&mut &pipe[..]).unwrap(), Some(FromGame::File(ask)));
        }
    }

    /// A game that sends anything ends, and VPX goes on.
    #[test]
    fn a_bad_message_is_refused() {
        let refused = |kind: u8, content: &[u8]| {
            let mut pipe = vec![];
            write_raw(&mut pipe, kind, &[content]).unwrap();
            FromGame::read(&mut &pipe[..]).is_err()
        };
        let frame = |w: u32, h: u32, kind: u8, dots: usize| [&w.to_le_bytes()[..], &h.to_le_bytes(), &[kind], &vec![0; dots]].concat();
        assert!(refused(9, &[]), "unknown");
        assert!(refused(1, &[0; 10]), "outputs cut short");
        assert!(refused(1, &[0; COILS + LAMPS + GI + 1]), "outputs too long");
        assert!(!refused(2, &frame(2, 2, 0, 4)));
        assert!(refused(2, &frame(2, 2, 0, 3)), "a dot is missing");
        assert!(refused(2, &frame(0, 2, 0, 0)) && refused(2, &frame(u32::MAX, u32::MAX, 0, 1)) && refused(2, &frame(4096, 4096, 0, 1)));
        assert!(refused(4, &[0; 7]), "half a sound");
        assert!(refused(4, &vec![0; MAX_BLOCK * 8 + 8]));
        assert!(refused(0, &vec![b'a'; MAX_TEXT + 1]));
        assert!(refused(6, &[]) && refused(6, &[9]) && refused(6, &[4, 255, 255, 255, 255, b'a']) && refused(6, &[4, 1, 0, 0, 0, 255]) && refused(6, &[0, 0, 0, 0, 0, 4]), "bad questions");
        assert!(refused(6, &vec![1; MAX_PIECE + 14]));
        // The length alone must not make the plugin take memory
        assert!(FromGame::read(&mut &[255, 255, 255, 255, 0, 1][..]).is_err());
        assert!(FromGame::read(&mut &[4, 0, 0, 0, 1, 1][..]).is_err(), "the pipe is cut in the middle");
    }
}
