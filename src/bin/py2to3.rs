//! Converts files to Python 3 syntax: py2to3 IN_DIR OUT_DIR (tests of the converter on a corpus).
use std::{fs, path::Path};

fn walk(dir: &Path, f: &mut impl FnMut(&Path)) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_symlink() {
            continue;
        }
        if p.is_dir() {
            walk(&p, f);
        } else if p.extension().is_some_and(|x| x == "py") {
            f(&p);
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (from, to) = (Path::new(&a[1]), Path::new(&a[2]));
    let (start, mut files, mut lines) = (std::time::Instant::now(), 0, 0);
    walk(from, &mut |p| {
        let text = vpx_pyprocgame::py2::convert_bytes(&fs::read(p).unwrap());
        files += 1;
        lines += text.lines().count();
        let out = to.join(p.strip_prefix(from).unwrap());
        fs::create_dir_all(out.parent().unwrap()).unwrap();
        fs::write(out, text).unwrap();
    });
    println!("{files} files, {lines} lines in {:.2} s", start.elapsed().as_secs_f64());
}
