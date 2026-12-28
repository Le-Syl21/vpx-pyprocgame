//! The files that VPX had open when it started this program: a game must not find them.
//!
//! Under Linux and macOS a program inherits all of them that were not marked: among them may be the connection to the
//! screen and the keyboard. Windows gives only the two pipes (src/launch_windows.rs).

/// Closes them all, but the input, the output and the errors.
#[cfg(unix)]
pub fn close() {
    unsafe extern "C" {
        #[cfg(target_os = "linux")]
        fn close_range(first: u32, last: u32, flags: i32) -> i32;
        fn close(file: i32) -> i32;
        fn getdtablesize() -> i32;
    }
    // SAFETY: called first, when nothing here has opened a file yet
    unsafe {
        #[cfg(target_os = "linux")]
        if close_range(3, u32::MAX, 0) == 0 {
            return;
        }
        (3..getdtablesize().clamp(1024, 1 << 20)).for_each(|f| {
            close(f);
        });
    }
}
#[cfg(windows)]
pub fn close() {}
