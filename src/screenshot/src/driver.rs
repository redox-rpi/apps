// SPDX-License-Identifier: MIT
//
// The two display drivers of a redox-rpi card and how they are asked for a
// picture of the screen. No program but the driver can read the screen's
// memory, so the driver writes the picture itself, as a binary PPM file.
//
// rpi-fbd  /tmp/fbshot.request holds the path to write to (moved there
//          whole). The driver looks twice a second, writes the picture and
//          then removes the request.
// vc4d     /tmp/vc4shot.request just has to exist. The driver looks every 3
//          seconds, removes the request and then writes /tmp/vc4shot.ppm.
//
// Both only need a file in /tmp, so this works as a normal user. The
// picture file is made here first: the driver, which runs as root, then
// writes into a file that belongs to the caller.

use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::picture::{self, Picture};

const POLL: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Driver {
    Vc4d,
    RpiFbd,
}

impl Driver {
    fn name(self) -> &'static str {
        match self {
            Driver::Vc4d => "vc4d",
            Driver::RpiFbd => "rpi-fbd",
        }
    }
}

/// The driver that has the display, from the kernel's list of processes.
/// vc4d ends at once when it is not chosen at boot, so it wins when it runs.
pub fn running(processes: &str) -> Option<Driver> {
    let runs = |name: &str| processes.split_whitespace().any(|word| word.rsplit('/').next() == Some(name));
    [Driver::Vc4d, Driver::RpiFbd].into_iter().find(|d| runs(d.name()))
}

/// Files that are removed again, whatever happens.
struct Remove(Vec<PathBuf>);

impl Drop for Remove {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

/// Asks `driver` for the screen; `tmp` is /tmp. Only one caller at a time
/// (see lock.rs): vc4d has one fixed picture file.
pub fn take(driver: Driver, tmp: &Path, wait: Duration) -> Result<Picture, String> {
    let name = driver.name();
    let (request, ppm) = match driver {
        Driver::Vc4d => (tmp.join("vc4shot.request"), tmp.join("vc4shot.ppm")),
        Driver::RpiFbd => (tmp.join("fbshot.request"), tmp.join(format!("screenshot-{}.ppm", std::process::id()))),
    };
    let request_new = tmp.join(format!("screenshot-{}.request", std::process::id()));
    // An old picture must not be taken for the new one.
    match fs::remove_file(&ppm) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(format!("cannot remove the old {}: {e}", ppm.display())),
        _ => {}
    }
    let _cleanup = Remove(vec![ppm.clone(), request.clone(), request_new.clone()]);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&ppm)
        .map_err(|e| format!("cannot write {}: {e}", ppm.display()))?;
    fs::write(&request_new, ppm.to_string_lossy().as_bytes())
        .and_then(|()| fs::rename(&request_new, &request))
        .map_err(|e| format!("cannot write {}: {e}", request.display()))?;

    let start = Instant::now();
    let mut size = 0;
    loop {
        // Asked before the file is read: rpi-fbd is done when its request
        // is gone. vc4d only starts then, so there the size decides.
        let answered = !request.exists();
        let len = fs::metadata(&ppm).map(|m| m.len()).unwrap_or(0);
        if answered && (len != size || driver == Driver::RpiFbd) {
            size = len;
            let data = fs::read(&ppm).map_err(|e| format!("cannot read {}: {e}", ppm.display()))?;
            if let Some(picture) = picture::parse_ppm(data)? {
                return Ok(picture);
            }
            if driver == Driver::RpiFbd {
                return Err(format!("{name} could not write the picture to {} (disk full?)", tmp.display()));
            }
        }
        if start.elapsed() > wait {
            return Err(if answered {
                format!("{name} did not finish the picture in {} (disk full?)", tmp.display())
            } else {
                format!("the display driver {name} did not answer within {} s", wait.as_secs())
            });
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const HEAD: &str = "PID   EUID  EGID  STAT  CPU   AFFINITY   ACTTIME     SCHTIME     PRIVATE SHARED  VIRT    NAME\n";

    #[test]
    fn which_driver() {
        let line = |name: &str| format!("21    0     0     UB    #1    all        00:00:01.02 00:00:00.03 1 MB    2 MB    3 MB    {name}\n");
        let fb = line("/scheme/initfs/bin/rpi-fbd");
        let vc4 = line("/usr/bin/vc4d");
        assert_eq!(running(&format!("{HEAD}{fb}")), Some(Driver::RpiFbd));
        assert_eq!(running(&format!("{HEAD}{fb}{vc4}")), Some(Driver::Vc4d));
        assert_eq!(running(&format!("{HEAD}{}", line("vc4d"))), Some(Driver::Vc4d));
        assert_eq!(running(&format!("{HEAD}{}", line("/usr/bin/vc4shot"))), None);
        assert_eq!(running(HEAD), None);
    }

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("screenshot-test-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn empty(dir: &Path) -> bool {
        fs::read_dir(dir).unwrap().next().is_none()
    }

    const PPM: &[u8] = b"P6\n2 1\n255\nabcdef";

    /// Waits for the request and removes it, like both drivers.
    fn request(path: &Path) -> String {
        loop {
            if let Ok(text) = fs::read_to_string(path) {
                return text;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn from_rpi_fbd() {
        let dir = dir("fbd");
        let d = dir.clone();
        let driver = std::thread::spawn(move || {
            let path = request(&d.join("fbshot.request"));
            fs::write(path, PPM).unwrap();
            fs::remove_file(d.join("fbshot.request")).unwrap();
        });
        let p = take(Driver::RpiFbd, &dir, Duration::from_secs(5)).unwrap();
        driver.join().unwrap();
        assert_eq!((p.width, p.height, p.rgb()), (2, 1, &b"abcdef"[..]));
        assert!(empty(&dir));
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn from_vc4d_written_in_parts_over_an_old_picture() {
        let dir = dir("vc4d");
        fs::write(dir.join("vc4shot.ppm"), b"P6\n1 1\n255\nold").unwrap();
        let d = dir.clone();
        let driver = std::thread::spawn(move || {
            request(&d.join("vc4shot.request"));
            fs::remove_file(d.join("vc4shot.request")).unwrap();
            std::thread::sleep(Duration::from_millis(150));
            let mut f = fs::File::create(d.join("vc4shot.ppm")).unwrap();
            for part in [&PPM[..7], &PPM[7..13], &PPM[13..]] {
                f.write_all(part).unwrap();
                std::thread::sleep(Duration::from_millis(120));
            }
        });
        let p = take(Driver::Vc4d, &dir, Duration::from_secs(5)).unwrap();
        driver.join().unwrap();
        assert_eq!(p.rgb(), b"abcdef");
        assert!(empty(&dir));
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn no_answer_and_a_full_disk() {
        let dir = dir("none");
        let wait = Duration::from_millis(200);
        let err = take(Driver::Vc4d, &dir, wait).err().unwrap();
        assert!(err.contains("did not answer"), "{err}");
        let d = dir.clone();
        let driver = std::thread::spawn(move || {
            let path = request(&d.join("fbshot.request"));
            fs::write(path, &PPM[..12]).unwrap();
            fs::remove_file(d.join("fbshot.request")).unwrap();
        });
        let err = take(Driver::RpiFbd, &dir, Duration::from_secs(5)).err().unwrap();
        driver.join().unwrap();
        assert!(err.contains("disk full"), "{err}");
        assert!(empty(&dir));
        fs::remove_dir(&dir).unwrap();
    }
}
