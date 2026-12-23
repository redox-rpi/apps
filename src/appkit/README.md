# appkit

Small shared parts of our own desktop apps ([calendar](../calendar),
[timetable](../timetable)): the run loop of an Orbital window, text with the
desktop's Fira font (rusttype, as orbfont does it), a one-line input field,
German or English by `LANG`, local dates and a small TOML data file.

Only `orbclient`, `rusttype` and `libc`: no toolkit. On a host that is not
Redox the apps draw into a picture instead of a window, so a layout can be
checked without a Pi:

```sh
cd src/calendar
APPKIT_FONT_DIR=<folder with Regular.ttf and Bold.ttf> APPKIT_TODAY=2026-12-23 HOME=/tmp/cal \
  cargo run -- --shot /tmp/cal.ppm --size 1920x1080 --steps "text Swimming; key tab tab; text 15:00; key enter"
```

`--steps` takes `click X Y`, `text ...`, `key enter|esc|tab|backtab|left|right|up|down|pgup|pgdn|home|end|bksp|del`
and `scroll N`, separated by `;`. `APPKIT_TODAY` and `APPKIT_TIME` fix
the date and time (also on Redox, for tests). `cargo test` here checks the
dates, the input field and the data file.
