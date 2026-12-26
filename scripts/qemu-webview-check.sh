#!/usr/bin/env bash
# QEMU check of webview-demo (redox-rpi#1229): the demo binary in an Orbital
# window on QEMU's raspi3b (1 GB, like the Pi 3B+), no GPU.
#   - install the desktop (rpi-desktop) from a package set, log in, start it
#   - install webview-demo and boa from the same package set and start
#     webview-demo; run a small script with boa
#   - screendump 1: the page; then wheel/keys scroll it, screendump 2
#   - memory (free) before and while it runs, its timing lines, no crash
#
# Card: redox-rpi's scripts/make-sdcard.sh --direct <img> --card-root (it is
# copied; the original stays as it is). Package set: redox-rpi's
# scripts/publish-pkg-repo.sh --flat with --closure rpi-desktop
# --closure webview-demo --closure boa.
#
# Usage: qemu-webview-check.sh <redox-rpi clone> <card image> <repo dir>
# PKG_PORT (default 18185) and the port after it are used on 127.0.0.1.
# Screendumps and logs go to <redox-rpi clone>/images/webview-*.
set -uo pipefail
clone="$(cd "${1:?redox-rpi clone}" && pwd)"
card="${2:?card image}"
repo="$(cd "${3:?repo dir}" && pwd)"
port="${PKG_PORT:-18185}"
[ -f "$repo/repo.toml" ] || { echo "$repo is not a flat repository" >&2; exit 2; }
work="$(mktemp -d)"
mkdir "$work/www"
cat > "$work/www/test.js" <<'JS'
function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
const t0 = Date.now(); const f = fib(20);
console.log("BOA-OK fib(20)=" + f + " in " + (Date.now() - t0) + " ms; " + JSON.stringify({ a: [1, 2] }));
JS
copy="$work/card.img"
cp "$card" "$copy"
read -r fat_start fat_sectors < <(partx -g -o START,SECTORS -n 1 "$copy")
dd if="$copy" of="$work/fat" bs=512 skip="$fat_start" count="$fat_sectors" status=none
mkdir "$work/fw"
mcopy -s -n -i "$work/fat" ::/ "$work/fw/" > /dev/null || { echo "cannot read the boot partition of $card" >&2; exit 2; }
mon="$work/monitor.sock"
log="$clone/images/qemu-test.log"
out_dir="$clone/images"
mkdir -p "$out_dir"
rm -f "$out_dir"/webview-*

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

steps="$work/www/steps.ion"
step() { printf '%s\n' "$1" >> "$steps"; }
echo "# webview" > "$steps"
step "echo \"flat http://10.0.2.2:$port\" > /etc/pkg.d/40_redox-rpi"
step "for p in [base base-initfs bootloader kernel relibc pkgutils]; echo \"\$p 10.0.2.2\" >> /tmp/hold; end"
step "cp /tmp/hold /etc/pkg/hold"
step "pkg --yes install rpi-desktop webview-demo boa &> /tmp/p.txt; echo INSTALL-STATUS \$?; tail -3 /tmp/p.txt; echo INSTALL-END"
step "ls -l /usr/bin/webview-demo /usr/bin/boa"
step "curl -s -o /tmp/test.js http://10.0.2.2:$((port + 1))/test.js; echo BOA-RUN; boa /tmp/test.js; echo BOA-RUN-END"
step "sleep 5; echo LOGIN-NOW; sleep 15"
step "desktop"
step "sleep 20; echo CLOSE-WELCOME; sleep 15"
step "echo MEM-BEFORE; free; echo MEM-BEFORE-END"
step "/usr/bin/webview-demo &> /tmp/app.txt &"
step "sleep 90"
step "echo MEM-RUNNING; free; ps; echo MEM-RUNNING-END"
step "echo SHOT1-NOW; sleep 15"
step "echo SCROLL-NOW; sleep 60"
step "echo SHOT2-NOW; sleep 15"
step "echo APP-PS; ps | grep webview-demo; echo APP-PS-END; echo APP-OUT; cat /tmp/app.txt; echo APP-OUT-END"

(
    marker LOGIN-NOW
    sendkeys r o o t ret; sleep 2; sendkeys p a s s w o r d ret
    marker CLOSE-WELCOME
    sleep 5
    sendkeys ret
    marker SHOT1-NOW
    monitor "screendump $out_dir/webview-1-page.ppm"
    marker SCROLL-NOW
    # Move the mouse into the window, then scroll down with keys.
    monitor "mouse_move 400 300" "wait 2" "mouse_button 1" "mouse_button 0"
    sendkeys pgdn
    marker SHOT2-NOW
    monitor "screendump $out_dir/webview-2-scrolled.ppm"
) &
helper=$!
"$clone/scripts/qemu-raspi3b.sh" --direct "$work/fw" --image "$copy" --usb-net \
    --timeout "${QEMU_TIMEOUT:-3600}" --monitor "$mon" --run "sleep 60" \
    --run "curl -s -o /tmp/steps.ion http://10.0.2.2:$((port + 1))/steps.ion" --run "ion /tmp/steps.ion; echo STEPS-DONE; sleep 5" \
    > "$out_dir/webview-qemu.out" 2>&1
echo "qemu: status $?"
kill "$helper" 2>/dev/null
cp "$log" "$out_dir/webview-boot.log"
out="$(tr -d '\r' < "$out_dir/webview-boot.log" | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g; s/\x1b\][^\a]*\a//g')"

fail=0
check() { if [ "$2" = 0 ]; then echo "PASS $1"; else echo "FAIL $1"; fail=1; fi; }
part() { sed -n "/^$2\$/,/^$2-END\$/p" <<< "$1"; }
grep -aq "^INSTALL-STATUS 0" <<< "$out"; check "pkg install rpi-desktop webview-demo boa" $?
part "$out" BOA-RUN | grep -aq "^BOA-OK fib(20)=6765"; check "boa runs a script" $?
part "$out" APP-PS | grep -aq webview-demo; check "webview-demo still runs at the end" $?
part "$out" APP-OUT | grep -aq "page parsed and laid out"; check "webview-demo parsed the page" $?
! grep -aqE "ended by signal SIG(SEGV|ABRT|BUS|ILL)|EXCEPTION RAISED|panicked" <<< "$out"
check "no crash" $?
for f in "$out_dir"/webview-*.ppm; do
    [ -f "$f" ] && command -v ffmpeg > /dev/null && ffmpeg -loglevel error -y -i "$f" "${f%.ppm}.png" && rm -f "$f"
done
echo "--- memory"; part "$out" MEM-BEFORE; part "$out" MEM-RUNNING
echo "--- boa"; part "$out" BOA-RUN
echo "--- app"; part "$out" APP-OUT
ls -la "$out_dir"/webview-* 2>/dev/null
exit $fail
