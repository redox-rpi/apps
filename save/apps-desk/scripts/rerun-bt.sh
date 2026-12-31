set -x
cd ~/rpi-project/apps-desk/redox-rpi
scripts/with-build-lock.sh nice -n 10 scripts/build-image.sh --sdcard --keymap de --no-test-experiments --experiment rpi-fb --experiment sound --experiment btaudio --experiment bluetooth --experiment pkg-hold --experiment pkg-repo --experiment desktop-via-pkg --pkg-only orbital --pkg-only desktop --pkg-only apps-desk > ../build-bt.log 2>&1 || exit 1
rm -rf ../testrepo-bt
nice -n 10 scripts/publish-pkg-repo.sh --flat --out ../testrepo-bt --closure rpi-desktop --closure bluetooth-app > ../publish-bt.log 2>&1 || exit 2
nice -n 10 scripts/make-sdcard.sh --direct upstream/redox/build/aarch64/sdcard/harddrive.img --card-root --root-free 512 --keymap de --out ../card-bt.img > ../card-bt.log 2>&1 || exit 3
echo BUILD-OK
