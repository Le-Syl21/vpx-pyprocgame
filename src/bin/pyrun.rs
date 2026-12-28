//! Runs a Python 2 file in the embedded Python 3: pyrun FILE.py
fn main() {
    let path = std::env::args().nth(1).expect("pyrun FILE.py");
    if vpx_pyprocgame::python::run_file(&path).is_err() {
        std::process::exit(1);
    }
}
