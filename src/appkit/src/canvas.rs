use std::cell::Cell;
use std::io::Write;

use orbclient::{renderer::Renderer, Color, Mode};

/// A picture in memory that one can draw on like on a window.
pub struct Canvas {
    w: u32,
    h: u32,
    data: Vec<Color>,
    mode: Cell<Mode>,
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Self {
        Canvas { w, h, data: vec![Color::rgb(0, 0, 0); (w * h) as usize], mode: Cell::new(Mode::Blend) }
    }

    /// Writes the picture as a binary PPM file (convert it with any tool).
    pub fn write_ppm(&self, path: &str) -> std::io::Result<()> {
        let mut out = Vec::with_capacity((self.w * self.h * 3) as usize + 20);
        write!(out, "P6\n{} {}\n255\n", self.w, self.h)?;
        for c in &self.data {
            out.extend_from_slice(&[c.r(), c.g(), c.b()]);
        }
        std::fs::write(path, out)
    }
}

impl Renderer for Canvas {
    fn width(&self) -> u32 {
        self.w
    }
    fn height(&self) -> u32 {
        self.h
    }
    fn data(&self) -> &[Color] {
        &self.data
    }
    fn data_mut(&mut self) -> &mut [Color] {
        &mut self.data
    }
    fn sync(&mut self) -> bool {
        true
    }
    fn update(&mut self) -> bool {
        true
    }
    fn update_rects(&mut self, _: &[(i32, i32, u32, u32)]) -> bool {
        true
    }
    fn mode(&self) -> &Cell<Mode> {
        &self.mode
    }
}
