set -x
cd ~/rpi-project/apps-desk/redox-rpi-direct
scripts/with-build-lock.sh nice -n 10 scripts/build-image.sh --sdcard --keymap de --no-test-experiments --experiment rpi-fb --experiment pkg-hold --experiment pkg-repo --experiment desktop-via-pkg --pkg-only orbital --pkg-only orbital-apps --pkg-only cosmic-apps-source --pkg-only desktop --pkg-only desktop-autologin --pkg-only desktop-autostart --pkg-only sdl1-orbital --pkg-only tuxtype --pkg-only tuxpaint --pkg-only apps-direct > ../build-direct.log 2>&1 || exit 1
rm -rf ../testrepo-direct
nice -n 10 scripts/publish-pkg-repo.sh --flat --out ../testrepo-direct --closure calendar --closure timetable --closure clock --closure confirm --closure desktop-autologin --closure desktop-autostart --closure cosmic-edit --closure nano --closure tuxpaint > ../publish-direct.log 2>&1 || exit 2
echo DONE
