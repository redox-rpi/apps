// SPDX-License-Identifier: MIT
//
// One screenshot at a time: a lock file with the holder's process number.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Lock(PathBuf);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only asks whether the process exists.
    let gone = unsafe { libc::kill(pid, 0) } != 0
        && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
    !gone
}

/// Waits for its turn. A lock whose holder no longer runs is taken over.
pub fn take(path: &Path, wait: Duration) -> Result<Lock, String> {
    let start = Instant::now();
    loop {
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(mut file) => {
                let lock = Lock(path.to_path_buf());
                write!(file, "{}", std::process::id()).map_err(|e| format!("{}: {e}", path.display()))?;
                return Ok(lock);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
        let holder = fs::read_to_string(path).ok().and_then(|s| s.trim().parse().ok());
        // No number: just made, or its maker died before writing it.
        if !holder.map_or(start.elapsed() < Duration::from_secs(3), alive) {
            let _ = fs::remove_file(path);
            continue;
        }
        if start.elapsed() > wait {
            return Err("another screenshot is still being taken".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_at_a_time() {
        let path = std::env::temp_dir().join(format!("screenshot-test-{}.lock", std::process::id()));
        let first = take(&path, Duration::ZERO).unwrap();
        assert!(take(&path, Duration::from_millis(100)).is_err());
        drop(first);
        drop(take(&path, Duration::ZERO).unwrap());
        // Left behind by a process that is gone.
        fs::write(&path, i32::MAX.to_string()).unwrap();
        drop(take(&path, Duration::ZERO).unwrap());
        assert!(!path.exists());
    }
}
