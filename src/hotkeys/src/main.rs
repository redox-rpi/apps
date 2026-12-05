// SPDX-License-Identifier: MIT
//
// hotkeys (redox-rpi/apps#3, redox-rpi/redox-rpi#936): runs a configured
// command when a key combination is pressed, at the text console and on
// the desktop, from boot.
//
// Every key goes through inputd, and inputd hands keys only to the active
// terminal. So this service opens inputd's hotkeys handle
// (/scheme/input/hotkeys, root only, redox-rpi base patch 0175), writes
// the combinations of /etc/hotkeys.toml to it ("<modifiers> <scancode>"
// lines), and waits. inputd keeps a listed combination from every program
// and reports the press as the same line; the service then starts the
// bound command as the configured user (not root unless the file says
// so), without waiting for it.
//
//   hotkeys            the service (init starts it)
//   hotkeys --check    reads the config, prints the bindings and problems

mod config;

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode, Stdio};

use config::{Binding, Config};

const CONFIG: &str = "/etc/hotkeys.toml";
const HANDLE: &str = "/scheme/input/hotkeys";

/// Who the commands run as.
struct RunAs {
    name: String,
    uid: u32,
    gid: u32,
    home: String,
}

fn load() -> Result<Config, String> {
    let text = std::fs::read_to_string(CONFIG).map_err(|e| format!("{CONFIG}: {e}"))?;
    Ok(config::parse(&text))
}

fn run_as(config: &Config) -> Result<RunAs, String> {
    let name = config.user.clone().unwrap_or_else(|| "user".into());
    let passwd = std::fs::read_to_string("/etc/passwd").map_err(|e| format!("/etc/passwd: {e}"))?;
    let (uid, gid, home) = config::lookup_user(&passwd, &name).ok_or(format!("no user {name} in /etc/passwd"))?;
    Ok(RunAs { name, uid, gid, home })
}

fn start(binding: &Binding, who: &RunAs) {
    let mut cmd = Command::new(&binding.command[0]);
    cmd.args(&binding.command[1..])
        .env("USER", &who.name)
        .env("LOGNAME", &who.name)
        .env("HOME", &who.home)
        .current_dir(if std::path::Path::new(&who.home).is_dir() { &who.home } else { "/" })
        .stdin(Stdio::null());
    if who.uid != 0 {
        cmd.gid(who.gid).uid(who.uid);
    }
    match cmd.spawn() {
        Ok(mut child) => {
            let name = binding.name.clone();
            // Reap it on a thread of its own, so the next key need not wait.
            std::thread::spawn(move || match child.wait() {
                Ok(status) if status.success() => {}
                Ok(status) => println!("hotkeys: {name}: the command ended with {status}"),
                Err(err) => println!("hotkeys: {name}: {err}"),
            });
        }
        Err(err) => println!("hotkeys: {}: cannot start {}: {err}", binding.name, binding.command[0]),
    }
}

/// Waits until the handle can be read (poll on the inputd handle).
fn wait_readable(fd: i32) -> std::io::Result<()> {
    let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    loop {
        // SAFETY: one valid pollfd.
        let n = unsafe { libc::poll(&mut pfd, 1, -1) };
        if n > 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        if n < 0 && err.kind() != std::io::ErrorKind::Interrupted {
            return Err(err);
        }
    }
}

fn serve() -> Result<(), String> {
    let config = load()?;
    for problem in &config.problems {
        println!("hotkeys: {CONFIG}: {problem}, left out");
    }
    if config.bindings.is_empty() {
        println!("hotkeys: no key combinations in {CONFIG}, nothing to do");
        return Ok(());
    }
    let who = run_as(&config)?;
    let mut handle = OpenOptions::new()
        .read(true)
        .write(true)
        .open(HANDLE)
        .map_err(|e| format!("{HANDLE}: {e} (does this OS's inputd have the hotkeys handle?)"))?;
    handle
        .write_all(config::handle_list(&config.bindings).as_bytes())
        .map_err(|e| format!("{HANDLE}: {e}"))?;
    let names: Vec<&str> = config.bindings.iter().map(|b| b.name.as_str()).collect();
    println!("hotkeys: {} as {} ({})", names.join(", "), who.name, who.uid);

    let mut pending = String::new();
    let mut buf = [0u8; 256];
    loop {
        wait_readable(handle.as_raw_fd()).map_err(|e| format!("waiting for keys: {e}"))?;
        let n = handle.read(&mut buf).map_err(|e| format!("{HANDLE}: {e}"))?;
        pending.push_str(&String::from_utf8_lossy(&buf[..n]));
        while let Some(end) = pending.find('\n') {
            let line: String = pending.drain(..=end).collect();
            match config::find(&config.bindings, &line) {
                Some(binding) => start(binding, &who),
                None => println!("hotkeys: unexpected report {:?}", line.trim()),
            }
        }
    }
}

fn check() -> Result<(), String> {
    let config = load()?;
    for b in &config.bindings {
        println!("{} = {}", b.name, b.command.join(" "));
    }
    for problem in &config.problems {
        println!("problem: {problem}");
    }
    match run_as(&config) {
        Ok(who) => println!("runs as {} (uid {}, gid {})", who.name, who.uid, who.gid),
        Err(err) => println!("problem: {err}"),
    }
    if config.problems.is_empty() { Ok(()) } else { Err(format!("{} problems", config.problems.len())) }
}

fn main() -> ExitCode {
    let result = match std::env::args().nth(1).as_deref() {
        None => serve(),
        Some("--check") => check(),
        Some(_) => {
            eprintln!("usage: hotkeys [--check]   (config {CONFIG})");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("hotkeys: {err}");
            ExitCode::FAILURE
        }
    }
}
