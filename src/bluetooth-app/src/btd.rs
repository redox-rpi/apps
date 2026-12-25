//! Talking to btd through `/scheme/bt` (redox-rpi `tools/bt/API.md`):
//! reading `status` and `devices`, waiting on `events`, and one request at a
//! time on `control`. The waiting happens in threads; the window learns of
//! it through a channel.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// The folder of btd's files; BT_SCHEME names another (for tests).
pub fn scheme() -> String {
    std::env::var("BT_SCHEME").unwrap_or_else(|_| "/scheme/bt".into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Connected,
    Disconnected,
    /// Disconnected on request: btd leaves it alone until `connect`.
    Held,
}

/// One line of `devices`. The file has no addresses, so neither has this.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub number: u32,
    pub classic: bool,
    pub link: Link,
    pub audio: bool,
    pub kind: String,
    pub name: String,
}

/// The fields of `status` the app uses; the others are ignored.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// `off`, `starting`, `on` or `failed`; empty if not given.
    pub chip: String,
    pub audio: Option<u32>,
}

pub fn parse_devices(text: &str) -> Vec<Device> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut parts = line.splitn(6, ' ');
        let (Some(number), Some(tech), Some(link), Some(audio), Some(kind)) =
            (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Ok(number) = number.parse() else { continue };
        let link = match link {
            "connected" => Link::Connected,
            "held" => Link::Held,
            _ => Link::Disconnected,
        };
        out.push(Device {
            number,
            classic: tech == "classic",
            link,
            audio: audio == "audio",
            kind: kind.to_string(),
            name: parts.next().unwrap_or("").trim().to_string(),
        });
    }
    out
}

pub fn parse_status(text: &str) -> Status {
    let mut s = Status::default();
    for line in text.lines() {
        match line.split_once(' ') {
            Some(("chip", v)) => s.chip = v.trim().to_string(),
            Some(("audio", v)) => s.audio = v.trim().parse().ok(),
            _ => {}
        }
    }
    s
}

/// One device that `pair` found: its number in that list, not in `devices`.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub number: u32,
    pub kind: String,
    pub name: String,
}

/// `device <n> <kind> <name>` from `pair`.
pub fn parse_found(line: &str) -> Option<Found> {
    let rest = line.strip_prefix("device ")?;
    let mut parts = rest.splitn(3, ' ');
    let number = parts.next()?.parse().ok()?;
    let kind = parts.next()?.to_string();
    Some(Found { number, kind, name: parts.next().unwrap_or("").trim().to_string() })
}

/// Reads `status` and `devices`; None if btd does not run.
pub fn snapshot() -> Option<(Status, Vec<Device>)> {
    let dir = scheme();
    let status = std::fs::read_to_string(format!("{dir}/status")).ok()?;
    let devices = std::fs::read_to_string(format!("{dir}/devices")).unwrap_or_default();
    Some((parse_status(&status), parse_devices(&devices)))
}

/// What the threads tell the window.
#[derive(Debug, PartialEq)]
pub enum Msg {
    /// The change counter moved (or `events` opened): read the files again.
    Changed,
    /// `events` cannot be opened: btd does not run.
    NoBtd,
    /// A line of the running request's answer (not `done`, not `error`).
    Line(String),
    /// The request ended well.
    Done,
    /// The request failed; the text is for the user.
    Failed(Failure),
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    NotRunning,
    NotAllowed,
    Busy,
    /// btd's own `error <text>`, or a system error.
    Text(String),
}

fn wait_readable(file: &File, ms: i32) {
    let mut fd = libc::pollfd { fd: file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    // SAFETY: `fd` is one pollfd that lives through the call.
    unsafe { libc::poll(&mut fd, 1, ms) };
}

/// Waits on `events` for ever and sends `Changed` after each change, with
/// the event queue (poll), as the API asks. When btd is gone it says so and
/// tries again every few seconds.
pub fn watch(tx: Sender<Msg>) {
    thread::spawn(move || loop {
        let path = format!("{}/events", scheme());
        let mut file = match OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&path) {
            Ok(f) => f,
            Err(_) => {
                if tx.send(Msg::NoBtd).is_err() {
                    return;
                }
                thread::sleep(Duration::from_secs(3));
                continue;
            }
        };
        let mut buf = [0u8; 32];
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    if tx.send(Msg::Changed).is_err() {
                        return;
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => wait_readable(&file, 5000),
                Err(_) => break,
            }
        }
        thread::sleep(Duration::from_secs(1));
    });
}

/// A request running on `control` in its own thread.
pub struct Job {
    pub rx: Receiver<Msg>,
    answer: Sender<String>,
    cancel: Arc<AtomicBool>,
}

impl Job {
    /// Sends btd a line during the request (`choose <n>`).
    pub fn answer(&self, line: String) {
        let _ = self.answer.send(line);
    }
}

impl Drop for Job {
    /// Closing `control` cancels a request that still runs.
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// How long to wait while another program holds `control`.
const BUSY_WAIT: Duration = Duration::from_secs(3);

fn open_control() -> Result<File, Failure> {
    let path = format!("{}/control", scheme());
    let started = Instant::now();
    loop {
        match OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(&path) {
            Ok(f) => return Ok(f),
            Err(e) if e.raw_os_error() == Some(libc::EBUSY) => {
                if started.elapsed() > BUSY_WAIT {
                    return Err(Failure::Busy);
                }
                thread::sleep(Duration::from_millis(100));
            }
            Err(e) if e.kind() == ErrorKind::PermissionDenied => return Err(Failure::NotAllowed),
            Err(e) if e.kind() == ErrorKind::NotFound => return Err(Failure::NotRunning),
            Err(e) => return Err(Failure::Text(e.to_string())),
        }
    }
}

/// Starts one request (`connect 1`, `pair`, …) on `control`.
pub fn request(line: &str) -> Job {
    let (tx, rx) = std::sync::mpsc::channel();
    let (answer, answers) = std::sync::mpsc::channel::<String>();
    let cancel = Arc::new(AtomicBool::new(false));
    let job = Job { rx, answer, cancel: cancel.clone() };
    let line = format!("{}\n", line.trim_end());
    thread::spawn(move || {
        let result = talk(&line, &tx, &answers, &cancel);
        if !cancel.load(Ordering::Relaxed) {
            let _ = tx.send(match result {
                Ok(()) => Msg::Done,
                Err(f) => Msg::Failed(f),
            });
        }
    });
    job
}

fn talk(line: &str, tx: &Sender<Msg>, answers: &Receiver<String>, cancel: &AtomicBool) -> Result<(), Failure> {
    let mut control = open_control()?;
    control.write_all(line.as_bytes()).map_err(|e| Failure::Text(e.to_string()))?;
    let (mut text, mut buf) = (Vec::<u8>::new(), [0u8; 512]);
    loop {
        if cancel.load(Ordering::Relaxed) {
            // Dropping `control` closes it, which cancels the request.
            return Ok(());
        }
        while let Some(end) = text.iter().position(|&b| b == b'\n') {
            let raw: Vec<u8> = text.drain(..=end).collect();
            let line = String::from_utf8_lossy(&raw[..end]).to_string();
            if line == "done" {
                return Ok(());
            }
            if let Some(err) = line.strip_prefix("error ") {
                return Err(Failure::Text(err.to_string()));
            }
            if tx.send(Msg::Line(line)).is_err() {
                return Ok(());
            }
        }
        while let Ok(a) = answers.try_recv() {
            match control.write_all(a.as_bytes()) {
                // Too late: btd gave up already; its next line says why.
                Err(e) if e.kind() == ErrorKind::InvalidInput => {}
                Err(e) => return Err(Failure::Text(e.to_string())),
                Ok(()) => {}
            }
        }
        match control.read(&mut buf) {
            Ok(0) => return Err(Failure::NotRunning),
            Ok(n) => text.extend_from_slice(&buf[..n]),
            // Short waits: answers from the window and a cancel come in
            // between.
            Err(e) if e.kind() == ErrorKind::WouldBlock => wait_readable(&control, 200),
            Err(e) => return Err(Failure::Text(e.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices() {
        let d = parse_devices("1 classic connected audio headphones Test headset\n2 le disconnected - keyboard Test  keyboard\n3 le held - mouse\nbad line\n");
        assert_eq!(d.len(), 3);
        assert_eq!(d[0], Device { number: 1, classic: true, link: Link::Connected, audio: true, kind: "headphones".into(), name: "Test headset".into() });
        assert_eq!((d[1].link, d[1].audio, d[1].name.as_str()), (Link::Disconnected, false, "Test  keyboard"));
        assert_eq!((d[2].link, d[2].name.as_str()), (Link::Held, ""));
    }

    #[test]
    fn status() {
        let s = parse_status("chip on\nfirmware 344\naudio 1\nchanges 17\nnew thing\n");
        assert_eq!(s, Status { chip: "on".into(), audio: Some(1) });
        assert_eq!(parse_status("chip starting\naudio none\n").audio, None);
    }

    #[test]
    fn found() {
        assert_eq!(parse_found("device 2 headphones Test headset"), Some(Found { number: 2, kind: "headphones".into(), name: "Test headset".into() }));
        assert_eq!(parse_found("choose"), None);
        assert_eq!(parse_found("device x y"), None);
    }
}
