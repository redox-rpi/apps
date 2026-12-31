set -x
cd ~/rpi-project/apps-desk/redox-rpi
scripts/with-build-lock.sh nice -n 10 scripts/build-image.sh --sdcard --keymap de --no-test-experiments --experiment rpi-fb --experiment sound --experiment pkg-hold --experiment pkg-repo --experiment desktop-via-pkg --pkg-only orbital --pkg-only desktop --pkg-only apps-desk > ../build3.log 2>&1 || exit 1
rm -rf ../testrepo
nice -n 10 scripts/publish-pkg-repo.sh --flat --out ../testrepo --closure rpi-desktop --closure calendar --closure timetable > ../publish.log 2>&1 || exit 2
nice -n 10 scripts/make-sdcard.sh --direct upstream/redox/build/aarch64/sdcard/harddrive.img --card-root --root-free 512 --keymap de --out ../card.img > ../card.log 2>&1 || exit 3
cd ..
for a in calendar timetable; do nice -n 10 apps/scripts/qemu-app-check.sh redox-rpi card.img testrepo $a > qemu-$a.log 2>&1; echo "$a EXIT $?"; done
