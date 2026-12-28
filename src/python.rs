//! The embedded Python: our modules, and the thread the games run on.
use crate::{
    Level,
    host::{Dots, HOST},
    log,
};
use pyo3::{prelude::*, types::PyDict};
use std::{
    ffi::CString,
    path::PathBuf,
    sync::{Condvar, Mutex, OnceLock, mpsc},
    time::Duration,
};

/// What the Python part asks the plugin for.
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
        log([Level::Debug, Level::Info, Level::Warning, Level::Error][level.min(3) as usize], text);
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
        HOST.set_outputs(coils, lamps, gi);
    }
    /// Shows a frame: `kind` is 0 for a brightness, 1 for a brightness and a color, 2 for RGB.
    #[pyfunction]
    fn frame(width: usize, height: usize, dots: &[u8], kind: u8) {
        let kind = [Dots::Mono, Dots::Palette, Dots::Rgb][kind.min(2) as usize];
        if HOST.display.show(width, height, dots, kind) {
            crate::plugin::display_changed();
        }
    }
    /// Shows the two lines of a display with segments, 16 bits per character.
    #[pyfunction]
    fn segments(lines: [[u16; crate::host::CHARACTERS]; 2]) {
        HOST.segments.iter().zip(&lines).for_each(|(l, c)| l.set(c));
        crate::plugin::segments_used();
    }

    // ---- The sound

    #[pyfunction]
    fn sound_length(path: PathBuf) -> Option<f64> {
        crate::audio::length(&path)
    }
    #[pyfunction]
    #[pyo3(signature = (path, volume, loops, max_ms, fade_ms, channel=None))]
    fn sound_play(path: PathBuf, volume: f32, loops: i64, max_ms: u64, fade_ms: u64, channel: Option<usize>) -> Option<usize> {
        HOST.mixer.lock().unwrap().play(&path, volume, loops, max_ms, fade_ms, channel)
    }
    #[pyfunction]
    fn sound_stop(path: PathBuf, fade_ms: u64) {
        HOST.mixer.lock().unwrap().stop(&path, fade_ms);
    }
    #[pyfunction]
    fn sound_volume(path: PathBuf, volume: f32) {
        HOST.mixer.lock().unwrap().set_volume(&path, volume);
    }
    #[pyfunction]
    fn sound_playing(path: PathBuf) -> usize {
        HOST.mixer.lock().unwrap().playing(&path)
    }
    /// What is asked for a channel, or for all of them (-1): "stop", "volume", "busy", "count", "pause".
    #[pyfunction]
    #[pyo3(signature = (what, n=-1, value=0.0))]
    fn channel(what: &str, n: i64, value: f64) -> bool {
        let mut m = HOST.mixer.lock().unwrap();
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
        HOST.mixer.lock().unwrap().music_load(&path);
    }
    #[pyfunction]
    fn music_play(path: PathBuf, loops: i64, start: f64, fade_ms: u64) {
        HOST.mixer.lock().unwrap().music_play(&path, loops, start, fade_ms);
    }
    #[pyfunction]
    fn music_stop(fade_ms: u64) {
        HOST.mixer.lock().unwrap().music_stop(fade_ms);
    }
    #[pyfunction]
    fn music_pause(paused: bool) {
        HOST.mixer.lock().unwrap().music_pause(paused);
    }
    #[pyfunction]
    fn music_volume(volume: f32) {
        HOST.mixer.lock().unwrap().music_volume(volume);
    }
    /// Seconds since the start of the music, None when it is over.
    #[pyfunction]
    fn music_position() -> Option<f64> {
        HOST.mixer.lock().unwrap().music_position()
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
    pyo3::append_to_inittab!(pinproc);
    pyo3::append_to_inittab!(vpxhost);
    match home {
        // SAFETY: called once, before anything else of Python
        Some(home) => unsafe { start_isolated(home) }?,
        None => Python::initialize(),
    }
    Python::attach(|py| {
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
    #[cfg(target_os = "linux")]
    {
        unsafe extern "C" {
            fn dlopen(name: *const std::ffi::c_char, flags: std::ffi::c_int) -> *mut std::ffi::c_void;
        }
        // The compiled modules (Pillow...) look for Python among the global symbols, where VPX does not put the plugins
        // SAFETY: already loaded. RTLD_NOW, RTLD_NOLOAD and RTLD_GLOBAL
        unsafe { dlopen(c"libpython3.15.so.1.0".as_ptr(), 0x2 | 0x4 | 0x100) };
    }
    // SAFETY: the calls follow the documentation of PyConfig; the GIL is released at the end, as pyo3 expects
    unsafe {
        let mut config = std::mem::zeroed::<PyConfig>();
        PyConfig_InitIsolatedConfig(&mut config);
        let field = &raw mut config.home;
        let mut status = PyConfig_SetString(&mut config, field, wide.as_ptr().cast());
        config.site_import = 0;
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

/// A game to run.
pub struct Game {
    /// Folder of the game
    pub folder: PathBuf,
    /// Name given by the table (`cGameName`)
    pub name: String,
    /// Folder of the plugin
    pub plugin: PathBuf,
    /// Where the converted sources are kept
    pub cache: Option<PathBuf>,
    /// Where the Python 3 version of the game is left, for who wants to change it
    pub python3: Option<PathBuf>,
    /// The table numbers its switches and lamps like the manual of a System 11
    pub sys11: bool,
}

static RUNNING: Mutex<bool> = Mutex::new(false);
static IDLE: Condvar = Condvar::new();

pub fn is_running() -> bool {
    *RUNNING.lock().unwrap()
}

/// Waits for the end of the game.
pub fn wait_end(wait: Duration) -> bool {
    !*IDLE.wait_timeout_while(RUNNING.lock().unwrap(), wait, |r| *r).unwrap().0
}

/// Runs a game on the Python thread, that lives as long as VPX.
pub fn start(game: Game) -> Result<(), String> {
    static THREAD: OnceLock<Result<Mutex<mpsc::Sender<Game>>, String>> = OnceLock::new();
    let thread = THREAD.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Game>();
        let work = move || {
            let mut ready = None;
            for game in rx {
                let home = game.plugin.join("python");
                let ok = ready.get_or_insert_with(|| initialize(home.is_dir().then_some(home.as_path())).map_err(|e| e.to_string()));
                match ok {
                    Ok(()) => run(&game),
                    Err(e) => log(Level::Error, e),
                }
                *RUNNING.lock().unwrap() = false;
                IDLE.notify_all();
            }
        };
        // Some games go deep in recursion
        std::thread::Builder::new().name("pyprocgame".into()).stack_size(16 << 20).spawn(work).map(|_| Mutex::new(tx)).map_err(|e| e.to_string())
    });
    let mut running = RUNNING.lock().unwrap();
    if *running {
        return Err("the previous game is still running".into());
    }
    thread.as_ref().map_err(Clone::clone)?.lock().unwrap().send(game).map_err(|_| "the Python thread is gone".to_owned())?;
    *running = true;
    Ok(())
}

fn run(game: &Game) {
    let result = Python::attach(|py| {
        let options = PyDict::new(py);
        options.set_item("folder", &game.folder)?;
        options.set_item("name", &game.name)?;
        options.set_item("plugin", &game.plugin)?;
        options.set_item("cache", &game.cache)?;
        options.set_item("python3", &game.python3)?;
        options.set_item("sys11", game.sys11)?;
        py.import("runner")?.call_method("run", (), Some(&options))?;
        Ok::<_, PyErr>(())
    });
    if let Err(e) = result {
        log(Level::Error, &format!("The game stopped: {e}"));
    }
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
