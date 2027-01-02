// SPDX-License-Identifier: MIT
//
// Where the picture goes: ~/Pictures/screenshot-<date>-<time>.png, or the
// file the caller names.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Year, month, day, hour, minute, second.
pub type Time = [i32; 6];

pub fn now() -> Time {
    // SAFETY: time and localtime_r fill values that belong to us.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            libc::gmtime_r(&t, &mut tm);
        }
        [tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec]
    }
}

/// The file's name; from the second picture in the same second on with a
/// number.
pub fn file_name(t: Time, n: u32) -> String {
    let [y, mo, d, h, mi, s] = t;
    let more = if n > 1 { format!("-{n}") } else { String::new() };
    format!("screenshot-{y:04}-{mo:02}-{d:02}-{h:02}{mi:02}{s:02}{more}.png")
}

/// Writes all of it, or leaves no file behind.
fn write(mut file: File, path: &Path, data: &[u8]) -> Result<(), String> {
    file.write_all(data).and_then(|()| file.sync_all()).map_err(|e| {
        let _ = fs::remove_file(path);
        format!("cannot write {}: {e}", path.display())
    })
}

/// Saves into `dir` (made if missing) under a name no file has yet.
pub fn in_dir(dir: &Path, time: Time, data: &[u8]) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    for n in 1..1000 {
        let path = dir.join(file_name(time, n));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return write(file, &path, data).map(|()| path),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("cannot write {}: {e}", path.display())),
        }
    }
    Err(format!("no free file name in {}", dir.display()))
}

/// Saves as `path`. A file that is there is only replaced by a whole one.
pub fn as_file(path: &Path, data: &[u8]) -> Result<PathBuf, String> {
    let name = path.file_name().ok_or(format!("{} is not a file name", path.display()))?;
    let part = path.with_file_name(format!(".{}.{}.part", name.to_string_lossy(), std::process::id()));
    let file = File::create(&part).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    write(file, &part, data)?;
    fs::rename(&part, path).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("cannot write {}: {e}", path.display())
    })?;
    Ok(path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIME: Time = [2027, 1, 2, 18, 15, 0];

    #[test]
    fn names() {
        assert_eq!(file_name(TIME, 1), "screenshot-2027-01-02-181500.png");
        assert_eq!(file_name([2027, 11, 22, 3, 4, 5], 2), "screenshot-2027-11-22-030405-2.png");
    }

    #[test]
    fn saving() {
        let dir = std::env::temp_dir().join(format!("screenshot-test-{}-save", std::process::id()));
        let pictures = dir.join("Pictures");
        let a = in_dir(&pictures, TIME, b"a").unwrap();
        let b = in_dir(&pictures, TIME, b"b").unwrap();
        assert_eq!(a, pictures.join("screenshot-2027-01-02-181500.png"));
        assert_eq!(b, pictures.join("screenshot-2027-01-02-181500-2.png"));
        assert_eq!((fs::read(&a).unwrap(), fs::read(&b).unwrap()), (b"a".to_vec(), b"b".to_vec()));
        as_file(&a, b"new").unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"new");
        assert!(as_file(&dir.join("missing/x.png"), b"x").is_err());
        assert!(as_file(&pictures, b"x").is_err(), "a folder");
        assert_eq!(fs::read_dir(&pictures).unwrap().count(), 2, "no parts left");
        fs::remove_dir_all(&dir).unwrap();
    }
}
