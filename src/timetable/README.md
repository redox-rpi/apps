# timetable

A weekly school timetable for the redox-rpi desktop, made to be easy for
children ([apps#6](https://github.com/redox-rpi/apps/issues/6)). Package
`timetable`, recipe `recipes/gui/timetable/`, launcher entry `51_timetable`.

```sh
pkg install timetable
```

- Monday to Friday, one row per lesson with its number and times. Today's
  column is yellow; the lesson that runs now has an orange frame.
- Click a cell: subject, room (optional) and a colour. "Clear" empties it.
- Click a lesson's time to change start and end. "+ Lesson" and "− Lesson"
  add or remove the last row (1 to 12 rows; a row with entries asks first).
- Keyboard: arrows pick a cell, Enter changes it; in the dialog Tab moves
  between subject, room and colour, left/right pick the colour, Enter saves,
  Esc cancels. Typing a letter starts the selected cell's subject.
- German or English: `LANG` (`LC_ALL`, `LC_MESSAGES`), else German when
  `/etc/keymap` is `de`.

The data is in `~/.config/timetable/timetable.toml`:

```toml
[[lesson]]
start = "08:00"
end = "08:45"

[[cell]]
day = 1          # 1 = Monday ... 5 = Friday
lesson = 1
subject = "Maths"
room = "12"
color = "blue"   # red orange yellow green teal blue purple pink brown grey
```

Without the file it starts with six lessons from 08:00 to 13:20.

Built with [appkit](../appkit) (orbclient and rusttype, the desktop's Fira
font from orbdata).

## Pictures

At 1920x1080 (drawn on the build host with `--shot`, Wednesday 09:10) and
in QEMU raspi3b (640x480, after `pkg install` and a reboot,
`scripts/qemu-app-check.sh`):

![The week](doc/1920x1080-week.png)
![Changing a cell](doc/1920x1080-cell.png)
![Small screen, 800x480](doc/800x480.png)
![QEMU, after a reboot](doc/qemu-2-after-reboot.png)
