//! The program finds the Python that is in its folder.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // A portable Python does not know where it was unpacked
    println!("cargo:rerun-if-env-changed=PYO3_PYTHON");
    if let Some(python) = std::env::var_os("PYO3_PYTHON").map(std::path::PathBuf::from)
        && let Some(root) = python.parent().and_then(|p| if p.ends_with("bin") { p.parent() } else { Some(p) })
    {
        for lib in ["lib", "libs"].map(|l| root.join(l)).iter().filter(|l| l.is_dir()) {
            println!("cargo:rustc-link-search=native={}", lib.display());
        }
    }
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => println!("cargo:rustc-link-arg-bins=-Wl,-rpath,@loader_path/python/lib"),
        Ok("linux") => println!("cargo:rustc-link-arg-bins=-Wl,-rpath,$ORIGIN/python/lib"),
        _ => {}
    }
}
