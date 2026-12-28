//! The plugin seen by VPX: the `VPROC.Controller` object of the table scripts, the display and the sound.
use crate::{
    Level,
    api::*,
    host::{CHARACTERS, COILS, GI, HOST, LAMPS, SWITCHES, render_frame, segment_state},
    log, python, view,
};
use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::{Path, PathBuf},
    sync::{
        LazyLock, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

// ---- The host --------------------------------------------------------------------------------------------

static API: AtomicPtr<MsgPluginAPI> = AtomicPtr::new(std::ptr::null_mut());
static ENDPOINT: AtomicU32 = AtomicU32::new(0);
static LOGGER: AtomicPtr<LoggingPluginAPI> = AtomicPtr::new(std::ptr::null_mut());
static SCRIPT: AtomicPtr<ScriptablePluginAPI> = AtomicPtr::new(std::ptr::null_mut());

fn api() -> Option<&'static MsgPluginAPI> {
    // SAFETY: null, or the table of the host, valid until the plugin is unloaded
    unsafe { API.load(Ordering::Acquire).as_ref() }
}
pub fn endpoint() -> u32 {
    ENDPOINT.load(Ordering::Relaxed)
}
fn message(name: &CStr) -> u32 {
    // SAFETY: called on the plugin thread, with strings that end by NUL
    api().map_or(0, |a| unsafe { (a.GetMsgID)(c"Controller".as_ptr(), name.as_ptr()) })
}
/// Sends a message to everybody. On the plugin thread only.
fn broadcast(name: &CStr, data: *mut c_void) {
    if let Some(a) = api() {
        let id = message(name);
        // SAFETY: `data` is what the message expects
        unsafe {
            (a.BroadcastMsg)(endpoint(), id, data);
            (a.ReleaseMsgID)(id);
        }
    }
}
/// The functions of VPX itself. On the plugin thread only.
pub fn vpx() -> Option<&'static VPXPluginAPI> {
    // SAFETY: the table of functions of VPX, or null
    unsafe { get_api::<VPXPluginAPI>(c"VPX", c"GetAPI:1").as_ref() }
}
pub fn playing() -> bool {
    PLAYING.load(Ordering::Acquire)
}
/// Asks another part of VPX for its table of functions.
fn get_api<T>(space: &CStr, name: &CStr) -> *mut T {
    let mut found: *mut T = std::ptr::null_mut();
    if let Some(a) = api() {
        // SAFETY: the answer to these messages is a pointer to a table of functions
        unsafe {
            let id = (a.GetMsgID)(space.as_ptr(), name.as_ptr());
            (a.BroadcastMsg)(endpoint(), id, (&raw mut found).cast());
            (a.ReleaseMsgID)(id);
        }
    }
    found
}
/// Runs a function on the thread of VPX.
fn on_main_thread<T: Send>(f: extern "C" fn(*mut c_void), data: T) {
    let data = Box::into_raw(Box::new(data)).cast();
    match api() {
        // SAFETY: the function takes the box back
        Some(a) => unsafe { (a.RunOnMainThread)(endpoint(), 0.0, std::mem::transmute::<extern "C" fn(*mut c_void), TimerCallback>(f), data) },
        // SAFETY: nobody else has it
        None => drop(unsafe { Box::from_raw(data.cast::<T>()) }),
    }
}

pub fn write_log(level: Level, text: &str) {
    // SAFETY: null, or the table of the host
    match unsafe { LOGGER.load(Ordering::Acquire).as_ref() } {
        Some(l) => {
            let text = CString::new(text.replace('\0', "")).unwrap_or_default();
            let level = [0x00, 0x10, 0x20, 0x40][level as usize];
            // SAFETY: strings that end by NUL
            unsafe { (l.Log)(c"PyProcGame".as_ptr(), c"".as_ptr(), 0, level, text.as_ptr()) }
        }
        None => eprintln!("{text}"),
    }
}

// ---- Lists: controller, display, sound -------------------------------------------------------------------

/// Numbers from 0, like PinMAME: the score layouts of VPX ask for "seg?id=0"
const DISPLAY_ID: u32 = 0;
const SOUND_ID: u32 = 1;

struct List<T> {
    get: &'static CStr,
    changed: &'static CStr,
    items: Mutex<Vec<T>>,
    /// Number of the message we answer to. VPX gives it to another message once nobody holds it: kept while subscribed
    subscribed: Mutex<Option<u32>>,
}
// SAFETY: the pointers inside are to things that are never freed
unsafe impl<T> Sync for List<T> {}

impl<T: Copy + 'static> List<T> {
    const fn new(get: &'static CStr, changed: &'static CStr) -> Self {
        Self { get, changed, items: Mutex::new(vec![]), subscribed: Mutex::new(None) }
    }
    unsafe extern "C" fn answer(_id: u32, me: *mut c_void, data: *mut c_void) {
        // SAFETY: `me` is the list given to SubscribeMsg, the message is a list to fill
        let (me, msg) = unsafe { (&*me.cast::<Self>(), &mut *data.cast::<GetListMsg<T>>()) };
        for item in me.items.lock().unwrap().iter() {
            if msg.count < msg.maxEntryCount {
                // SAFETY: there is room for maxEntryCount items
                unsafe { *msg.entries.add(msg.count as usize) = *item };
            }
            msg.count += 1;
        }
    }
    /// Replaces the content, in two steps so that nobody still reads the old one. On the plugin thread.
    fn set(&'static self, content: Vec<T>) {
        let Some(a) = api() else { return };
        let me = std::ptr::from_ref(self).cast_mut().cast();
        self.items.lock().unwrap().clear();
        if let Some(id) = self.subscribed.lock().unwrap().take() {
            // SAFETY: subscribed below
            unsafe {
                (a.UnsubscribeMsg)(id, Self::answer, me);
                (a.ReleaseMsgID)(id);
            }
            broadcast(self.changed, std::ptr::null_mut());
        }
        if !content.is_empty() {
            *self.items.lock().unwrap() = content;
            let id = message(self.get);
            // SAFETY: the list lives for ever
            unsafe { (a.SubscribeMsg)(endpoint(), id, Self::answer, me) };
            *self.subscribed.lock().unwrap() = Some(id);
            broadcast(self.changed, std::ptr::null_mut());
        }
    }
}

static CONTROLLERS: List<ControllerDef> = List::new(c"GetControllers:1", c"OnControllersChanged:1");
static DISPLAYS: List<DisplaySrcId> = List::new(c"GetDisplays:1", c"OnDisplaysChanged:1");
static SEGMENTS: List<SegSrcId> = List::new(c"GetSegDisplays:1", c"OnSegDisplaysChanged:1");
static STATES: List<StateSrcId> = List::new(c"GetStateSrc:1", c"OnStateSrcChanged:1");
static SOUNDS: List<AudioSrcId> = List::new(c"GetAudioSrc:1", c"OnAudioSrcChanged:1");

/// The coils, lamps, GI strings and switches, as PinMAME gives them: the backglass, DOF... read them there.
fn states() -> Vec<StateSrcId> {
    unsafe extern "C" fn light(value: *mut c_void, out: *mut c_void) {
        // SAFETY: one of the values of HOST, and room for the format declared
        unsafe { *out.cast::<f32>() = f32::from((*value.cast::<std::sync::atomic::AtomicU8>()).load(Ordering::Relaxed)) }
    }
    unsafe extern "C" fn byte(value: *mut c_void, out: *mut c_void) {
        // SAFETY: as above
        unsafe { *out.cast::<u8>() = (*value.cast::<std::sync::atomic::AtomicU8>()).load(Ordering::Relaxed) }
    }
    unsafe extern "C" fn gi_level(value: *mut c_void, out: *mut c_void) {
        // SAFETY: as above
        unsafe { *out.cast::<u8>() = 8 * (*value.cast::<std::sync::atomic::AtomicU8>()).load(Ordering::Relaxed) }
    }
    unsafe extern "C" fn get_switch(n: *mut c_void, out: *mut c_void) {
        // SAFETY: room for the format declared; the context is the number itself
        unsafe { *out.cast::<u8>() = HOST.switch(n as usize) as u8 }
    }
    unsafe extern "C" fn set_switch(n: *mut c_void, value: *const c_void) {
        // SAFETY: as above
        HOST.set_switch(n as usize, unsafe { *value.cast::<u8>() } != 0);
    }
    struct Shared(Vec<(u32, &'static CStr, &'static [StateDef])>);
    // SAFETY: the pointers are to things that are never freed
    unsafe impl Send for Shared {}
    unsafe impl Sync for Shared {}
    static ALL: OnceLock<Shared> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        type Get = unsafe extern "C" fn(*mut c_void, *mut c_void);
        let line = |label: &str, numbers: std::ops::Range<usize>, of: &'static [std::sync::atomic::AtomicU8], format: c_int, kind: c_int, get: Get| -> &'static [StateDef] {
            Vec::leak(numbers.map(|n| {
                let name: &'static CStr = Box::leak(CString::new(format!("{label} #{n:02}")).unwrap_or_default().into_boxed_c_str());
                StateDef { name: name.as_ptr(), desc: std::ptr::null(), mappingId: n as u32, dataFormat: format, semanticType: kind, callContext: std::ptr::from_ref(&of[n]).cast_mut().cast(), GetState: Some(get), SetState: None }
            }).collect())
        };
        let switches = Vec::leak((1..SWITCHES).map(|n| {
            let name: &'static CStr = Box::leak(CString::new(format!("Switch #{n:02}")).unwrap_or_default().into_boxed_c_str());
            StateDef { name: name.as_ptr(), desc: std::ptr::null(), mappingId: n as u32, dataFormat: STATE_UINT8, semanticType: 1, callContext: n as *mut c_void, GetState: Some(get_switch), SetState: Some(set_switch) }
        }).collect());
        // The numbers of the groups are those of PinMAMEPlugin.h
        Shared(vec![
            (1, c"Solenoids", line("Solenoid", 1..COILS, &HOST.coils, STATE_FLOAT, 0, light)),
            (2, c"Global illumination", line("GI", 0..GI, &HOST.gi, STATE_FLOAT, 2, light)),
            (3, c"Lamps", line("Lamp", 1..LAMPS, &HOST.lamps, STATE_FLOAT, 2, light)),
            (5, c"Switches", switches),
            (8, c"VPinMAME solenoids", line("Solenoid", 1..COILS, &HOST.coils, STATE_UINT8, 0, byte)),
            (9, c"VPinMAME GI", line("GI", 0..GI, &HOST.gi, STATE_UINT8, 0, gi_level)),
            (10, c"VPinMAME lamps", line("Lamp", 1..LAMPS, &HOST.lamps, STATE_UINT8, 0, byte)),
        ])
    });
    all.0.iter().map(|(group, name, defs)| StateSrcId { id: CtlResId { endpointId: endpoint(), resId: *group }, name: name.as_ptr(), desc: std::ptr::null(), nStates: defs.len() as u32, stateDefs: defs.as_ptr() }).collect()
}

/// The game has a display, or a new kind of one.
pub fn display_changed() {
    extern "C" fn update(data: *mut c_void) {
        // SAFETY: given by on_main_thread
        drop(unsafe { Box::from_raw(data.cast::<()>()) });
        let display = HOST.display.current().filter(|_| PLAYING.load(Ordering::Acquire)).map(|f| DisplaySrcId {
            id: CtlResId { endpointId: endpoint(), resId: DISPLAY_ID },
            overrideId: CtlResId::NONE,
            width: f.width as u32,
            height: f.height as u32,
            hardware: if f.format == DISPLAY_LUM32F { HARDWARE_NEON_PLASMA } else { HARDWARE_RGB_LED },
            callContext: std::ptr::from_ref(f).cast_mut().cast(),
            frameFormat: f.format,
            GetRenderFrame: Some(render_frame),
            identifyFormat: 0,
            GetIdentifyFrame: None,
        });
        DISPLAYS.set(display.into_iter().collect());
    }
    on_main_thread(update, ());
}

static SEGMENTS_USED: AtomicBool = AtomicBool::new(false);

/// The game writes on a display with segments.
pub fn segments_used() {
    extern "C" fn update(data: *mut c_void) {
        // SAFETY: given by on_main_thread
        drop(unsafe { Box::from_raw(data.cast::<()>()) });
        if !PLAYING.load(Ordering::Acquire) {
            return;
        }
        let group = CtlResId { endpointId: endpoint(), resId: DISPLAY_ID };
        let line = |n: usize| SegSrcId {
            id: CtlResId { endpointId: endpoint(), resId: DISPLAY_ID + n as u32 },
            groupId: group,
            hardware: SEG_NEON_PLASMA,
            nElements: CHARACTERS as u32,
            elementType: [SEG_14_DOT_COMMA; 32],
            callContext: std::ptr::from_ref(&HOST.segments[n]).cast_mut().cast(),
            GetState: Some(segment_state),
        };
        SEGMENTS.set(vec![line(0), line(1)]);
    }
    if !SEGMENTS_USED.swap(true, Ordering::AcqRel) {
        on_main_thread(update, ());
    }
}

// ---- Sound -----------------------------------------------------------------------------------------------

static MIXING: AtomicBool = AtomicBool::new(false);

fn send_sound(rate: f64, samples: Option<Vec<[f32; 2]>>) {
    extern "C" fn send(data: *mut c_void) {
        // SAFETY: given by on_main_thread
        let mut b = unsafe { Box::from_raw(data.cast::<(f64, Option<Vec<[f32; 2]>>)>()) };
        let (size, buffer) = b.1.as_mut().map_or((0, std::ptr::null_mut()), |s| (size_of_val(&s[..]) as u32, s.as_mut_ptr().cast()));
        let id = CtlResId { endpointId: endpoint(), resId: SOUND_ID };
        let mut msg = AudioUpdateMsg { sourceId: id, streamId: id, channelFormat: STEREO, sampleFormat: SAMPLE_FLOAT, sampleRate: b.0, volume: 1.0, bufferSize: size, buffer };
        broadcast(c"AudioUpdate:1", (&raw mut msg).cast());
    }
    on_main_thread(send, (rate, samples));
}

/// Mixes ahead of what is heard, as long as there is a game.
fn mix_sound() {
    const BLOCK: f64 = 0.01;
    /// VPX takes the blocks once per frame: this is what it needs not to run dry
    const AHEAD: f64 = 0.05;
    let rate = HOST.mixer.lock().unwrap().rate();
    if let Some(mut file) = std::env::var_os("PYPROCGAME_RECORD").and_then(|f| std::fs::File::create(f).ok()) {
        // For the videos made by VPX, that have no sound: written at the pace of the game (32 bit floats, stereo), nothing is heard
        let mut written = 0.0;
        while MIXING.load(Ordering::Acquire) {
            while written < HOST.time() {
                let mut block = vec![[0.0; 2]; (rate * BLOCK) as usize];
                HOST.mixer.lock().unwrap().mix(&mut block);
                let bytes: Vec<u8> = block.iter().flatten().flat_map(|v| v.to_ne_bytes()).collect();
                let _ = std::io::Write::write_all(&mut file, &bytes);
                written += BLOCK;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        return;
    }
    let (mut start, mut sent, mut silent) = (Instant::now(), 0.0, 1.0);
    while MIXING.load(Ordering::Acquire) {
        if silent >= 1.0 {
            // Nothing to hear for a while: sends nothing, then starts afresh, as the clock of the sound card is not ours
            if HOST.paused() || !HOST.mixer.lock().unwrap().sounding() {
                std::thread::sleep(Duration::from_millis(4));
                continue;
            }
            (start, sent, silent) = (Instant::now(), 0.0, 0.0);
        }
        while sent < start.elapsed().as_secs_f64() + AHEAD {
            let mut block = vec![[0.0; 2]; (rate * BLOCK) as usize];
            let heard = !HOST.paused() && HOST.mixer.lock().unwrap().mix(&mut block);
            silent = if heard { 0.0 } else { silent + BLOCK };
            sent += BLOCK;
            send_sound(rate, Some(block));
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    send_sound(rate, None);
}

// ---- The game --------------------------------------------------------------------------------------------

/// Properties of the controller that are only kept.
struct Properties {
    game: String,
    splash: String,
    sys11: bool,
    modulated: i32,
    values: std::collections::HashMap<&'static str, i32>,
    last: [Vec<u8>; 3],
}
static PROPERTIES: LazyLock<Mutex<Properties>> = LazyLock::new(|| Mutex::new(Properties { game: String::new(), splash: String::new(), sys11: false, modulated: 0, values: Default::default(), last: Default::default() }));
static PLAYING: AtomicBool = AtomicBool::new(false);
static MIXER: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

fn string(s: *const c_char) -> String {
    // SAFETY: a string of the host, or null
    if s.is_null() { String::new() } else { unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned() }
}

/// The folder the plugin was loaded from.
fn plugin_folder() -> PathBuf {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| own_path().and_then(|p| p.parent().map(Path::to_owned)).unwrap_or_default()).clone()
}

#[cfg(unix)]
fn own_path() -> Option<PathBuf> {
    #[repr(C)]
    struct DlInfo {
        name: *const c_char,
        base: *mut c_void,
        symbol: *const c_char,
        address: *mut c_void,
    }
    unsafe extern "C" {
        fn dladdr(address: *const c_void, info: *mut DlInfo) -> c_int;
    }
    let mut info = DlInfo { name: std::ptr::null(), base: std::ptr::null_mut(), symbol: std::ptr::null(), address: std::ptr::null_mut() };
    // SAFETY: an address of this library
    let ok = unsafe { dladdr(own_path as *const c_void, &mut info) } != 0;
    ok.then(|| PathBuf::from(string(info.name)))
}
#[cfg(windows)]
fn own_path() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    unsafe extern "system" {
        fn GetModuleHandleExW(flags: u32, address: *const c_void, module: *mut *mut c_void) -> c_int;
        fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
    }
    let (mut module, mut name) = (std::ptr::null_mut(), vec![0u16; 32768]);
    // SAFETY: an address of this library (0x4), without counting a reference (0x2)
    let n = unsafe {
        if GetModuleHandleExW(0x6, own_path as *const c_void, &mut module) == 0 {
            return None;
        }
        GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32)
    };
    Some(std::ffi::OsString::from_wide(&name[..n as usize]).into())
}

/// Python cannot start twice in a process: the library must stay when VPX unloads the plugin.
fn stay_loaded() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Some(path) = own_path() else { return };
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
            }
            let Ok(path) = CString::new(path.to_string_lossy().into_owned()) else { return };
            // SAFETY: a library already loaded; the reference is kept for ever. RTLD_NOW
            unsafe { dlopen(path.as_ptr(), 2) };
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            unsafe extern "system" {
                fn LoadLibraryW(name: *const u16) -> *mut c_void;
            }
            let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: as above
            unsafe { LoadLibraryW(path.as_ptr()) };
        }
    });
}

fn has_python(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|d| d.flatten().any(|e| e.path().extension().is_some_and(|x| x == "py")))
}

/// The file of the table.
fn table_file() -> PathBuf {
    let mut info = VPXTableInfo { path: std::ptr::null(), tableWidth: 0.0, tableHeight: 0.0 };
    if let Some(vpx) = vpx() {
        // SAFETY: as declared by the header
        unsafe { (vpx.GetTableInfo)(&mut info) };
    }
    PathBuf::from(string(info.path))
}

/// The P-ROC game that belongs to this table and to no other one: `pyprocgame` next to it when it is alone in its folder,
/// else `pyprocgame/<name of the file of the table>`.
fn game_of_table() -> Option<PathBuf> {
    let table = table_file();
    let games = table.parent()?.join("pyprocgame");
    let own = games.join(table.file_stem()?);
    if has_python(&own) {
        return Some(own);
    }
    let is_table = |p: &Path| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("vpx") || x.eq_ignore_ascii_case("vpz"));
    let alone = std::fs::read_dir(table.parent()?).ok()?.flatten().filter(|e| is_table(&e.path())).count() <= 1;
    (alone && has_python(&games)).then_some(games)
}

/// Where the game of a table is: next to the table, or in the folder of the settings.
fn find_game(name: &str) -> Result<PathBuf, String> {
    if let Some(game) = game_of_table() {
        return Ok(game);
    }
    let table = table_file().parent().map(|p| p.join("pyprocgame"));
    let settings = Some(PathBuf::from(FOLDER.lock().unwrap().to_string_lossy().into_owned())).filter(|p| !p.as_os_str().is_empty());
    let places: Vec<PathBuf> = table.iter().chain(&settings).flat_map(|p| [p.join(name), p.clone()]).collect();
    places.iter().find(|p| has_python(p)).cloned().ok_or_else(|| format!("No P-ROC game for \"{name}\". Looked in: {}", places.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")))
}

/// The folder of the plugin in the preferences of VPX.
fn own_folder() -> Option<PathBuf> {
    let mut info = VPXInfo { path: std::ptr::null(), prefPath: std::ptr::null() };
    // SAFETY: the table of functions of VPX, or null
    unsafe { (get_api::<VPXPluginAPI>(c"VPX", c"GetAPI:1").as_ref()?.GetVpxInfo)(&mut info) };
    (!info.prefPath.is_null()).then(|| PathBuf::from(string(info.prefPath)).join("pyprocgame"))
}

fn run() -> Result<(), String> {
    stop();
    let (name, sys11) = {
        let mut p = PROPERTIES.lock().unwrap();
        p.last = Default::default();
        *CHARACTERS_SENT.lock().unwrap() = [0; 32];
        (p.game.clone(), p.sys11)
    };
    let folder = find_game(&name)?;
    if !python::wait_end(Duration::from_secs(5)) {
        return Err("The previous P-ROC game did not stop".into());
    }
    let mut output = GetAudioOutputMsg { target: 0, sampleRate: 0 };
    broadcast(c"GetAudioOutput:1", (&raw mut output).cast());
    let rate = if (8000..=96000).contains(&output.sampleRate) { f64::from(output.sampleRate) } else { 48000.0 };
    HOST.reset();
    HOST.mixer.lock().unwrap().reset(rate);
    HOST.display.clear();
    log(Level::Info, &format!("P-ROC game \"{name}\" in {}", folder.display()));
    let own = own_folder();
    let game = python::Game { folder, name: name.clone(), plugin: plugin_folder(), cache: own.as_ref().map(|p| p.join("cache")), python3: own.map(|p| p.join("python3").join(&name)), sys11 };
    python::start(game)?;
    PLAYING.store(true, Ordering::Release);

    static IDS: Mutex<Vec<&'static CStr>> = Mutex::new(vec![]);
    // "What is emulated and how it is exposed, not who emulates it" (ControllerPlugin.h): the machine, numbered like PinMAME
    let id = CString::new(format!("pinmame::{name}")).unwrap_or_default();
    let mut ids = IDS.lock().unwrap();
    let id = ids.iter().copied().find(|i| *i == id.as_c_str()).unwrap_or_else(|| {
        let id: &'static CStr = Box::leak(id.into_boxed_c_str());
        ids.push(id);
        id
    });
    CONTROLLERS.set(vec![ControllerDef { endpointId: endpoint(), gameId: id.as_ptr() }]);
    STATES.set(states());
    let id = CtlResId { endpointId: endpoint(), resId: SOUND_ID };
    SOUNDS.set(vec![AudioSrcId { id, overrideId: CtlResId::NONE, name: c"P-ROC".as_ptr(), desc: c"Sound of the P-ROC game".as_ptr(), target: 0 }]);
    MIXING.store(true, Ordering::Release);
    *MIXER.lock().unwrap() = std::thread::Builder::new().name("pyprocgame sound".into()).spawn(mix_sound).ok();
    Ok(())
}

fn stop() {
    if !PLAYING.swap(false, Ordering::AcqRel) {
        return;
    }
    HOST.ask_stop();
    MIXING.store(false, Ordering::Release);
    if let Some(t) = MIXER.lock().unwrap().take() {
        let _ = t.join();
    }
    if !python::wait_end(Duration::from_secs(3)) {
        log(Level::Warning, "The P-ROC game is slow to stop");
    }
    if let Some(a) = api() {
        // SAFETY: on the plugin thread
        unsafe { (a.FlushPendingCallbacks)(endpoint()) };
    }
    DISPLAYS.set(vec![]);
    SEGMENTS.set(vec![]);
    SEGMENTS_USED.store(false, Ordering::Release);
    SOUNDS.set(vec![]);
    STATES.set(vec![]);
    HOST.mechs.lock().unwrap().clear();
    CONTROLLERS.set(vec![]);
    HOST.mixer.lock().unwrap().reset(48000.0);
    HOST.clear_switches();
}

// ---- The objects of the scripts --------------------------------------------------------------------------

enum Value {
    None,
    Bool(bool),
    Int(i32),
    Text(String),
    /// Rows of two numbers
    Pairs(Vec<[i32; 2]>),
    /// Rows of three numbers
    Triples(Vec<[i32; 3]>),
    Object(&'static Class),
}

type Member = fn(&[ScriptVariant]) -> Value;

struct Class {
    definition: AtomicPtr<ScriptClassDef>,
    members: Vec<Member>,
    references: AtomicI32,
    last_released: fn(),
}

unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn free(p: *mut c_void);
}
unsafe extern "C" fn free_array(a: *mut ScriptArray) {
    // SAFETY: from malloc, below
    unsafe { free(a.cast()) }
}
unsafe extern "C" fn free_text(s: *mut ScriptString) {
    // SAFETY: from CString::into_raw, below
    drop(unsafe { CString::from_raw((*s).string) });
}

unsafe extern "C" fn call(me: *mut c_void, member: c_int, args: *mut ScriptVariant, ret: *mut ScriptVariant) {
    // SAFETY: the object is a Class, the arguments are those of its definition
    let (class, args) = unsafe {
        let class = &*me.cast::<Class>();
        let n = (*(&raw const (*class.definition.load(Ordering::Relaxed)).members).cast::<ScriptClassMemberDef>().add(member as usize)).nArgs as usize;
        (class, if args.is_null() || n == 0 { &[] } else { std::slice::from_raw_parts(args, n) })
    };
    let value = match member {
        0 => Value::Int(class.references.fetch_add(1, Ordering::AcqRel) + 1),
        1 => {
            let n = class.references.fetch_sub(1, Ordering::AcqRel) - 1;
            if n == 0 {
                (class.last_released)();
            }
            Value::Int(n)
        }
        _ => class.members[member as usize - 2](args),
    };
    if ret.is_null() {
        return;
    }
    // SAFETY: the host gives room for the value
    unsafe {
        *ret = match value {
            Value::None => return,
            Value::Bool(b) => ScriptVariant { vBool: b as c_char },
            Value::Int(i) => ScriptVariant { vInt: i },
            Value::Text(s) => ScriptVariant { vString: ScriptString { Release: free_text, string: CString::new(s).unwrap_or_default().into_raw() } },
            Value::Object(c) => {
                c.references.fetch_add(1, Ordering::AcqRel);
                ScriptVariant { vObject: std::ptr::from_ref(c).cast_mut().cast() }
            }
            Value::Pairs(rows) => ScriptVariant { vArray: array(&rows) },
            Value::Triples(rows) => ScriptVariant { vArray: array(&rows) },
        };
    }
}

/// An array of rows for the script: the function that frees it, the two lengths, then the data.
unsafe fn array<const N: usize>(rows: &[[i32; N]]) -> *mut ScriptArray {
    // SAFETY: room for all of it
    unsafe {
        let a = malloc(size_of::<ScriptArray>() + 8 + size_of_val(rows)).cast::<ScriptArray>();
        (*a).Release = free_array;
        let data = a.add(1).cast::<i32>();
        *data = rows.len() as i32;
        *data.add(1) = N as i32;
        std::ptr::copy_nonoverlapping(rows.as_ptr().cast(), data.add(2), rows.len() * N);
        a
    }
}

/// A name for the host: "@Game" is the class Game of this family.
fn family_name(prefix: &str, name: &'static CStr) -> &'static CStr {
    match name.to_str().unwrap_or("").strip_prefix('@') {
        Some(rest) => Box::leak(CString::new(format!("{prefix}{rest}")).unwrap_or_default().into_boxed_c_str()),
        None => name,
    }
}

/// Builds a class: (name, type, types of the arguments, function).
fn class(prefix: &str, name: &'static CStr, create: Option<unsafe extern "C" fn() -> *mut c_void>, last_released: fn(), members: &[(&'static CStr, &'static CStr, &[&'static CStr], Member)]) -> Class {
    let named = |name: &'static CStr| ScriptTypeNameDef { name: family_name(prefix, name).as_ptr(), id: 0 };
    let nothing = ScriptTypeNameDef { name: std::ptr::null(), id: 0 };
    let member = |name, kind, args: &[&'static CStr]| {
        let mut m = ScriptClassMemberDef { name: named(name), kind: named(kind), nArgs: args.len() as u32, callArgType: [nothing; MAX_ARGS], Call: call };
        m.callArgType.iter_mut().zip(args).for_each(|(a, n)| *a = named(n));
        m
    };
    let all: Vec<_> = [member(c"AddRef", c"uint32", &[]), member(c"Release", c"uint32", &[])].into_iter().chain(members.iter().map(|(n, k, a, _)| member(n, k, a))).collect();
    // SAFETY: room for the definition followed by its members; never freed
    let definition = unsafe {
        let d = malloc(size_of::<ScriptClassDef>() + size_of_val(&all[..])).cast::<ScriptClassDef>();
        (&raw mut (*d).name).write(named(name));
        (&raw mut (*d).CreateObject).write(create);
        (&raw mut (*d).nMembers).write(all.len() as u32);
        std::ptr::copy_nonoverlapping(all.as_ptr(), (&raw mut (*d).members).cast(), all.len());
        d
    };
    Class { definition: AtomicPtr::new(definition), members: members.iter().map(|m| m.3).collect(), references: AtomicI32::new(0), last_released }
}

// The kind of each argument is the one declared with the member
fn int(v: &ScriptVariant) -> i32 {
    // SAFETY: declared "int32"
    unsafe { v.vInt }
}
fn boolean(v: &ScriptVariant) -> bool {
    // SAFETY: declared "bool"
    unsafe { v.vBool != 0 }
}
fn words(v: &ScriptVariant) -> String {
    // SAFETY: declared "string"
    string(unsafe { v.vString.string })
}

/// Reports an error in the script of the table.
fn script_error(text: &str) {
    log(Level::Error, text);
    // SAFETY: null, or the table of the host
    if let Some(s) = unsafe { SCRIPT.load(Ordering::Acquire).as_ref() } {
        let text = CString::new(text).unwrap_or_default();
        // SAFETY: a string that ends by NUL
        unsafe { (s.OnError)(0, text.as_ptr()) };
    }
}

fn read(line: &[std::sync::atomic::AtomicU8]) -> Vec<u8> {
    line.iter().map(|v| v.load(Ordering::Relaxed)).collect()
}
/// What changed since the last call. `on` is the value of what is lit, unless the script asked for more precise ones
/// (`Controller.SolMask(2)`): from 1 for the coils, 2 for the lamps and the GI, as PinMAME does.
fn changes(which: usize, now: Vec<u8>, on: i32) -> Value {
    let mut p = PROPERTIES.lock().unwrap();
    let on = if p.modulated >= if which == 0 { 1 } else { 2 } { 255 } else { on };
    let last = &mut p.last[which];
    last.resize(now.len(), 0);
    let rows = now.iter().zip(&*last).enumerate().filter(|(_, (n, l))| n != l).map(|(i, (n, _))| [i as i32, i32::from(*n) * on]).collect();
    *last = now;
    Value::Pairs(rows)
}
/// The characters that changed: number, segments that changed, segments that are lit. For the tables that draw the score.
fn changed_segments(a: &[ScriptVariant]) -> Value {
    let mut last = CHARACTERS_SENT.lock().unwrap();
    let wanted = (int(&a[0]) as u32 as u64) << 32 | int(&a[1]) as u32 as u64;
    let now = HOST.segments.iter().flat_map(|l| l.characters()).map(|c| match c & 0x7f7f {
        // Three letters that pyprocgame does not draw like the ROMs, whose drawings the tables know
        0x2a4f => c & !0x0040, // B
        0x0879 | 0x0871 => c & !0x0800, // E, F
        _ => c,
    });
    let rows = now.zip(last.iter_mut()).enumerate().filter(|(i, (n, l))| wanted >> i & 1 != 0 && *n != **l);
    Value::Triples(rows.map(|(i, (n, l))| [i as i32, i32::from(std::mem::replace(l, n) ^ n), i32::from(n)]).collect())
}
static CHARACTERS_SENT: Mutex<[u16; 32]> = Mutex::new([0; 32]);

fn start() {
    if let Err(e) = run() {
        script_error(&e);
    }
}

/// A property that is only kept.
macro_rules! kept {
    ($name:literal, bool) => {
        [
            ($name, c"bool", &[], |_| Value::Bool(kept($name) != 0)),
            ($name, c"void", &[c"bool"], |a| keep($name, boolean(&a[0]) as i32)),
        ]
    };
    ($name:literal, $kind:literal) => {
        [($name, $kind, &[], |_| Value::Int(kept($name))), ($name, c"void", &[$kind], |a| keep($name, int(&a[0])))]
    };
}
fn kept(name: &'static CStr) -> i32 {
    PROPERTIES.lock().unwrap().values.get(name.to_str().unwrap_or("")).copied().unwrap_or(0)
}
fn keep(name: &'static CStr, value: i32) -> Value {
    PROPERTIES.lock().unwrap().values.insert(name.to_str().unwrap_or(""), value);
    Value::None
}

const PAIRS: &CStr = c"@StructArray";

/// The classes given to the scripts. There are two families of them: ours, and the ones that take the names of the
/// classes of PinMAME, for a table that asks for PinMAME and has a P-ROC game next to it.
struct Family {
    controller: Class,
    game: Class,
    game_settings: Class,
    settings: Class,
    array: SyncArray,
}
static OURS: LazyLock<Family> = LazyLock::new(|| family("PyProcGame_"));
static AS_PINMAME: LazyLock<Family> = LazyLock::new(|| family("PinMAME_"));
/// The family in use.
static PINMAME: AtomicBool = AtomicBool::new(false);
fn current() -> &'static Family {
    if PINMAME.load(Ordering::Acquire) { &AS_PINMAME } else { &OURS }
}

fn family(prefix: &'static str) -> Family {
    let value: &[MemberDef] = &[(c"Value", c"int", &[c"string"], |_| Value::Int(0)), (c"Value", c"void", &[c"string", c"int"], |_| Value::None)];
    Family {
        controller: class(prefix, c"@Controller", Some(create), stop, &controller_members()),
        game: class(prefix, c"@Game", None, || {}, &[
            (c"Name", c"string", &[], |_| Value::Text(PROPERTIES.lock().unwrap().game.clone())),
            (c"Settings", c"@GameSettings", &[], |_| Value::Object(&current().game_settings)),
        ]),
        game_settings: class(prefix, c"@GameSettings", None, || {}, value),
        settings: class(prefix, c"@Settings", None, || {}, value),
        array: SyncArray(std::cell::UnsafeCell::new(ScriptArrayDef {
            name: ScriptTypeNameDef { name: family_name(prefix, PAIRS).as_ptr(), id: NOT_REGISTERED },
            kind: ScriptTypeNameDef { name: c"int32".as_ptr(), id: 0 },
            nDimensions: 2,
            lowerBounds: [0; 10],
        })),
    }
}
impl Family {
    fn classes(&self) -> [&Class; 4] {
        [&self.settings, &self.game_settings, &self.game, &self.controller]
    }
}

type MemberDef = (&'static CStr, &'static CStr, &'static [&'static CStr], Member);
fn controller_members() -> Vec<MemberDef> {
    let mut m: Vec<MemberDef> = vec![
        // Above the version that all the scripts ask for
        (c"Version", c"string", &[], |_| Value::Text("03070000".into())),
        (c"IsPlugin", c"bool", &[], |_| Value::Bool(true)),
        (c"GameName", c"string", &[], |_| Value::Text(PROPERTIES.lock().unwrap().game.clone())),
        (c"GameName", c"void", &[c"string"], |a| {
            PROPERTIES.lock().unwrap().game = words(&a[0]);
            Value::None
        }),
        (c"ROMName", c"string", &[], |_| Value::Text(PROPERTIES.lock().unwrap().game.clone())),
        (c"SplashInfoLine", c"string", &[], |_| Value::Text(PROPERTIES.lock().unwrap().splash.clone())),
        (c"SplashInfoLine", c"void", &[c"string"], |a| {
            PROPERTIES.lock().unwrap().splash = words(&a[0]);
            Value::None
        }),
        (c"Sys11", c"bool", &[], |_| Value::Bool(PROPERTIES.lock().unwrap().sys11)),
        (c"Sys11", c"void", &[c"bool"], |a| {
            PROPERTIES.lock().unwrap().sys11 = boolean(&a[0]);
            Value::None
        }),
        (c"SolMask", c"int32", &[c"int"], |_| Value::Int(PROPERTIES.lock().unwrap().modulated)),
        (c"SolMask", c"void", &[c"int", c"int32"], |a| {
            if int(&a[0]) == 2 {
                PROPERTIES.lock().unwrap().modulated = int(&a[1]);
            }
            Value::None
        }),
        (c"Run", c"void", &[], |_| {
            start();
            Value::None
        }),
        (c"Run", c"void", &[c"int32"], |_| {
            start();
            Value::None
        }),
        (c"Run", c"void", &[c"int32", c"int"], |_| {
            start();
            Value::None
        }),
        (c"Stop", c"void", &[], |_| {
            stop();
            Value::None
        }),
        (c"Running", c"bool", &[], |_| Value::Bool(PLAYING.load(Ordering::Acquire) && python::is_running())),
        (c"Pause", c"bool", &[], |_| Value::Bool(HOST.paused())),
        (c"Pause", c"void", &[c"bool"], |a| {
            HOST.pause(boolean(&a[0]));
            Value::None
        }),
        (c"Switch", c"bool", &[c"int"], |a| Value::Bool(usize::try_from(int(&a[0])).is_ok_and(|n| HOST.switch(n)))),
        (c"Switch", c"void", &[c"int", c"bool"], |a| {
            if let Ok(n) = usize::try_from(int(&a[0])) {
                HOST.set_switch(n, boolean(&a[1]));
            }
            Value::None
        }),
        (c"Lamp", c"bool", &[c"int"], |a| Value::Bool(read(&HOST.lamps).get(int(&a[0]) as usize).is_some_and(|v| *v != 0))),
        (c"Solenoid", c"bool", &[c"int"], |a| Value::Bool(read(&HOST.coils).get(int(&a[0]) as usize).is_some_and(|v| *v != 0))),
        (c"GIString", c"int32", &[c"int"], |a| Value::Int(read(&HOST.gi).get(int(&a[0]) as usize).map_or(0, |v| i32::from(*v) * 8))),
        (c"ChangedSolenoids", PAIRS, &[], |_| changes(0, read(&HOST.coils), 1)),
        (c"ChangedLamps", PAIRS, &[], |_| changes(1, read(&HOST.lamps), 1)),
        (c"ChangedGIStrings", PAIRS, &[], |_| changes(2, read(&HOST.gi)[..GI].to_vec(), 8)),
        (c"ChangedLEDs", PAIRS, &[c"int", c"int"], changed_segments),
        (c"ChangedLEDs", PAIRS, &[c"int", c"int", c"int"], changed_segments),
        (c"ChangedLEDs", PAIRS, &[c"int", c"int", c"int", c"int"], changed_segments),
        (c"TimeFence", c"void", &[c"double"], |a| {
            // SAFETY: declared "double"
            HOST.set_fence(unsafe { a[0].vDouble });
            Value::None
        }),
        (c"NewSoundCommands", PAIRS, &[], |_| Value::Pairs(vec![])),
        (c"Mech", c"void", &[c"int", c"int32"], |a| {
            HOST.mechs.lock().unwrap().set(int(&a[0]), int(&a[1]));
            Value::None
        }),
        (c"GetMech", c"int32", &[c"int"], |a| Value::Int(HOST.mechs.lock().unwrap().get(int(&a[0])))),
        (c"Dip", c"int32", &[c"int"], |_| Value::Int(0)),
        (c"Dip", c"void", &[c"int", c"int32"], |_| Value::None),
        (c"Games", c"@Game", &[c"string"], |_| Value::Object(&current().game)),
        (c"Settings", c"@Settings", &[], |_| Value::Object(&current().settings)),
        (c"ChangedNVRAM", PAIRS, &[], |_| Value::Pairs(vec![])),
        (c"ShowOptsDialog", c"void", &[], |_| Value::None),
        (c"ShowOptsDialog", c"void", &[c"int32"], |_| Value::None),
    ];
    m.extend(kept!(c"HandleKeyboard", bool) as [MemberDef; 2]);
    m.extend(kept!(c"Hidden", bool) as [MemberDef; 2]);
    m.extend(kept!(c"DoubleSize", bool) as [MemberDef; 2]);
    m.extend(kept!(c"LockDisplay", bool) as [MemberDef; 2]);
    m.extend(kept!(c"ShowFrame", bool) as [MemberDef; 2]);
    m.extend(kept!(c"ShowDMDOnly", bool) as [MemberDef; 2]);
    m.extend(kept!(c"ShowTitle", bool) as [MemberDef; 2]);
    m.extend(kept!(c"IgnoreRomCrc", bool) as [MemberDef; 2]);
    m.extend(kept!(c"CabinetMode", bool) as [MemberDef; 2]);
    m.extend(kept!(c"HandleMechanics", c"int32") as [MemberDef; 2]);
    m.extend(kept!(c"FastFrames", c"int") as [MemberDef; 2]);
    m.extend(kept!(c"SoundMode", c"int") as [MemberDef; 2]);
    m
}

unsafe extern "C" fn create() -> *mut c_void {
    let mut p = PROPERTIES.lock().unwrap();
    (p.sys11, p.modulated) = (false, 0);
    p.values.clear();
    drop(p);
    HOST.clear_switches();
    let me = &current().controller;
    me.references.fetch_add(1, Ordering::AcqRel);
    std::ptr::from_ref(me).cast_mut().cast()
}

struct SyncArray(std::cell::UnsafeCell<ScriptArrayDef>);
// SAFETY: only the host touches it, on its thread
unsafe impl Sync for SyncArray {}
// SAFETY: as above
unsafe impl Send for SyncArray {}

// ---- Settings, load and unload ---------------------------------------------------------------------------

static FOLDER: LazyLock<Mutex<CString>> = LazyLock::new(Mutex::default);
static SETTING: SyncSetting = SyncSetting(std::cell::UnsafeCell::new(MsgSettingDef {
    propId: c"GamesFolder".as_ptr(),
    name: c"P-ROC games folder".as_ptr(),
    description: c"Folder that holds the pyprocgame games, one subfolder per game name. A 'pyprocgame' folder next to the table comes first".as_ptr(),
    isUserEditable: 1,
    kind: SETTING_FOLDER,
    defVal: c"".as_ptr(),
    Get: get_folder,
    Set: set_folder,
    unused: [0; 2],
}));
struct SyncSetting(std::cell::UnsafeCell<MsgSettingDef>);
// SAFETY: only the host touches it, on its thread
unsafe impl Sync for SyncSetting {}
extern "C" fn get_folder() -> *const c_char {
    FOLDER.lock().unwrap().as_ptr()
}
extern "C" fn set_folder(v: *const c_char) {
    *FOLDER.lock().unwrap() = CString::new(string(v)).unwrap_or_default();
}

/// Called by VPX when the plugin is enabled.
///
/// # Safety
/// `host` is the table of functions of VPX.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn PyProcGamePluginLoad(id: u32, host: *const MsgPluginAPI) {
    ENDPOINT.store(id, Ordering::Relaxed);
    API.store(host.cast_mut(), Ordering::Release);
    LOGGER.store(get_api(c"Login", c"GetAPI:1"), Ordering::Release);
    stay_loaded();
    let script = get_api::<ScriptablePluginAPI>(c"Scriptable", c"GetAPI:1");
    SCRIPT.store(script, Ordering::Release);
    PINMAME.store(false, Ordering::Release);
    // SAFETY: the tables of the host, and definitions that are never freed
    unsafe {
        ((*host).RegisterSetting)(id, SETTING.0.get());
        if let Some(s) = script.as_ref() {
            register(s, &OURS, id);
            (s.SetCOMObjectOverride)(c"VPROC.Controller".as_ptr(), OURS.controller.definition.load(Ordering::Relaxed));
        }
        // PinMAME may be loaded after us
        let loaded = ((*host).GetMsgID)(c"MsgPlugin".as_ptr(), c"OnPluginLoaded:1".as_ptr());
        ((*host).SubscribeMsg)(id, loaded, on_plugin_loaded, std::ptr::null_mut());
        PLUGIN_LOADED.store(loaded, Ordering::Release); // Released with the subscription
        let unloaded = ((*host).GetMsgID)(c"MsgPlugin".as_ptr(), c"OnPluginUnloaded:1".as_ptr());
        ((*host).SubscribeMsg)(id, unloaded, on_plugin_unloaded, std::ptr::null_mut());
        PLUGIN_UNLOADED.store(unloaded, Ordering::Release);
        view::open(&*host);
    }
    crate::page::open(get_api(c"PagedUI", c"GetAPI:1"), id);
    follow_table(true);
}

unsafe fn register(s: &ScriptablePluginAPI, family: &Family, id: u32) {
    // SAFETY: definitions that are never freed
    unsafe {
        (s.RegisterScriptArrayType)(family.array.0.get());
        for c in family.classes() {
            (s.RegisterScriptClass)(c.definition.load(Ordering::Relaxed));
        }
        (s.SubmitTypeLibrary)(id);
    }
}

/// Number of a type that VPX does not know
const NOT_REGISTERED: u32 = u32::MAX;

unsafe fn unregister(s: &ScriptablePluginAPI, family: &Family) {
    // SAFETY: definitions that are never freed; VPX may have others under the same names
    unsafe {
        for c in family.classes().into_iter().rev() {
            let d = c.definition.load(Ordering::Relaxed);
            if (s.GetClassDef)((*d).name.name) == d {
                (s.UnregisterScriptClass)(d);
            }
        }
        let array = family.array.0.get();
        if (*array).name.id != NOT_REGISTERED {
            (s.UnregisterScriptArrayType)(array);
            (*array).name.id = NOT_REGISTERED;
        }
    }
}

static PLUGIN_LOADED: AtomicU32 = AtomicU32::new(0);
unsafe extern "C" fn on_plugin_loaded(_: u32, _: *mut c_void, _: *mut c_void) {
    follow_table(true);
}
static PLUGIN_UNLOADED: AtomicU32 = AtomicU32::new(0);
unsafe extern "C" fn on_plugin_unloaded(_: u32, _: *mut c_void, name: *mut c_void) {
    if string(name.cast_const().cast()) == "PinMAME" {
        THEIRS.lock().unwrap().0.clear(); // Its definitions are freed
    }
}

/// The classes of PinMAME, while ours are in their place.
struct Theirs(Vec<*mut ScriptClassDef>);
// SAFETY: only used on the thread of the plugins
unsafe impl Send for Theirs {}
static THEIRS: Mutex<Theirs> = Mutex::new(Theirs(vec![]));

/// Tells everybody that classes have changed.
fn tell_plugins(event: &CStr) {
    if let Some(a) = api() {
        // SAFETY: strings that end by NUL
        unsafe {
            let id = (a.GetMsgID)(c"MsgPlugin".as_ptr(), event.as_ptr());
            (a.BroadcastMsg)(endpoint(), id, c"PyProcGame".as_ptr().cast_mut().cast());
            (a.ReleaseMsgID)(id);
        }
    }
}

/// VPX keeps the plugins from one table to the next: PinMAME gets its place back for a table that has no P-ROC game.
/// Called each time the table may have changed, before its script starts.
pub fn follow_table(again: bool) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    static LAST: Mutex<Option<PathBuf>> = Mutex::new(None);
    // SAFETY: null, or the table of the host
    let Some(s) = (unsafe { SCRIPT.load(Ordering::Acquire).as_ref() }) else { return };
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let table = Some(table_file());
    let changed = std::mem::replace(&mut *LAST.lock().unwrap(), table.clone()) != table;
    if changed || again {
        if game_of_table().is_some() {
            take_the_place_of_pinmame(s);
        } else if PINMAME.load(Ordering::Acquire) {
            give_the_place_back(s);
        }
    }
    BUSY.store(false, Ordering::Release);
}

fn give_the_place_back(s: &ScriptablePluginAPI) {
    // SAFETY: the definitions of PinMAME are forgotten when it is unloaded
    unsafe {
        unregister(s, &AS_PINMAME);
        tell_plugins(c"OnPluginUnloaded:1");
        for d in std::mem::take(&mut THEIRS.lock().unwrap().0) {
            (s.RegisterScriptClass)(d); // Does nothing for those that are still there
        }
        (s.SubmitTypeLibrary)(endpoint());
        PINMAME.store(false, Ordering::Release);
        tell_plugins(c"OnPluginLoaded:1");
        (s.SetCOMObjectOverride)(c"VPinMAME.Controller".as_ptr(), (s.GetClassDef)(c"PinMAME_Controller".as_ptr()));
        if (s.GetClassDef)(c"B2S_Server".as_ptr()).is_null() {
            (s.SetCOMObjectOverride)(c"B2S.Server".as_ptr(), std::ptr::null());
        }
    }
    log(Level::Info, "This table has no P-ROC game: PinMAME is back in its place");
}

/// A table that asks for PinMAME gets the P-ROC game that is next to it, without a change in its script.
///
/// The classes of PinMAME are replaced by ours under the same names, so the B2S plugin, that looks for them by name,
/// lights the backglass with the P-ROC game too.
fn take_the_place_of_pinmame(s: &ScriptablePluginAPI) {
    let ours = AS_PINMAME.controller.definition.load(Ordering::Relaxed);
    // SAFETY: the definitions are those of the plugins that are loaded, or ours
    unsafe {
        if (s.GetClassDef)(c"PinMAME_Controller".as_ptr()) != ours {
            // Removing a class removes those that mention it: all of them are kept, to give them back
            let names = [c"PinMAME_Rom", c"PinMAME_Roms", c"PinMAME_Game", c"PinMAME_Games", c"PinMAME_Settings", c"PinMAME_GameSettings", c"PinMAME_ControllerSettings", c"PinMAME_Controller"];
            let theirs: Vec<_> = names.iter().map(|n| (s.GetClassDef)(n.as_ptr())).filter(|d| !d.is_null()).collect();
            for c in AS_PINMAME.classes() {
                let d = (s.GetClassDef)((*c.definition.load(Ordering::Relaxed)).name.name);
                if !d.is_null() {
                    (s.UnregisterScriptClass)(d);
                }
            }
            if !theirs.is_empty() {
                tell_plugins(c"OnPluginUnloaded:1"); // Who kept them must look for them again
            }
            THEIRS.lock().unwrap().0 = theirs;
            register(s, &AS_PINMAME, endpoint());
            PINMAME.store(true, Ordering::Release);
            tell_plugins(c"OnPluginLoaded:1");
            log(Level::Info, "This table has a P-ROC game: it takes the place of PinMAME");
        }
        (s.SetCOMObjectOverride)(c"VPinMAME.Controller".as_ptr(), ours);
        if (s.GetClassDef)(c"B2S_Server".as_ptr()).is_null() {
            // Without the B2S plugin, the B2S server of the computer would start the real PinMAME: the script goes on without it
            (s.SetCOMObjectOverride)(c"B2S.Server".as_ptr(), no_object());
        }
    }
}

/// A class that never gives an object.
fn no_object() -> *const ScriptClassDef {
    static NOTHING: LazyLock<Class> = LazyLock::new(|| class("PyProcGame_", c"@Nothing", None, || {}, &[]));
    NOTHING.definition.load(Ordering::Relaxed)
}

/// Called by VPX when the plugin is disabled.
///
/// # Safety
/// After `PyProcGamePluginLoad`, on the same thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn PyProcGamePluginUnload() {
    stop();
    crate::page::close(get_api(c"PagedUI", c"GetAPI:1"), endpoint());
    // SAFETY: as above
    unsafe {
        if let Some(s) = SCRIPT.swap(std::ptr::null_mut(), Ordering::AcqRel).as_ref() {
            (s.SetCOMObjectOverride)(c"VPROC.Controller".as_ptr(), std::ptr::null());
            unregister(s, &OURS);
            if PINMAME.swap(false, Ordering::AcqRel) {
                (s.SetCOMObjectOverride)(c"VPinMAME.Controller".as_ptr(), std::ptr::null());
                if (s.GetClassDef)(c"B2S_Server".as_ptr()).is_null() {
                    (s.SetCOMObjectOverride)(c"B2S.Server".as_ptr(), std::ptr::null());
                }
                unregister(s, &AS_PINMAME);
            }
            THEIRS.lock().unwrap().0.clear();
        }
        if let Some(a) = api() {
            let loaded = PLUGIN_LOADED.load(Ordering::Acquire);
            (a.UnsubscribeMsg)(loaded, on_plugin_loaded, std::ptr::null_mut());
            (a.ReleaseMsgID)(loaded);
            let unloaded = PLUGIN_UNLOADED.load(Ordering::Acquire);
            (a.UnsubscribeMsg)(unloaded, on_plugin_unloaded, std::ptr::null_mut());
            (a.ReleaseMsgID)(unloaded);
            view::close(a);
            (a.FlushPendingCallbacks)(endpoint());
        }
    }
    LOGGER.store(std::ptr::null_mut(), Ordering::Release);
    API.store(std::ptr::null_mut(), Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// VPX takes the first member that fits: a second one would never be called.
    #[test]
    fn each_member_is_declared_once() {
        let mut seen = std::collections::HashSet::new();
        for (name, kind, args, _) in controller_members() {
            assert!(seen.insert((name, kind == c"void", args.len())), "{name:?} with {} arguments is declared twice", args.len());
        }
    }
}
