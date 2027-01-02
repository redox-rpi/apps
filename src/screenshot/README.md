# screenshot

Saves the screen as a PNG, at the text console, on the desktop and in a
full-screen program ([apps#20](https://github.com/redox-rpi/apps/issues/20)).
Package `screenshot`, recipe `recipes/tools/screenshot/`.

```sh
pkg install screenshot hotkeys
screenshot               # ~/Pictures/screenshot-2027-01-02-181500.png
screenshot desk.png      # this file
```

With the package [hotkeys](../hotkeys) Super+Print and Super+S take one (on
an OS whose `inputd` has the hotkeys handle). A short high tone means the
picture is saved, two low ones that it is not.

It prints the file's name, or one line that says what went wrong, and then
ends with status 1. It needs no root rights.

## How it works

Only the display driver can read the screen, so `screenshot` asks it
through files in `/tmp`, as the test tools `fbshot` and `vc4shot` do:

| Driver | Request | Picture | Answers within |
|---|---|---|---|
| `rpi-fbd` | `/tmp/fbshot.request` with the picture's path | `/tmp/screenshot-<pid>.ppm` | half a second |
| `vc4d` | `/tmp/vc4shot.request` | `/tmp/vc4shot.ppm` | 3 seconds |

With vc4d the picture can show the screen up to 3 seconds after the key.
Which driver runs is in the kernel's list of processes
(`/scheme/sys/context`). `/tmp/screenshot.lock` lets one call after the
other ask, and the temporary files are removed again.
