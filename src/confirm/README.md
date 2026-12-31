# confirm

A small yes/no dialog for the redox-rpi desktop
([apps#11](https://github.com/redox-rpi/apps/issues/11), for
[redox-rpi#1405](https://github.com/redox-rpi/redox-rpi/issues/1405)): the
Restart and Power off entries ask with it instead of a terminal window.
Package `confirm`, recipe `recipes/gui/confirm/`; it has no launcher entry
of its own.

```sh
confirm poweroff && echo poweroff > /tmp/desktop.action
confirm restart
confirm --yes Delete --no Keep "Delete all events of this month?"
```

- Exit status 0 for yes; 1 for no, Esc or a closed window; 2 for wrong
  arguments.
- Enter presses the marked button (Yes at the start), Tab or left/right
  move the mark, Esc is no.
- `poweroff` and `restart` bring their own texts and sign; with a question
  of your own `--title`, `--yes` and `--no` change the labels.
- German or English: `LANG` (`LC_ALL`, `LC_MESSAGES`), else German when
  `/etc/keymap` is `de`.
- A small window (half the screen, at most 720x360), with buttons big enough
  for children.

Built with [appkit](../appkit).

## Pictures

Drawn on the build host with `--shot`:

![Power off, German](doc/poweroff-de.png)
![Restart, German, No marked after Tab](doc/restart-de-no-marked.png)
![Own question, English, 360x200](doc/question-en-360x200.png)

In QEMU raspi3b (640x480, German card, `scripts/qemu-confirm-check.sh`):

![QEMU, power off](doc/qemu-poweroff.png)
![QEMU, own question, No marked](doc/qemu-question-no-marked.png)
