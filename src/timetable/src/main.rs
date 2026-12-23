//! School timetable for the redox-rpi desktop: Monday to Friday, one row per
//! lesson with its times, cells with subject, room and a colour. Today's
//! column and the lesson that runs now are marked. German or English by
//! LANG. The data is in ~/.config/timetable/timetable.toml.

use std::path::PathBuf;

use appkit::date::{format_time, local_now, parse_time};
use appkit::store::{self, Record};
use appkit::{button, fill, frame, round, theme, App, Color, Fonts, Hits, Input, Key, Lang, Rect, Renderer, TextField};

const DAYS: usize = 5;
const MAX_LESSONS: usize = 12;

/// Colours a cell can have: name in the file, colour, German and English name.
const COLOURS: [(&str, Color, &str, &str); 10] = [
    ("red", Color::rgb(0xf6, 0xb1, 0xa8), "Rot", "Red"),
    ("orange", Color::rgb(0xf9, 0xcb, 0x9c), "Orange", "Orange"),
    ("yellow", Color::rgb(0xfb, 0xe8, 0x8f), "Gelb", "Yellow"),
    ("green", Color::rgb(0xb9, 0xe2, 0xa6), "Grün", "Green"),
    ("teal", Color::rgb(0xa6, 0xde, 0xd6), "Türkis", "Teal"),
    ("blue", Color::rgb(0xa9, 0xcc, 0xf2), "Blau", "Blue"),
    ("purple", Color::rgb(0xcf, 0xb8, 0xec), "Lila", "Purple"),
    ("pink", Color::rgb(0xf6, 0xbd, 0xdc), "Rosa", "Pink"),
    ("brown", Color::rgb(0xd9, 0xc2, 0xa5), "Braun", "Brown"),
    ("grey", Color::rgb(0xd4, 0xd4, 0xd4), "Grau", "Grey"),
];

fn colour(name: &str) -> Option<usize> {
    COLOURS.iter().position(|c| c.0 == name)
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Cell {
    subject: String,
    room: String,
    colour: Option<usize>,
}

impl Cell {
    fn is_empty(&self) -> bool {
        self.subject.is_empty() && self.room.is_empty() && self.colour.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Lesson {
    start: u32,
    end: u32,
}

#[derive(Clone, Debug, PartialEq)]
enum Action {
    Cell(usize, usize),
    Lesson(usize),
    AddLesson,
    RemoveLesson,
    Field(usize),
    Colour(Option<usize>),
    Save,
    Clear,
    Cancel,
    ConfirmRemove,
    None,
}

enum Dialog {
    /// Change the cell of a day (0 = Monday) and lesson.
    Cell { day: usize, lesson: usize, fields: [TextField; 2], colour: Option<usize>, focus: usize },
    /// Change the times of a lesson.
    Times { lesson: usize, fields: [TextField; 2], focus: usize, error: Option<String> },
    /// The last lesson has entries: remove it anyway?
    Remove,
}

struct Timetable {
    fonts: Fonts,
    lang: Lang,
    path: PathBuf,
    lessons: Vec<Lesson>,
    /// cells[lesson][day]
    cells: Vec<[Cell; DAYS]>,
    sel: (usize, usize),
    dialog: Option<Dialog>,
    hits: Hits<Action>,
    message: Option<String>,
}

/// Usual times of a German school morning, until someone changes them.
fn default_lessons() -> Vec<Lesson> {
    [(480, 525), (530, 575), (595, 640), (645, 690), (705, 750), (755, 800)]
        .iter()
        .map(|&(start, end)| Lesson { start, end })
        .collect()
}

fn load(path: &PathBuf) -> Result<(Vec<Lesson>, Vec<[Cell; DAYS]>), String> {
    let records = store::load(path)?;
    let mut lessons: Vec<Lesson> = records
        .iter()
        .filter(|r| r.section == "lesson")
        .filter_map(|r| {
            let start = r.get("start").and_then(parse_time)?;
            let end = r.get("end").and_then(parse_time).unwrap_or(start + 45);
            Some(Lesson { start, end })
        })
        .take(MAX_LESSONS)
        .collect();
    if lessons.is_empty() {
        lessons = default_lessons();
    }
    let mut cells = vec![<[Cell; DAYS]>::default(); lessons.len()];
    for r in records.iter().filter(|r| r.section == "cell") {
        let day = r.get("day").and_then(|d| d.parse::<usize>().ok()).unwrap_or(0);
        let lesson = r.get("lesson").and_then(|d| d.parse::<usize>().ok()).unwrap_or(0);
        if (1..=DAYS).contains(&day) && (1..=lessons.len()).contains(&lesson) {
            cells[lesson - 1][day - 1] = Cell {
                subject: r.get("subject").unwrap_or("").to_string(),
                room: r.get("room").unwrap_or("").to_string(),
                colour: r.get("color").and_then(colour),
            };
        }
    }
    Ok((lessons, cells))
}

impl Timetable {
    fn new(fonts: Fonts) -> Self {
        let path = store::data_path("timetable", "timetable.toml");
        let ((lessons, cells), message) = match load(&path) {
            Ok(v) => (v, None),
            Err(e) => ((default_lessons(), vec![Default::default(); 6]), Some(e)),
        };
        let (today, _) = local_now();
        let day = (today.weekday() as usize).min(DAYS - 1);
        Timetable {
            fonts,
            lang: Lang::detect(),
            path,
            lessons,
            cells,
            sel: (day, 0),
            dialog: None,
            hits: Hits::new(),
            message,
        }
    }

    fn t<'a>(&self, de: &'a str, en: &'a str) -> &'a str {
        self.lang.t(de, en)
    }

    fn save(&mut self) {
        let mut records = Vec::new();
        for l in &self.lessons {
            let mut r = Record::new("lesson");
            r.set("start", &format_time(l.start)).set("end", &format_time(l.end));
            records.push(r);
        }
        for (li, row) in self.cells.iter().enumerate() {
            for (d, c) in row.iter().enumerate() {
                if c.is_empty() {
                    continue;
                }
                let mut r = Record::new("cell");
                r.set("day", &(d + 1).to_string()).set("lesson", &(li + 1).to_string());
                r.set("subject", &c.subject).set("room", &c.room);
                if let Some(i) = c.colour {
                    r.set("color", COLOURS[i].0);
                }
                records.push(r);
            }
        }
        let text = store::write(
            "School timetable of the redox-rpi desktop (timetable).\n[[lesson]]: one per row, start and end as \"HH:MM\".\n[[cell]]: day 1 = Monday ... 5 = Friday, lesson = row number, subject, room,\ncolor = red, orange, yellow, green, teal, blue, purple, pink, brown or grey.",
            &records,
            &["day", "lesson"],
        );
        self.message = store::save(&self.path, &text).err();
    }

    /// The lesson running now, when today is a school day.
    fn now(&self) -> (Option<usize>, Option<usize>) {
        let (today, min) = local_now();
        let wd = today.weekday() as usize;
        if wd >= DAYS {
            return (None, None);
        }
        (Some(wd), self.lessons.iter().position(|l| min >= l.start && min < l.end))
    }

    fn open_cell(&mut self, day: usize, lesson: usize, first: &str) {
        let c = &self.cells[lesson][day];
        let subject = if first.is_empty() { c.subject.clone() } else { first.to_string() };
        self.sel = (day, lesson);
        self.dialog = Some(Dialog::Cell {
            day,
            lesson,
            fields: [TextField::new(&subject, 30), TextField::new(&c.room, 15)],
            colour: c.colour,
            focus: 0,
        });
    }

    fn open_times(&mut self, lesson: usize) {
        let l = self.lessons[lesson];
        self.dialog = Some(Dialog::Times {
            lesson,
            fields: [TextField::new(&format_time(l.start), 5), TextField::new(&format_time(l.end), 5)],
            focus: 0,
            error: None,
        });
    }

    fn add_lesson(&mut self) {
        if self.lessons.len() >= MAX_LESSONS {
            return;
        }
        let last = self.lessons.last().copied().unwrap_or(Lesson { start: 420, end: 465 });
        let start = (last.end + 5).min(23 * 60);
        self.lessons.push(Lesson { start, end: (start + 45).min(24 * 60 - 1) });
        self.cells.push(Default::default());
        self.save();
    }

    fn remove_lesson(&mut self, confirmed: bool) {
        if self.lessons.len() <= 1 {
            return;
        }
        let last = self.cells.last().map(|row| row.iter().any(|c| !c.is_empty())).unwrap_or(false);
        if last && !confirmed {
            self.dialog = Some(Dialog::Remove);
            return;
        }
        self.lessons.pop();
        self.cells.pop();
        self.sel.1 = self.sel.1.min(self.lessons.len() - 1);
        self.dialog = None;
        self.save();
    }

    fn dialog_save(&mut self) {
        let lang = self.lang;
        match self.dialog.as_mut() {
            Some(Dialog::Cell { day, lesson, fields, colour, .. }) => {
                self.cells[*lesson][*day] = Cell {
                    subject: fields[0].text.trim().to_string(),
                    room: fields[1].text.trim().to_string(),
                    colour: *colour,
                };
            }
            Some(Dialog::Times { lesson, fields, focus, error }) => {
                let (Some(start), Some(end)) = (parse_time(&fields[0].text), parse_time(&fields[1].text)) else {
                    *error = Some(lang.t("Bitte Uhrzeiten wie 08:00 schreiben.", "Please write times like 08:00.").into());
                    *focus = if parse_time(&fields[0].text).is_none() { 0 } else { 1 };
                    return;
                };
                if end <= start {
                    *error = Some(lang.t("Das Ende muss nach dem Beginn sein.", "The end must be after the start.").into());
                    *focus = 1;
                    return;
                }
                self.lessons[*lesson] = Lesson { start, end };
            }
            Some(Dialog::Remove) => return self.remove_lesson(true),
            None => return,
        }
        self.dialog = None;
        self.save();
    }

    fn action(&mut self, a: Action) -> bool {
        match a {
            Action::Cell(d, l) => self.open_cell(d, l, ""),
            Action::Lesson(l) => self.open_times(l),
            Action::AddLesson => self.add_lesson(),
            Action::RemoveLesson => self.remove_lesson(false),
            Action::Field(f) => match self.dialog.as_mut() {
                Some(Dialog::Cell { focus, .. }) | Some(Dialog::Times { focus, .. }) => *focus = f,
                _ => {}
            },
            Action::Colour(c) => {
                if let Some(Dialog::Cell { colour, focus, .. }) = self.dialog.as_mut() {
                    *colour = c;
                    *focus = 2;
                }
            }
            Action::Save | Action::ConfirmRemove => self.dialog_save(),
            Action::Clear => {
                if let Some(Dialog::Cell { day, lesson, .. }) = self.dialog {
                    self.cells[lesson][day] = Cell::default();
                    self.dialog = None;
                    self.save();
                }
            }
            Action::Cancel => self.dialog = None,
            Action::None => return false,
        }
        true
    }

    fn key(&mut self, k: Key) -> bool {
        match self.dialog.as_mut() {
            Some(Dialog::Cell { fields, colour, focus, .. }) => match k {
                Key::Esc => self.dialog = None,
                Key::Enter => self.dialog_save(),
                Key::Tab | Key::Down => *focus = (*focus + 1) % 3,
                Key::BackTab | Key::Up => *focus = (*focus + 2) % 3,
                // On the colour row: left and right pick a colour.
                Key::Left | Key::Right if *focus == 2 => {
                    let n = COLOURS.len() as i32 + 1; // and "none"
                    let cur = colour.map(|c| c as i32 + 1).unwrap_or(0);
                    let next = (cur + if k == Key::Left { n - 1 } else { 1 }) % n;
                    *colour = if next == 0 { None } else { Some(next as usize - 1) };
                }
                k if *focus < 2 => return fields[*focus].key(k),
                _ => return false,
            },
            Some(Dialog::Times { fields, focus, .. }) => match k {
                Key::Esc => self.dialog = None,
                Key::Enter => self.dialog_save(),
                Key::Tab | Key::Down | Key::BackTab | Key::Up => *focus = 1 - *focus,
                k => return fields[*focus].key(k),
            },
            Some(Dialog::Remove) => match k {
                Key::Enter => self.remove_lesson(true),
                Key::Esc => self.dialog = None,
                _ => return false,
            },
            None => {
                let (d, l) = self.sel;
                let n = self.lessons.len();
                match k {
                    Key::Left => self.sel.0 = d.saturating_sub(1),
                    Key::Right => self.sel.0 = (d + 1).min(DAYS - 1),
                    Key::Up => self.sel.1 = l.saturating_sub(1),
                    Key::Down => self.sel.1 = (l + 1).min(n - 1),
                    Key::Home => self.sel.0 = 0,
                    Key::End => self.sel.0 = DAYS - 1,
                    Key::Enter => self.open_cell(d, l, ""),
                    _ => return false,
                }
            }
        }
        true
    }

    // ---- drawing ----

    fn draw_header(&mut self, r: &mut dyn Renderer, rect: Rect, u: f32) {
        fill(r, rect, theme::HEADER);
        let pad = (u * 0.4) as i32;
        let bh = rect.h - 2 * pad;
        let plus = self.t("+ Stunde", "+ Lesson");
        let minus = self.t("− Stunde", "− Lesson");
        let bw = (self.fonts.width(plus, u * 0.9, true).max(self.fonts.width(minus, u * 0.9, true)) as f32 + u * 1.4) as i32;
        let minus_r = Rect::new(rect.x + rect.w - pad - bw, rect.y + pad, bw, bh);
        let plus_r = Rect::new(minus_r.x - pad - bw, minus_r.y, bw, bh);
        let can_add = self.lessons.len() < MAX_LESSONS;
        let can_remove = self.lessons.len() > 1;
        let fg = |on: bool| if on { theme::BUTTON_TEXT } else { theme::MUTED };
        button(r, &self.fonts, plus_r, plus, u * 0.9, theme::BUTTON, fg(can_add));
        button(r, &self.fonts, minus_r, minus, u * 0.9, theme::BUTTON, fg(can_remove));
        if can_add {
            self.hits.add(plus_r, Action::AddLesson);
        }
        if can_remove {
            self.hits.add(minus_r, Action::RemoveLesson);
        }
        let title = self.t("Stundenplan", "Timetable");
        let tr = Rect::new(rect.x + pad * 2, rect.y, plus_r.x - pad * 3 - rect.x, rect.h);
        let ts = self.fonts.fit(title, u * 1.4, true, tr.w);
        self.fonts.bold(r, title, ts, tr.x, tr.y + (tr.h - ts as i32) / 2, theme::HEADER_TEXT);
    }

    fn draw_grid(&mut self, r: &mut dyn Renderer, rect: Rect, u: f32) {
        let (now_day, now_lesson) = self.now();
        let time_w = (u * 5.2).min(rect.w as f32 * 0.22) as i32;
        let head_h = (u * 1.9) as i32;
        let n = self.lessons.len() as i32;
        let gap = (u / 6.0).max(2.0) as i32;
        let col_w = (rect.w - time_w) / DAYS as i32;
        let help_h = (u * 1.3) as i32;
        let row_h = ((rect.h - head_h - help_h) / n).min((u * 6.0) as i32);
        let x0 = rect.x + time_w;
        let y0 = rect.y + head_h;
        // Today's column: a yellow band behind its header and cells.
        if let Some(d) = now_day {
            let band = Rect::new(x0 + d as i32 * col_w, rect.y, col_w, head_h + row_h * n);
            round(r, band, (u / 3.0) as i32, theme::TODAY);
        }
        for d in 0..DAYS {
            let hr = Rect::new(x0 + d as i32 * col_w, rect.y, col_w, head_h);
            let name = if col_w as f32 > u * 6.0 { self.lang.weekday(d as u32) } else { self.lang.weekday_short(d as u32) };
            let color = theme::TEXT;
            self.fonts.centered(r, name, u * 1.0, true, hr, color);
        }
        for (li, lesson) in self.lessons.clone().iter().enumerate() {
            let y = y0 + li as i32 * row_h;
            // Number and times of the lesson; a click changes the times.
            let tr = Rect::new(rect.x, y, time_w - gap, row_h).inset(gap);
            let is_now = now_lesson == Some(li);
            round(r, tr, (u / 4.0) as i32, if is_now { theme::TODAY_DARK } else { theme::BUTTON });
            let fg = if is_now { Color::rgb(255, 255, 255) } else { theme::BUTTON_TEXT };
            let num = format!("{}.", li + 1);
            let times = format!("{}–{}", format_time(lesson.start), format_time(lesson.end));
            let big = (u * 1.1).min(tr.h as f32 * 0.45);
            let small = self.fonts.fit(&times, (u * 0.7).min(tr.h as f32 * 0.3), false, tr.w - gap * 2);
            let both = big + small * 1.2;
            let ty = tr.y + ((tr.h as f32 - both) / 2.0) as i32;
            self.fonts.centered(r, &num, big, true, Rect::new(tr.x, ty, tr.w, big as i32), fg);
            self.fonts.centered(r, &times, small, false, Rect::new(tr.x, ty + (big * 1.15) as i32, tr.w, small as i32), fg);
            self.hits.add(tr, Action::Lesson(li));
            for d in 0..DAYS {
                let cr = Rect::new(x0 + d as i32 * col_w, y, col_w, row_h).inset(gap);
                self.draw_cell(r, cr, li, d, u, now_day == Some(d) && is_now);
                self.hits.add(cr, Action::Cell(d, li));
            }
        }
        let help = self.t(
            "Klick auf ein Feld oder Pfeile + Enter: ändern · Klick auf die Zeit: Uhrzeit ändern",
            "Click a cell or arrows + Enter: change · click a time: change the times",
        );
        let hy = y0 + n * row_h + gap;
        let hs = self.fonts.fit(help, u * 0.65, false, rect.w);
        self.fonts.draw(r, help, hs, rect.x, hy + gap, theme::MUTED);
    }

    fn draw_cell(&mut self, r: &mut dyn Renderer, cr: Rect, li: usize, d: usize, u: f32, now: bool) {
        let c = &self.cells[li][d];
        let bg = c.colour.map(|i| COLOURS[i].1).unwrap_or(theme::CELL);
        round(r, cr, (u / 4.0) as i32, bg);
        let pad = (u * 0.3) as i32;
        let inner = cr.inset(pad);
        if !c.subject.is_empty() {
            let has_room = !c.room.is_empty() && inner.h as f32 > u * 1.4;
            let big = (u * 1.15).min(inner.h as f32 * if has_room { 0.5 } else { 0.7 });
            let one = self.fonts.fit(&c.subject, big, true, inner.w);
            // A long subject: two lines when that makes it bigger.
            let two_size = (big * 0.8).min(inner.h as f32 * if has_room { 0.32 } else { 0.42 });
            let two = self.fonts.wrap(&c.subject, two_size, true, inner.w, 2);
            let (lines, size) = if one < two_size * 0.85 && two.len() == 2 {
                (two, two_size)
            } else {
                (vec![c.subject.clone()], one)
            };
            let small = (u * 0.75).min(inner.h as f32 * 0.3);
            let line_h = size * 1.1;
            let total = line_h * lines.len() as f32 + if has_room { small * 1.15 } else { 0.0 };
            let mut y = inner.y as f32 + (inner.h as f32 - total) / 2.0;
            for l in &lines {
                self.fonts.centered(r, l, size, true, Rect::new(inner.x, y as i32, inner.w, size as i32), theme::TEXT);
                y += line_h;
            }
            if has_room {
                let ry = y as i32 + (small * 0.1) as i32;
                self.fonts.centered(r, &c.room, small, false, Rect::new(inner.x, ry, inner.w, small as i32), Color::rgb(0x44, 0x44, 0x44));
            }
        } else if !c.room.is_empty() {
            self.fonts.centered(r, &c.room, u * 0.75, false, inner, Color::rgb(0x44, 0x44, 0x44));
        }
        if now {
            frame(r, cr, (u / 5.0).max(3.0) as i32, theme::TODAY_DARK);
        }
        if self.sel == (d, li) && self.dialog.is_none() {
            frame(r, cr, (u / 6.0).max(3.0) as i32, theme::SELECT);
        }
    }

    fn dialog_frame(&mut self, r: &mut dyn Renderer, w: i32, h: i32, u: f32, dw: f32, dh: i32) -> Rect {
        fill(r, Rect::new(0, 0, w, h), theme::SHADE);
        self.hits.add(Rect::new(0, 0, w, h), Action::None);
        let dw = (u * dw).min(w as f32 * 0.94) as i32;
        let dh = dh.min(h);
        let d = Rect::new((w - dw) / 2, ((h - dh) / 2).max(0), dw, dh);
        round(r, d, (u / 2.0) as i32, theme::BG);
        d
    }

    /// The buttons at the bottom of a dialog, equally wide.
    fn dialog_buttons(&mut self, r: &mut dyn Renderer, d: Rect, u: f32, buttons: &[(&str, Color, Color, Action)]) {
        let pad = (u * 0.8) as i32;
        let inner = d.inset(pad);
        let bh = (u * 2.0) as i32;
        let gap = pad / 2;
        let n = buttons.len() as i32;
        let bw = (inner.w - gap * (n - 1)) / n;
        for (i, (label, bg, fg, a)) in buttons.iter().enumerate() {
            let br = Rect::new(inner.x + i as i32 * (bw + gap), d.y + d.h - pad - bh, bw, bh);
            button(r, &self.fonts, br, label, u, *bg, *fg);
            self.hits.add(br, a.clone());
        }
    }

    fn draw_dialog(&mut self, r: &mut dyn Renderer, w: i32, h: i32, u: f32) {
        let white = Color::rgb(255, 255, 255);
        let lang = self.lang;
        let pad = (u * 0.8) as i32;
        let ls = u * 0.75;
        let fs = u * 1.0;
        let field_h = (u * 1.8) as i32;
        let row = (u * 3.4) as i32;
        match self.dialog.take() {
            Some(Dialog::Cell { day, lesson, fields, colour, focus }) => {
                let dh = (u * 2.2) as i32 + row * 2 + (u * 4.4) as i32 + (u * 2.0) as i32 + pad * 3;
                let d = self.dialog_frame(r, w, h, u, 26.0, dh);
                let inner = d.inset(pad);
                let title = format!("{}, {}", lang.weekday(day as u32), lesson_name(lang, lesson));
                let ts = self.fonts.fit(&title, u * 1.2, true, inner.w);
                self.fonts.bold(r, &title, ts, inner.x, inner.y, theme::TEXT);
                let mut y = inner.y + (u * 2.0) as i32;
                let labels = [
                    (lang.t("Fach", "Subject"), lang.t("z. B. Mathe", "e.g. Maths")),
                    (lang.t("Raum (kann leer bleiben)", "Room (can stay empty)"), lang.t("z. B. 12", "e.g. 12")),
                ];
                for (i, (label, hint)) in labels.iter().enumerate() {
                    self.fonts.draw(r, label, ls, inner.x, y, theme::TEXT);
                    let fr = Rect::new(inner.x, y + (ls * 1.3) as i32, inner.w, field_h);
                    fields[i].draw(r, &self.fonts, fr, fs, focus == i, hint);
                    self.hits.add(fr, Action::Field(i));
                    y += row;
                }
                // The colours: "none" and ten swatches.
                let name = colour.map(|i| lang.t(COLOURS[i].2, COLOURS[i].3)).unwrap_or(lang.t("keine", "none"));
                let label = format!("{}: {}", lang.t("Farbe", "Colour"), name);
                self.fonts.draw(r, &label, ls, inner.x, y, if focus == 2 { theme::SELECT } else { theme::TEXT });
                let n = COLOURS.len() as i32 + 1;
                let sw = (inner.w / n).min((u * 2.4) as i32);
                let sy = y + (ls * 1.4) as i32;
                for i in 0..n {
                    let sr = Rect::new(inner.x + i * sw, sy, sw, sw.min((u * 2.2) as i32)).inset((u / 8.0).max(2.0) as i32);
                    let which = if i == 0 { None } else { Some(i as usize - 1) };
                    if let Some(c) = which {
                        round(r, sr, sr.h / 4, COLOURS[c].1);
                    } else {
                        round(r, sr, sr.h / 4, theme::CELL);
                        frame(r, sr, 1, theme::LINE);
                        // A cross for "no colour".
                        let m = sr.w / 4;
                        for o in -1..=1 {
                            r.line(sr.x + m + o, sr.y + m, sr.x + sr.w - m + o, sr.y + sr.h - m, theme::MUTED);
                            r.line(sr.x + sr.w - m + o, sr.y + m, sr.x + m + o, sr.y + sr.h - m, theme::MUTED);
                        }
                    }
                    if which == colour {
                        let t = (u / 6.0).max(3.0) as i32;
                        frame(r, sr.inset(-t), t, if focus == 2 { theme::SELECT } else { theme::TEXT });
                    }
                    self.hits.add(sr, Action::Colour(which));
                }
                self.dialog = Some(Dialog::Cell { day, lesson, fields, colour, focus });
                self.dialog_buttons(
                    r,
                    d,
                    u,
                    &[
                        (lang.t("Speichern", "Save"), theme::OK, white, Action::Save),
                        (lang.t("Leeren", "Clear"), theme::DANGER, white, Action::Clear),
                        (lang.t("Abbrechen", "Cancel"), theme::BUTTON, theme::BUTTON_TEXT, Action::Cancel),
                    ],
                );
            }
            Some(Dialog::Times { lesson, fields, focus, error }) => {
                let dh = (u * 2.2) as i32 + row * 2 + (u * 1.2) as i32 + (u * 2.0) as i32 + pad * 3;
                let d = self.dialog_frame(r, w, h, u, 20.0, dh);
                let inner = d.inset(pad);
                let title = lesson_name(lang, lesson);
                self.fonts.bold(r, &title, u * 1.2, inner.x, inner.y, theme::TEXT);
                let mut y = inner.y + (u * 2.0) as i32;
                for (i, label) in [lang.t("Beginn", "Start"), lang.t("Ende", "End")].iter().enumerate() {
                    self.fonts.draw(r, label, ls, inner.x, y, theme::TEXT);
                    let fr = Rect::new(inner.x, y + (ls * 1.3) as i32, inner.w, field_h);
                    fields[i].draw(r, &self.fonts, fr, fs, focus == i, "08:00");
                    self.hits.add(fr, Action::Field(i));
                    y += row;
                }
                if let Some(e) = &error {
                    let es = self.fonts.fit(e, ls, true, inner.w);
                    self.fonts.bold(r, e, es, inner.x, y - (u * 0.3) as i32, theme::DANGER);
                }
                self.dialog = Some(Dialog::Times { lesson, fields, focus, error });
                self.dialog_buttons(
                    r,
                    d,
                    u,
                    &[
                        (lang.t("Speichern", "Save"), theme::OK, white, Action::Save),
                        (lang.t("Abbrechen", "Cancel"), theme::BUTTON, theme::BUTTON_TEXT, Action::Cancel),
                    ],
                );
            }
            Some(Dialog::Remove) => {
                let dh = (u * 6.5) as i32 + pad * 2;
                let d = self.dialog_frame(r, w, h, u, 24.0, dh);
                let inner = d.inset(pad);
                let n = self.lessons.len();
                let q = match lang {
                    Lang::De => format!("Die {n}. Stunde hat Einträge. Trotzdem löschen?"),
                    Lang::En => format!("Lesson {n} has entries. Remove it anyway?"),
                };
                let lines = self.fonts.wrap(&q, u, true, inner.w, 2);
                for (i, l) in lines.iter().enumerate() {
                    self.fonts.bold(r, l, u, inner.x, inner.y + i as i32 * (u * 1.3) as i32, theme::TEXT);
                }
                self.dialog = Some(Dialog::Remove);
                self.dialog_buttons(
                    r,
                    d,
                    u,
                    &[
                        (lang.t("Löschen", "Remove"), theme::DANGER, white, Action::ConfirmRemove),
                        (lang.t("Abbrechen", "Cancel"), theme::BUTTON, theme::BUTTON_TEXT, Action::Cancel),
                    ],
                );
            }
            None => {}
        }
    }
}

/// "2. Stunde" or "Lesson 2" (`lesson` counts from 0).
fn lesson_name(lang: Lang, lesson: usize) -> String {
    match lang {
        Lang::De => format!("{}. Stunde", lesson + 1),
        Lang::En => format!("Lesson {}", lesson + 1),
    }
}

/// The size unit: about the height of a line of normal text.
fn unit(w: i32, h: i32) -> f32 {
    (w as f32 / 40.0).min(h as f32 / 24.0).clamp(12.0, 44.0)
}

impl App for Timetable {
    fn draw(&mut self, r: &mut dyn Renderer) {
        let (w, h) = (r.width() as i32, r.height() as i32);
        let u = unit(w, h);
        self.hits.clear();
        r.set(theme::BG);
        let head_h = (u * 2.8) as i32;
        self.draw_header(r, Rect::new(0, 0, w, head_h), u);
        let pad = (u * 0.5) as i32;
        self.draw_grid(r, Rect::new(pad, head_h + pad, w - 2 * pad, h - head_h - 2 * pad), u);
        if let Some(msg) = &self.message {
            let mr = Rect::new(0, h - (u * 1.6) as i32, w, (u * 1.6) as i32);
            fill(r, mr, theme::DANGER);
            let text = format!("{}: {msg}", self.lang.t("Fehler beim Speichern", "Could not save"));
            self.fonts.centered(r, &text, u * 0.8, true, mr, Color::rgb(255, 255, 255));
        }
        if self.dialog.is_some() {
            self.draw_dialog(r, w, h, u);
        }
    }

    fn input(&mut self, input: Input) -> bool {
        match input {
            Input::Click(x, y) => match self.hits.at(x, y) {
                Some(a) => self.action(a),
                None => false,
            },
            Input::Text(c) => {
                match self.dialog.as_mut() {
                    Some(Dialog::Cell { fields, focus, .. }) if *focus < 2 => fields[*focus].insert(c),
                    Some(Dialog::Times { fields, focus, error, .. }) => {
                        fields[*focus].insert(c);
                        *error = None;
                    }
                    Some(_) => return false,
                    None if !c.is_whitespace() => {
                        // Just start typing: the selected cell gets a new subject.
                        let (d, l) = self.sel;
                        self.open_cell(d, l, &c.to_string());
                    }
                    None => return false,
                }
                true
            }
            Input::Key(k) => self.key(k),
            Input::Scroll(_) => false,
        }
    }
}

fn main() {
    let fonts = match Fonts::load() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("timetable: {e}");
            std::process::exit(1);
        }
    };
    let app = Timetable::new(fonts);
    let title = app.t("Stundenplan", "Timetable").to_string();
    if let Err(e) = appkit::run(app, &title) {
        eprintln!("timetable: {e}");
        std::process::exit(1);
    }
}
