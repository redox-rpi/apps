# bluetooth-app

Bluetooth for the redox-rpi desktop on the Pi 400
([apps#13](https://github.com/redox-rpi/apps/issues/13), step 10 of
[redox-rpi#1497](https://github.com/redox-rpi/redox-rpi/issues/1497)).
Package `bluetooth-app`, recipe `recipes/gui/bluetooth-app/`, launcher entry
`53_bluetooth`.

```sh
pkg install bluetooth-app
```

- **My devices**: the paired devices, with their kind and their state:
  connected (and "the sound plays here" for headphones that play),
  not connected (it connects by itself when it is on), or disconnected
  (held: it stays off until you press Connect).
- **Add a device**: put the device in pairing mode and press the button. The
  app searches, lists what it found, and pairs the one you pick. If the
  device shows a number, the app asks whether it is the same; for a keyboard
  it shows the number to type.
- **Connect / Disconnect**, and **Forget** (asks first).
- No volume: the desktop's volume control already works for headphones.
- No Bluetooth addresses anywhere.
- The window opens at half the screen (960x540 on 1920x1080, at least
  640x400), not as large as the other apps (redox-rpi#1642).
- Mouse or keyboard: Tab or the arrow keys move the blue mark, Enter or Space
  press the marked button, Esc cancels.
- German or English: `LANG` (`LC_ALL`, `LC_MESSAGES`), else German when
  `/etc/keymap` is `de`.

## How it talks to btd

Only through btd's API, `/scheme/bt`, as `tools/bt/API.md` in redox-rpi
describes it:
- It reads `status` and `devices`, and reads them again after each change.
- It waits on `events` with `poll` and does not poll the files.
- `control`: one request at a time (`pair`, `connect <n>`, `disconnect <n>`,
  `forget <n>`), in a thread, answered line by line; `choose <n>` during
  `pair`. Closing it cancels a pairing.

The normal user may do this when they are in the group `bluetooth` (the
experiment `bluetooth` puts `user` in it). Without btd, the window says that
Bluetooth is not running.

## Pictures without a Pi

`BT_DEMO=list|empty|off|search|choose|compare|forget|added` fills the window
with made-up devices and talks to nobody:

```sh
cd src/bluetooth-app
BT_DEMO=list LANG=de_DE.UTF-8 cargo run --release -- --shot /tmp/bt.ppm --size 1280x720
```

`BT_SCHEME=<folder>` reads the files from another folder than `/scheme/bt`.

## QEMU check

`scripts/qemu-bluetooth-check.sh` runs the whole cycle in the app, by
keyboard, against the Bumble headset of redox-rpi's Bluetooth checks
(`patches/experiments/bluetooth/partner/partner.py` on the mini UART):
add the headset, disconnect, connect, forget. After each step the console
reads `/scheme/bt/devices`. The app runs as `user`.

## Pictures

From the QEMU check (640x480): the found list, paired with the sound, held
after Disconnect, the Forget question.

![found](doc/qemu-1-found.png) ![paired](doc/qemu-2-paired.png)
![held](doc/qemu-3-held.png) ![forget](doc/qemu-4-forget-question.png)

From the host (`BT_DEMO`, 1280x720 and 640x400):

![list](doc/list-de-1280x720.png)
![compare](doc/compare-de-1280x720.png)
![small](doc/list-en-640x400.png)
