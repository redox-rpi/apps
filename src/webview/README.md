# webview

An embedded web view for our Redox apps (redox-rpi/redox-rpi#1229): a page
of HTML and CSS, shown in an Orbital window. Not a browser.

- **Engine:** [Blitz](https://github.com/DioxusLabs/blitz), pinned to one
  commit: html5ever parses, Servo's CSS engine Stylo styles, Taffy lays out
  (block, flex, grid), Parley sets text.
- **Drawing:** on the CPU with vello_cpu into a pixel buffer. No GPU, no
  Mesa, no winit, no wgpu.
- **Window:** orbclient 0.4 (0.3 crashes in today's Orbital).
- **Fonts:** read from `/usr/share/fonts` (Fira from `orbdata`); Parley has
  no font service on Redox.
- **App logic:** in Rust, through Blitz's DOM (`document_mut()`:
  `get_element_by_id`, `mutate().set_node_text`, `set_attribute`, ...).
- **JavaScript:** off by default. The feature `script` runs `<script>` tags
  with Boa, a JavaScript interpreter in Rust (no JIT), through Blitz's
  experimental `blitz-vibey-script`.

## Use

```rust
let fonts = webview::load_fonts(&[std::path::Path::new("/usr/share/fonts")]);
let view = webview::WebView::new(html, None, fonts, 800, 600, 1.0);
webview::orbital::run("My app", view, |view| {
    // change the DOM here; called before each redraw
});
```

On Linux, build with `--no-default-features` (no Orbital): `render()` gives
an RGBA buffer, which is how `webview-demo` is tested on the build host.

## Measured (2026-12-26)

| | Linux host | Redox, QEMU raspi3b (1 GB, emulated) |
|---|---|---|
| Binary (webview-demo, stripped) | 16 MB | 12.7 MB, static |
| with `script` (Boa) | 27 MB | 22 MB |
| Memory of the process | 22 MB peak (33 MB with Boa) | 16 MB private |
| Parse and lay out the demo page | 2 ms | 0.5 to 2 s |
| One 800x600 frame | 4 ms | 0.3 s |

## Open

- Each redraw paints the whole window; no damage tracking yet.
- Keys: only scrolling keys; no text input, no links or navigation yet.
- `border-collapse` tables show no cell borders.
- Not yet run on a real Pi.
