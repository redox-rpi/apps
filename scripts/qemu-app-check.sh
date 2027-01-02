#!/usr/bin/env bash
# QEMU check for one of our desktop apps (calendar #5, timetable #6, clock #9) on a
# card without the desktop, as people use them: `pkg install rpi-desktop
# <app>` from a package set, then
#   boot 1: the launcher entry is there and names the binary; the desktop
#           starts; the app starts; a typed entry is saved to its data file;
#           the app starts again and shows it (screendump 1 and 2);
#   boot 2: after a reboot of the same card the data file is unchanged and
#           the app shows the entry (screendump 3). The clock starts there
#           with APPKIT_TIME at its alarm time, so it rings (and flashes).
# Keys are typed with QEMU's sendkey, so the guest's keymap applies: the
# typed text avoids y and z (swapped on the German layout). CARD_KEYMAP
# names the card's keymap (default de), for the "+" key.
#
# Card: redox-rpi's scripts/make-sdcard.sh --direct <img> --card-root (the
# root, with root's home and the installed packages, must survive the reboot). The
# card is copied; the original stays as it is. Package set: redox-rpi's
# scripts/publish-pkg-repo.sh --flat, served on 127.0.0.1 for the guest
# (QEMU's user network: 10.0.2.2).
#
# Usage: qemu-app-check.sh <redox-rpi clone> <card image> <repo dir> calendar|timetable|clock
# PKG_PORT (default 18175) and the port after it are used on 127.0.0.1.
# Screendumps and the console logs go to <redox-rpi clone>/images/app-<app>-*.
# Prints PASS or FAIL per step; exit status 0 when every step passes.
set -uo pipefail
clone="$(cd "${1:?redox-rpi clone}" && pwd)"
card="${2:?card image}"
repo="$(cd "${3:?repo dir}" && pwd)"
app="${4:?calendar, timetable or clock}"
env2=
ring=
expect2=
# The key for "+" depends on the card's keymap.
case "${CARD_KEYMAP:-de}" in de) plus=bracket_right ;; *) plus=shift-equal ;; esac
port="${PKG_PORT:-18175}"
case "$app" in
    calendar) entry=50_calendar; data=.config/calendar/events.toml
        # Typing a letter opens "new event" for today; Tab Tab is the time.
        keys=(shift-s c h w i m m e n tab tab 1 5 3 0 ret); expect='title = "Schwimmen"' ;;
    timetable) entry=51_timetable; data=.config/timetable/timetable.toml
        # Typing a letter opens the selected cell; Tab is the room, then the
        # colour row, where right picks the first colour (red). Then "+"
        # adds a lesson and 1400 is its start (#18).
        keys=(shift-m a t h e tab 1 2 tab right ret "$plus" 1 4 0 0 ret); expect='subject = "Mathe"'
        expect2=$'start = "14:00"\nend = "14:45"' ;;
    clock) entry=52_clock; data=.config/clock/alarm.toml
        # Enter opens "set the alarm", 0730 is 07:30, Enter saves and
        # switches the alarm on. After the reboot it starts at 07:30:05.
        keys=(ret 0 7 3 0 ret); expect='time = "07:30"'
        env2="env APPKIT_TIME=07:30:05 "; ring="clock: the alarm rings (07:30" ;;
    *) echo "no app $app" >&2; exit 2 ;;
esac
[ -f "$repo/repo.toml" ] && [ -f "$repo/id_ed25519.pub.toml" ] || { echo "$repo is not a flat repository" >&2; exit 2; }
work="$(mktemp -d)"
mkdir "$work/www"
copy="$work/card.img"
cp "$card" "$copy"
read -r fat_start fat_sectors < <(partx -g -o START,SECTORS -n 1 "$copy")
dd if="$copy" of="$work/fat" bs=512 skip="$fat_start" count="$fat_sectors" status=none
mkdir "$work/fw"
mcopy -s -n -i "$work/fat" ::/ "$work/fw/" > /dev/null || { echo "cannot read the boot partition of $card" >&2; exit 2; }
mon="$work/monitor.sock"
log="$clone/images/qemu-test.log"
out_dir="$clone/images"
rm -f "$out_dir"/app-"$app"-*

python3 -m http.server "$port" --bind 127.0.0.1 --directory "$repo" > "$work/http1.log" 2>&1 &
http1=$!
python3 -m http.server "$((port + 1))" --bind 127.0.0.1 --directory "$work/www" > "$work/http2.log" 2>&1 &
http2=$!
helper=
trap 'kill $http1 $http2 $helper 2>/dev/null; rm -rf "$work"' EXIT
sleep 1

marker() {
    for _ in $(seq 3000); do
        [ -f "$log" ] && tr -d "\r" < "$log" 2>/dev/null | grep -aq "^$1" && return
        sleep 1
    done
}
monitor() {
    python3 - "$mon" "$@" <<'PY'
import socket, sys, time
m = socket.socket(socket.AF_UNIX); m.connect(sys.argv[1])
for command in sys.argv[2:]:
    if command.startswith("wait "): time.sleep(float(command[5:])); continue
    m.sendall(command.encode() + b"\n"); time.sleep(0.25)
time.sleep(2)
PY
}
sendkeys() { local a=(); for k in "$@"; do a+=("sendkey $k"); done; monitor "${a[@]}"; }

# The desktop starts for the user logged in on the console (#814): log in as
# root there, then close the welcome terminal.
login_helper() {
    marker LOGIN-NOW
    sendkeys r o o t ret; sleep 2; sendkeys p a s s w o r d ret
    marker CLOSE-WELCOME
    sleep 5
    sendkeys ret
}

# Steps as an ion script the card fetches (one long command line would stop
# at the first command that fails to start).
steps="$work/www/steps.ion"
step() { printf '%s\n' "$1" >> "$steps"; }
start_desktop() {
    step "sleep 5; echo LOGIN-NOW; sleep 15"
    step "desktop"
    step "sleep 20; echo CLOSE-WELCOME; sleep 15"
}
start_app() { step "${1:-}/usr/bin/$app &> /tmp/app.txt &"; step "sleep 25"; }
end_app() {
    step "echo $1-PS; ps | grep /usr/bin/$app; echo $1-PS-END; cat /tmp/app.txt"
    step "let row = [@(ps | grep /usr/bin/$app)]; kill @row[0]; sleep 3"
}
show_data() { step "echo $1-DATA; cat \$HOME/$data; echo $1-DATA-END"; }

run_qemu() {
    "$clone/scripts/qemu-raspi3b.sh" --direct "$work/fw" --image "$copy" --usb-net \
        --timeout "${QEMU_TIMEOUT:-3600}" --monitor "$mon" --run "sleep 60" \
        --run "curl -s -o /tmp/steps.ion http://10.0.2.2:$((port + 1))/steps.ion" --run "ion /tmp/steps.ion; echo STEPS-DONE; sleep 5" \
        > "$out_dir/app-$app-qemu$1.out" 2>&1
    echo "qemu boot $1: status $?"
    cp "$log" "$out_dir/app-$app-boot$1.log"
}

# ---- boot 1
echo "# boot 1" > "$steps"
step "echo \"flat http://10.0.2.2:$port\" > /etc/pkg.d/40_redox-rpi"
step "for p in [base base-initfs bootloader kernel relibc pkgutils]; echo \"\$p 10.0.2.2\" >> /tmp/hold; end"
step "cp /tmp/hold /etc/pkg/hold"
step "pkg --yes install rpi-desktop $app &> /tmp/p.txt; echo INSTALL-STATUS \$?; tail -3 /tmp/p.txt; echo INSTALL-END"
step "echo ENTRY; cat /usr/share/ui/apps/$entry; ls -l /usr/bin/$app /usr/share/icons/apps/rpi-$app.png; echo ENTRY-END; echo LANGINFO; cat /etc/keymap; env | grep -E 'LANG|LC_'; echo LANGINFO-END"
start_desktop
start_app
step "echo TYPE-NOW; sleep 30"
step "echo SHOT1-NOW; sleep 10"
end_app A
show_data A
start_app
step "echo SHOT2-NOW; sleep 10"
end_app B
(
    login_helper
    marker TYPE-NOW
    sendkeys "${keys[@]}"
    marker SHOT1-NOW
    monitor "screendump $out_dir/app-$app-1-typed.ppm"
    marker SHOT2-NOW
    monitor "screendump $out_dir/app-$app-2-restarted.ppm"
) &
helper=$!
run_qemu 1
kill "$helper" 2>/dev/null
out1="$(tr -d '\r' < "$out_dir/app-$app-boot1.log" | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g; s/\x1b\][^\a]*\a//g')"

# ---- boot 2: the same card again. qemu-raspi3b.sh boots a copy of the
# image (images/run.img) and leaves it there: that is the card after boot 1.
cp "$clone/images/run.img" "$copy"
echo "# boot 2" > "$steps"
show_data C
start_desktop
start_app "$env2"
step "echo SHOT3-NOW; sleep 10"
end_app D
(
    login_helper
    marker SHOT3-NOW
    monitor "screendump $out_dir/app-$app-3-after-reboot.ppm"
) &
helper=$!
run_qemu 2
kill "$helper" 2>/dev/null
out2="$(tr -d '\r' < "$out_dir/app-$app-boot2.log" | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g; s/\x1b\][^\a]*\a//g')"

fail=0
check() { if [ "$2" = 0 ]; then echo "PASS $1"; else echo "FAIL $1"; fail=1; fi; }
part() { sed -n "/^$2\$/,/^$2-END\$/p" <<< "$1"; }
running() { part "$1" "$2-PS" | grep -aq "/usr/bin/$app"; }
part "$out1" INSTALL-STATUS | true
sed -n '/^INSTALL-STATUS/,/^INSTALL-END/p' <<< "$out1" | grep -aq "^INSTALL-STATUS 0" &&
    ! sed -n '/^INSTALL-STATUS/,/^INSTALL-END/p' <<< "$out1" | grep -aqi "error"
check "pkg install rpi-desktop $app" $?
part "$out1" ENTRY | grep -aq "^binary=/usr/bin/$app" && ! part "$out1" ENTRY | grep -aq "No such file"
check "launcher entry $entry names /usr/bin/$app, binary and icon are there" $?
running "$out1" A; check "$app runs in the desktop" $?
part "$out1" A-DATA | grep -aqF "$expect"; check "the typed entry is in $data" $?
if [ -n "$expect2" ]; then
    [[ "$(part "$out1" A-DATA)" == *"$expect2"* ]]; check "the lesson added with + and 1400 is in $data, 14:00 to 14:45" $?
fi
running "$out1" B; check "$app starts again" $?
body() { part "$1" "$2" | sed '1d;$d'; }
[ -n "$(body "$out1" A-DATA)" ] && [ "$(body "$out1" A-DATA)" = "$(body "$out2" C-DATA)" ]
check "after a reboot $data is unchanged" $?
running "$out2" D; check "$app runs after the reboot" $?
if [ -n "$ring" ]; then
    grep -aqF "$ring" <<< "$out2"; check "the alarm rings at its time after the reboot" $?
fi
! grep -aqE "ended by signal SIG(SEGV|ABRT|BUS|ILL)|EXCEPTION RAISED|panicked" <<< "$out1$out2"
check "no crash" $?
for f in "$out_dir"/app-"$app"-*.ppm; do
    [ -f "$f" ] && command -v ffmpeg > /dev/null && ffmpeg -loglevel error -y -i "$f" "${f%.ppm}.png" && rm -f "$f"
done
echo "--- data after boot 1"
part "$out1" A-DATA
ls -la "$out_dir"/app-"$app"-* 2>/dev/null
exit $fail
