//! webview: an embedded web view for Redox apps (redox-rpi/redox-rpi#1229).
//!
//! Blitz lays out and paints HTML and CSS (Servo's CSS engine Stylo, Taffy
//! for layout, Parley for text), and vello_cpu draws it into a pixel buffer
//! on the CPU. No JavaScript, no GPU, no network: pages come from strings
//! or local files. The app changes the page from Rust through the DOM
//! (see [`WebView::document_mut`]).
//!
//! With the `orbital` feature, [`orbital::run`] shows a view in an Orbital
//! window and passes the mouse, the wheel and the keyboard to it.
//!
//! With the `script` feature, [`WebView::with_scripts`] also runs the page's
//! `<script>` tags with Boa, a JavaScript interpreter written in Rust
//! (Blitz's experimental blitz-vibey-script).

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyrender::{AntiAliasing, PaintScene as _, render_to_buffer};
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{BaseDocument, DocGuardMut, Document, DocumentConfig, util::Color};
use blitz_html::HtmlDocument;
use blitz_traits::events::{
    BlitzPointerEvent, BlitzPointerId, BlitzWheelDelta, BlitzWheelEvent, MouseEventButton,
    MouseEventButtons, PointerCoords, UiEvent, UiEventData,
};
use blitz_traits::shell::{ColorScheme, Viewport};
use blitz_traits::time::Timestamp;
use parley::FontContext;
use parley::fontique::{Blob, GenericFamily};
use peniko::Fill;
use peniko::kurbo::Rect;

#[cfg(feature = "orbital")]
pub mod orbital;

pub use blitz_dom;
pub use blitz_traits;

/// Where Redox keeps its fonts. Orbital's own fonts (Fira) are under ui/.
pub const FONT_DIRS: &[&str] = &["/usr/share/ui/fonts", "/usr/share/fonts", "/ui/fonts"];

/// Font families to use for the CSS generic names, best first.
const SANS: &[&str] = &["Fira Sans", "DejaVu Sans", "Noto Sans", "FreeSans"];
const SERIF: &[&str] = &["DejaVu Serif", "Noto Serif", "FreeSerif", "Fira Sans"];
const MONO: &[&str] = &["Fira Mono", "Fira Code", "DejaVu Sans Mono", "Hack", "FreeMono"];

/// Load every .ttf and .otf below `dirs` into a font context and map the CSS
/// generic families (sans-serif, serif, monospace, system-ui) onto them.
/// Redox has no font service that Parley knows, so the fonts are read here.
pub fn load_fonts(dirs: &[&Path]) -> FontContext {
    let mut ctx = FontContext::default();
    let mut files = Vec::new();
    for dir in dirs {
        collect_font_files(dir, &mut files, 0);
    }
    files.sort();
    let mut first = None;
    for file in &files {
        if let Ok(bytes) = std::fs::read(file) {
            let added = ctx.collection.register_fonts(Blob::new(Arc::new(bytes)), None);
            if first.is_none() {
                first = added.first().map(|(id, _)| *id);
            }
        }
    }
    let mut pick = |names: &[&str]| -> Vec<_> {
        let found: Vec<_> = names.iter().filter_map(|n| ctx.collection.family_id(n)).collect();
        if found.is_empty() { first.into_iter().collect() } else { found }
    };
    let sans = pick(SANS);
    let serif = pick(SERIF);
    let mono = pick(MONO);
    for generic in [GenericFamily::SansSerif, GenericFamily::SystemUi, GenericFamily::UiSansSerif] {
        ctx.collection.set_generic_families(generic, sans.iter().copied());
    }
    ctx.collection.set_generic_families(GenericFamily::Serif, serif.iter().copied());
    ctx.collection.set_generic_families(GenericFamily::Monospace, mono.iter().copied());
    ctx
}

fn collect_font_files(dir: &Path, out: &mut Vec<std::path::PathBuf>, depth: u32) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_font_files(&path, out, depth + 1);
        } else if matches!(
            path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
            Some("ttf" | "otf")
        ) {
            out.push(path);
        }
    }
}

/// One web page, laid out for a viewport of `width` x `height` pixels.
pub struct WebView {
    doc: Box<dyn Document>,
    width: u32,
    height: u32,
    scale: f32,
    start: Instant,
    buttons: MouseEventButtons,
    mouse: (f32, f32),
}

impl WebView {
    /// Parse `html`. Relative links (images, style sheets) are resolved
    /// against `base_url`, for example `file:///usr/share/app/`.
    /// Scripts in the page are not run.
    pub fn new(html: &str, base_url: Option<&str>, fonts: FontContext, width: u32, height: u32, scale: f32) -> Self {
        let config = Self::config(base_url, fonts, width, height, scale);
        let doc = HtmlDocument::from_markup(html, config);
        Self::with_document(Box::new(doc), width, height, scale)
    }

    /// Like [`Self::new`], but runs the page's scripts with Boa (no JIT).
    /// Messages from `console.log` and script errors go to stderr.
    #[cfg(feature = "script")]
    pub fn with_scripts(html: &str, base_url: Option<&str>, fonts: FontContext, width: u32, height: u32, scale: f32) -> Self {
        let config = Self::config(base_url, fonts, width, height, scale);
        let mut doc = blitz_vibey_script::ScriptDocument::from_html(html, config);
        doc.execute_scripts();
        for m in doc.take_messages() {
            eprintln!("js: {m}");
        }
        for e in doc.take_js_errors() {
            eprintln!("js error: {e}");
        }
        Self::with_document(Box::new(doc), width, height, scale)
    }

    fn config(base_url: Option<&str>, fonts: FontContext, width: u32, height: u32, scale: f32) -> DocumentConfig {
        DocumentConfig {
            base_url: base_url.map(str::to_owned),
            viewport: Some(Viewport::new(width, height, scale, ColorScheme::Light)),
            font_ctx: Some(fonts),
            ..Default::default()
        }
    }

    /// Wrap any Blitz document.
    pub fn with_document(doc: Box<dyn Document>, width: u32, height: u32, scale: f32) -> Self {
        let mut view = Self {
            doc,
            width,
            height,
            scale,
            start: Instant::now(),
            buttons: MouseEventButtons::None,
            mouse: (0.0, 0.0),
        };
        view.update();
        view
    }

    /// Load a local HTML file; its folder becomes the base for relative links.
    pub fn from_file(path: &Path, fonts: FontContext, width: u32, height: u32, scale: f32) -> std::io::Result<Self> {
        let html = std::fs::read_to_string(path)?;
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let base = format!("file://{}", abs.display());
        Ok(Self::new(&html, Some(&base), fonts, width, height, scale))
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The DOM, to read or change the page from Rust.
    pub fn document_mut(&mut self) -> DocGuardMut<'_> {
        self.doc.inner_mut()
    }

    fn now(&self) -> Timestamp {
        Timestamp::from_duration(self.start.elapsed())
    }

    /// Bring style and layout up to date (call before [`Self::render`]).
    pub fn update(&mut self) {
        let now = self.now();
        self.doc.poll(None);
        self.doc.resolve_and_settle(now, None);
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.width = width.max(1);
        self.height = height.max(1);
        let vp = Viewport::new(self.width, self.height, self.scale, ColorScheme::Light);
        self.doc.inner_mut().set_viewport(vp);
    }

    /// Scroll the page by a number of pixels (positive y: down).
    pub fn scroll_by(&mut self, dx: f64, dy: f64) {
        let event = BlitzWheelEvent {
            delta: BlitzWheelDelta::Pixels(dx, dy),
            phase: Default::default(),
            source: Default::default(),
            coords: self.coords(),
            buttons: self.buttons,
            mods: Default::default(),
            element: Default::default(),
        };
        self.ui_event(UiEventData::Wheel(event));
    }

    fn coords(&self) -> PointerCoords {
        let (x, y) = (self.mouse.0 / self.scale, self.mouse.1 / self.scale);
        PointerCoords { page_x: x, page_y: y, screen_x: x, screen_y: y, client_x: x, client_y: y }
    }

    fn pointer(&self, button: MouseEventButton) -> BlitzPointerEvent {
        BlitzPointerEvent {
            id: BlitzPointerId::MOUSE,
            is_primary: true,
            coords: self.coords(),
            button,
            buttons: self.buttons,
            mods: Default::default(),
            details: Default::default(),
            element: Default::default(),
            active_pointers: Default::default(),
        }
    }

    /// The mouse moved to (x, y), in window pixels.
    pub fn mouse_move(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        let e = self.pointer(MouseEventButton::Main);
        self.ui_event(UiEventData::PointerMove(e));
    }

    /// The left mouse button went down (`true`) or up (`false`).
    pub fn mouse_button(&mut self, down: bool) {
        if down {
            self.buttons |= MouseEventButtons::Primary;
            let e = self.pointer(MouseEventButton::Main);
            self.ui_event(UiEventData::PointerDown(e));
        } else {
            self.buttons.remove(MouseEventButtons::Primary);
            let e = self.pointer(MouseEventButton::Main);
            self.ui_event(UiEventData::PointerUp(e));
        }
    }

    /// Pass any other event (keys, text) straight to the document.
    pub fn ui_event(&mut self, data: UiEventData) {
        let now = self.now();
        self.doc.handle_ui_event(UiEvent::new(data, now));
    }

    /// Lay out and paint the page into an RGBA8 buffer of
    /// `width * height * 4` bytes (premultiplied alpha), white background.
    pub fn render(&mut self) -> Vec<u8> {
        self.update();
        let (w, h) = (self.width, self.height);
        let mut guard = self.doc.inner_mut();
        let doc: &mut BaseDocument = &mut guard;
        render_to_buffer::<VelloCpuImageRenderer, _>(
            |scene| {
                scene.fill(
                    Fill::NonZero,
                    Default::default(),
                    Color::WHITE,
                    Default::default(),
                    &Rect::new(0.0, 0.0, w as f64, h as f64),
                    AntiAliasing::Enabled,
                );
                paint_scene(scene, doc, w, h);
            },
            w,
            h,
        )
    }

    /// Time since the view was made (for frame timing).
    pub fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }
}

fn paint_scene(scene: &mut impl anyrender::PaintScene, doc: &mut BaseDocument, w: u32, h: u32) {
    blitz_paint::paint_scene(scene, doc, 1.0, w, h, 0, 0);
}
