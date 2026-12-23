//! Calendar for the redox-rpi desktop: a month with today marked, simple
//! events (date, optional time, title), German or English by LANG. The
//! events are in ~/.config/calendar/events.toml, a TOML file one can also
//! edit by hand.

use std::path::PathBuf;

use appkit::date::{format_time, parse_time, Date};
use appkit::store::{self, Record};
use appkit::{arrow_button, button, fill, frame, mix, round, theme, App, Color, Fonts, Hits, Input, Key, Lang, Rect, Renderer, TextField};

#[derive(Clone, Debug, PartialEq)]
struct Event {
    date: Date,
    time: Option<u32>,
    title: String,
}

#[derive(Clone, Debug, PartialEq)]
enum Action {
    PrevMonth,
    NextMonth,
    Today,
    Day(Date),
    New,
    Edit(usize),
    Field(usize),
    Save,
    Delete,
    Cancel,
    None,
}

/// The dialog to add or change one event.
struct Editor {
    /// Index into `events` when an event is changed, None for a new one.
    index: Option<usize>,
    fields: [TextField; 3],
    focus: usize,
    error: Option<String>,
}

// In the order of the dialog: what, then when.
const F_TITLE: usize = 0;
const F_DATE: usize = 1;
const F_TIME: usize = 2;

struct Calendar {
    fonts: Fonts,
    lang: Lang,
    path: PathBuf,
    events: Vec<Event>,
    today: Date,
    selected: Date,
    /// Keyboard focus in the day's list (Tab), else None.
    list_focus: Option<usize>,
    editor: Option<Editor>,
    hits: Hits<Action>,
    message: Option<String>,
}

fn load(path: &PathBuf) -> Result<Vec<Event>, String> {
    let mut out = Vec::new();
    for r in store::load(path)? {
        if r.section != "event" {
            continue;
        }
        let Some(date) = r.get("date").and_then(Date::parse) else { continue };
        let time = r.get("time").and_then(parse_time);
        let title = r.get("title").unwrap_or("").to_string();
        out.push(Event { date, time, title });
    }
    sort(&mut out);
    Ok(out)
}

fn sort(events: &mut [Event]) {
    events.sort_by(|a, b| (a.date, a.time.map(|t| t + 1).unwrap_or(0)).cmp(&(b.date, b.time.map(|t| t + 1).unwrap_or(0))));
}

impl Calendar {
    fn new(fonts: Fonts) -> Self {
        let path = store::data_path("calendar", "events.toml");
        let (events, message) = match load(&path) {
            Ok(e) => (e, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        let today = Date::today();
        Calendar {
            fonts,
            lang: Lang::detect(),
            path,
            events,
            today,
            selected: today,
            list_focus: None,
            editor: None,
            hits: Hits::new(),
            message,
        }
    }

    fn t<'a>(&self, de: &'a str, en: &'a str) -> &'a str {
        self.lang.t(de, en)
    }

    fn save(&mut self) {
        sort(&mut self.events);
        let records: Vec<Record> = self
            .events
            .iter()
            .map(|e| {
                let mut r = Record::new("event");
                r.set("date", &e.date.iso());
                if let Some(t) = e.time {
                    r.set("time", &format_time(t));
                }
                r.set("title", &e.title);
                r
            })
            .collect();
        let text = store::write(
            "Calendar of the redox-rpi desktop (calendar).\nOne [[event]] per entry: date = \"YYYY-MM-DD\", time = \"HH:MM\" (optional), title.",
            &records,
            &[],
        );
        self.message = store::save(&self.path, &text).err();
    }

    /// Indices of the events of one day, in order.
    fn day_events(&self, d: Date) -> Vec<usize> {
        (0..self.events.len()).filter(|&i| self.events[i].date == d).collect()
    }

    fn open_new(&mut self, title: &str) {
        let date = self.lang.date(self.selected);
        self.editor = Some(Editor {
            index: None,
            fields: [TextField::new(title, 60), TextField::new(&date, 12), TextField::new("", 5)],
            focus: F_TITLE,
            error: None,
        });
    }

    fn open_edit(&mut self, i: usize) {
        let e = &self.events[i];
        self.editor = Some(Editor {
            index: Some(i),
            fields: [
                TextField::new(&e.title, 60),
                TextField::new(&self.lang.date(e.date), 12),
                TextField::new(&e.time.map(format_time).unwrap_or_default(), 5),
            ],
            focus: F_TITLE,
            error: None,
        });
    }

    fn editor_save(&mut self) {
        let lang = self.lang;
        let Some(ed) = self.editor.as_mut() else { return };
        let Some(date) = Date::parse(&ed.fields[F_DATE].text) else {
            ed.error = Some(lang.t("Das Datum stimmt nicht (z. B. 24.12.2026).", "The date is not right (e.g. 2026-12-24).").into());
            ed.focus = F_DATE;
            return;
        };
        let time_text = ed.fields[F_TIME].text.trim().to_string();
        let time = if time_text.is_empty() {
            None
        } else if let Some(t) = parse_time(&time_text) {
            Some(t)
        } else {
            ed.error = Some(lang.t("Die Uhrzeit stimmt nicht (z. B. 14:30) – oder leer lassen.", "The time is not right (e.g. 14:30), or leave it empty.").into());
            ed.focus = F_TIME;
            return;
        };
        let title = ed.fields[F_TITLE].text.trim().to_string();
        if title.is_empty() {
            ed.error = Some(lang.t("Bitte einen Titel schreiben.", "Please write a title.").into());
            ed.focus = F_TITLE;
            return;
        }
        let ev = Event { date, time, title };
        match ed.index {
            Some(i) => self.events[i] = ev,
            None => self.events.push(ev),
        }
        self.editor = None;
        self.selected = date;
        self.list_focus = None;
        self.save();
    }

    fn editor_delete(&mut self) {
        if let Some(Editor { index: Some(i), .. }) = self.editor {
            self.events.remove(i);
            self.editor = None;
            self.list_focus = None;
            self.save();
        }
    }

    fn select(&mut self, d: Date) {
        self.selected = d;
        self.list_focus = None;
    }

    fn action(&mut self, a: Action) -> bool {
        match a {
            Action::PrevMonth => self.select(self.selected.add_months(-1)),
            Action::NextMonth => self.select(self.selected.add_months(1)),
            Action::Today => {
                self.today = Date::today();
                self.select(self.today)
            }
            Action::Day(d) => self.select(d),
            Action::New => self.open_new(""),
            Action::Edit(i) => self.open_edit(i),
            Action::Field(f) => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.focus = f;
                }
            }
            Action::Save => self.editor_save(),
            Action::Delete => self.editor_delete(),
            Action::Cancel => self.editor = None,
            Action::None => return false,
        }
        true
    }

    fn key(&mut self, k: Key) -> bool {
        if let Some(ed) = self.editor.as_mut() {
            match k {
                Key::Esc => self.editor = None,
                Key::Enter => self.editor_save(),
                Key::Tab | Key::Down => ed.focus = (ed.focus + 1) % 3,
                Key::BackTab | Key::Up => ed.focus = (ed.focus + 2) % 3,
                k => return ed.fields[ed.focus].key(k),
            }
            return true;
        }
        let list = self.day_events(self.selected);
        if let Some(f) = self.list_focus {
            match k {
                Key::Up => self.list_focus = Some(f.saturating_sub(1)),
                Key::Down => self.list_focus = Some((f + 1).min(list.len().saturating_sub(1))),
                Key::Enter => {
                    if let Some(&i) = list.get(f) {
                        self.open_edit(i);
                    }
                }
                Key::Tab | Key::Esc | Key::BackTab => self.list_focus = None,
                _ => return false,
            }
            return true;
        }
        match k {
            Key::Left => self.select(self.selected.add_days(-1)),
            Key::Right => self.select(self.selected.add_days(1)),
            Key::Up => self.select(self.selected.add_days(-7)),
            Key::Down => self.select(self.selected.add_days(7)),
            Key::PageUp => self.select(self.selected.add_months(-1)),
            Key::PageDown => self.select(self.selected.add_months(1)),
            Key::Home => {
                self.action(Action::Today);
            }
            Key::Enter => self.open_new(""),
            Key::Tab if !list.is_empty() => self.list_focus = Some(0),
            _ => return false,
        }
        true
    }

    // ---- drawing ----

    fn draw_header(&mut self, r: &mut dyn Renderer, rect: Rect, u: f32) {
        fill(r, rect, theme::HEADER);
        let pad = (u * 0.4) as i32;
        let bh = rect.h - 2 * pad;
        let bw = (u * 2.6) as i32;
        let prev = Rect::new(rect.x + pad, rect.y + pad, bw, bh);
        let next = Rect::new(prev.x + bw + pad, prev.y, bw, bh);
        let today_w = (self.fonts.width(self.t("Heute", "Today"), u, true) as f32 + u * 1.6) as i32;
        let today = Rect::new(rect.x + rect.w - pad - today_w, prev.y, today_w, bh);
        arrow_button(r, prev, true, theme::BUTTON, theme::BUTTON_TEXT);
        arrow_button(r, next, false, theme::BUTTON, theme::BUTTON_TEXT);
        button(r, &self.fonts, today, self.t("Heute", "Today"), u, theme::TODAY, theme::TEXT);
        self.hits.add(prev, Action::PrevMonth);
        self.hits.add(next, Action::NextMonth);
        self.hits.add(today, Action::Today);
        let title = format!("{} {}", self.lang.month_name(self.selected.month), self.selected.year);
        let tx = next.x + next.w + pad;
        let trect = Rect::new(tx, rect.y, today.x - pad - tx, rect.h);
        self.fonts.bold_centered(r, &title, u * 1.4, trect, theme::HEADER_TEXT);
    }

    fn draw_month(&mut self, r: &mut dyn Renderer, rect: Rect, u: f32) {
        let first = self.selected.first_of_month();
        let start = first.add_days(-(first.weekday() as i64));
        let head_h = (u * 1.5) as i32;
        let cw = rect.w / 7;
        let x0 = rect.x + (rect.w - cw * 7) / 2;
        for d in 0..7 {
            let c = Rect::new(x0 + d * cw, rect.y, cw, head_h);
            let color = if d >= 5 { theme::DANGER } else { theme::TEXT };
            let name = if cw as f32 > u * 5.5 { self.lang.weekday(d as u32) } else { self.lang.weekday_short(d as u32) };
            self.fonts.centered(r, name, u * 0.85, true, c, color);
        }
        let ch = (rect.h - head_h) / 6;
        let gap = (u / 8.0).max(1.0) as i32;
        for row in 0..6 {
            for col in 0..7 {
                let day = start.add_days((row * 7 + col) as i64);
                let cell = Rect::new(x0 + col * cw, rect.y + head_h + row * ch, cw, ch).inset(gap);
                self.draw_day(r, cell, day, col >= 5, u);
                self.hits.add(cell, Action::Day(day));
            }
        }
    }

    fn draw_day(&mut self, r: &mut dyn Renderer, cell: Rect, day: Date, weekend: bool, u: f32) {
        let in_month = day.month == self.selected.month;
        let is_today = day == self.today;
        let bg = if is_today {
            mix(theme::CELL, theme::TODAY, 110)
        } else if !in_month {
            theme::BG
        } else if weekend {
            theme::WEEKEND
        } else {
            theme::CELL
        };
        round(r, cell, (u / 4.0) as i32, bg);
        let num = format!("{}", day.day);
        let ns = u * 1.05;
        let pad = (u * 0.3) as i32;
        let num_color = if !in_month { theme::MUTED } else if weekend { theme::DANGER } else { theme::TEXT };
        if is_today {
            // A yellow disc behind the number.
            let d = (ns * 1.45) as i32;
            let disc = Rect::new(cell.x + pad / 2, cell.y + pad / 2, d, d);
            r.circle(disc.x + d / 2, disc.y + d / 2, -(d / 2), theme::TODAY_DARK);
            self.fonts.bold_centered(r, &num, ns, disc, Color::rgb(255, 255, 255));
        } else {
            self.fonts.bold(r, &num, ns, cell.x + pad, cell.y + pad, num_color);
        }
        // The events: lines while there is room, else dots.
        let evs = self.day_events(day);
        if !evs.is_empty() {
            let es = (u * 0.62).max(10.0);
            let top = cell.y + pad + (ns * 1.35) as i32;
            let line_h = (es * 1.25) as i32;
            let lines = ((cell.y + cell.h - pad / 2 - top) / line_h).max(0) as usize;
            let inner_w = cell.w - 2 * pad;
            if lines >= 1 && inner_w as f32 > u * 2.5 {
                let shown = if evs.len() > lines { lines.saturating_sub(1) } else { evs.len() };
                for (n, &i) in evs.iter().take(shown).enumerate() {
                    let e = &self.events[i];
                    let label = match e.time {
                        Some(t) => format!("{} {}", format_time(t), e.title),
                        None => e.title.clone(),
                    };
                    let y = top + n as i32 * line_h;
                    round(r, Rect::new(cell.x + pad / 2, y, cell.w - pad, line_h - 2), 3, mix(theme::BUTTON, theme::SELECT, 30));
                    let txt = self.fonts.ellipsis(&label, es, false, inner_w);
                    self.fonts.draw(r, &txt, es, cell.x + pad, y + (line_h - es as i32) / 2 - 1, theme::BUTTON_TEXT);
                }
                if shown < evs.len() {
                    let more = format!("+{}", evs.len() - shown);
                    let y = top + shown as i32 * line_h;
                    self.fonts.bold(r, &more, es, cell.x + pad, y, theme::BUTTON_TEXT);
                }
            } else {
                let dr = (u / 6.0).max(3.0) as i32;
                for n in 0..evs.len().min(3) as i32 {
                    r.circle(cell.x + cell.w - pad - dr - n * dr * 3, cell.y + pad + dr, -dr, theme::SELECT);
                }
            }
        }
        if day == self.selected {
            frame(r, cell, (u / 6.0).max(3.0) as i32, theme::SELECT);
        }
    }

    fn draw_day_panel(&mut self, r: &mut dyn Renderer, rect: Rect, u: f32) {
        round(r, rect, (u / 3.0) as i32, theme::CELL);
        let pad = (u * 0.6) as i32;
        let inner = rect.inset(pad);
        let mut y = inner.y;
        let d = self.selected;
        let head = format!("{}, {}", self.lang.weekday(d.weekday()), self.lang.date(d));
        let hs = self.fonts.fit(&head, u * 1.1, true, inner.w);
        self.fonts.bold(r, &head, hs, inner.x, y, theme::TEXT);
        y += (u * 1.7) as i32;
        let bh = (u * 2.0) as i32;
        let new_btn = Rect::new(inner.x, y, inner.w, bh);
        button(r, &self.fonts, new_btn, self.t("+  Neuer Termin", "+  New event"), u, theme::OK, Color::rgb(255, 255, 255));
        self.hits.add(new_btn, Action::New);
        y += bh + pad;
        let list = self.day_events(d);
        if list.is_empty() {
            self.fonts.draw(r, self.t("Keine Termine.", "No events."), u * 0.9, inner.x, y, theme::MUTED);
        }
        let row_h = (u * 2.0) as i32;
        let help_h = (u * 1.6) as i32;
        for (n, &i) in list.iter().enumerate() {
            if y + row_h > inner.y + inner.h - help_h {
                let more = format!("… +{}", list.len() - n);
                self.fonts.draw(r, &more, u * 0.8, inner.x, y, theme::MUTED);
                break;
            }
            let row = Rect::new(inner.x, y, inner.w, row_h - (u / 5.0) as i32);
            let focused = self.list_focus == Some(n);
            round(r, row, (u / 4.0) as i32, mix(theme::BUTTON, theme::CELL, 60));
            if focused {
                frame(r, row, (u / 6.0).max(3.0) as i32, theme::SELECT);
            }
            let ts = u * 0.9;
            let tw = self.fonts.width("00:00", ts, true) + pad;
            let ty = row.y + (row.h - ts as i32) / 2;
            if let Some(t) = self.events[i].time {
                self.fonts.bold(r, &format_time(t), ts, row.x + pad / 2, ty, theme::BUTTON_TEXT);
            } else {
                self.fonts.draw(r, "—", ts, row.x + pad / 2, ty, theme::MUTED);
            }
            let title = self.fonts.ellipsis(&self.events[i].title, ts, false, row.w - tw - pad);
            self.fonts.draw(r, &title, ts, row.x + pad / 2 + tw, ty, theme::TEXT);
            self.hits.add(row, Action::Edit(i));
            y += row_h;
        }
        let help = self.t(
            "Pfeile: Tag · Bild ↑↓: Monat · Enter: neu · Tab: Liste",
            "Arrows: day · Page ↑↓: month · Enter: new · Tab: list",
        );
        let hs = self.fonts.fit(help, u * 0.6, false, inner.w);
        self.fonts.draw(r, help, hs, inner.x, inner.y + inner.h - hs as i32, theme::MUTED);
    }

    fn draw_editor(&mut self, r: &mut dyn Renderer, w: i32, h: i32, u: f32) {
        // Everything below is covered: only the dialog reacts.
        fill(r, Rect::new(0, 0, w, h), theme::SHADE);
        self.hits.add(Rect::new(0, 0, w, h), Action::None);
        let Some(ed) = self.editor.as_ref() else { return };
        let dw = (u * 24.0).min(w as f32 * 0.94) as i32;
        let row = (u * 3.4) as i32;
        let dh = ((u * 2.6) as i32 + row * 3 + (u * 1.4) as i32 + (u * 2.6) as i32 + (u * 1.0) as i32).min(h);
        let d = Rect::new((w - dw) / 2, ((h - dh) / 2).max(0), dw, dh);
        round(r, d, (u / 2.0) as i32, theme::BG);
        let pad = (u * 0.8) as i32;
        let inner = d.inset(pad);
        let title = if ed.index.is_some() { self.lang.t("Termin ändern", "Change event") } else { self.lang.t("Neuer Termin", "New event") };
        self.fonts.bold(r, title, u * 1.2, inner.x, inner.y, theme::TEXT);
        let mut y = inner.y + (u * 1.9) as i32;
        let labels = [
            (self.lang.t("Was?", "What?"), self.lang.t("z. B. Oma besuchen", "e.g. visit Grandma")),
            (self.lang.t("Datum", "Date"), ""),
            (self.lang.t("Uhrzeit (kann leer bleiben)", "Time (can stay empty)"), self.lang.t("z. B. 14:30", "e.g. 14:30")),
        ];
        let ls = u * 0.75;
        let fs = u * 1.0;
        let mut field_rects = Vec::new();
        for (i, (label, hint)) in labels.iter().enumerate() {
            self.fonts.draw(r, label, ls, inner.x, y, theme::TEXT);
            let fr = Rect::new(inner.x, y + (ls * 1.3) as i32, inner.w, (u * 1.8) as i32);
            ed.fields[i].draw(r, &self.fonts, fr, fs, ed.focus == i, hint);
            field_rects.push(fr);
            y += row;
        }
        if let Some(err) = &ed.error {
            let es = self.fonts.fit(err, u * 0.75, true, inner.w);
            self.fonts.bold(r, err, es, inner.x, y - (u * 0.4) as i32, theme::DANGER);
        }
        let bh = (u * 2.0) as i32;
        let by = d.y + d.h - pad - bh;
        let gap = pad / 2;
        let n = if ed.index.is_some() { 3 } else { 2 };
        let bw = (inner.w - gap * (n - 1)) / n;
        let mut x = inner.x;
        let save = Rect::new(x, by, bw, bh);
        let is_edit = ed.index.is_some();
        button(r, &self.fonts, save, self.lang.t("Speichern", "Save"), u, theme::OK, Color::rgb(255, 255, 255));
        x += bw + gap;
        let mut del = None;
        if is_edit {
            let rr = Rect::new(x, by, bw, bh);
            button(r, &self.fonts, rr, self.lang.t("Löschen", "Delete"), u, theme::DANGER, Color::rgb(255, 255, 255));
            del = Some(rr);
            x += bw + gap;
        }
        let cancel = Rect::new(x, by, bw, bh);
        button(r, &self.fonts, cancel, self.lang.t("Abbrechen", "Cancel"), u, theme::BUTTON, theme::BUTTON_TEXT);
        for (i, fr) in field_rects.into_iter().enumerate() {
            self.hits.add(fr, Action::Field(i));
        }
        self.hits.add(save, Action::Save);
        if let Some(rr) = del {
            self.hits.add(rr, Action::Delete);
        }
        self.hits.add(cancel, Action::Cancel);
    }
}

/// The size unit: about the height of a line of normal text.
pub fn unit(w: i32, h: i32) -> f32 {
    (w as f32 / 40.0).min(h as f32 / 24.0).clamp(12.0, 44.0)
}

impl App for Calendar {
    fn draw(&mut self, r: &mut dyn Renderer) {
        let (w, h) = (r.width() as i32, r.height() as i32);
        let u = unit(w, h);
        self.hits.clear();
        r.set(theme::BG);
        let head_h = (u * 2.8) as i32;
        self.draw_header(r, Rect::new(0, 0, w, head_h), u);
        let pad = (u * 0.5) as i32;
        let body = Rect::new(pad, head_h + pad, w - 2 * pad, h - head_h - 2 * pad);
        let wide = body.w as f32 > body.h as f32 * 1.25 && body.w as f32 > u * 30.0;
        if wide {
            let panel_w = (body.w as f32 * 0.32).max(u * 14.0) as i32;
            let month = Rect::new(body.x, body.y, body.w - panel_w - pad, body.h);
            self.draw_month(r, month, u);
            self.draw_day_panel(r, Rect::new(month.x + month.w + pad, body.y, panel_w, body.h), u);
        } else {
            let mh = body.h * 58 / 100;
            let month = Rect::new(body.x, body.y, body.w, mh);
            self.draw_month(r, month, u);
            self.draw_day_panel(r, Rect::new(body.x, body.y + mh + pad, body.w, body.h - mh - pad), u);
        }
        if let Some(msg) = &self.message {
            let mr = Rect::new(0, h - (u * 1.6) as i32, w, (u * 1.6) as i32);
            fill(r, mr, theme::DANGER);
            let text = format!("{}: {msg}", self.lang.t("Fehler beim Speichern", "Could not save"));
            self.fonts.centered(r, &text, u * 0.8, true, mr, Color::rgb(255, 255, 255));
        }
        if self.editor.is_some() {
            self.draw_editor(r, w, h, u);
        }
    }

    fn input(&mut self, input: Input) -> bool {
        match input {
            Input::Click(x, y) => match self.hits.at(x, y) {
                Some(a) => self.action(a),
                None => false,
            },
            Input::Text(c) => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.fields[ed.focus].insert(c);
                    ed.error = None;
                } else if !c.is_whitespace() {
                    // Just start typing: a new event with this letter.
                    self.open_new(&c.to_string());
                } else {
                    return false;
                }
                true
            }
            Input::Key(k) => self.key(k),
            Input::Scroll(s) if self.editor.is_none() => {
                self.select(self.selected.add_months(if s > 0 { -1 } else { 1 }));
                true
            }
            Input::Scroll(_) => false,
        }
    }
}

fn main() {
    let fonts = match Fonts::load() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("calendar: {e}");
            std::process::exit(1);
        }
    };
    let app = Calendar::new(fonts);
    let title = app.t("Kalender", "Calendar").to_string();
    if let Err(e) = appkit::run(app, &title) {
        eprintln!("calendar: {e}");
        std::process::exit(1);
    }
}
