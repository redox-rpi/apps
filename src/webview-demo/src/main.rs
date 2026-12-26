//! webview-demo: shows a local HTML page with the webview library.
//!
//!   webview-demo [page.html]
//!   webview-demo --js          (feature `script`)
//!
//! Without an argument it shows its built-in page. --js shows a built-in
//! page whose script runs with Boa. On Redox it opens an
//! Orbital window; built without the `orbital` feature (on Linux) it
//! renders one frame to webview-demo.png and prints the timings.

use std::path::Path;
use std::time::Instant;

use webview::{WebView, load_fonts};

const PAGE: &str = include_str!("page.html");
#[cfg(feature = "script")]
const SCRIPT_PAGE: &str = include_str!("script.html");
const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

fn main() {
    let t0 = Instant::now();
    let font_dirs: Vec<String> = match std::env::var("WEBVIEW_FONTS") {
        Ok(dirs) => dirs.split(':').map(str::to_owned).collect(),
        Err(_) => webview::FONT_DIRS.iter().map(|s| s.to_string()).collect(),
    };
    let dirs: Vec<&Path> = font_dirs.iter().map(Path::new).collect();
    let fonts = load_fonts(&dirs);
    eprintln!("webview-demo: fonts loaded in {:?}", t0.elapsed());

    let t1 = Instant::now();
    let view = match std::env::args().nth(1) {
        #[cfg(feature = "script")]
        Some(arg) if arg == "--js" => WebView::with_scripts(SCRIPT_PAGE, None, fonts, WIDTH, HEIGHT, 1.0),
        Some(path) => WebView::from_file(Path::new(&path), fonts, WIDTH, HEIGHT, 1.0)
            .unwrap_or_else(|e| panic!("cannot read {path}: {e}")),
        None => WebView::new(PAGE, None, fonts, WIDTH, HEIGHT, 1.0),
    };
    eprintln!("webview-demo: page parsed and laid out in {:?}", t1.elapsed());

    run(view);
}

/// Seconds since start into the element with id "clock".
fn tick(view: &mut WebView) {
    let secs = view.elapsed().as_secs();
    let mut doc = view.document_mut();
    if let Some(id) = doc.get_element_by_id("clock") {
        let text = doc.get_node(id).and_then(|n| n.children.first().copied());
        if let Some(text) = text {
            doc.mutate().set_node_text(text, &secs.to_string());
        }
    }
}

#[cfg(feature = "orbital")]
fn run(view: WebView) {
    webview::orbital::run("webview demo", view, tick);
}

#[cfg(not(feature = "orbital"))]
fn run(mut view: WebView) {
    tick(&mut view);
    let t = Instant::now();
    let rgba = view.render();
    eprintln!("webview-demo: first frame in {:?}", t.elapsed());
    let t = Instant::now();
    let rgba2 = view.render();
    eprintln!("webview-demo: next frame in {:?}", t.elapsed());
    drop(rgba2);
    let (w, h) = view.size();
    let file = std::fs::File::create("webview-demo.png").expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    eprintln!("webview-demo: wrote webview-demo.png ({w}x{h})");
}
