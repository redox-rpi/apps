//! Clock for the redox-rpi desktop: big digits, today's date and one alarm.
//! The alarm plays a beep through `/scheme/audio` when the board has sound
//! and always lets the window flash. It is kept in
//! `~/.config/clock/alarm.toml`. German or English by LANG.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use appkit::date::{format_time, local_now_seconds, parse_time, Date};
use appkit::store::{self, Record};
use appkit::{button, fill, frame, round, theme, App, Color, Fonts, Hits, Input, Key, Lang, Rect, Renderer};

/// How long the alarm rings when nobody stops it.
const RING_FOR: Duration = Duration::from_secs(5 * 60);
/// Snooze length in minutes.
const SNOOZE_MIN: u32 = 5;
const MIN_PER_DAY: u32 = 24 * 60;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Toggle,
    Set,
    Stop,
    Snooze,
    Up(usize),
    Down(usize),
    Part(usize),
    Save,
    Cancel,
}

/// The "set the alarm" dialog: hours and minutes, the part with focus and
/// the digits typed so far.
struct SetDialog {
    min: u32,
    focus: usize,
    typed: String,
}

/// The ringing alarm.
struct Ring {
    since: Instant,
    /// Set to false to end the beeping; None when there is no sound.
    sound: Option<Arc<AtomicBool>>,
}

struct Clock {
    fonts: Fonts,
    lang: Lang,
    path: PathBuf,
    alarm: u32,
    on: bool,
    /// The minute the alarm last went off, so it rings once per day.
    fired: Option<(Date, u32)>,
    /// Ring again at this minute (after "+5 minutes").
    snooze: Option<(Date, u32)>,
    ring: Option<Ring>,
    dialog: Option<SetDialog>,
    /// Day and second shown last; a tick redraws only when they change.
    shown: (Date, u32),
    ticks: u32,
    hits: Hits<Action>,
    message: Option<String>,
}

/// 0.6 s of beep-beep at 44.1 kHz, stereo, 16 bit, then 0.4 s of quiet:
/// the format audiod takes.
fn beep_second() -> Vec<u8> {
    let rate = 44_100.0f64;
    let mut out = Vec::with_capacity(44_100 * 4);
    for i in 0..44_100 {
        let t = i as f64 / rate;
        let on = |a: f64, b: f64| t >= a && t < b;
        let (f, a, b) = if on(0.0, 0.15) {
            (880.0, 0.0, 0.15)
        } else if on(0.22, 0.37) {
            (880.0, 0.22, 0.37)
        } else if on(0.44, 0.6) {
            (1175.0, 0.44, 0.6)
        } else {
            (0.0, 0.0, 0.0)
        };
        let v = if f > 0.0 {
            // 5 ms fade in and out: no clicks.
            let fade = ((t - a) / 0.005).min((b - t) / 0.005).clamp(0.0, 1.0);
            0.35 * fade * (2.0 * std::f64::consts::PI * f * t).sin()
        } else {
            0.0
        };
        let s = ((v * i16::MAX as f64) as i16).to_le_bytes();
        out.extend_from_slice(&s);
        out.extend_from_slice(&s);
    }
    out
}

/// Starts the beeping in a thread; None when there is no audio output.
fn start_sound() -> Option<Arc<AtomicBool>> {
    if std::env::var_os("CLOCK_NO_SOUND").is_some() {
        return None;
    }
    let mut f = std::fs::OpenOptions::new().write(true).open("/scheme/audio").ok()?;
    let go = Arc::new(AtomicBool::new(true));
    let flag = go.clone();
    std::thread::spawn(move || {
        let second = beep_second();
        // Small pieces, so "stop" is heard within a tenth of a second or so.
        while flag.load(Ordering::Relaxed) {
            for piece in second.chunks(4410 * 4) {
                if !flag.load(Ordering::Relaxed) || f.write_all(piece).is_err() {
                    return;
                }
            }
        }
    });
    Some(go)
}

fn load(path: &PathBuf) -> Result<(u32, bool), String> {
    let records = store::load(path)?;
    let top = records.first().cloned().unwrap_or_default();
    let alarm = top.get("time").and_then(parse_time).unwrap_or(7 * 60);
    let on = matches!(top.get("on"), Some("yes") | Some("true") | Some("1"));
    Ok((alarm, on))
}

/// Draws a triangle pointing up or down in the middle of the rectangle.
fn updown(r: &mut dyn Renderer, rect: Rect, up: bool, c: Color) {
    let w = (rect.w.min(rect.h) * 11 / 20).max(6);
    let h = w * 3 / 5;
    let x0 = rect.x + (rect.w - w) / 2;
    let y0 = rect.y + (rect.h - h) / 2;
    for dy in 0..h {
        let row = if up { dy } else { h - 1 - dy };
        let len = ((row as f32 + 1.0) / h as f32 * w as f32).round() as i32;
        fill(r, Rect::new(x0 + (w - len) / 2, y0 + dy, len, 1), c);
    }
}

/// A bell: a dome, a rim and the clapper.
fn bell(r: &mut dyn Renderer, rect: Rect, c: Color) {
    let s = rect.w.min(rect.h);
    let cx = rect.x + rect.w / 2;
    let top = rect.y + (rect.h - s) / 2;
    let dome = Rect::new(cx - s * 3 / 10, top + s / 8, s * 6 / 10, s * 6 / 10);
    round(r, dome, dome.w / 2, c);
    fill(r, Rect::new(dome.x, dome.y + dome.h / 2, dome.w, dome.h / 2), c);
    round(r, Rect::new(cx - s * 2 / 5, dome.y + dome.h - s / 20, s * 4 / 5, s / 9), s / 20, c);
    // A negative radius fills the circle.
    r.circle(cx, top + s * 17 / 20, -(s / 10).max(2), c);
}

impl Clock {
    fn new(fonts: Fonts) -> Self {
        let path = store::data_path("clock", "alarm.toml");
        let ((alarm, on), message) = match load(&path) {
            Ok(v) => (v, None),
            Err(e) => ((7 * 60, false), Some(e)),
        };
        let now = local_now_seconds();
        let mut c = Clock {
            fonts,
            lang: Lang::detect(),
            path,
            alarm,
            on,
            fired: None,
            snooze: None,
            ring: None,
            dialog: None,
            shown: now,
            ticks: 0,
            hits: Hits::new(),
            message,
        };
        c.check(now);
        c
    }

    fn t<'a>(&self, de: &'a str, en: &'a str) -> &'a str {
        self.lang.t(de, en)
    }

    fn save(&mut self) {
        let mut top = Record::new("");
        top.set("time", &format_time(self.alarm)).set("on", if self.on { "yes" } else { "no" });
        let text = store::write(
            "Alarm of the redox-rpi desktop clock (clock).\ntime = \"HH:MM\", on = \"yes\" or \"no\".",
            &[top],
            &[],
        );
        self.message = store::save(&self.path, &text).err();
    }

    /// Starts ringing when the alarm time (or the snooze time) has come.
    fn check(&mut self, (day, sec): (Date, u32)) {
        let minute = sec / 60;
        if let Some(ring) = &self.ring {
            if ring.since.elapsed() >= RING_FOR {
                self.stop();
            }
            return;
        }
        let alarm_due = self.on && minute == self.alarm && self.fired != Some((day, minute));
        let snooze_due = self.snooze.is_some_and(|(d, m)| (day, minute) >= (d, m));
        if alarm_due || snooze_due {
            self.fired = Some((day, minute));
            self.snooze = None;
            self.dialog = None;
            let sound = start_sound();
            // One line for logs and tests.
            eprintln!(
                "clock: the alarm rings ({}, {})",
                format_time(minute),
                if sound.is_some() { "with sound" } else { "no audio output: flash only" }
            );
            self.ring = Some(Ring { since: Instant::now(), sound });
        }
    }

    fn stop(&mut self) {
        if let Some(ring) = self.ring.take() {
            if let Some(go) = ring.sound {
                go.store(false, Ordering::Relaxed);
            }
        }
    }

    fn snooze(&mut self) {
        self.stop();
        let (day, sec) = local_now_seconds();
        let m = sec / 60 + SNOOZE_MIN;
        self.snooze = Some(if m >= MIN_PER_DAY { (day.add_days(1), m - MIN_PER_DAY) } else { (day, m) });
    }

    /// "rings in 8 h 5 min" for the alarm card.
    fn rings_in(&self, now_min: u32) -> String {
        let target = self.snooze.map(|(_, m)| m).unwrap_or(self.alarm);
        let d = (target + MIN_PER_DAY - now_min) % MIN_PER_DAY;
        let d = if d == 0 { MIN_PER_DAY } else { d };
        let (h, m) = (d / 60, d % 60);
        let when = match (h, m) {
            (0, m) => format!("{m} min"),
            (h, 0) => format!("{h} {}", self.t("Std.", "h")),
            (h, m) => format!("{h} {} {m} min", self.t("Std.", "h")),
        };
        if self.snooze.is_some() {
            format!("{} {when}", self.t("Schlummern: klingelt wieder in", "Snoozing: rings again in"))
        } else {
            format!("{} {when}", self.t("Klingelt in", "Rings in"))
        }
    }

    fn date_text(&self, d: Date) -> String {
        let wd = self.lang.weekday(d.weekday());
        let month = self.lang.month_name(d.month);
        match self.lang {
            Lang::De => format!("{wd}, {}. {month} {}", d.day, d.year),
            Lang::En => format!("{wd}, {} {month} {}", d.day, d.year),
        }
    }

    /// "12:34" in even steps, so the digits do not jump as the time changes.
    fn draw_digits(&self, r: &mut dyn Renderer, text: &str, size: f32, rect: Rect, c: Color) {
        let digit = self.fonts.width("0", size, true);
        let colon = self.fonts.width(":", size, true);
        let width = |s: &str| s.chars().map(|ch| if ch == ':' { colon } else { digit }).sum::<i32>();
        let mut x = rect.x + (rect.w - width(text)) / 2;
        let y = rect.y + (rect.h - size as i32) / 2;
        for ch in text.chars() {
            let cw = if ch == ':' { colon } else { digit };
            let s = ch.to_string();
            let gw = self.fonts.width(&s, size, true);
            self.fonts.bold(r, &s, size, x + (cw - gw) / 2, y, c);
            x += cw;
        }
    }

    /// The largest size at which "00:00" fits into the rectangle.
    fn digit_size(&self, sample: &str, rect: Rect) -> f32 {
        let size = rect.h as f32 * 0.95;
        let digit = self.fonts.width("0", size, true);
        let colon = self.fonts.width(":", size, true);
        let w: i32 = sample.chars().map(|ch| if ch == ':' { colon } else { digit }).sum();
        if w > rect.w {
            (size * rect.w as f32 / w as f32).floor()
        } else {
            size
        }
    }

    fn draw_main(&mut self, r: &mut dyn Renderer, w: i32, h: i32, u: f32, now: (Date, u32)) {
        let (day, sec) = now;
        let pad = (u * 1.2) as i32;
        let card_h = (u * 6.5) as i32;
        let date_h = (u * 3.2) as i32;
        let time_area = Rect::new(pad, pad, w - 2 * pad, (h - card_h - date_h - 3 * pad).max(u as i32 * 4));

        // Big digits, the seconds small beside them; the two together in
        // the middle, as large as the space allows.
        let hm = format_time(sec / 60);
        let gap = (u * 0.6) as i32;
        let group = |size: f32| {
            let digits = self.fonts.width("0", size, true) * 4 + self.fonts.width(":", size, true);
            let secs = self.fonts.width("00", (size * 0.28).max(u), true);
            (digits, digits + gap + secs)
        };
        let mut size = self.digit_size("00:00", Rect::new(0, 0, i32::MAX, time_area.h));
        let (_, g) = group(size);
        if g > time_area.w * 94 / 100 {
            size = (size * (time_area.w * 94 / 100) as f32 / g as f32).floor();
        }
        let (digits_w, g) = group(size);
        let sec_size = (size * 0.28).max(u);
        let gx = time_area.x + (time_area.w - g) / 2;
        self.draw_digits(r, &hm, size, Rect::new(gx, time_area.y, digits_w, time_area.h), theme::TEXT);
        let sy = time_area.y + (time_area.h + size as i32) / 2 - (sec_size * 1.25) as i32;
        self.fonts.bold(r, &format!("{:02}", sec % 60), sec_size, gx + digits_w + gap, sy, theme::MUTED);

        // Today's date.
        let date = self.date_text(day);
        let dr = Rect::new(pad, time_area.y + time_area.h, w - 2 * pad, date_h);
        self.fonts.bold_centered(r, &date, u * 2.4, dr, theme::HEADER);

        // The alarm card.
        let card = Rect::new(pad, h - pad - card_h, w - 2 * pad, card_h);
        round(r, card, (u * 0.8) as i32, theme::CELL);
        frame(r, card, 1, theme::LINE);
        let inner = card.inset((u * 0.9) as i32);
        let fg = if self.on { theme::TODAY_DARK } else { theme::MUTED };
        let bell_r = Rect::new(inner.x, inner.y, inner.h, inner.h);
        bell(r, bell_r, fg);

        let bw = (u * 7.5) as i32;
        let set_r = Rect::new(inner.x + inner.w - bw, inner.y + (inner.h - (u * 3.0) as i32) / 2, bw, (u * 3.0) as i32);
        let tog_r = Rect::new(set_r.x - bw - (u * 0.8) as i32, set_r.y, bw, set_r.h);
        let (tog_label, tog_bg) = if self.on { (self.t("An", "On"), theme::OK) } else { (self.t("Aus", "Off"), theme::MUTED) };
        button(r, &self.fonts, tog_r, tog_label, u * 1.5, tog_bg, Color::rgb(255, 255, 255));
        self.hits.add(tog_r, Action::Toggle);
        button(r, &self.fonts, set_r, self.t("Stellen", "Set"), u * 1.5, theme::BUTTON, theme::BUTTON_TEXT);
        self.hits.add(set_r, Action::Set);

        let tx = bell_r.x + bell_r.w + (u * 0.8) as i32;
        let tw = (tog_r.x - tx - (u * 0.6) as i32).max(0);
        let label = self.t("Wecker", "Alarm");
        let ls = self.fonts.fit(label, u * 1.2, false, tw);
        self.fonts.draw(r, label, ls, tx, inner.y, theme::MUTED);
        let ts = self.fonts.fit("00:00", u * 3.0, true, tw);
        let time_c = if self.on { theme::TEXT } else { theme::MUTED };
        let ty = inner.y + (u * 1.4) as i32;
        let tww = self.fonts.bold(r, &format_time(self.alarm), ts, tx, ty, time_c);
        if self.on || self.snooze.is_some() {
            let note = self.rings_in(sec / 60);
            let ns = u * 1.0;
            let nx = tx + tww + (u * 0.8) as i32;
            let room = tx + tw - nx;
            if room > (u * 6.0) as i32 {
                for (i, line) in self.fonts.wrap(&note, ns, false, room, 2).iter().enumerate() {
                    self.fonts.draw(r, line, ns, nx, ty + (u * 0.4) as i32 + i as i32 * (ns * 1.3) as i32, theme::TEXT);
                }
            }
        }
        if let Some(m) = &self.message {
            let ms = u * 0.9;
            let line = self.fonts.ellipsis(m, ms, false, w - 2 * pad);
            self.fonts.draw(r, &line, ms, pad, (u * 0.2) as i32, theme::DANGER);
        }
    }

    fn draw_ring(&mut self, r: &mut dyn Renderer, w: i32, h: i32, u: f32, now: (Date, u32)) {
        // Two colours, swapping every half second (ticks are 250 ms).
        let bright = (self.ticks / 2) % 2 == 0;
        let (bg, fg) = if bright { (theme::TODAY, theme::TEXT) } else { (theme::DANGER, Color::rgb(255, 255, 255)) };
        fill(r, Rect::new(0, 0, w, h), bg);
        let pad = (u * 1.2) as i32;
        let title_h = (h as f32 * 0.22) as i32;
        let title = self.t("Wecker!", "Alarm!");
        self.fonts.bold_centered(r, title, title_h as f32 * 0.85, Rect::new(pad, pad, w - 2 * pad, title_h), fg);
        let tr = Rect::new(pad, pad + title_h, w - 2 * pad, (h as f32 * 0.32) as i32);
        let size = self.digit_size("00:00", Rect::new(0, 0, tr.w * 70 / 100, tr.h));
        self.draw_digits(r, &format_time(now.1 / 60), size, tr, fg);
        let no_sound = self.ring.as_ref().is_some_and(|ring| ring.sound.is_none());

        let bh = ((h - tr.y - tr.h - 2 * pad) as f32).min(u * 6.0).max(u * 2.5) as i32;
        let by = h - pad - bh - if no_sound { (u * 1.6) as i32 } else { 0 };
        let gap = (u * 1.2) as i32;
        let bw = ((w - 2 * pad - gap) / 2).min((u * 18.0) as i32);
        let x0 = (w - (2 * bw + gap)) / 2;
        let stop_r = Rect::new(x0, by, bw, bh);
        let snooze_r = Rect::new(x0 + bw + gap, by, bw, bh);
        round(r, stop_r.inset(-3), stop_r.h / 4 + 3, Color::rgb(255, 255, 255));
        button(r, &self.fonts, stop_r, self.t("Stopp", "Stop"), u * 2.6, theme::TEXT, Color::rgb(255, 255, 255));
        self.hits.add(stop_r, Action::Stop);
        let snooze = format!("+{SNOOZE_MIN} {}", self.t("Minuten", "minutes"));
        button(r, &self.fonts, snooze_r, &snooze, u * 2.0, theme::BUTTON, theme::BUTTON_TEXT);
        self.hits.add(snooze_r, Action::Snooze);
        if no_sound {
            let note = self.t("(ohne Ton: dieses Gerät hat keine Tonausgabe)", "(no sound: this device has no audio output)");
            self.fonts.centered(r, note, u * 1.0, false, Rect::new(pad, by + bh, w - 2 * pad, (u * 1.6) as i32), fg);
        }
    }

    fn draw_dialog(&mut self, r: &mut dyn Renderer, w: i32, h: i32, u: f32) {
        let Some(d) = self.dialog.take() else { return };
        fill(r, Rect::new(0, 0, w, h), theme::SHADE);
        let dw = ((u * 30.0) as i32).min(w - (u * 1.0) as i32);
        let dh = ((u * 22.0) as i32).min(h - (u * 1.0) as i32);
        let dr = Rect::new((w - dw) / 2, (h - dh) / 2, dw, dh);
        round(r, dr, (u * 0.8) as i32, theme::BG);
        frame(r, dr, 1, theme::LINE);
        let inner = dr.inset((u * 1.0) as i32);
        let title = self.t("Wecker stellen", "Set the alarm");
        let ts = self.fonts.fit(title, u * 1.6, true, inner.w);
        self.fonts.bold(r, title, ts, inner.x, inner.y, theme::TEXT);

        // HH : MM with arrows above and below each part.
        let arrow_h = (u * 2.6) as i32;
        let btn_h = (u * 3.0) as i32;
        let digits_top = inner.y + (u * 2.6) as i32 + arrow_h;
        let digits_h = (inner.y + inner.h - btn_h - (u * 1.0) as i32 - arrow_h - digits_top).max((u * 2.0) as i32);
        let size = (digits_h as f32 * 0.95).min(u * 7.0);
        let digit = self.fonts.width("0", size, true);
        let colon = self.fonts.width(":", size, true);
        let part_w = 2 * digit + (u * 0.8) as i32;
        let total = 2 * part_w + colon;
        let x0 = inner.x + (inner.w - total) / 2;
        let parts = [(d.min / 60, x0), (d.min % 60, x0 + part_w + colon)];
        for (i, (v, x)) in parts.iter().enumerate() {
            let pr = Rect::new(*x, digits_top, part_w, digits_h);
            if d.focus == i {
                round(r, pr, (u * 0.5) as i32, theme::TODAY);
            }
            self.draw_digits(r, &format!("{v:02}"), size, pr, theme::TEXT);
            self.hits.add(pr, Action::Part(i));
            let up = Rect::new(*x, digits_top - arrow_h, part_w, arrow_h).inset((u * 0.25) as i32);
            let down = Rect::new(*x, digits_top + digits_h, part_w, arrow_h).inset((u * 0.25) as i32);
            for (rect, is_up) in [(up, true), (down, false)] {
                round(r, rect, rect.h / 4, theme::BUTTON);
                updown(r, rect, is_up, theme::BUTTON_TEXT);
            }
            self.hits.add(up, Action::Up(i));
            self.hits.add(down, Action::Down(i));
        }
        self.draw_digits(r, ":", size, Rect::new(x0 + part_w, digits_top, colon, digits_h), theme::TEXT);

        let bw = ((inner.w - (u * 1.0) as i32) / 2).min((u * 11.0) as i32);
        let by = inner.y + inner.h - btn_h;
        let save = Rect::new(inner.x + inner.w - bw, by, bw, btn_h);
        let cancel = Rect::new(save.x - bw - (u * 1.0) as i32, by, bw, btn_h);
        button(r, &self.fonts, save, self.t("Speichern", "Save"), u * 1.4, theme::OK, Color::rgb(255, 255, 255));
        button(r, &self.fonts, cancel, self.t("Abbrechen", "Cancel"), u * 1.4, theme::BUTTON, theme::BUTTON_TEXT);
        self.hits.add(save, Action::Save);
        self.hits.add(cancel, Action::Cancel);
        self.dialog = Some(d);
    }

    fn act(&mut self, a: Action) -> bool {
        if self.ring.is_some() {
            match a {
                Action::Stop => self.stop(),
                Action::Snooze => self.snooze(),
                _ => return false,
            }
            return true;
        }
        if let Some(d) = &mut self.dialog {
            match a {
                Action::Up(i) => d.min = step(d.min, i, 1),
                Action::Down(i) => d.min = step(d.min, i, -1),
                Action::Part(i) => {
                    d.focus = i;
                    d.typed.clear();
                }
                Action::Save => {
                    self.alarm = d.min;
                    self.on = true;
                    self.snooze = None;
                    self.dialog = None;
                    self.save();
                }
                Action::Cancel => self.dialog = None,
                _ => return false,
            }
            return true;
        }
        match a {
            Action::Toggle => {
                self.on = !self.on;
                self.snooze = None;
                self.save();
            }
            Action::Set => self.dialog = Some(SetDialog { min: self.alarm, focus: 0, typed: String::new() }),
            _ => return false,
        }
        true
    }
}

/// One step up or down of the hours (part 0) or minutes (part 1).
fn step(min: u32, part: usize, dir: i32) -> u32 {
    let (h, m) = ((min / 60) as i32, (min % 60) as i32);
    let (h, m) = if part == 0 { ((h + dir).rem_euclid(24), m) } else { (h, (m + dir).rem_euclid(60)) };
    (h * 60 + m) as u32
}

impl App for Clock {
    fn draw(&mut self, r: &mut dyn Renderer) {
        let (w, h) = (r.width() as i32, r.height() as i32);
        let u = (h as f32 / 28.0).min(w as f32 / 36.0).max(8.0);
        self.hits.clear();
        let now = local_now_seconds();
        self.shown = now;
        if self.ring.is_some() {
            self.draw_ring(r, w, h, u, now);
            return;
        }
        fill(r, Rect::new(0, 0, w, h), theme::BG);
        self.draw_main(r, w, h, u, now);
        self.draw_dialog(r, w, h, u);
    }

    fn input(&mut self, input: Input) -> bool {
        if self.ring.is_some() {
            return match input {
                Input::Click(x, y) => self.hits.at(x, y).is_some_and(|a| self.act(a)),
                Input::Key(Key::Enter | Key::Esc) | Input::Text(' ') => self.act(Action::Stop),
                Input::Text('+') => self.act(Action::Snooze),
                _ => false,
            };
        }
        if let Some(d) = &mut self.dialog {
            match input {
                Input::Click(x, y) => {
                    return match self.hits.at(x, y) {
                        Some(a) => self.act(a),
                        None => false,
                    }
                }
                Input::Key(Key::Enter) => return self.act(Action::Save),
                Input::Key(Key::Esc) => return self.act(Action::Cancel),
                Input::Key(Key::Up) => d.min = step(d.min, d.focus, 1),
                Input::Key(Key::Down) => d.min = step(d.min, d.focus, -1),
                Input::Key(Key::PageUp) => d.min = step(d.min, d.focus, if d.focus == 0 { 6 } else { 10 }),
                Input::Key(Key::PageDown) => d.min = step(d.min, d.focus, if d.focus == 0 { -6 } else { -10 }),
                Input::Key(Key::Left | Key::Right | Key::Tab | Key::BackTab) => {
                    d.focus = 1 - d.focus;
                    d.typed.clear();
                }
                Input::Scroll(n) => d.min = step(d.min, d.focus, n.signum()),
                Input::Key(Key::Backspace) => {
                    d.typed.pop();
                }
                // Digits: "7" is 07:00, "730" and "0730" are 07:30.
                Input::Text(c) if c.is_ascii_digit() => {
                    if d.typed.len() >= 4 {
                        d.typed.clear();
                    }
                    d.typed.push(c);
                    if let Some(m) = parse_time(&d.typed) {
                        d.min = m;
                        d.focus = if d.typed.len() >= 3 { 1 } else { 0 };
                    }
                }
                _ => return false,
            }
            return true;
        }
        match input {
            Input::Click(x, y) => self.hits.at(x, y).is_some_and(|a| self.act(a)),
            Input::Key(Key::Enter) => self.act(Action::Set),
            Input::Text(' ') => self.act(Action::Toggle),
            Input::Text(c) if c.is_ascii_digit() => {
                self.act(Action::Set);
                self.input(Input::Text(c))
            }
            _ => false,
        }
    }

    fn tick_ms(&self) -> Option<u64> {
        Some(250)
    }

    fn tick(&mut self) -> bool {
        self.ticks = self.ticks.wrapping_add(1);
        let now = local_now_seconds();
        let was_ringing = self.ring.is_some();
        self.check(now);
        // Redraw when the second changed, and every tick while it flashes.
        now != self.shown || self.ring.is_some() || was_ringing
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        self.stop();
    }
}

fn main() {
    let fonts = match Fonts::load() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("clock: {e}");
            std::process::exit(1);
        }
    };
    let app = Clock::new(fonts);
    let title = app.t("Uhr", "Clock").to_string();
    if let Err(e) = appkit::run(app, &title) {
        eprintln!("clock: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_wrap() {
        assert_eq!(step(23 * 60 + 59, 0, 1), 59);
        assert_eq!(step(0, 1, -1), 59);
        assert_eq!(step(7 * 60, 1, 10), 7 * 60 + 10);
    }

    #[test]
    fn beep_is_one_second() {
        assert_eq!(beep_second().len(), 44_100 * 4);
    }

    #[test]
    fn read_alarm() {
        let dir = std::env::temp_dir().join(format!("clock-test-{}", std::process::id()));
        let path = dir.join("alarm.toml");
        store::save(&path, "time = \"06:45\"\non = \"yes\"\n").unwrap();
        assert_eq!(load(&path).unwrap(), (6 * 60 + 45, true));
        let _ = std::fs::remove_dir_all(dir);
    }
}
