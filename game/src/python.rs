//! The embedded Python, and our modules in it.
use crate::{
    audio::MIXER,
    host::{Dots, HOST},
    log, out,
};
use common::{
    files::{Ask, How, Refusal},
    wire::Start,
};
use pyo3::{exceptions::PyOSError, prelude::*, types::PyDict};
use std::{ffi::CString, path::PathBuf, time::Duration};

/// What the Python part asks for.
#[pymodule]
pub mod vpxhost {
    use super::*;
    #[pymodule_export]
    use crate::surface::{Font, Surface};
    use std::sync::atomic::Ordering;

    /// Python 2 source (bytes) -> Python 3 syntax.
    #[pyfunction]
    fn syntax(source: &[u8]) -> String {
        crate::py2::convert_bytes(source)
    }
    #[pyfunction]
    fn write_log(level: u8, text: &str) {
        log(level.into(), text);
    }

    /// What the game says, for its own log.
    #[pyfunction]
    fn note(text: &str) {
        out::note(text);
    }

    // ---- The files to write

    fn asked(py: Python<'_>, ask: Ask, path: &str) -> PyResult<u32> {
        py.detach(|| out::ask(&ask)).map_err(|Refusal(why)| {
            let text = match why {
                13 => "Permission denied",
                2 => "No such file or directory",
                17 => "File exists",
                20 => "Not a directory",
                21 => "Is a directory",
                28 => "No space left on device",
                _ => "Input/output error",
            };
            PyOSError::new_err((why, text, path.to_owned()))
        })
    }
    /// `how`: 0 empty, 1 as it is, 2 as it is and it must be there, 3 it must not be there. Gives its number.
    #[pyfunction]
    fn file_open(py: Python<'_>, path: &str, how: u8) -> PyResult<u32> {
        let how = [How::New, How::Keep, How::Old, How::First][how.min(3) as usize];
        asked(py, Ask::Open { path: path.into(), how }, path)
    }
    #[pyfunction]
    fn file_write(py: Python<'_>, file: u32, at: u64, bytes: Vec<u8>, path: &str) -> PyResult<()> {
        asked(py, Ask::Write { file, at, bytes }, path).map(|_| ())
    }
    #[pyfunction]
    fn file_cut(py: Python<'_>, file: u32, size: u64, path: &str) -> PyResult<()> {
        asked(py, Ask::Cut { file, size }, path).map(|_| ())
    }
    #[pyfunction]
    fn file_close(py: Python<'_>, file: u32) -> PyResult<()> {
        asked(py, Ask::Close { file }, "").map(|_| ())
    }
    /// The Python 3 version of the game is written: the game starts.
    #[pyfunction]
    fn file_converted(py: Python<'_>) -> PyResult<()> {
        asked(py, Ask::Converted, "").map(|_| ())
    }
    #[pyfunction]
    fn file_change(py: Python<'_>, what: &str, path: &str, to: &str) -> PyResult<()> {
        let of = |path: &str| path.to_owned();
        let ask = match what {
            "remove" => Ask::Remove { path: of(path) },
            "mkdir" => Ask::MakeFolder { path: of(path) },
            "rmdir" => Ask::RemoveFolder { path: of(path) },
            _ => Ask::Rename { from: of(path), to: of(to) },
        };
        asked(py, ask, path).map(|_| ())
    }

    // ---- The board

    /// True once the game must stop.
    #[pyfunction]
    fn stopping() -> bool {
        HOST.stop.load(Ordering::Acquire)
    }
    /// Seconds played, without the pauses.
    #[pyfunction]
    fn time() -> f64 {
        HOST.time()
    }
    #[pyfunction]
    fn all_switches() -> Vec<bool> {
        HOST.all_switches()
    }
    /// How the script numbers the switches: 0 when nothing tells yet, 1 by column and row, 2 from 1 to 64.
    #[pyfunction]
    fn numbering() -> u8 {
        HOST.numbering() as u8
    }
    /// The switches that changed: [(number, closed)]. Waits up to `ms` for one.
    #[pyfunction]
    fn switches(py: Python<'_>, ms: f64) -> Vec<(usize, bool)> {
        py.detach(|| HOST.wait(Duration::from_secs_f64(ms.max(0.0) / 1000.0)))
    }
    /// The state of the coils, lamps and GI strings, by number of VPinMAME.
    #[pyfunction]
    fn outputs(coils: &[u8], lamps: &[u8], gi: &[u8]) {
        out::outputs(coils, lamps, gi);
    }
    /// Shows a frame: `kind` is 0 for a brightness, 1 for a brightness and a color, 2 for RGB.
    #[pyfunction]
    fn frame(width: usize, height: usize, dots: &[u8], kind: u8) {
        out::frame(width, height, [Dots::Mono, Dots::Palette, Dots::Rgb][kind.min(2) as usize], dots);
    }
    /// Shows the two lines of a display with segments, 16 bits per character.
    #[pyfunction]
    fn segments(lines: [[u16; crate::host::CHARACTERS]; 2]) {
        out::segments(&lines);
    }

    // ---- The sound

    #[pyfunction]
    fn sound_length(path: PathBuf) -> Option<f64> {
        crate::audio::length(&path)
    }
    #[pyfunction]
    #[pyo3(signature = (path, volume, loops, max_ms, fade_ms, channel=None))]
    fn sound_play(path: PathBuf, volume: f32, loops: i64, max_ms: u64, fade_ms: u64, channel: Option<usize>) -> Option<usize> {
        MIXER.lock().unwrap().play(&path, volume, loops, max_ms, fade_ms, channel)
    }
    #[pyfunction]
    fn sound_stop(path: PathBuf, fade_ms: u64) {
        MIXER.lock().unwrap().stop(&path, fade_ms);
    }
    #[pyfunction]
    fn sound_volume(path: PathBuf, volume: f32) {
        MIXER.lock().unwrap().set_volume(&path, volume);
    }
    #[pyfunction]
    fn sound_playing(path: PathBuf) -> usize {
        MIXER.lock().unwrap().playing(&path)
    }
    /// What is asked for a channel, or for all of them (-1): "stop", "volume", "busy", "count", "pause".
    #[pyfunction]
    #[pyo3(signature = (what, n=-1, value=0.0))]
    fn channel(what: &str, n: i64, value: f64) -> bool {
        let mut m = MIXER.lock().unwrap();
        let one = usize::try_from(n).ok();
        match (what, one) {
            ("stop", Some(n)) => m.stop_channel(n, value as u64),
            ("stop", None) => m.stop_all(value as u64),
            ("volume", Some(n)) => m.set_channel_volume(n, value as f32),
            ("busy", Some(n)) => return m.channel_busy(n),
            ("busy", None) => return m.busy(),
            ("count", _) => m.set_channels(value as usize),
            ("pause", _) => m.pause(value != 0.0),
            _ => {}
        }
        false
    }
    #[pyfunction]
    fn music_load(path: PathBuf) {
        MIXER.lock().unwrap().music_load(&path);
    }
    #[pyfunction]
    fn music_play(path: PathBuf, loops: i64, start: f64, fade_ms: u64) {
        MIXER.lock().unwrap().music_play(&path, loops, start, fade_ms);
    }
    #[pyfunction]
    fn music_stop(fade_ms: u64) {
        MIXER.lock().unwrap().music_stop(fade_ms);
    }
    #[pyfunction]
    fn music_pause(paused: bool) {
        MIXER.lock().unwrap().music_pause(paused);
    }
    #[pyfunction]
    fn music_volume(volume: f32) {
        MIXER.lock().unwrap().music_volume(volume);
    }
    /// Seconds since the start of the music, None when it is over.
    #[pyfunction]
    fn music_position() -> Option<f64> {
        MIXER.lock().unwrap().music_position()
    }
}

fn text(s: &str) -> CString {
    CString::new(s).expect("no NUL in the sources of the plugin")
}

/// Adds a module whose source is in the plugin.
fn add_module(py: Python<'_>, name: &str, source: &str) -> PyResult<()> {
    PyModule::from_code(py, &text(source), &text(&format!("<{name}.py>")), &text(name))?;
    Ok(())
}

/// Starts the interpreter; `home` is the folder of the Python of the plugin.
fn initialize(home: Option<&std::path::Path>) -> PyResult<()> {
    use crate::pinproc::pinproc;
    crate::guard::watch();
    pyo3::append_to_inittab!(pinproc);
    pyo3::append_to_inittab!(vpxhost);
    match home {
        // SAFETY: called once, before anything else of Python
        Some(home) => unsafe { start_isolated(home) }?,
        None => Python::initialize(),
    }
    Python::attach(|py| {
        add_module(py, "vpxfiles", include_str!("../py/files.py"))?;
        add_module(py, "py2rt", include_str!("../py/py2rt.py"))?;
        add_module(py, "runner", include_str!("../py/runner.py"))?;
        add_module(py, "hd", include_str!("../py/hd.py"))
    })
}

/// The Python of the plugin, blind to the one that may be installed on the computer.
unsafe fn start_isolated(home: &std::path::Path) -> PyResult<()> {
    use pyo3::ffi::*;
    #[cfg(windows)]
    let wide: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(home.as_os_str()).chain([0]).collect();
    #[cfg(unix)]
    let wide: Vec<u32> = home.to_string_lossy().chars().map(u32::from).chain([0]).collect();
    // SAFETY: the calls follow the documentation of PyConfig; the GIL is released at the end, as pyo3 expects
    unsafe {
        let mut config = std::mem::zeroed::<PyConfig>();
        PyConfig_InitIsolatedConfig(&mut config);
        let field = &raw mut config.home;
        let mut status = PyConfig_SetString(&mut config, field, wide.as_ptr().cast());
        config.site_import = 0;
        config.write_bytecode = 0; // The folder of the plugin is not for a game to change
        config.install_signal_handlers = 0;
        if PyStatus_Exception(status) == 0 {
            status = Py_InitializeFromConfig(&config);
        }
        PyConfig_Clear(&mut config);
        if PyStatus_Exception(status) != 0 {
            let why = if status.err_msg.is_null() { "unknown error".into() } else { std::ffi::CStr::from_ptr(status.err_msg).to_string_lossy() };
            return Err(pyo3::exceptions::PyRuntimeError::new_err(format!("Python did not start: {why}")));
        }
        PyEval_SaveThread();
    }
    Ok(())
}

/// Runs a game, up to its end. Once per process, on a thread with a deep stack: some games go deep in recursion.
pub fn run(game: &Start) -> Result<(), String> {
    let home = game.plugin.join("python");
    initialize(home.is_dir().then_some(home.as_path())).map_err(|e| e.to_string())?;
    Python::attach(|py| {
        crate::guard::lock();
        let options = PyDict::new(py);
        options.set_item("folder", &game.folder)?;
        options.set_item("name", &game.name)?;
        options.set_item("plugin", &game.plugin)?;
        options.set_item("cache", &game.cache)?;
        options.set_item("python3", &game.python3)?;
        options.set_item("sys11", game.sys11)?;
        py.import("runner")?.call_method("run", (), Some(&options))?;
        Ok::<_, PyErr>(())
    })
    .map_err(|e| e.to_string())
}

/// Runs a function on a thread with a deep stack and waits for it.
pub fn deep<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    std::thread::Builder::new().name("pyprocgame".into()).stack_size(16 << 20).spawn(work).ok()?.join().ok()
}

/// Runs one Python 2 file (tests).
pub fn run_file(path: &str) -> PyResult<()> {
    initialize(None)?;
    Python::attach(|py| {
        let g = PyDict::new(py);
        g.set_item("PATH", path)?;
        let code = c"import os, sys, py2rt, vpxhost\nsys.argv = [PATH]\npy2rt.install([os.path.dirname(os.path.abspath(PATH))], vpxhost.syntax, os.environ.get('PY2_CACHE'))\ntry: py2rt.run_file(PATH)\nfinally: sys.stdout.flush()";
        py.run(code, Some(&g), None).inspect_err(|e| e.print(py))
    })
}
