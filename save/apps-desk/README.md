# Saved from the apps build folder (check-in, 2026-12-31)

Files that existed only on the old build host. No pull request; kept for
reference.

- `experiments/apps-pitest/`: redox-rpi experiment for pi-tests row 1388
  (passed on a Pi 3B+). It puts calendar, timetable, clock and confirm in a
  network-boot image, with `apps-pitest` (starts each app, takes a
  screenshot, checks the clock alarm and confirm's yes/no status) and
  `apps-pitest-press` (a screenshot, then a key through pointer-bench).
  The recipes it used are the ones on the apps branches calendar-5,
  timetable-6, clock-9 and confirm-11 (not copied here). Copy the folder to
  `patches/experiments/` in a redox-rpi clone, add the four recipes under
  `recipes/gui/`, and build with `--experiment apps-pitest`.
- `experiments/apps-direct/`: the package list used to add the apps, nano
  and cosmic-edit to the pi400-min-direct package set (built at redox-rpi
  be49c2ce, with `--pkg-only apps-direct`).
- `scripts/merge-into-repo.py`: adds the packages of a new flat package set
  to an existing one without changing anything already there.
- `scripts/qemu-direct-install.sh`: QEMU check that `pkg install` of those
  packages works from the package set as it is.
- `scripts/rerun*.sh`: the build, publish and QEMU commands used for the
  apps (calendar, timetable, clock, confirm, Bluetooth, direct set).
