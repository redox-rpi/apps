//! Bluetooth for the redox-rpi desktop (apps#13, redox-rpi#1497 step 10):
//! the paired devices and their state, adding a device (pairing), connect,
//! disconnect and forget. Everything goes through btd's `/scheme/bt`; the
//! app shows no Bluetooth addresses and has no volume (the desktop has one).

mod btd;

use std::time::Instant;

use appkit::{button, fill, frame, mix, round, theme, App, Color, Fonts, Input, Key, Lang, Rect, Renderer};
use btd::{Device, Failure, Found, Job, Link, Msg, Status};

const WHITE: Color = Color::rgb(255, 255, 255);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Add,
    /// Connect or disconnect device n (from `devices`).
    Main(u32),
    Forget(u32),
    /// A device that `pair` found, by its number there.
    Pick(u32),
    Cancel,
    Again,
    Yes,
    No,
    ForgetYes,
    ForgetNo,
}

#[derive(Clone, Debug, PartialEq)]
enum Pairing {
    Searching,
    /// `choose` came: the person picks one of the found devices.
    Choose,
    Connecting,
    /// Does the device show these digits?
    Compare(String),
    /// Type these digits on the device's keyboard.
    Passkey(String),
}

#[derive(Clone, Debug, PartialEq)]
enum Page {
    List,
    Add { step: Pairing, found: Vec<Found> },
    Forget { number: u32, name: String },
}

#[derive(Clone, Debug, PartialEq)]
enum Task {
    Pair,
    Connect(u32),
    Disconnect(u32),
    Forget(u32),
}

struct BtApp {
    fonts: Fonts,
    lang: Lang,
    page: Page,
    /// None: btd does not run (or has not answered yet).
    status: Option<Status>,
    devices: Vec<Device>,
    job: Option<(Job, Task)>,
    /// The name of the device the running request is about.
    job_name: String,
    /// The answer to `confirm` waits for the next `choose`.
    comparing: Option<String>,
    note: Option<(String, bool, Instant)>,
    events: Option<std::sync::mpsc::Receiver<Msg>>,
    /// The button with the keyboard mark; None: the page's first choice.
    focus: Option<Action>,
    order: Vec<(Rect, Action)>,
    default_focus: Option<Action>,
    scroll: usize,
    frame: u32,
}

/// How long a note under the title stays.
const NOTE_SECONDS: u64 = 12;

impl BtApp {
    fn new(fonts: Fonts, lang: Lang) -> Self {
        BtApp {
            fonts,
            lang,
            page: Page::List,
            status: None,
            devices: Vec::new(),
            job: None,
            job_name: String::new(),
            comparing: None,
            note: None,
            events: None,
            focus: None,
            order: Vec::new(),
            default_focus: None,
            scroll: 0,
            frame: 0,
        }
    }

    fn t(&self, de: &str, en: &str) -> String {
        self.lang.t(de, en).to_string()
    }

    fn start(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        btd::watch(tx);
        self.events = Some(rx);
        self.refresh();
    }

    fn refresh(&mut self) {
        match btd::snapshot() {
            Some((s, d)) => {
                self.status = Some(s);
                self.devices = d;
            }
            None => {
                self.status = None;
                self.devices.clear();
            }
        }
    }

    fn say(&mut self, text: String, error: bool) {
        self.note = Some((text, error, Instant::now()));
    }

    fn kind_name(&self, kind: &str) -> String {
        let (de, en) = match kind {
            "headphones" => ("Kopfhörer", "Headphones"),
            "headset" => ("Headset", "Headset"),
            "loudspeaker" => ("Lautsprecher", "Loudspeaker"),
            "audio-device" => ("Audiogerät", "Audio device"),
            "input-device" => ("Eingabegerät", "Input device"),
            "keyboard" => ("Tastatur", "Keyboard"),
            "mouse" => ("Maus", "Mouse"),
            "gamepad" => ("Gamepad", "Gamepad"),
            "phone" => ("Telefon", "Phone"),
            "computer" => ("Computer", "Computer"),
            _ => ("Gerät", "Device"),
        };
        self.t(de, en)
    }

    fn device_name(&self, d: &Device) -> String {
        if d.name.is_empty() {
            self.kind_name(&d.kind)
        } else {
            d.name.clone()
        }
    }

    fn found_name(&self, f: &Found) -> String {
        if f.name.is_empty() {
            self.kind_name(&f.kind)
        } else {
            f.name.clone()
        }
    }

    fn device(&self, n: u32) -> Option<&Device> {
        self.devices.iter().find(|d| d.number == n)
    }

    fn failure_text(&self, f: &Failure) -> String {
        match f {
            Failure::NotRunning => self.t("Bluetooth läuft nicht.", "Bluetooth is not running."),
            Failure::NotAllowed => {
                self.t("Nur Mitglieder der Gruppe bluetooth dürfen das.", "Only members of the group bluetooth may do this.")
            }
            Failure::Busy => self.t(
                "Ein anderes Programm benutzt Bluetooth gerade. Versuch es gleich noch einmal.",
                "Another program is using Bluetooth. Try again in a moment.",
            ),
            Failure::Text(t) => format!("{} {t}", self.t("Das ging nicht:", "That did not work:")),
        }
    }

    fn begin(&mut self, line: String, task: Task, name: String) {
        eprintln!("bluetooth-app: {task:?}: asking btd");
        self.job = Some((btd::request(&line), task));
        self.job_name = name;
        self.comparing = None;
        self.note = None;
    }

    fn act(&mut self, a: Action) -> bool {
        let busy = self.job.is_some();
        match a {
            Action::Add if !busy && self.status.is_some() => {
                self.page = Page::Add { step: Pairing::Searching, found: Vec::new() };
                self.focus = None;
                self.begin("pair".into(), Task::Pair, String::new());
            }
            Action::Again => {
                self.job = None;
                self.page = Page::Add { step: Pairing::Searching, found: Vec::new() };
                self.focus = None;
                self.begin("pair".into(), Task::Pair, String::new());
            }
            Action::Main(n) if !busy => {
                let Some(d) = self.device(n) else { return false };
                let name = self.device_name(d);
                if d.link == Link::Connected {
                    self.begin(format!("disconnect {n}"), Task::Disconnect(n), name);
                } else {
                    self.begin(format!("connect {n}"), Task::Connect(n), name);
                }
            }
            Action::Forget(n) if !busy => {
                let Some(d) = self.device(n) else { return false };
                self.page = Page::Forget { number: n, name: self.device_name(d) };
                self.focus = None;
            }
            Action::ForgetYes => {
                if let Page::Forget { number, name } = self.page.clone() {
                    self.page = Page::List;
                    self.focus = None;
                    self.begin(format!("forget {number}"), Task::Forget(number), name);
                }
            }
            Action::ForgetNo => {
                self.page = Page::List;
                self.focus = None;
            }
            Action::Pick(n) => {
                if let Page::Add { step, found } = &mut self.page {
                    if *step == Pairing::Choose {
                        if let Some(f) = found.iter().find(|f| f.number == n) {
                            self.job_name = if f.name.is_empty() { self.lang.t("Gerät", "Device").to_string() } else { f.name.clone() };
                        }
                        *step = Pairing::Connecting;
                        self.focus = None;
                        if let Some((job, _)) = &self.job {
                            job.answer(format!("choose {n}\n"));
                        }
                    }
                }
            }
            Action::Yes | Action::No => {
                if let Page::Add { step, .. } = &mut self.page {
                    if matches!(step, Pairing::Compare(_)) {
                        *step = Pairing::Connecting;
                        self.focus = None;
                        if let Some((job, _)) = &self.job {
                            job.answer(format!("choose {}\n", if a == Action::Yes { 1 } else { 0 }));
                        }
                    }
                }
            }
            Action::Cancel => {
                // Dropping the job closes `control`: btd stops the pairing.
                if matches!(self.job, Some((_, Task::Pair))) {
                    self.job = None;
                }
                self.page = Page::List;
                self.focus = None;
            }
            _ => return false,
        }
        true
    }

    /// One line of the running request's answer.
    fn line(&mut self, line: String) {
        let Page::Add { step, found } = &mut self.page else { return };
        if let Some(f) = btd::parse_found(&line) {
            found.retain(|o| o.number != f.number);
            found.push(f);
        } else if let Some(digits) = line.strip_prefix("confirm ") {
            self.comparing = Some(digits.trim().to_string());
        } else if let Some(digits) = line.strip_prefix("passkey ") {
            *step = Pairing::Passkey(digits.trim().to_string());
            self.focus = None;
        } else if line == "choose" {
            *step = match self.comparing.take() {
                Some(d) => Pairing::Compare(d),
                None => Pairing::Choose,
            };
            self.focus = None;
        }
    }

    fn finished(&mut self, result: Result<(), Failure>) {
        let Some((_, task)) = self.job.take() else { return };
        let name = std::mem::take(&mut self.job_name);
        self.refresh();
        // One line per request, for the console and the QEMU check; btd's
        // texts hold no addresses, the device names are what they say.
        match &result {
            Ok(()) => eprintln!("bluetooth-app: {task:?}: done"),
            Err(f) => eprintln!("bluetooth-app: {task:?}: failed: {f:?}"),
        }
        match result {
            Ok(()) => {
                let text = match task {
                    Task::Pair => format!("{name} {}", self.t("ist hinzugefügt.", "is added.")),
                    Task::Connect(_) => format!("{name} {}", self.t("ist verbunden.", "is connected.")),
                    Task::Disconnect(_) => format!("{name} {}", self.t("ist getrennt.", "is disconnected.")),
                    Task::Forget(_) => format!("{name} {}", self.t("ist vergessen.", "is forgotten.")),
                };
                if task == Task::Pair {
                    self.page = Page::List;
                    self.focus = None;
                }
                self.say(text, false);
            }
            Err(f) => {
                let mut text = self.failure_text(&f);
                if task == Task::Pair {
                    if let Page::Add { found, .. } = &self.page {
                        if found.is_empty() && matches!(f, Failure::Text(_)) {
                            text = format!(
                                "{} ({text})",
                                self.t(
                                    "Kein Gerät gefunden. Ist es im Kopplungsmodus?",
                                    "No device found. Is it in pairing mode?"
                                )
                            );
                        }
                    }
                    self.page = Page::List;
                    self.focus = None;
                }
                self.say(text, true);
            }
        }
    }

    fn label_main(&self, d: &Device) -> String {
        if d.link == Link::Connected {
            self.t("Trennen", "Disconnect")
        } else {
            self.t("Verbinden", "Connect")
        }
    }

    fn state_text(&self, d: &Device) -> (String, Color) {
        if let Some((_, task)) = &self.job {
            let busy = match task {
                Task::Connect(n) if *n == d.number => Some(self.t("Verbinde …", "Connecting …")),
                Task::Disconnect(n) if *n == d.number => Some(self.t("Trenne …", "Disconnecting …")),
                Task::Forget(n) if *n == d.number => Some(self.t("Vergesse …", "Forgetting …")),
                _ => None,
            };
            if let Some(b) = busy {
                return (b, theme::BUTTON_TEXT);
            }
        }
        match (d.link, d.audio) {
            (Link::Connected, true) => (self.t("Verbunden · der Ton spielt hier", "Connected · the sound plays here"), theme::OK),
            (Link::Connected, false) => (self.t("Verbunden", "Connected"), theme::OK),
            (Link::Held, _) => (
                self.t("Getrennt · bleibt aus bis „Verbinden“", "Disconnected · stays off until Connect"),
                theme::TODAY_DARK,
            ),
            (Link::Disconnected, _) => (
                self.t("Nicht verbunden · verbindet sich, wenn es an ist", "Not connected · connects when it is on"),
                theme::MUTED,
            ),
        }
    }

    fn add_target(&mut self, rect: Rect, a: Action) {
        self.order.push((rect, a));
    }

    fn mark(&self, r: &mut dyn Renderer, rect: Rect, a: Action, u: f32) {
        if self.focus.or(self.default_focus) == Some(a) {
            let m = (u / 6.0).max(3.0) as i32;
            round(r, rect.inset(-m), rect.h / 4 + m, theme::SELECT);
        }
    }

    /// A button that is in the keyboard order, with its mark.
    #[allow(clippy::too_many_arguments)]
    fn push_button(&mut self, r: &mut dyn Renderer, rect: Rect, label: &str, size: f32, bg: Color, fg: Color, a: Action, u: f32) {
        self.mark(r, rect, a, u);
        let s = self.fonts.fit(label, size, true, rect.w - (u * 0.8) as i32).min(size);
        button(r, &self.fonts, rect, label, s, bg, fg);
        self.add_target(rect, a);
    }

    fn draw_header(&mut self, r: &mut dyn Renderer, w: i32, u: f32) -> i32 {
        let hh = (u * 3.0) as i32;
        fill(r, Rect::new(0, 0, w, hh), theme::HEADER);
        let pad = u as i32;
        let icon = Rect::new(pad, (hh - (u * 2.0) as i32) / 2, (u * 2.0) as i32, (u * 2.0) as i32);
        rune(r, icon, WHITE, (u / 7.0).max(1.0) as i32);
        let ts = u * 1.5;
        self.fonts.bold(r, "Bluetooth", ts, icon.x + icon.w + pad / 2, (hh - ts as i32) / 2, theme::HEADER_TEXT);
        let state = match &self.status {
            None => self.t("läuft nicht", "not running"),
            Some(s) => match s.chip.as_str() {
                "on" => self.t("an", "on"),
                "starting" => self.t("startet …", "starting …"),
                "off" => self.t("aus", "off"),
                "failed" => self.t("Fehler im Chip", "chip failed"),
                _ => String::new(),
            },
        };
        let ss = u * 1.0;
        let sw = self.fonts.width(&state, ss, false);
        self.fonts.draw(r, &state, ss, w - pad - sw, (hh - ss as i32) / 2, theme::HEADER_TEXT);
        let mut y = hh;
        if let Some((text, error, _)) = self.note.clone() {
            let nh = (u * 2.2) as i32;
            let (bg, fg) = if error {
                (mix(theme::DANGER, WHITE, 215), theme::DANGER)
            } else {
                (mix(theme::OK, WHITE, 215), mix(theme::OK, theme::TEXT, 90))
            };
            fill(r, Rect::new(0, y, w, nh), bg);
            let ns = u * 1.0;
            let shown = self.fonts.ellipsis(&text, ns, true, w - 2 * pad);
            self.fonts.bold(r, &shown, ns, pad, y + (nh - ns as i32) / 2, fg);
            y += nh;
        }
        y
    }

    fn draw_list(&mut self, r: &mut dyn Renderer, top: i32, w: i32, h: i32, u: f32) {
        let pad = u as i32;
        let busy = self.job.is_some();
        let bh = (u * 2.6) as i32;
        let add = Rect::new(pad, top + pad, ((u * 15.0) as i32).min(w - 2 * pad), bh);
        let add_label = format!("+ {}", self.t("Gerät hinzufügen", "Add a device"));
        if self.status.is_some() && !busy {
            self.push_button(r, add, &add_label, u * 1.2, theme::HEADER, WHITE, Action::Add, u);
        } else {
            button(r, &self.fonts, add, &add_label, u * 1.2, theme::LINE, WHITE);
        }
        let mut y = add.y + add.h + pad;
        if self.status.is_none() {
            let lines = self.fonts.wrap(
                &self.t(
                    "Bluetooth läuft auf diesem Computer nicht. Der Raspberry Pi braucht dafür das Paket bluetooth.",
                    "Bluetooth is not running on this computer. The Raspberry Pi needs the package bluetooth for it.",
                ),
                u * 1.2,
                false,
                w - 2 * pad,
                4,
            );
            for l in lines {
                self.fonts.draw(r, &l, u * 1.2, pad, y, theme::TEXT);
                y += (u * 1.6) as i32;
            }
            return;
        }
        let hs = u * 1.0;
        self.fonts.draw(r, &self.t("Meine Geräte", "My devices"), hs, pad, y, theme::MUTED);
        y += (hs * 1.6) as i32;
        if self.devices.is_empty() {
            let lines = self.fonts.wrap(
                &self.t(
                    "Noch keine Geräte. Schalte dein Gerät in den Kopplungsmodus und drücke „Gerät hinzufügen“.",
                    "No devices yet. Put your device in pairing mode and press “Add a device”.",
                ),
                u * 1.2,
                false,
                w - 2 * pad,
                4,
            );
            for l in lines {
                self.fonts.draw(r, &l, u * 1.2, pad, y, theme::TEXT);
                y += (u * 1.6) as i32;
            }
            return;
        }
        let row_h = (u * 4.4) as i32;
        let gap = (u * 0.5) as i32;
        let fits = (((h - pad - y) + gap) / (row_h + gap)).max(1) as usize;
        // Keep the marked row in sight.
        if let Some(Action::Main(n) | Action::Forget(n)) = self.focus {
            if let Some(i) = self.devices.iter().position(|d| d.number == n) {
                if i < self.scroll {
                    self.scroll = i;
                } else if i >= self.scroll + fits {
                    self.scroll = i + 1 - fits;
                }
            }
        }
        self.scroll = self.scroll.min(self.devices.len().saturating_sub(fits));
        let devices = self.devices.clone();
        for d in devices.iter().skip(self.scroll).take(fits) {
            let row = Rect::new(pad, y, w - 2 * pad, row_h);
            round(r, row, (u * 0.6) as i32, theme::CELL);
            frame(r, row, 1, theme::LINE);
            let is = (u * 2.8) as i32;
            let ir = Rect::new(row.x + pad, row.y + (row_h - is) / 2, is, is);
            let colour = match d.link {
                Link::Connected => theme::HEADER,
                Link::Held => theme::TODAY_DARK,
                Link::Disconnected => theme::MUTED,
            };
            device_icon(r, ir, &d.kind, colour, (u / 5.0).max(1.0) as i32);

            let fw = (u * 6.5) as i32;
            let mw = (u * 7.5) as i32;
            let bh = (u * 2.4) as i32;
            let by = row.y + (row_h - bh) / 2;
            let fr = Rect::new(row.x + row.w - pad - fw, by, fw, bh);
            let mr = Rect::new(fr.x - (u * 0.7) as i32 - mw, by, mw, bh);
            let tx = ir.x + ir.w + pad;
            let tw = mr.x - pad - tx;
            let ns = u * 1.3;
            let name = self.fonts.ellipsis(&self.device_name(d), ns, true, tw);
            self.fonts.bold(r, &name, ns, tx, row.y + (u * 0.7) as i32, theme::TEXT);
            let (state, sc) = self.state_text(d);
            let ss = u * 0.95;
            let state = self.fonts.ellipsis(&format!("{} · {state}", self.kind_name(&d.kind)), ss, false, tw);
            self.fonts.draw(r, &state, ss, tx, row.y + (u * 2.5) as i32, sc);

            let main = self.label_main(d);
            let forget = self.t("Vergessen", "Forget");
            if busy {
                button(r, &self.fonts, mr, &main, u * 1.05, theme::WEEKEND, theme::MUTED);
                button(r, &self.fonts, fr, &forget, u * 1.05, theme::WEEKEND, theme::MUTED);
            } else {
                let (bg, fg) = if d.link == Link::Connected { (theme::BUTTON, theme::BUTTON_TEXT) } else { (theme::OK, WHITE) };
                self.push_button(r, mr, &main, u * 1.05, bg, fg, Action::Main(d.number), u);
                self.push_button(r, fr, &forget, u * 1.05, mix(theme::DANGER, WHITE, 225), theme::DANGER, Action::Forget(d.number), u);
            }
            y += row_h + gap;
        }
        if self.devices.len() > fits {
            let more = format!("{}–{} / {}", self.scroll + 1, (self.scroll + fits).min(self.devices.len()), self.devices.len());
            let ms = u * 0.9;
            let mw = self.fonts.width(&more, ms, false);
            self.fonts.draw(r, &more, ms, w - pad - mw, h - (u * 1.2) as i32, theme::MUTED);
        }
    }

    fn draw_add(&mut self, r: &mut dyn Renderer, top: i32, w: i32, h: i32, u: f32, step: Pairing, found: Vec<Found>) {
        let pad = u as i32;
        let mut y = top + pad;
        let ts = u * 1.5;
        self.fonts.bold(r, &self.t("Gerät hinzufügen", "Add a device"), ts, pad, y, theme::TEXT);
        y += (ts * 1.6) as i32;
        let text_w = w - 2 * pad;
        let bs = u * 1.2;
        let bh = (u * 2.6) as i32;
        let bw = ((u * 9.0) as i32).min((w - 3 * pad) / 2);
        let bottom = h - pad - bh;
        let para = |me: &mut Self, r: &mut dyn Renderer, text: &str, y: &mut i32, size: f32, bold: bool| {
            for l in me.fonts.wrap(text, size, bold, text_w, 4) {
                if bold {
                    me.fonts.bold(r, &l, size, pad, *y, theme::TEXT);
                } else {
                    me.fonts.draw(r, &l, size, pad, *y, theme::TEXT);
                }
                *y += (size * 1.35) as i32;
            }
        };
        let name = self.job_name.clone();
        match &step {
            Pairing::Searching | Pairing::Connecting => {
                let text = if step == Pairing::Searching {
                    self.t(
                        "Schalte das Gerät ein und in den Kopplungsmodus. Bei Kopfhörern hältst du dafür meist den Einschaltknopf lange gedrückt.",
                        "Turn the device on and put it in pairing mode. On headphones you usually hold the power button for a few seconds.",
                    )
                } else {
                    format!("{} {name} …", self.t("Verbinde mit", "Connecting to"))
                };
                para(self, r, &text, &mut y, u * 1.2, false);
                y += pad;
                let dots = ".".repeat((self.frame / 3 % 4) as usize);
                let what = if step == Pairing::Searching { self.t("Ich suche", "Searching") } else { self.t("Einen Moment", "One moment") };
                self.fonts.bold(r, &format!("{what} {dots}"), u * 1.4, pad, y, theme::HEADER);
            }
            Pairing::Choose => {
                if found.is_empty() {
                    para(self, r, &self.t("Kein Gerät gefunden. Ist es im Kopplungsmodus?", "No device found. Is it in pairing mode?"), &mut y, u * 1.2, true);
                    let again = Rect::new(pad, y + pad, bw, bh);
                    self.push_button(r, again, &self.t("Nochmal suchen", "Search again"), bs, theme::HEADER, WHITE, Action::Again, u);
                } else {
                    para(self, r, &self.t("Wähle dein Gerät:", "Pick your device:"), &mut y, u * 1.2, false);
                    y += pad / 2;
                    let ih = (u * 3.2) as i32;
                    let gap = (u * 0.5) as i32;
                    let fits = (((bottom - pad - y) + gap) / (ih + gap)).max(1) as usize;
                    for f in found.iter().take(fits) {
                        let rect = Rect::new(pad, y, text_w.min((u * 24.0) as i32), ih);
                        self.mark(r, rect, Action::Pick(f.number), u);
                        round(r, rect, ih / 4, theme::BUTTON);
                        let is = (u * 2.2) as i32;
                        let ir = Rect::new(rect.x + pad / 2, rect.y + (ih - is) / 2, is, is);
                        device_icon(r, ir, &f.kind, theme::HEADER, (u / 6.0).max(1.0) as i32);
                        let tx = ir.x + ir.w + pad / 2;
                        let label = format!("{}  ·  {}", self.found_name(f), self.kind_name(&f.kind));
                        let label = self.fonts.ellipsis(&label, u * 1.2, true, rect.x + rect.w - pad / 2 - tx);
                        self.fonts.bold(r, &label, u * 1.2, tx, rect.y + (ih - (u * 1.2) as i32) / 2, theme::BUTTON_TEXT);
                        self.add_target(rect, Action::Pick(f.number));
                        y += ih + gap;
                    }
                }
            }
            Pairing::Compare(digits) => {
                let q = format!("{} {name}{}", self.t("Zeigt", "Does"), self.t(" diese Zahl?", " show this number?"));
                para(self, r, &q, &mut y, u * 1.3, true);
                y += pad / 2;
                self.fonts.bold(r, &spaced(digits), u * 3.0, pad, y, theme::HEADER);
                let yes = Rect::new(w - pad - bw, bottom, bw, bh);
                let no = Rect::new(yes.x - pad - bw, bottom, bw, bh);
                self.push_button(r, no, &self.t("Nein", "No"), bs, theme::BUTTON, theme::BUTTON_TEXT, Action::No, u);
                self.push_button(r, yes, &self.t("Ja, gleich", "Yes, the same"), bs, theme::OK, WHITE, Action::Yes, u);
                return;
            }
            Pairing::Passkey(digits) => {
                let q = format!("{} {name}{}", self.t("Tippe auf der Tastatur", "Type on the keyboard"), self.t(" diese Zahl und dann Enter:", " this number, then Enter:"));
                let q = if name.is_empty() { q.replace("  ", " ") } else { q };
                para(self, r, &q, &mut y, u * 1.3, true);
                y += pad / 2;
                self.fonts.bold(r, &spaced(digits), u * 3.0, pad, y, theme::HEADER);
            }
        }
        let cancel = Rect::new(w - pad - bw, bottom, bw, bh);
        self.push_button(r, cancel, &self.t("Abbrechen", "Cancel"), bs, theme::BUTTON, theme::BUTTON_TEXT, Action::Cancel, u);
    }

    fn draw_forget(&mut self, r: &mut dyn Renderer, top: i32, w: i32, h: i32, u: f32, name: String) {
        let pad = u as i32;
        let mut y = top + pad * 2;
        let q = format!("{name} {}", self.t("vergessen?", "– forget it?"));
        for l in self.fonts.wrap(&q, u * 1.6, true, w - 2 * pad, 3) {
            self.fonts.bold(r, &l, u * 1.6, pad, y, theme::TEXT);
            y += (u * 2.1) as i32;
        }
        y += pad / 2;
        let more = self.t(
            "Danach verbindet es sich nicht mehr von selbst. Um es wieder zu benutzen, fügst du es neu hinzu.",
            "It will no longer connect by itself. To use it again, add it again.",
        );
        for l in self.fonts.wrap(&more, u * 1.2, false, w - 2 * pad, 4) {
            self.fonts.draw(r, &l, u * 1.2, pad, y, theme::TEXT);
            y += (u * 1.6) as i32;
        }
        let bh = (u * 2.6) as i32;
        let bw = ((u * 9.0) as i32).min((w - 3 * pad) / 2);
        let yes = Rect::new(w - pad - bw, h - pad - bh, bw, bh);
        let no = Rect::new(yes.x - pad - bw, yes.y, bw, bh);
        self.push_button(r, no, &self.t("Abbrechen", "Cancel"), u * 1.2, theme::BUTTON, theme::BUTTON_TEXT, Action::ForgetNo, u);
        self.push_button(r, yes, &self.t("Vergessen", "Forget"), u * 1.2, theme::DANGER, WHITE, Action::ForgetYes, u);
    }

    /// The button Enter presses before anybody moved the mark.
    fn page_default(&self) -> Option<Action> {
        match &self.page {
            Page::List if self.job.is_some() || self.status.is_none() => None,
            Page::List => self.devices.get(self.scroll).map(|d| Action::Main(d.number)).or(Some(Action::Add)),
            Page::Add { step: Pairing::Choose, found } => Some(found.first().map_or(Action::Again, |f| Action::Pick(f.number))),
            Page::Add { step: Pairing::Compare(_), .. } => Some(Action::Yes),
            Page::Add { .. } => Some(Action::Cancel),
            Page::Forget { .. } => Some(Action::ForgetYes),
        }
    }

    fn move_focus(&mut self, forward: bool) -> bool {
        if self.order.is_empty() {
            return false;
        }
        let now = self.focus.or(self.default_focus);
        let i = self.order.iter().position(|(_, a)| Some(*a) == now);
        let n = self.order.len();
        let next = match i {
            None => 0,
            Some(i) if forward => (i + 1) % n,
            Some(i) => (i + n - 1) % n,
        };
        self.focus = Some(self.order[next].1);
        true
    }
}

/// "123456" as "123 456", easier to compare.
fn spaced(digits: &str) -> String {
    if digits.len() == 6 && digits.is_ascii() {
        format!("{} {}", &digits[..3], &digits[3..])
    } else {
        digits.to_string()
    }
}

/// A thick line: the line, moved by up to `t`/2 pixels either way.
fn thick(r: &mut dyn Renderer, a: (i32, i32), b: (i32, i32), t: i32, c: Color) {
    for dx in -(t / 2)..=(t - 1) / 2 {
        for dy in -(t / 2)..=(t - 1) / 2 {
            r.line(a.0 + dx, a.1 + dy, b.0 + dx, b.1 + dy, c);
        }
    }
}

/// The Bluetooth sign, in lines, inside the rectangle.
fn rune(r: &mut dyn Renderer, rect: Rect, c: Color, t: i32) {
    let s = rect.w.min(rect.h) as f32;
    let (cx, cy) = (rect.x + rect.w / 2, rect.y + rect.h / 2);
    let p = |x: f32, y: f32| (cx + (x * s) as i32, cy + (y * s) as i32);
    let (top, bottom) = (p(0.0, -0.42), p(0.0, 0.42));
    let (rt, rb) = (p(0.21, -0.21), p(0.21, 0.21));
    let (lt, lb) = (p(-0.21, -0.21), p(-0.21, 0.21));
    thick(r, top, bottom, t, c);
    thick(r, top, rt, t, c);
    thick(r, rt, lb, t, c);
    thick(r, bottom, rb, t, c);
    thick(r, rb, lt, t, c);
}

/// A disc in `c` with a white picture of the kind of device.
fn device_icon(r: &mut dyn Renderer, rect: Rect, kind: &str, c: Color, t: i32) {
    let s = rect.w.min(rect.h);
    let (cx, cy) = (rect.x + rect.w / 2, rect.y + rect.h / 2);
    r.circle(cx, cy, -(s / 2), c);
    let u = s as f32 / 10.0;
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::new(cx + (x * u) as i32, cy + (y * u) as i32, (w * u) as i32, (h * u) as i32);
    match kind {
        "headphones" | "headset" | "audio-device" => {
            // The band: half a ring, drawn as dots; the ear cups below.
            let ring = (u * 2.6) as i32;
            for i in 0..=40 {
                let a = std::f32::consts::PI * i as f32 / 40.0;
                let x = cx - (ring as f32 * a.cos()) as i32;
                let y = cy - (ring as f32 * a.sin()) as i32 + (u * 0.6) as i32;
                r.circle(x, y, -(t / 2).max(1), WHITE);
            }
            round(r, at(-3.4, 0.2, 1.6, 2.6), (u * 0.5) as i32, WHITE);
            round(r, at(1.8, 0.2, 1.6, 2.6), (u * 0.5) as i32, WHITE);
        }
        "loudspeaker" => {
            // A small box and the cone, wider to the right.
            fill(r, at(-2.8, -1.1, 1.6, 2.2), WHITE);
            let x0 = cx - (u * 1.2) as i32;
            let cw = (u * 3.4) as i32;
            for dx in 0..cw.max(1) {
                let half = (u * 1.1 + dx as f32 * (u * 1.9) / cw.max(1) as f32) as i32;
                fill(r, Rect::new(x0 + dx, cy - half, 1, half * 2), WHITE);
            }
        }
        "keyboard" => {
            let body = at(-3.6, -1.8, 7.2, 3.6);
            round(r, body, (u * 0.6) as i32, WHITE);
            for row in 0..3 {
                for col in 0..5 {
                    let k = at(-3.0 + col as f32 * 1.25, -1.3 + row as f32 * 1.0, 0.8, 0.6);
                    fill(r, k, c);
                }
            }
        }
        "mouse" => {
            round(r, at(-1.6, -2.8, 3.2, 5.6), (u * 1.5) as i32, WHITE);
            fill(r, at(-0.15, -2.8, 0.3, 2.0), c);
        }
        "gamepad" => {
            round(r, at(-3.8, -1.6, 7.6, 3.4), (u * 1.4) as i32, WHITE);
            fill(r, at(-2.7, -0.3, 2.0, 0.6), c);
            fill(r, at(-2.0, -1.0, 0.6, 2.0), c);
            r.circle(cx + (u * 1.6) as i32, cy - (u * 0.4) as i32, -((u * 0.45) as i32).max(1), c);
            r.circle(cx + (u * 2.6) as i32, cy + (u * 0.4) as i32, -((u * 0.45) as i32).max(1), c);
        }
        "phone" => {
            round(r, at(-1.6, -3.0, 3.2, 6.0), (u * 0.6) as i32, WHITE);
            fill(r, at(-1.1, -2.4, 2.2, 4.2), c);
        }
        "computer" => {
            fill(r, at(-3.0, -2.4, 6.0, 3.8), WHITE);
            fill(r, at(-2.5, -1.9, 5.0, 2.8), c);
            fill(r, at(-3.6, 1.8, 7.2, 0.8), WHITE);
        }
        _ => rune(r, rect.inset(s / 5), WHITE, t),
    }
}

impl App for BtApp {
    /// A list and a few buttons: half the screen (960x540 on 1920x1080),
    /// not less than 640x400, where the layout was checked (redox-rpi#1642).
    fn window_size(&self, (dw, dh): (u32, u32)) -> Option<(u32, u32)> {
        Some(((dw / 2).max(640), (dh / 2).max(400)))
    }

    fn draw(&mut self, r: &mut dyn Renderer) {
        let (w, h) = (r.width() as i32, r.height() as i32);
        let u = (h as f32 / 25.0).min(w as f32 / 34.0).max(8.0);
        self.order.clear();
        self.default_focus = self.page_default();
        fill(r, Rect::new(0, 0, w, h), theme::BG);
        let top = self.draw_header(r, w, u);
        match self.page.clone() {
            Page::List => self.draw_list(r, top, w, h, u),
            Page::Add { step, found } => self.draw_add(r, top, w, h, u, step, found),
            Page::Forget { name, .. } => self.draw_forget(r, top, w, h, u, name),
        }
        // A mark on something that is gone goes back to the page's choice
        // (shown from the next picture on).
        if let Some(f) = self.focus {
            if !self.order.iter().any(|(_, a)| *a == f) {
                self.focus = None;
            }
        }
    }

    fn input(&mut self, input: Input) -> bool {
        match input {
            Input::Click(x, y) => {
                let hit = self.order.iter().rev().find(|(rect, _)| rect.contains(x, y)).map(|(_, a)| *a);
                match hit {
                    Some(a) => {
                        self.focus = Some(a);
                        self.act(a)
                    }
                    None => false,
                }
            }
            Input::Key(Key::Enter) | Input::Text(' ') => match self.focus.or(self.default_focus) {
                Some(a) if self.order.iter().any(|(_, o)| *o == a) => self.act(a),
                _ => false,
            },
            Input::Key(Key::Esc) => match self.page {
                Page::Add { .. } => self.act(Action::Cancel),
                Page::Forget { .. } => self.act(Action::ForgetNo),
                Page::List => {
                    let had = self.note.is_some();
                    self.note = None;
                    had
                }
            },
            Input::Key(Key::Tab | Key::Down | Key::Right) => self.move_focus(true),
            Input::Key(Key::BackTab | Key::Up | Key::Left) => self.move_focus(false),
            Input::Scroll(s) => {
                if s > 0 {
                    self.scroll = self.scroll.saturating_sub(1);
                } else {
                    self.scroll += 1;
                }
                true
            }
            _ => false,
        }
    }

    fn tick_ms(&self) -> Option<u64> {
        Some(150)
    }

    fn tick(&mut self) -> bool {
        let mut redraw = false;
        let mut changed = false;
        let mut gone = false;
        if let Some(rx) = &self.events {
            while let Ok(m) = rx.try_recv() {
                match m {
                    Msg::Changed => changed = true,
                    Msg::NoBtd => gone = true,
                    _ => {}
                }
            }
        }
        if changed || (gone && self.status.is_some()) {
            self.refresh();
            redraw = true;
        }
        let mut msgs = Vec::new();
        if let Some((job, _)) = &self.job {
            while let Ok(m) = job.rx.try_recv() {
                msgs.push(m);
            }
        }
        for m in msgs {
            redraw = true;
            match m {
                Msg::Line(l) => self.line(l),
                Msg::Done => self.finished(Ok(())),
                Msg::Failed(f) => self.finished(Err(f)),
                _ => {}
            }
        }
        if let Some((_, _, since)) = &self.note {
            if since.elapsed().as_secs() >= NOTE_SECONDS {
                self.note = None;
                redraw = true;
            }
        }
        self.frame = self.frame.wrapping_add(1);
        let animating = matches!(self.page, Page::Add { step: Pairing::Searching | Pairing::Connecting, .. });
        if animating && self.frame % 3 == 0 {
            redraw = true;
        }
        redraw
    }
}

/// Pictures without a Pi: BT_DEMO=list|empty|off|search|choose|compare|forget
/// fills the window with made-up devices; nothing talks to btd.
fn demo(app: &mut BtApp, what: &str) {
    let dev = |n, link, audio, kind: &str, name: &str| Device {
        number: n,
        classic: true,
        link,
        audio,
        kind: kind.into(),
        name: name.into(),
    };
    app.status = Some(Status { chip: "on".into(), audio: Some(1) });
    app.devices = vec![
        dev(1, Link::Connected, true, "headphones", "Lenas Kopfhörer"),
        dev(2, Link::Held, false, "loudspeaker", "Küchenradio"),
        dev(3, Link::Disconnected, false, "keyboard", "Tastatur K380"),
    ];
    let found = vec![
        Found { number: 1, kind: "headphones".into(), name: "Test headset".into() },
        Found { number: 2, kind: "gamepad".into(), name: "Gamepad".into() },
    ];
    match what {
        "empty" => app.devices.clear(),
        "off" => {
            app.status = None;
            app.devices.clear();
        }
        "search" => app.page = Page::Add { step: Pairing::Searching, found: Vec::new() },
        "choose" => app.page = Page::Add { step: Pairing::Choose, found },
        "compare" => {
            app.job_name = "Test headset".into();
            app.page = Page::Add { step: Pairing::Compare("204519".into()), found };
        }
        "forget" => app.page = Page::Forget { number: 2, name: "Küchenradio".into() },
        "added" => app.say(format!("Test headset {}", app.t("ist hinzugefügt.", "is added.")), false),
        _ => {}
    }
}

fn main() {
    let fonts = match Fonts::load() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("bluetooth-app: {e}");
            std::process::exit(1);
        }
    };
    let mut app = BtApp::new(fonts, Lang::detect());
    match std::env::var("BT_DEMO") {
        Ok(what) => demo(&mut app, &what),
        Err(_) => app.start(),
    }
    if let Err(e) = appkit::run(app, "Bluetooth") {
        eprintln!("bluetooth-app: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> BtApp {
        BtApp::new(Fonts::load().expect("a font for the tests"), Lang::from_name("en"))
    }

    #[test]
    fn pairing_lines() {
        let mut a = app();
        a.page = Page::Add { step: Pairing::Searching, found: Vec::new() };
        a.line("device 1 headphones Test headset".into());
        a.line("device 2 keyboard K".into());
        a.line("choose".into());
        match &a.page {
            Page::Add { step: Pairing::Choose, found } => assert_eq!(found.len(), 2),
            p => panic!("{p:?}"),
        }
        a.line("confirm 123456".into());
        a.line("choose".into());
        assert!(matches!(&a.page, Page::Add { step: Pairing::Compare(d), .. } if d == "123456"));
        a.line("passkey 000042".into());
        assert!(matches!(&a.page, Page::Add { step: Pairing::Passkey(d), .. } if d == "000042"));
    }

    #[test]
    fn spacing() {
        assert_eq!(spaced("123456"), "123 456");
        assert_eq!(spaced("12"), "12");
    }
}
