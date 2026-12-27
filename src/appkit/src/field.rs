//! A one-line text input field.

use orbclient::{Color, Renderer};

use crate::{fill, frame, round, theme, Fonts, Key, Rect};

#[derive(Clone, Debug, Default)]
pub struct TextField {
    pub text: String,
    /// Cursor position in characters.
    pub cursor: usize,
    pub max_chars: usize,
}

impl TextField {
    pub fn new(text: &str, max_chars: usize) -> Self {
        TextField { text: text.to_string(), cursor: text.chars().count(), max_chars }
    }

    fn byte(&self, i: usize) -> usize {
        self.text.char_indices().nth(i).map(|(b, _)| b).unwrap_or(self.text.len())
    }

    pub fn insert(&mut self, c: char) {
        if c.is_control() || self.text.chars().count() >= self.max_chars {
            return;
        }
        let b = self.byte(self.cursor);
        self.text.insert(b, c);
        self.cursor += 1;
    }

    /// Handles editing keys; returns false for keys it does not use.
    pub fn key(&mut self, key: Key) -> bool {
        let n = self.text.chars().count();
        match key {
            Key::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                let b = self.byte(self.cursor);
                self.text.remove(b);
            }
            Key::Delete if self.cursor < n => {
                let b = self.byte(self.cursor);
                self.text.remove(b);
            }
            Key::Left => self.cursor = self.cursor.saturating_sub(1),
            Key::Right => self.cursor = (self.cursor + 1).min(n),
            Key::Home => self.cursor = 0,
            Key::End => self.cursor = n,
            Key::Backspace | Key::Delete => {}
            _ => return false,
        }
        true
    }

    /// Draws the field; a focused field has a thick blue frame and a cursor.
    pub fn draw(&self, r: &mut dyn Renderer, fonts: &Fonts, rect: Rect, size: f32, focused: bool, hint: &str) {
        round(r, rect, rect.h / 6, theme::CELL);
        let t = (size / 10.0).max(2.0) as i32;
        if focused {
            frame(r, rect, t, theme::SELECT);
        } else {
            frame(r, rect, 1.max(t / 2), theme::LINE);
        }
        let pad = (size / 2.0) as i32;
        let inner = Rect::new(rect.x + pad, rect.y, rect.w - 2 * pad, rect.h);
        let y = rect.y + (rect.h - size as i32) / 2;
        if self.text.is_empty() && !focused {
            fonts.draw_clipped(r, hint, size, false, inner.x, y, Some(inner), theme::MUTED);
            return;
        }
        // Keep the cursor visible: shift the text left when it is too long.
        let before: String = self.text.chars().take(self.cursor).collect();
        let cur_x = fonts.width(&before, size, false);
        let shift = (cur_x - inner.w + t * 2).max(0);
        fonts.draw_clipped(r, &self.text, size, false, inner.x - shift, y, Some(inner), theme::TEXT);
        if focused {
            let cx = inner.x - shift + cur_x;
            fill(r, Rect::new(cx, y, t.max(2), size as i32), Color::rgb(0x2f, 0x6f, 0xb3));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editing() {
        let mut f = TextField::new("Ma", 10);
        f.insert('t');
        f.key(Key::Left);
        f.key(Key::Left);
        f.insert('ä');
        assert_eq!(f.text, "Mäat");
        f.key(Key::Backspace);
        f.key(Key::End);
        f.key(Key::Backspace);
        assert_eq!(f.text, "Ma");
    }
}
