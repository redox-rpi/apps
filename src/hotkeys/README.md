# hotkeys

Runs a configured command when a key combination is pressed, at the text
console and on the desktop, from boot. Package `hotkeys`
([apps#3](https://github.com/redox-rpi/apps/issues/3)); the recipe is
`recipes/tools/hotkeys/`.

```sh
pkg install hotkeys       # then reboot, or start /usr/bin/hotkeys as root
hotkeys --check           # the bindings of /etc/hotkeys.toml and any problems
```

`/etc/hotkeys.toml` (the shipped file explains every key name):

```toml
user = "user"                         # the commands run as this account

[keys]
"Super+1" = "ddc set input 15"        # monitor input over DDC/CI
"Super+2" = "ddc set input 17"
"Super+PageUp" = "ddc set brightness +10"
"Super+Print" = "screenshot"          # package screenshot
"Super+S" = "screenshot"
```

A command is a program and its arguments, no shell. A combination needs
Super, Ctrl or Alt: `inputd` refuses a plain key or Shift alone, so that
no service can read what someone types. Super+F1..F12 (terminal
switching) and Orbital's own Super shortcuts are refused too.

It needs an OS whose `inputd` has the hotkeys handle
(`/scheme/input/hotkeys`, redox-rpi base patch 0302,
[redox-rpi#936](https://github.com/redox-rpi/redox-rpi/issues/936)):
every key goes through `inputd`, which gives keys only to the active
terminal. The service registers its combinations there; `inputd` keeps
them from every program and reports each press. Other keys are not
touched.
