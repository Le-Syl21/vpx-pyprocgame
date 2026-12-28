//! Runs one game for the plugin, that talks to it through its input and its output (common/src/wire.rs).
use common::{
    Level, log,
    host::{HOST, IN_GAME},
    wire::{Start, ToGame},
};
use game::{audio, cage, files, guard, out, python};
use std::{fs::File, io::BufReader, sync::atomic::Ordering};

/// Takes the two pipes for us alone: a library that prints would write in the middle of a message.
fn pipes() -> std::io::Result<(File, File)> {
    #[cfg(unix)]
    let pipes = {
        use std::os::fd::AsFd;
        (std::io::stdin().as_fd().try_clone_to_owned()?.into(), std::io::stdout().as_fd().try_clone_to_owned()?.into())
    };
    #[cfg(windows)]
    let pipes = {
        use std::os::windows::io::AsHandle;
        (std::io::stdin().as_handle().try_clone_to_owned()?.into(), std::io::stdout().as_handle().try_clone_to_owned()?.into())
    };
    #[cfg_attr(windows, link(name = "ucrt"))]
    unsafe extern "C" {
        #[cfg_attr(windows, link_name = "_open")]
        fn open(path: *const std::ffi::c_char, flags: i32, ...) -> i32;
        #[cfg_attr(windows, link_name = "_dup2")]
        fn dup2(from: i32, to: i32) -> i32;
    }
    // SAFETY: a text that ends by NUL, and numbers of files; read and write
    unsafe {
        let nothing = open(if cfg!(windows) { c"NUL" } else { c"/dev/null" }.as_ptr(), 2);
        dup2(nothing, 0);
        dup2(nothing, 1);
    }
    Ok(pipes)
}

/// Follows what the plugin says, until the end.
fn follow(mut from: BufReader<File>) {
    loop {
        match ToGame::read(&mut from) {
            Ok(Some(ToGame::Switches(all))) => all.iter().enumerate().for_each(|(n, on)| HOST.set_switch(n, *on)),
            Ok(Some(ToGame::Switch(n, on))) => HOST.set_switch(n, on),
            Ok(Some(ToGame::Numbering(n))) => HOST.set_numbering(n),
            Ok(Some(ToGame::Pause(p))) => HOST.pause(p),
            Ok(Some(ToGame::Fence(t))) => HOST.set_fence(t),
            Ok(Some(ToGame::Start(_))) => {}
            Ok(Some(ToGame::Stop)) => HOST.ask_stop(),
            // VPX is gone
            Ok(None) | Err(_) => {
                HOST.ask_stop();
                std::thread::sleep(std::time::Duration::from_secs(3));
                std::process::exit(2);
            }
        }
    }
}

fn play(start: Start, from: BufReader<File>) -> bool {
    guard::allow(&start);
    // First of all, and before the first thread
    let cage = cage::enter(&guard::Folders::of(&start));
    log(if cage == cage::Cage::Closed { Level::Info } else { Level::Warning }, cage.text());
    HOST.reset();
    audio::MIXER.lock().unwrap().reset(start.rate.clamp(8000.0, 96000.0));
    std::thread::spawn(move || follow(from));
    let recorded = start.recorded;
    let sound = std::thread::spawn(move || audio::play(recorded));
    let result = python::deep(move || python::run(&start));
    if let Some(Err(e)) = &result {
        log(Level::Error, &format!("The game stopped: {e}"));
    }
    HOST.stop.store(true, Ordering::Release);
    let _ = sound.join();
    matches!(result, Some(Ok(())))
}

fn main() {
    files::close();
    // Said by the plugin, but this program is always in a game
    // SAFETY: there is no other thread yet
    unsafe { std::env::set_var("PYPROCGAME_IN_GAME", "1") };
    assert!(*IN_GAME);
    let Ok((from, to)) = pipes() else { std::process::exit(3) };
    let mut from = BufReader::new(from);
    let Ok(Some(ToGame::Start(start))) = ToGame::read(&mut from) else {
        eprintln!("This program is started by the plugin of Visual Pinball X, with a game");
        std::process::exit(3);
    };
    out::to_plugin(to);
    // Without waiting for Python to put everything away
    std::process::exit(i32::from(!play(*start, from)));
}
