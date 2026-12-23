//! Text with the desktop's own font (Fira Sans from orbdata), drawn with
//! rusttype as orbfont does it.

use orbclient::{Color, Renderer};
use rusttype::{point, Font, Scale};

use crate::Rect;

pub struct Fonts {
    regular: Font<'static>,
    bold: Font<'static>,
}

/// Where the fonts are: Orbital's orbdata package, then fonts a Linux host
/// may have (for `--shot`). APPKIT_FONT_DIR names a folder with
/// Regular.ttf and Bold.ttf.
fn candidates(style: &str) -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(dir) = std::env::var("APPKIT_FONT_DIR") {
        v.push(format!("{dir}/{style}.ttf"));
    }
    v.push(format!("/usr/share/fonts/Sans/Fira/{style}.ttf"));
    v.push(format!("/ui/fonts/Sans/Fira/{style}.ttf"));
    let dejavu = if style == "Bold" { "DejaVuSans-Bold" } else { "DejaVuSans" };
    v.push(format!("/usr/share/fonts/truetype/dejavu/{dejavu}.ttf"));
    v
}

fn load(style: &str) -> Result<Font<'static>, String> {
    for path in candidates(style) {
        if let Ok(data) = std::fs::read(&path) {
            if let Some(f) = Font::try_from_vec(data) {
                return Ok(f);
            }
        }
    }
    Err(format!("no font {style}: looked in {:?}", candidates(style)))
}

impl Fonts {
    pub fn load() -> Result<Fonts, String> {
        let regular = load("Regular")?;
        let bold = load("Bold").or_else(|_| load("SemiBold")).unwrap_or_else(|_| regular.clone());
        Ok(Fonts { regular, bold })
    }

    fn font(&self, bold: bool) -> &Font<'static> {
        if bold {
            &self.bold
        } else {
            &self.regular
        }
    }

    /// Width of the text in pixels.
    pub fn width(&self, text: &str, size: f32, bold: bool) -> i32 {
        let font = self.font(bold);
        let scale = Scale::uniform(size);
        let mut w = 0.0f32;
        let mut last = None;
        for g in font.glyphs_for(text.chars()) {
            if let Some(prev) = last {
                w += font.pair_kerning(scale, prev, g.id());
            }
            last = Some(g.id());
            w += g.scaled(scale).h_metrics().advance_width;
        }
        w.ceil() as i32
    }

    /// Draws one line; `y` is the top of the line, which is `size` high.
    /// Nothing is drawn left of `clip.x` or right of its end. Returns the width.
    pub fn draw_clipped(
        &self,
        r: &mut dyn Renderer,
        text: &str,
        size: f32,
        bold: bool,
        x: i32,
        y: i32,
        clip: Option<Rect>,
        color: Color,
    ) -> i32 {
        let font = self.font(bold);
        let scale = Scale::uniform(size);
        let vm = font.v_metrics(scale);
        // Centre the letters in the line: ascent + descent is a bit more
        // than `size` for most fonts.
        let line = vm.ascent - vm.descent;
        let base = y as f32 + (size - line) / 2.0 + vm.ascent;
        let (cx0, cx1) = match clip {
            Some(c) => (c.x, c.x + c.w),
            None => (i32::MIN, i32::MAX),
        };
        let (rw, rh) = (r.width() as i32, r.height() as i32);
        for g in font.layout(text, scale, point(x as f32, base)) {
            if let Some(bb) = g.pixel_bounding_box() {
                g.draw(|gx, gy, v| {
                    let px = bb.min.x + gx as i32;
                    let py = bb.min.y + gy as i32;
                    if v > 0.0 && px >= cx0 && px < cx1 && px >= 0 && py >= 0 && px < rw && py < rh {
                        let a = ((v.min(1.0)) * color.a() as f32) as u32;
                        r.pixel(px, py, Color { data: (a << 24) | (color.data & 0x00ff_ffff) });
                    }
                });
            }
        }
        self.width(text, size, bold)
    }

    pub fn draw(&self, r: &mut dyn Renderer, text: &str, size: f32, x: i32, y: i32, color: Color) -> i32 {
        self.draw_clipped(r, text, size, false, x, y, None, color)
    }

    pub fn bold(&self, r: &mut dyn Renderer, text: &str, size: f32, x: i32, y: i32, color: Color) -> i32 {
        self.draw_clipped(r, text, size, true, x, y, None, color)
    }

    /// The largest size up to `size` at which the text fits into `w`
    /// pixels (but not below half of `size`).
    pub fn fit(&self, text: &str, size: f32, bold: bool, w: i32) -> f32 {
        let full = self.width(text, size, bold);
        if full <= w || full == 0 {
            return size;
        }
        (size * w as f32 / full as f32).max(size / 2.0).floor()
    }

    /// The text shortened with "…" so that it fits into `w` pixels.
    pub fn ellipsis(&self, text: &str, size: f32, bold: bool, w: i32) -> String {
        if self.width(text, size, bold) <= w {
            return text.to_string();
        }
        let mut s: Vec<char> = text.chars().collect();
        while !s.is_empty() {
            s.pop();
            let t: String = s.iter().collect::<String>() + "…";
            if self.width(&t, size, bold) <= w {
                return t;
            }
        }
        String::new()
    }

    /// Bold, in the middle of the rectangle, smaller if it does not fit.
    pub fn bold_centered(&self, r: &mut dyn Renderer, text: &str, size: f32, rect: Rect, color: Color) {
        self.centered(r, text, size, true, rect, color)
    }

    pub fn centered(&self, r: &mut dyn Renderer, text: &str, size: f32, bold: bool, rect: Rect, color: Color) {
        let size = self.fit(text, size, bold, rect.w - (size / 3.0) as i32);
        let text = self.ellipsis(text, size, bold, rect.w);
        let w = self.width(&text, size, bold);
        let x = rect.x + (rect.w - w) / 2;
        let y = rect.y + (rect.h - size as i32) / 2;
        self.draw_clipped(r, &text, size, bold, x, y, Some(rect), color);
    }

    /// Breaks the text into at most `max_lines` lines of width `w`; the last
    /// one ends in "…" when text is left over.
    pub fn wrap(&self, text: &str, size: f32, bold: bool, w: i32, max_lines: usize) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let mut cur = String::new();
        for word in text.split_whitespace() {
            let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if self.width(&cand, size, bold) <= w || cur.is_empty() {
                cur = cand;
            } else {
                lines.push(std::mem::take(&mut cur));
                cur = word.to_string();
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        if lines.len() > max_lines {
            let rest = lines[max_lines - 1..].join(" ");
            lines.truncate(max_lines - 1);
            lines.push(self.ellipsis(&(rest + " …"), size, bold, w));
        }
        lines.into_iter().map(|l| self.ellipsis(&l, size, bold, w)).collect()
    }
}
