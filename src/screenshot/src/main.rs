// SPDX-License-Identifier: MIT
//
// screenshot (redox-rpi/apps#20): saves the screen as a PNG, as a normal
// user and with either display driver (driver.rs).
//
//   screenshot             ~/Pictures/screenshot-<date>-<time>.png
//   screenshot <file.png>  that file

mod driver;
mod lock;
mod picture;
mod save;
mod sound;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const TMP: &str = "/tmp";
const PROCESSES: &str = "/scheme/sys/context";
/// vc4d looks for a request only every 3 seconds.
const ANSWER: Duration = Duration::from_secs(20);
const TURN: Duration = Duration::from_secs(60);

fn pictures() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty()).ok_or("HOME is not set, name a file")?;
    Ok(Path::new(&home).join("Pictures"))
}

fn screenshot(file: Option<&Path>) -> Result<PathBuf, String> {
    let time = save::now();
    let processes = std::fs::read(PROCESSES).map_err(|e| format!("{PROCESSES}: {e}"))?;
    let driver = driver::running(&String::from_utf8_lossy(&processes))
        .ok_or("no display driver that can take a picture (vc4d or rpi-fbd) is running")?;
    let picture = {
        let _turn = lock::take(&Path::new(TMP).join("screenshot.lock"), TURN)?;
        driver::take(driver, Path::new(TMP), ANSWER)?
    };
    let png = picture::to_png(&picture)?;
    match file {
        Some(file) => save::as_file(file, &png),
        None => save::in_dir(&pictures()?, time, &png),
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() > 1 || args.first().is_some_and(|a| a.to_string_lossy().starts_with('-')) {
        eprintln!("usage: screenshot [file.png]   (default: ~/Pictures/screenshot-<date>-<time>.png)");
        return ExitCode::from(2);
    }
    let result = screenshot(args.first().map(Path::new));
    match &result {
        Ok(path) => println!("{}", path.display()),
        Err(err) => eprintln!("screenshot: {err}"),
    }
    // After the picture is saved, so it never waits for the sound.
    sound::play(result.is_ok());
    if result.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
