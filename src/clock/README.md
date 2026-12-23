# clock

A clock with one alarm for the redox-rpi desktop, readable from across the
room ([apps#9](https://github.com/redox-rpi/apps/issues/9)). Package
`clock`, recipe `recipes/gui/clock/`, launcher entry `52_clock`.

```sh
pkg install clock
```

- The time in big digits, the seconds small beside them, and today's date
  written out ("Mittwoch, 23. Dezember 2026").
- One alarm. "Stellen" (Set) opens a dialog: arrows above and below the
  hours and the minutes, or type the time (`7`, `730`, `0730`); Save also
  switches the alarm on. "An"/"Aus" (On/Off) switches it. The card says
  how long until it rings.
- When it rings the window flashes yellow and red and, when the board has
  sound, beeps through `/scheme/audio` (the volume of `volume`). "Stopp"
  ends it, "+5 Minuten" rings again in 5 minutes. Without anybody it stops
  after 5 minutes. Without an audio output it only flashes and says so.
- The alarm rings only while the clock is open (it is an app, not a
  service).
- Keyboard: Enter opens the dialog, Space switches the alarm on or off; in
  the dialog arrows up/down change the part with the yellow mark, left/right
  or Tab switch between hours and minutes, Enter saves, Esc cancels. While it
  rings Enter, Esc or Space stop it and `+` snoozes.
- German or English: `LANG` (`LC_ALL`, `LC_MESSAGES`), else German when
  `/etc/keymap` is `de`.

The alarm is kept in `~/.config/clock/alarm.toml`:

```toml
time = "07:30"
on = "yes"
```

`CLOCK_NO_SOUND=1` keeps it silent (only the flash). Built with
[appkit](../appkit) (orbclient and rusttype, the desktop's Fira font from
orbdata).

## Pictures

At 1920x1080 (drawn on the build host with `--shot`, Wednesday 16:42) and
in QEMU raspi3b (640x480, after `pkg install` and a reboot,
`scripts/qemu-app-check.sh`):

![The clock](doc/1920x1080-clock.png)
![Setting the alarm](doc/1920x1080-set-alarm.png)
![The alarm rings](doc/1920x1080-ringing.png)
![Small screen, 800x480](doc/800x480.png)
![QEMU, alarm set](doc/qemu-1-alarm-set.png)
![QEMU, after a reboot, at the alarm time](doc/qemu-2-ringing-after-reboot.png)
