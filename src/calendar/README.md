# calendar

A month calendar for the redox-rpi desktop, made to be easy for children
([apps#5](https://github.com/redox-rpi/apps/issues/5)). Package `calendar`,
recipe `recipes/gui/calendar/`, launcher entry `50_calendar`.

```sh
pkg install calendar
```

- Today has a yellow mark; the arrows at the top change the month, "Today"
  goes back.
- Click a day: its events are on the right (below on a small screen).
  "New event" or Enter adds one; click an event to change or delete it.
- An event has a title, a date and, if you want, a time.
- Keyboard: arrows pick a day, Page Up/Down change the month, Home is today,
  Enter adds an event, Tab goes into the day's list (Enter changes the event
  there). Typing a letter starts a new event with it.
- German or English: `LANG` (`LC_ALL`, `LC_MESSAGES`), else German when
  `/etc/keymap` is `de`.

The events are in `~/.config/calendar/events.toml`; any text editor can
change it:

```toml
[[event]]
date = "2026-12-24"
time = "18:00"        # optional
title = "Christmas"
```

Built with [appkit](../appkit) (orbclient and rusttype, the desktop's Fira
font from orbdata).

## Pictures

At 1920x1080 (drawn on the build host with `--shot`) and in QEMU raspi3b
(640x480, after `pkg install` and a reboot, `scripts/qemu-app-check.sh`):

![Month view](doc/1920x1080-month.png)
![New event](doc/1920x1080-new-event.png)
![Small screen, 800x480](doc/800x480.png)
![QEMU, after a reboot](doc/qemu-2-after-reboot.png)
