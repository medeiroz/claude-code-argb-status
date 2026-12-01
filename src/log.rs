//! A small log in the data folder. It starts over when it reaches the limit; failures are ignored, because there
//! is nowhere else to report them.

use std::io::Write;
use std::path::Path;

use crate::clock::local_stamp;

pub const LIMIT: u64 = 200 * 1024;

pub fn log(home: &Path, line: &str) {
    let path = home.join("app.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() >= LIMIT) {
        let _ = std::fs::remove_file(&path);
    }
    let _ = std::fs::create_dir_all(home);
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{} {line}", local_stamp());
    }
}
