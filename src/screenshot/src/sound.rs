// SPDX-License-Identifier: MIT
//
// Short feedback for someone who pressed a key: a high tone when the
// picture is saved, two low ones when not. Nothing without audio output.

use std::io::Write;
use std::sync::mpsc;
use std::time::Duration;

/// Stereo, 16 bit, 44.1 kHz: what audiod takes.
fn samples(ok: bool) -> Vec<u8> {
    let tones: &[(f64, f64)] = if ok { &[(1320.0, 0.09)] } else { &[(330.0, 0.14), (0.0, 0.06), (330.0, 0.14)] };
    let mut out = Vec::new();
    for &(freq, seconds) in tones {
        for i in 0..(seconds * 44_100.0) as usize {
            let t = i as f64 / 44_100.0;
            // 5 ms fade in and out: no clicks.
            let fade = (t / 0.005).min((seconds - t) / 0.005).clamp(0.0, 1.0);
            let v = (0.25 * fade * (std::f64::consts::TAU * freq * t).sin() * f64::from(i16::MAX)) as i16;
            out.extend_from_slice(&v.to_le_bytes());
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

/// Plays it; a sound service that hangs holds the program up for 2 seconds
/// at most.
pub fn play(ok: bool) {
    let (done, wait) = mpsc::channel();
    std::thread::spawn(move || {
        if let Ok(mut audio) = std::fs::OpenOptions::new().write(true).open("/scheme/audio") {
            let samples = samples(ok);
            if audio.write_all(&samples).is_ok() {
                // audiod takes it all at once and drops what it has not
                // played when the file is closed.
                let played = Duration::from_secs_f64(samples.len() as f64 / (4.0 * 44_100.0));
                std::thread::sleep(played + Duration::from_millis(100));
            }
        }
        let _ = done.send(());
    });
    let _ = wait.recv_timeout(Duration::from_secs(2));
}
