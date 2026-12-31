#!/usr/bin/env bash
# QEMU check: `pkg install` of the packages added to pi400-min-direct, from
# that repository as it is (served read-only on 127.0.0.1), on a card built
# from the same commit (be49c2ce). Prints PASS/FAIL per step.
# Usage: qemu-direct-install.sh <redox-rpi clone> <card image> <repo dir>
set -uo pipefail
clone="$(cd "${1:?clone}" && pwd)"
card="${2:?card}"
repo="$(cd "${3:?repo}" && pwd)"
port="${PKG_PORT:-18181}"
export DEVSH_PORT="${DEVSH_PORT:-12443}" SSH_PORT="${SSH_PORT:-12442}"
pkgs="calendar clock timetable confirm desktop-autologin desktop-autostart cosmic-edit nano tuxpaint"
work="$(mktemp -d)"
mkdir "$work/www" "$work/fw"
cp "$card" "$work/card.img"
read -r fs fn < <(partx -g -o START,SECTORS -n 1 "$work/card.img")
dd if="$work/card.img" of="$work/fat" bs=512 skip="$fs" count="$fn" status=none
mcopy -s -n -i "$work/fat" ::/ "$work/fw/" > /dev/null || exit 2
python3 -m http.server "$port" --bind 127.0.0.1 --directory "$repo" > "$work/h1.log" 2>&1 & h1=$!
python3 -m http.server "$((port + 1))" --bind 127.0.0.1 --directory "$work/www" > "$work/h2.log" 2>&1 & h2=$!
trap 'kill $h1 $h2 2>/dev/null; rm -rf "$work"' EXIT
s="$work/www/steps.ion"
cat > "$s" <<EOF
echo "flat http://10.0.2.2:$port" > /etc/pkg.d/40_redox-rpi
for p in [base base-initfs bootloader kernel relibc pkgutils]; echo "\$p 10.0.2.2" >> /tmp/hold; end
cp /tmp/hold /etc/pkg/hold
pkg --yes install rpi-desktop $pkgs &> /tmp/p.txt; echo INSTALL-STATUS \$?; tail -5 /tmp/p.txt; echo INSTALL-END
echo FILES; ls -l /usr/bin/calendar /usr/bin/clock /usr/bin/timetable /usr/bin/confirm /usr/bin/desktop-autologin /usr/bin/desktop-boot /usr/bin/cosmic-edit /usr/bin/nano /usr/bin/tuxpaint /usr/share/ui/apps/50_calendar /usr/share/ui/apps/51_timetable /usr/share/ui/apps/52_clock; echo FILES-END
echo NANO; nano --version; echo NANO-STATUS \$?; echo NANO-END
echo TUX; tuxpaint --version; echo TUX-STATUS \$?; echo TUX-END
echo LIST; pkg list 2>/dev/null | grep -E '^(calendar|clock|timetable|confirm|desktop-autologin|desktop-autostart|cosmic-edit|nano|tuxpaint|fribidi)'; echo LIST-END
EOF
"$clone/scripts/qemu-raspi3b.sh" --direct "$work/fw" --image "$work/card.img" --usb-net \
    --timeout 2400 --run "sleep 60" \
    --run "curl -s -o /tmp/steps.ion http://10.0.2.2:$((port + 1))/steps.ion" \
    --run "ion /tmp/steps.ion; echo STEPS-DONE; sleep 5" > "$(dirname "$0")/qemu-direct-run.out" 2>&1
echo "qemu status $?"
out="$(tr -d '\r' < "$clone/images/qemu-test.log" | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g')"
cp "$clone/images/qemu-test.log" "$(dirname "$0")/qemu-direct.log"
part() { sed -n "/^$1/,/^$1-END/p" <<< "$out"; }
fail=0
check() { if [ "$2" = 0 ]; then echo "PASS $1"; else echo "FAIL $1"; fail=1; fi; }
part INSTALL; part FILES; part NANO; part TUX
part INSTALL | grep -aq '^INSTALL-STATUS 0'; check "pkg install rpi-desktop $pkgs" $?
part FILES | grep -aq '/usr/bin/nano' && ! part FILES | grep -aq 'No such file'; check "files of every package are there" $?
part NANO | grep -aq '^NANO-STATUS 0'; check "nano runs (shared libraries load)" $?
part TUX | grep -aqiE 'tux ?paint'; check "tuxpaint starts (prints its version)" $?
! grep -aqE "ended by signal SIG(SEGV|ABRT|BUS|ILL)|panicked" <<< "$out"; check "no crash" $?
exit $fail
