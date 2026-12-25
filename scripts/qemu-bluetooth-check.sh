#!/usr/bin/env bash
# QEMU check for bluetooth-app (#13, redox-rpi#1497 step 10): the whole
# cycle, done with the keyboard in the app, against the Bumble headset that
# redox-rpi's api-qemu-check.sh uses (patches/experiments/bluetooth/partner/
# partner.py plays the Bluetooth chip and the headphones on the mini UART).
#
#   pkg install rpi-desktop bluetooth-app; the desktop; the app as `user`
#   (in the group bluetooth), started with su from the console
#   Enter   Add a device: searching, the found list    (screendump 1)
#   Enter   pick "Test headset": paired, the sound plays (screendump 2)
#   Enter   Disconnect: held                            (screendump 3)
#   Enter   Connect: back, with the sound
#   Tab Enter   Forget: the question                    (screendump 4)
#   Enter   forgotten, the list is empty                (screendump 5)
# After each step the console reads /scheme/bt/devices and status; the app
# logs one line per request on stderr. Keys are typed with QEMU's sendkey.
#
# The card needs the experiments rpi-fb, sound, btaudio and bluetooth (from
# redox-rpi#1539 on) and desktop-via-pkg; the repository rpi-desktop and
# bluetooth-app (scripts/publish-pkg-repo.sh --flat).
# Usage: BUMBLE=<bumble source> qemu-bluetooth-check.sh <redox-rpi clone> <card image> <repo dir>
# Screendumps and the console log go to <redox-rpi clone>/images/app-bluetooth-*.
set -uo pipefail
clone="$(cd "${1:?redox-rpi clone}" && pwd)"
card="${2:?card image}"
repo="$(cd "${3:?repo dir}" && pwd)"
: "${BUMBLE:?the source folder of https://github.com/google/bumble}"
export BUMBLE
partner_py="$clone/patches/experiments/bluetooth/partner/partner.py"
[ -f "$partner_py" ] || { echo "$clone has no bluetooth partner (redox-rpi#1539)" >&2; exit 2; }
app=bluetooth
port="${PKG_PORT:-18177}"
bt_port="${QEMU_BT_PORT:-12401}"
# Ports of its own for the forwards of --usb-net, so it runs beside other
# QEMU checks.
export DEVSH_PORT="${DEVSH_PORT:-12433}" SSH_PORT="${SSH_PORT:-12432}"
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
partner_log="$out_dir/app-$app-partner.log"
rm -f "$out_dir"/app-"$app"-*

python3 "$partner_py" --port "$bt_port" --kinds headset --keys "$work/keys" > "$partner_log" 2>&1 &
partner=$!
python3 -m http.server "$port" --bind 127.0.0.1 --directory "$repo" > "$work/http1.log" 2>&1 &
http1=$!
python3 -m http.server "$((port + 1))" --bind 127.0.0.1 --directory "$work/www" > "$work/http2.log" 2>&1 &
http2=$!
helper=
trap 'kill $partner $http1 $http2 $helper 2>/dev/null; rm -rf "$work"' EXIT
for _ in $(seq 100); do grep -q "^ready" "$partner_log" && break; sleep 0.1; done
grep -q "^ready" "$partner_log" || { echo "FAIL: the Bumble partner did not start"; cat "$partner_log"; exit 1; }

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
shot() { monitor "screendump $out_dir/app-$app-$1.ppm"; }

# Steps as an ion script the card fetches. S<n> ... S<n>e enclose what the
# console reads after step n. ion waits for the app (started with &) at the
# end of the script, so the helper ends QEMU once STEPS-END has come.
steps="$work/www/steps.ion"
step() { printf '%s\n' "$1" >> "$steps"; }
state() { step "echo S$1; cat /scheme/bt/devices; cat /scheme/bt/status; echo S$1e"; }
echo "# bluetooth-app" > "$steps"
step "echo \"flat http://10.0.2.2:$port\" > /etc/pkg.d/40_redox-rpi"
step "for p in [base base-initfs bootloader kernel relibc pkgutils]; echo \"\$p 10.0.2.2\" >> /tmp/hold; end"
step "cp /tmp/hold /etc/pkg/hold"
step "pkg --yes install rpi-desktop bluetooth-app &> /tmp/p.txt; echo INSTALL-STATUS \$?; tail -3 /tmp/p.txt; echo INSTALL-END"
step "echo ENTRY; cat /usr/share/ui/apps/53_bluetooth; ls /usr/bin/bluetooth-app; echo ENTRY-END"
step "sleep 5; echo LOGIN-NOW; sleep 15"
step "desktop"
step "sleep 20; echo CLOSE-WELCOME; sleep 15"
# The app as the normal user, in the background; its stderr comes here.
step "echo 'echo USER-ID; id; /usr/bin/bluetooth-app; echo APP-ENDED' > /tmp/app.ion"
step "chmod 644 /tmp/app.ion"
step "su user < /tmp/app.ion &"
step "sleep 15"
state 0
step "echo PAIR-NOW; sleep 90"
state 1
step "echo DISCONNECT-NOW; sleep 25"
state 2
step "echo CONNECT-NOW; sleep 35"
state 3
step "echo FORGET-NOW; sleep 30"
state 4
step "echo PS; ps; echo PS-END"
step "echo STEPS-END"

(
    marker LOGIN-NOW
    sendkeys r o o t ret; sleep 2; sendkeys p a s s w o r d ret
    marker CLOSE-WELCOME
    sleep 5
    sendkeys ret
    marker PAIR-NOW
    sendkeys ret
    # btd searches for about 8 s, then lists what it found.
    sleep 30; shot 1-found
    sendkeys ret
    sleep 45; shot 2-paired
    marker DISCONNECT-NOW
    sendkeys ret
    sleep 15; shot 3-held
    marker CONNECT-NOW
    sendkeys ret
    marker FORGET-NOW
    sendkeys tab ret
    sleep 5; shot 4-forget-question
    sendkeys ret
    sleep 15; shot 5-forgotten
    marker STEPS-END
    sleep 3
    monitor quit
) &
helper=$!
"$clone/scripts/qemu-raspi3b.sh" --direct "$work/fw" --image "$copy" --usb-net \
    --mini-uart "tcp:127.0.0.1:$bt_port" \
    --timeout "${QEMU_TIMEOUT:-2400}" --monitor "$mon" --run "sleep 60" \
    --run "curl -s -o /tmp/steps.ion http://10.0.2.2:$((port + 1))/steps.ion" --run "ion /tmp/steps.ion" \
    > "$out_dir/app-$app-qemu.out" 2>&1
# Status 1 is expected: the helper quits QEMU (see above).
echo "qemu: status $?"
kill "$helper" 2>/dev/null
cp "$log" "$out_dir/app-$app-boot.log"
out="$(tr -d '\r' < "$out_dir/app-$app-boot.log" | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g; s/\x1b\][^\a]*\a//g')"
plog="$(cat "$partner_log")"

fail=0
check() { if [ "$2" = 0 ]; then echo "PASS $1"; else echo "FAIL $1"; fail=1; fi; }
part() { sed -n "/^$1\$/,/^$2\$/p" <<< "$out"; }
has() { part "$1" "$2" | grep -aqE "$3"; }
install="$(sed -n '/^INSTALL-STATUS/,/^INSTALL-END/p' <<< "$out")"
grep -aq "^INSTALL-STATUS 0" <<< "$install" && ! grep -aqi "error" <<< "$install"
check "pkg install rpi-desktop bluetooth-app" $?
has ENTRY ENTRY-END "^binary=/usr/bin/bluetooth-app"; check "launcher entry 53_bluetooth" $?
grep -aqE "^uid=[1-9][0-9]*\(user\)" <<< "$out"; check "the app runs as the normal user" $?
# btd switches the chip on at the first request.
has S0 S0e "^chip " && ! has S0 S0e "^[0-9]+ (classic|le) "; check "at the start: btd answers, no device" $?
grep -aq "^bluetooth-app: Pair: done" <<< "$out"; check "the app paired (Enter, Enter)" $?
has S1 S1e "^1 classic connected audio headphones Test headset$"; check "then: connected, the sound plays there" $?
grep -aq "^bluetooth-app: Disconnect(1): done" <<< "$out"; check "Disconnect in the app" $?
has S2 S2e "^1 classic held - headphones Test headset$"; check "then: held" $?
grep -aq "^bluetooth-app: Connect(1): done" <<< "$out"; check "Connect in the app" $?
has S3 S3e "^1 classic connected audio headphones Test headset$"; check "then: connected with the sound again" $?
grep -aq "^bluetooth-app: Forget(1): done" <<< "$out"; check "Forget in the app (Tab, Enter, Enter)" $?
! has S4 S4e "^[0-9]+ (classic|le) "; check "then: no device" $?
! grep -aq "^bluetooth-app: .*failed" <<< "$out"; check "no request failed" $?
! grep -aq "^APP-ENDED" <<< "$out" && has PS PS-END "bluetooth-app"; check "the app still runs at the end" $?
[ "$(grep -c "^headset: paired$" <<< "$plog")" -eq 1 ]; check "the headset was paired once" $?
[ "$(grep -c "^headset: a2dp started$" <<< "$plog")" -ge 2 ]; check "two streams: after pairing and after Connect" $?
[ "$(grep -c "^headset: disconnected" <<< "$plog")" -ge 2 ]; check "Disconnect and Forget ended the link" $?
! grep -aqE "([0-9A-Fa-f]{2}:){5}[0-9A-Fa-f]{2}" <<< "$(grep -a "^bluetooth-app:" <<< "$out")"
check "no address in the app's lines" $?
! grep -aqE "ended by signal SIG(SEGV|ABRT|BUS|ILL)|EXCEPTION RAISED|panicked|KERNEL PANIC" <<< "$out"
check "no crash" $?
for f in "$out_dir"/app-"$app"-*.ppm; do
    [ -f "$f" ] && command -v ffmpeg > /dev/null && ffmpeg -loglevel error -y -i "$f" "${f%.ppm}.png" && rm -f "$f"
done
grep -a "^bluetooth-app:" <<< "$out"
exit $fail
