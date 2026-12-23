#!/usr/bin/env bash
# QEMU check for confirm (#11), the yes/no dialog, on a card without the
# desktop: `pkg install rpi-desktop confirm`, then in the desktop
#   A: confirm poweroff, Enter       -> exit status 0 (screendump 1)
#   B: confirm restart, Esc          -> exit status 1 (screendump 2)
#   C: confirm "own question", Tab Enter (No is marked) -> exit status 1
# Keys are typed with QEMU's sendkey. Nothing is powered off: confirm only
# answers.
#
# Card and package set as for qemu-app-check.sh.
# Usage: qemu-confirm-check.sh <redox-rpi clone> <card image> <repo dir>
# Screendumps and the console log go to <redox-rpi clone>/images/app-confirm-*.
set -uo pipefail
clone="$(cd "${1:?redox-rpi clone}" && pwd)"
card="${2:?card image}"
repo="$(cd "${3:?repo dir}" && pwd)"
app=confirm
port="${PKG_PORT:-18175}"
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

# Steps as an ion script the card fetches.
steps="$work/www/steps.ion"
step() { printf '%s\n' "$1" >> "$steps"; }
echo "# confirm" > "$steps"
step "echo \"flat http://10.0.2.2:$port\" > /etc/pkg.d/40_redox-rpi"
step "for p in [base base-initfs bootloader kernel relibc pkgutils]; echo \"\$p 10.0.2.2\" >> /tmp/hold; end"
step "cp /tmp/hold /etc/pkg/hold"
step "pkg --yes install rpi-desktop confirm &> /tmp/p.txt; echo INSTALL-STATUS \$?; tail -3 /tmp/p.txt; echo INSTALL-END"
step "ls -l /usr/bin/confirm; echo LANGINFO; cat /etc/keymap; echo LANGINFO-END"
step "sleep 5; echo LOGIN-NOW; sleep 15"
step "desktop"
step "sleep 20; echo CLOSE-WELCOME; sleep 15"
step "echo RUN-A; /usr/bin/confirm poweroff; echo \"EXIT-A \$?\""
step "echo RUN-B; /usr/bin/confirm restart; echo \"EXIT-B \$?\""
step "echo RUN-C; /usr/bin/confirm --yes Delete \"Delete it all?\"; echo \"EXIT-C \$?\""
step "echo RUN-D; /usr/bin/confirm --bogus; echo \"EXIT-D \$?\""

(
    marker LOGIN-NOW
    sendkeys r o o t ret; sleep 2; sendkeys p a s s w o r d ret
    marker CLOSE-WELCOME
    sleep 5
    sendkeys ret
    marker RUN-A; sleep 15
    monitor "screendump $out_dir/app-confirm-1-poweroff.ppm"
    sendkeys ret
    marker RUN-B; sleep 15
    monitor "screendump $out_dir/app-confirm-2-restart.ppm"
    sendkeys esc
    marker RUN-C; sleep 15
    sendkeys tab
    monitor "screendump $out_dir/app-confirm-3-question-no-marked.ppm"
    sendkeys ret
) &
helper=$!
"$clone/scripts/qemu-raspi3b.sh" --direct "$work/fw" --image "$copy" --usb-net \
    --timeout "${QEMU_TIMEOUT:-2400}" --monitor "$mon" --run "sleep 60" \
    --run "curl -s -o /tmp/steps.ion http://10.0.2.2:$((port + 1))/steps.ion" --run "ion /tmp/steps.ion; echo STEPS-DONE; sleep 5" \
    > "$out_dir/app-confirm-qemu.out" 2>&1
echo "qemu: status $?"
kill "$helper" 2>/dev/null
cp "$log" "$out_dir/app-confirm-boot.log"
out="$(tr -d '\r' < "$out_dir/app-confirm-boot.log" | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g; s/\x1b\][^\a]*\a//g')"

fail=0
check() { if [ "$2" = 0 ]; then echo "PASS $1"; else echo "FAIL $1"; fail=1; fi; }
sed -n '/^INSTALL-STATUS/,/^INSTALL-END/p' <<< "$out" | grep -aq "^INSTALL-STATUS 0" &&
    ! sed -n '/^INSTALL-STATUS/,/^INSTALL-END/p' <<< "$out" | grep -aqi "error"
check "pkg install rpi-desktop confirm" $?
grep -aq "^EXIT-A 0$" <<< "$out"; check "confirm poweroff, Enter: exit 0 (yes)" $?
grep -aq "^EXIT-B 1$" <<< "$out"; check "confirm restart, Esc: exit 1 (no)" $?
grep -aq "^EXIT-C 1$" <<< "$out"; check "own question, Tab Enter: exit 1 (no)" $?
grep -aq "^EXIT-D 2$" <<< "$out"; check "a wrong option: exit 2" $?
! grep -aqE "ended by signal SIG(SEGV|ABRT|BUS|ILL)|EXCEPTION RAISED|panicked" <<< "$out"
check "no crash" $?
for f in "$out_dir"/app-confirm-*.ppm; do
    [ -f "$f" ] && command -v ffmpeg > /dev/null && ffmpeg -loglevel error -y -i "$f" "${f%.ppm}.png" && rm -f "$f"
done
grep -a "^EXIT-" <<< "$out"
exit $fail
