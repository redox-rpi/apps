set -x
cd ~/rpi-project/apps-desk/redox-rpi
scripts/with-build-lock.sh nice -n 10 scripts/build-image.sh --sdcard --keymap de --no-test-experiments --experiment rpi-fb --experiment sound --experiment pkg-hold --experiment pkg-repo --experiment desktop-via-pkg --pkg-only orbital --pkg-only desktop --pkg-only apps-desk > ../build-confirm.log 2>&1 || exit 1
rm -rf ../testrepo-confirm
nice -n 10 scripts/publish-pkg-repo.sh --flat --out ../testrepo-confirm --closure rpi-desktop --closure confirm > ../publish-confirm.log 2>&1 || exit 2
cd ..
nice -n 10 apps/scripts/qemu-confirm-check.sh redox-rpi card.img testrepo-confirm > qemu-confirm.log 2>&1; echo "confirm EXIT $?"
