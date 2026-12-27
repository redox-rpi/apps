//! The run loop: an Orbital window on Redox; elsewhere a picture of the
//! app after a few scripted steps (`--shot`), for checks without a Pi.

use orbclient::Renderer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Esc,
    Tab,
    BackTab,
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Backspace,
    Delete,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// Left mouse button pressed at this point.
    Click(i32, i32),
    /// A typed character (from Orbital's text input, so with the keymap).
    Text(char),
    Key(Key),
    /// Mouse wheel: positive is up.
    Scroll(i32),
}

pub trait App {
    /// Draws the whole window.
    fn draw(&mut self, r: &mut dyn Renderer);
    /// Handles one input; returns true when the window must be drawn again.
    fn input(&mut self, input: Input) -> bool;
    /// True when the app wants to end (it saved its data already).
    fn quit(&self) -> bool {
        false
    }
    /// The window's size on a display of `dw` x `dh`. Large by default:
    /// the apps are made to be read from a distance; the launcher bar at
    /// the bottom stays free.
    fn window_size(&self, dw: u32, dh: u32) -> (u32, u32) {
        ((dw * 9 / 10).max(320.min(dw)), (dh * 85 / 100).max(240.min(dh)))
    }
    /// Apps that change by themselves (a clock) give a period here; the
    /// window then also calls `tick` about that often, between inputs.
    fn tick_ms(&self) -> Option<u64> {
        None
    }
    /// Called every `tick_ms`; returns true when the window must be drawn
    /// again.
    fn tick(&mut self) -> bool {
        false
    }
}

impl Key {
    pub fn from_name(name: &str) -> Option<Key> {
        Some(match name.to_ascii_lowercase().as_str() {
            "enter" | "ret" | "return" => Key::Enter,
            "esc" => Key::Esc,
            "tab" => Key::Tab,
            "backtab" => Key::BackTab,
            "left" => Key::Left,
            "right" => Key::Right,
            "up" => Key::Up,
            "down" => Key::Down,
            "pgup" | "pageup" => Key::PageUp,
            "pgdn" | "pagedown" => Key::PageDown,
            "home" => Key::Home,
            "end" => Key::End,
            "backspace" | "bksp" => Key::Backspace,
            "delete" | "del" => Key::Delete,
            _ => return None,
        })
    }
}

/// Reads steps like `click 100 200; text Mathe; key enter; scroll -1`.
pub fn parse_steps(s: &str) -> Result<Vec<Input>, String> {
    let mut out = Vec::new();
    for step in s.split(';') {
        let step = step.trim_start();
        if step.trim().is_empty() {
            continue;
        }
        let (cmd, arg) = step.split_once(' ').unwrap_or((step.trim(), ""));
        match cmd {
            "click" => {
                let v: Vec<i32> = arg.split_whitespace().filter_map(|n| n.parse().ok()).collect();
                if v.len() != 2 {
                    return Err(format!("click needs x y: {step}"));
                }
                out.push(Input::Click(v[0], v[1]));
            }
            "text" => out.extend(arg.chars().map(Input::Text)),
            "key" => {
                for k in arg.split_whitespace() {
                    out.push(Input::Key(Key::from_name(k).ok_or(format!("unknown key {k}"))?));
                }
            }
            "scroll" => out.push(Input::Scroll(arg.trim().parse().map_err(|_| format!("bad step {step}"))?)),
            _ => return Err(format!("unknown step {step}")),
        }
    }
    Ok(out)
}

#[cfg(target_os = "redox")]
pub fn run<A: App>(mut app: A, title: &str) -> Result<(), String> {
    use orbclient::{EventOption, Window, WindowFlag, K_LEFT_SHIFT, K_RIGHT_SHIFT};

    let (dw, dh) = orbclient::get_display_size().unwrap_or((1280, 720));
    let (w, h) = app.window_size(dw, dh);
    let (w, h) = (w.min(dw), h.min(dh));
    let x = ((dw - w) / 2) as i32;
    let y = ((dh - h) / 3) as i32;
    let period = app.tick_ms().map(|ms| std::time::Duration::from_millis(ms.max(10)));
    let mut flags = vec![WindowFlag::Resizable];
    if period.is_some() {
        // Events without waiting, so the loop can tick between them.
        flags.push(WindowFlag::Async);
    }
    let mut window = Window::new_flags(x, y, w, h, title, orbclient::WindowFlags::new(&flags))
        .ok_or_else(|| "cannot open a window: is Orbital running?".to_string())?;
    let mut next_tick = std::time::Instant::now();
    app.draw(&mut window);
    window.sync();

    let mut shift = false;
    let mut left = false;
    let (mut mx, mut my) = (0, 0);
    while !app.quit() {
        let mut redraw = false;
        let mut any = false;
        for event in window.events() {
            any = true;
            let input = match event.to_option() {
                EventOption::Key(k) => {
                    if k.scancode == K_LEFT_SHIFT || k.scancode == K_RIGHT_SHIFT {
                        shift = k.pressed;
                    }
                    if !k.pressed {
                        continue;
                    }
                    let key = match k.scancode {
                        orbclient::K_ENTER => Key::Enter,
                        orbclient::K_ESC => Key::Esc,
                        orbclient::K_TAB if shift => Key::BackTab,
                        orbclient::K_TAB => Key::Tab,
                        orbclient::K_LEFT => Key::Left,
                        orbclient::K_RIGHT => Key::Right,
                        orbclient::K_UP => Key::Up,
                        orbclient::K_DOWN => Key::Down,
                        orbclient::K_PGUP => Key::PageUp,
                        orbclient::K_PGDN => Key::PageDown,
                        orbclient::K_HOME => Key::Home,
                        orbclient::K_END => Key::End,
                        orbclient::K_BKSP => Key::Backspace,
                        orbclient::K_DEL => Key::Delete,
                        _ => continue,
                    };
                    Input::Key(key)
                }
                EventOption::TextInput(t) => {
                    if t.character == '\0' || t.character.is_control() {
                        continue;
                    }
                    Input::Text(t.character)
                }
                EventOption::Mouse(m) => {
                    mx = m.x;
                    my = m.y;
                    continue;
                }
                EventOption::Button(b) => {
                    let was = left;
                    left = b.left;
                    if b.left && !was {
                        Input::Click(mx, my)
                    } else {
                        continue;
                    }
                }
                EventOption::Scroll(s) => Input::Scroll(s.y),
                EventOption::Resize(_) | EventOption::Screen(_) | EventOption::Focus(_) => {
                    redraw = true;
                    continue;
                }
                EventOption::Quit(_) => return Ok(()),
                _ => continue,
            };
            if app.input(input) {
                redraw = true;
            }
            if app.quit() {
                return Ok(());
            }
        }
        if let Some(p) = period {
            let now = std::time::Instant::now();
            if now >= next_tick {
                if app.tick() {
                    redraw = true;
                }
                next_tick = now + p;
            }
        }
        if redraw {
            app.draw(&mut window);
            window.sync();
        }
        if !any && period.is_some() {
            // Nothing came: a short nap, short enough for typing to feel direct.
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }
    Ok(())
}

/// Not on Redox: `--shot <file.ppm> [--size WxH] [--steps "..."]` draws the
/// app after the steps and writes the picture. The step `tick` calls the
/// app's `tick` once. Other arguments are the app's own and are left alone.
#[cfg(not(target_os = "redox"))]
pub fn run<A: App>(mut app: A, _title: &str) -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let mut shot = None;
    let (mut w, mut h) = (1920u32, 1080u32);
    let mut steps = Vec::new();
    let mut i = 1;
    while i < args.len() {
        if !matches!(args[i].as_str(), "--shot" | "--size" | "--steps") {
            // The app's own arguments.
            i += 1;
            continue;
        }
        let val = args.get(i + 1).cloned().ok_or(format!("{} needs a value", args[i]))?;
        match args[i].as_str() {
            "--shot" => shot = Some(val),
            "--size" => {
                let (a, b) = val.split_once('x').ok_or("--size WxH")?;
                w = a.parse().map_err(|_| "--size WxH")?;
                h = b.parse().map_err(|_| "--size WxH")?;
            }
            "--steps" => {
                for part in val.split(';') {
                    if part.trim() == "tick" {
                        steps.push(None);
                    } else {
                        steps.extend(parse_steps(part)?.into_iter().map(Some));
                    }
                }
            }
            _ => unreachable!(),
        }
        i += 2;
    }
    let shot = shot.ok_or("on this system only --shot <file.ppm> works (no Orbital)")?;
    let mut canvas = crate::Canvas::new(w, h);
    app.draw(&mut canvas);
    for s in steps {
        match s {
            Some(input) => {
                app.input(input);
            }
            None => {
                app.tick();
            }
        }
        // Draw after every step: clicks hit what the last frame showed.
        app.draw(&mut canvas);
    }
    canvas.write_ppm(&shot).map_err(|e| format!("{shot}: {e}"))
}
