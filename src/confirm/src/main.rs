//! A small yes/no dialog for the redox-rpi desktop (apps#11, for
//! redox-rpi#1405): `confirm poweroff && …`. Exit status 0 for yes, 1 for
//! no (also when the window is closed), 2 for wrong arguments.
//!
//! confirm poweroff | restart
//! confirm [--yes LABEL] [--no LABEL] [--title TITLE] QUESTION

use std::sync::atomic::{AtomicBool, Ordering};

use appkit::{button, fill, round, theme, App, Color, Fonts, Hits, Input, Key, Lang, Rect, Renderer};

/// The answer, read after the window has closed.
static YES: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Yes,
    No,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    PowerOff,
    Restart,
    Other,
}

struct Confirm {
    fonts: Fonts,
    kind: Kind,
    title: String,
    question: String,
    yes: String,
    no: String,
    /// The button that Enter presses: Yes at the start, Tab switches.
    focus: Action,
    done: bool,
    hits: Hits<Action>,
}

struct Args {
    kind: Kind,
    question: Option<String>,
    title: Option<String>,
    yes: Option<String>,
    no: Option<String>,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args { kind: Kind::Other, question: None, title: None, yes: None, no: None };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let mut value = || {
            i += 1;
            args.get(i).cloned().ok_or(format!("{arg} needs a value"))
        };
        match arg {
            "--yes" => a.yes = Some(value()?),
            "--no" => a.no = Some(value()?),
            "--title" => a.title = Some(value()?),
            // appkit's picture options on a host without Orbital.
            "--shot" | "--size" | "--steps" => {
                value()?;
            }
            "-h" | "--help" => return Err(String::new()),
            "poweroff" if a.question.is_none() => a.kind = Kind::PowerOff,
            "restart" | "reboot" if a.question.is_none() => a.kind = Kind::Restart,
            o if o.starts_with("--") => return Err(format!("unknown option {o}")),
            q => {
                if a.question.is_some() {
                    return Err("only one question".into());
                }
                a.question = Some(q.to_string());
            }
        }
        i += 1;
    }
    if a.kind == Kind::Other && a.question.is_none() {
        return Err("no question".into());
    }
    Ok(a)
}

impl Confirm {
    fn new(fonts: Fonts, lang: Lang, a: Args) -> Self {
        let t = |de: &str, en: &str| lang.t(de, en).to_string();
        let (title, question, yes) = match a.kind {
            Kind::PowerOff => (
                t("Ausschalten", "Power off"),
                t("Den Computer jetzt ausschalten?", "Power off the computer now?"),
                t("Ausschalten", "Power off"),
            ),
            Kind::Restart => (
                t("Neu starten", "Restart"),
                t("Den Computer jetzt neu starten?", "Restart the computer now?"),
                t("Neu starten", "Restart"),
            ),
            Kind::Other => (t("Frage", "Question"), String::new(), t("Ja", "Yes")),
        };
        Confirm {
            fonts,
            kind: a.kind,
            title: a.title.unwrap_or(title),
            question: a.question.unwrap_or(question),
            yes: a.yes.unwrap_or(yes),
            no: a.no.unwrap_or_else(|| t("Nein", "No")),
            focus: Action::Yes,
            done: false,
            hits: Hits::new(),
        }
    }

    fn answer(&mut self, a: Action) -> bool {
        YES.store(a == Action::Yes, Ordering::SeqCst);
        self.done = true;
        true
    }

    fn colour(&self) -> Color {
        match self.kind {
            Kind::PowerOff => theme::DANGER,
            Kind::Restart => theme::TODAY_DARK,
            Kind::Other => theme::HEADER,
        }
    }
}

/// The sign at the left: a power ring, a turning arrow or a question mark,
/// white on a coloured disc.
fn sign(r: &mut dyn Renderer, fonts: &Fonts, rect: Rect, kind: Kind, c: Color) {
    let s = rect.w.min(rect.h);
    let (cx, cy) = (rect.x + rect.w / 2, rect.y + rect.h / 2);
    r.circle(cx, cy, -(s / 2), c);
    let white = Color::rgb(255, 255, 255);
    let ring = s * 3 / 10;
    let t = (s / 14).max(2);
    match kind {
        Kind::PowerOff | Kind::Restart => {
            // A ring with a gap at the top, drawn as thick dots.
            let gap = if kind == Kind::PowerOff { 40.0 } else { 25.0 };
            let steps = (ring * 8).max(60);
            for i in 0..steps {
                let deg = i as f32 * 360.0 / steps as f32;
                let off = (deg - 0.0).abs().min((deg - 360.0).abs());
                if kind == Kind::PowerOff && off < gap {
                    continue;
                }
                if kind == Kind::Restart && deg > 360.0 - gap * 2.0 {
                    continue;
                }
                let a = deg.to_radians();
                let x = cx + (ring as f32 * a.sin()) as i32;
                let y = cy - (ring as f32 * a.cos()) as i32;
                r.circle(x, y, -(t / 2).max(1), white);
            }
            if kind == Kind::PowerOff {
                fill(r, Rect::new(cx - t / 2, cy - ring - t / 2, t, ring), white);
            } else {
                // The arrow head at the end of the ring (top, pointing right).
                let a = (360.0 - gap * 2.0f32).to_radians();
                let (x, y) = (cx + (ring as f32 * a.sin()) as i32, cy - (ring as f32 * a.cos()) as i32);
                let h = t * 2;
                for dy in -h..=h {
                    let len = h - dy.abs();
                    fill(r, Rect::new(x, y + dy, len + 1, 1), white);
                }
            }
        }
        Kind::Other => fonts.bold_centered(r, "?", s as f32 * 0.7, rect, white),
    }
}

impl App for Confirm {
    fn draw(&mut self, r: &mut dyn Renderer) {
        let (w, h) = (r.width() as i32, r.height() as i32);
        let u = (h as f32 / 14.0).min(w as f32 / 24.0).max(8.0);
        self.hits.clear();
        fill(r, Rect::new(0, 0, w, h), theme::BG);
        let pad = (u * 1.0) as i32;
        let btn_h = (u * 3.0) as i32;
        let body = Rect::new(pad, pad, w - 2 * pad, h - 3 * pad - btn_h);

        let sign_s = (body.h * 7 / 10).min((u * 5.0) as i32).min(body.w / 4);
        let sr = Rect::new(body.x, body.y + (body.h - sign_s) / 2, sign_s, sign_s);
        sign(r, &self.fonts, sr, self.kind, self.colour());

        let tx = sr.x + sr.w + pad;
        let tw = body.x + body.w - tx;
        let qs = u * 1.6;
        let lines = self.fonts.wrap(&self.question, qs, true, tw, 3);
        let ts = u * 1.0;
        let line_h = (qs * 1.25) as i32;
        let block = (ts * 1.6) as i32 + line_h * lines.len() as i32;
        let mut y = body.y + (body.h - block) / 2;
        self.fonts.draw(r, &self.fonts.ellipsis(&self.title, ts, false, tw), ts, tx, y, theme::MUTED);
        y += (ts * 1.6) as i32;
        for l in &lines {
            self.fonts.bold(r, l, qs, tx, y, theme::TEXT);
            y += line_h;
        }

        let gap = pad;
        let bw = ((w - 2 * pad - gap) / 2).min((u * 10.0) as i32);
        let by = h - pad - btn_h;
        let yes_r = Rect::new(w - pad - bw, by, bw, btn_h);
        let no_r = Rect::new(yes_r.x - gap - bw, by, bw, btn_h);
        let mark = (u / 6.0).max(3.0) as i32;
        let focused = if self.focus == Action::Yes { yes_r } else { no_r };
        round(r, focused.inset(-mark), btn_h / 4 + mark, theme::SELECT);
        button(r, &self.fonts, no_r, &self.no, u * 1.3, theme::BUTTON, theme::BUTTON_TEXT);
        button(r, &self.fonts, yes_r, &self.yes, u * 1.3, self.colour(), Color::rgb(255, 255, 255));
        self.hits.add(no_r, Action::No);
        self.hits.add(yes_r, Action::Yes);
    }

    fn input(&mut self, input: Input) -> bool {
        match input {
            Input::Click(x, y) => match self.hits.at(x, y) {
                Some(a) => self.answer(a),
                None => false,
            },
            Input::Key(Key::Enter) => self.answer(self.focus),
            Input::Key(Key::Esc) => self.answer(Action::No),
            Input::Key(Key::Tab | Key::BackTab | Key::Left | Key::Right) => {
                self.focus = if self.focus == Action::Yes { Action::No } else { Action::Yes };
                true
            }
            _ => false,
        }
    }

    fn quit(&self) -> bool {
        self.done
    }

    fn window_size(&self, dw: u32, dh: u32) -> (u32, u32) {
        // A small window, but big enough for children to hit the buttons.
        let w = (dw / 2).clamp(360.min(dw), 720);
        let h = (dh * 2 / 5).clamp(200.min(dh), 360);
        (w, h)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a = match parse_args(&args) {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("confirm: {e}");
            }
            eprintln!("usage: confirm poweroff|restart");
            eprintln!("       confirm [--yes LABEL] [--no LABEL] [--title TITLE] QUESTION");
            eprintln!("exit status 0 for yes, 1 for no or a closed window");
            std::process::exit(2);
        }
    };
    let fonts = match Fonts::load() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("confirm: {e}");
            std::process::exit(2);
        }
    };
    let lang = Lang::detect();
    let app = Confirm::new(fonts, lang, a);
    let title = app.title.clone();
    if let Err(e) = appkit::run(app, &title) {
        eprintln!("confirm: {e}");
        std::process::exit(2);
    }
    std::process::exit(if YES.load(Ordering::SeqCst) { 0 } else { 1 });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Result<Args, String> {
        parse_args(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn kinds() {
        assert_eq!(args(&["poweroff"]).unwrap().kind, Kind::PowerOff);
        assert_eq!(args(&["reboot"]).unwrap().kind, Kind::Restart);
        let a = args(&["--yes", "Delete", "Delete it?"]).unwrap();
        assert_eq!((a.kind, a.yes.as_deref(), a.question.as_deref()), (Kind::Other, Some("Delete"), Some("Delete it?")));
        assert!(args(&[]).is_err());
        assert!(args(&["--bogus"]).is_err());
        assert!(args(&["--shot", "x.ppm", "restart"]).is_ok());
    }
}
