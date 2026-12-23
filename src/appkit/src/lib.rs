//! Shared parts of the redox-rpi desktop apps (calendar, timetable, clock): a run
//! loop for an Orbital window, text with the desktop's Fira font, an input
//! field, the language from LANG, local dates and a small TOML data file.
//!
//! The apps draw everything themselves with orbclient's `Renderer`. On a
//! host other than Redox the same code draws into a `Canvas` and writes a
//! picture (`--shot`), so the layout can be checked without the Pi.

pub mod date;
pub mod field;
pub mod lang;
pub mod store;
pub mod text;

mod canvas;
mod run;

pub use canvas::Canvas;
pub use field::TextField;
pub use lang::Lang;
pub use orbclient::{Color, Renderer};
pub use run::{run, App, Input, Key};
pub use text::Fonts;

/// A rectangle on the screen, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    /// The same rectangle, `d` pixels smaller on every side.
    pub fn inset(&self, d: i32) -> Rect {
        Rect::new(self.x + d, self.y + d, (self.w - 2 * d).max(0), (self.h - 2 * d).max(0))
    }
}

/// Things one can click: the rectangles drawn in the last frame and what a
/// click there means.
pub struct Hits<A> {
    list: Vec<(Rect, A)>,
}

impl<A: Clone> Hits<A> {
    pub fn new() -> Self {
        Hits { list: Vec::new() }
    }
    pub fn clear(&mut self) {
        self.list.clear();
    }
    pub fn add(&mut self, r: Rect, a: A) {
        self.list.push((r, a));
    }
    /// The last one added wins: dialogs are drawn after what lies below.
    pub fn at(&self, x: i32, y: i32) -> Option<A> {
        self.list.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, a)| a.clone())
    }
}

impl<A: Clone> Default for Hits<A> {
    fn default() -> Self {
        Self::new()
    }
}

/// Colours shared by both apps: calm, with strong contrast for text.
pub mod theme {
    use orbclient::Color;
    pub const BG: Color = Color::rgb(0xfa, 0xf7, 0xf0);
    pub const TEXT: Color = Color::rgb(0x22, 0x22, 0x22);
    pub const MUTED: Color = Color::rgb(0x88, 0x88, 0x88);
    pub const LINE: Color = Color::rgb(0xcc, 0xc6, 0xb8);
    pub const CELL: Color = Color::rgb(0xff, 0xff, 0xff);
    pub const HEADER: Color = Color::rgb(0x2f, 0x6f, 0xb3);
    pub const HEADER_TEXT: Color = Color::rgb(0xff, 0xff, 0xff);
    pub const TODAY: Color = Color::rgb(0xff, 0xd8, 0x4d);
    pub const TODAY_DARK: Color = Color::rgb(0xd9, 0x8c, 0x00);
    pub const SELECT: Color = Color::rgb(0x2f, 0x6f, 0xb3);
    pub const BUTTON: Color = Color::rgb(0xe4, 0xec, 0xf7);
    pub const BUTTON_TEXT: Color = Color::rgb(0x1d, 0x4f, 0x86);
    pub const OK: Color = Color::rgb(0x2e, 0x8b, 0x57);
    pub const DANGER: Color = Color::rgb(0xc0, 0x39, 0x2b);
    pub const SHADE: Color = Color::rgba(0, 0, 0, 0x60);
    pub const WEEKEND: Color = Color::rgb(0xf1, 0xee, 0xe6);
}

/// Fills a rectangle (nothing when it is empty).
pub fn fill(r: &mut dyn Renderer, rect: Rect, c: Color) {
    if rect.w > 0 && rect.h > 0 {
        r.rect(rect.x, rect.y, rect.w as u32, rect.h as u32, c);
    }
}

/// A rectangle with round corners, filled.
pub fn round(r: &mut dyn Renderer, rect: Rect, radius: i32, c: Color) {
    if rect.w <= 0 || rect.h <= 0 {
        return;
    }
    let radius = radius.min(rect.w / 2).min(rect.h / 2).max(0) as u32;
    r.rounded_rect(rect.x, rect.y, rect.w as u32, rect.h as u32, radius, true, c);
}

/// A frame of `t` pixels along the inside of the rectangle.
pub fn frame(r: &mut dyn Renderer, rect: Rect, t: i32, c: Color) {
    fill(r, Rect::new(rect.x, rect.y, rect.w, t), c);
    fill(r, Rect::new(rect.x, rect.y + rect.h - t, rect.w, t), c);
    fill(r, Rect::new(rect.x, rect.y, t, rect.h), c);
    fill(r, Rect::new(rect.x + rect.w - t, rect.y, t, rect.h), c);
}

/// A button: rounded, its label in the middle. Returns its rectangle.
pub fn button(
    r: &mut dyn Renderer,
    fonts: &Fonts,
    rect: Rect,
    label: &str,
    size: f32,
    bg: Color,
    fg: Color,
) -> Rect {
    round(r, rect, rect.h / 4, bg);
    fonts.bold_centered(r, label, size, rect, fg);
    rect
}

/// Mixes two colours: `t` = 0 gives `a`, 255 gives `b`.
pub fn mix(a: Color, b: Color, t: u32) -> Color {
    let f = |x: u32, y: u32| (x * (255 - t) + y * t) / 255;
    Color::rgb(
        f(a.r() as u32, b.r() as u32) as u8,
        f(a.g() as u32, b.g() as u32) as u8,
        f(a.b() as u32, b.b() as u32) as u8,
    )
}

/// A filled triangle pointing left or right in the middle of the rectangle
/// (the font has no arrow signs).
pub fn arrow(r: &mut dyn Renderer, rect: Rect, left: bool, c: Color) {
    let h = (rect.h.min(rect.w) * 9 / 20).max(4);
    let w = h * 7 / 8;
    let x0 = rect.x + (rect.w - w) / 2;
    let y0 = rect.y + (rect.h - h) / 2;
    for dy in 0..h {
        // Width of this row: 0 at the tip ends, w in the middle.
        let half = h as f32 / 2.0;
        let t = 1.0 - ((dy as f32 + 0.5 - half).abs() / half);
        let len = (t * w as f32).round() as i32;
        let x = if left { x0 + w - len } else { x0 };
        fill(r, Rect::new(x, y0 + dy, len, 1), c);
    }
}

/// A button with an arrow instead of a label.
pub fn arrow_button(r: &mut dyn Renderer, rect: Rect, left: bool, bg: Color, fg: Color) -> Rect {
    round(r, rect, rect.h / 4, bg);
    arrow(r, rect, left, fg);
    rect
}
