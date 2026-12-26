//! Show a [`WebView`] in an Orbital window.

use orbclient::{Color, EventOption, Renderer as _, Window, WindowFlag, WindowFlags};

use crate::WebView;

/// Pixels one wheel step scrolls.
const WHEEL_STEP: f64 = 48.0;
const K_UP: u8 = 0x48;
const K_DOWN: u8 = 0x50;
const K_PGUP: u8 = 0x49;
const K_PGDN: u8 = 0x51;
const K_SPACE: u8 = 0x39;
const K_HOME: u8 = 0x47;
const K_END: u8 = 0x4F;

/// Open a resizable window of the view's size and run until it is closed.
/// `on_frame` is called before each redraw, after input and at least once a
/// second; the app can change the DOM there.
pub fn run(title: &str, mut view: WebView, mut on_frame: impl FnMut(&mut WebView)) {
    let (w, h) = view.size();
    let mut window = Window::new_flags(-1, -1, w, h, title, WindowFlags::new(&[WindowFlag::Resizable, WindowFlag::Async]))
        .expect("webview: cannot open an Orbital window");
    draw(&mut window, &mut view, &mut on_frame);

    let mut last_second = view.elapsed().as_secs();
    'run: loop {
        let mut dirty = false;
        // Async window: events() returns at once, so poll every 20 ms.
        for event in window.events() {
            match event.to_option() {
                EventOption::Quit(_) => break 'run,
                EventOption::Resize(r) => {
                    view.resize(r.width, r.height);
                    dirty = true;
                }
                EventOption::Mouse(m) => {
                    view.mouse_move(m.x as f32, m.y as f32);
                    dirty = true;
                }
                EventOption::Button(b) => {
                    view.mouse_button(b.left);
                    dirty = true;
                }
                EventOption::Scroll(s) => {
                    view.scroll_by(-(s.x as f64) * WHEEL_STEP, -(s.y as f64) * WHEEL_STEP);
                    dirty = true;
                }
                EventOption::Key(k) if k.pressed => {
                    let page = view.size().1 as f64 * 0.9;
                    let dy = match k.scancode {
                        K_UP => -WHEEL_STEP,
                        K_DOWN => WHEEL_STEP,
                        K_PGUP => -page,
                        K_PGDN | K_SPACE => page,
                        K_HOME => -1e9,
                        K_END => 1e9,
                        _ => 0.0,
                    };
                    if dy != 0.0 {
                        view.scroll_by(0.0, dy);
                        dirty = true;
                    }
                }
                _ => {}
            }
        }
        let second = view.elapsed().as_secs();
        if second != last_second {
            last_second = second;
            dirty = true;
        }
        if dirty {
            draw(&mut window, &mut view, &mut on_frame);
        } else {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

fn draw(window: &mut Window, view: &mut WebView, on_frame: &mut impl FnMut(&mut WebView)) {
    let (ww, wh) = (window.width(), window.height());
    if view.size() != (ww, wh) {
        view.resize(ww, wh);
    }
    on_frame(view);
    let rgba = view.render();
    let data = window.data_mut();
    for (px, c) in data.iter_mut().zip(rgba.chunks_exact(4)) {
        // Premultiplied RGBA on a white background, so alpha is 255.
        *px = Color::rgb(c[0], c[1], c[2]);
    }
    window.sync();
}
