#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Real VLC MPRIS, dummy audio, and Phosphor share only a private D-Bus session.
export PHOSPHOR_TEST_EXTERNAL=1
source "$(dirname "$0")/native-session.sh"
expect '.running == true'
export DBUS_SESSION_BUS_ADDRESS="$(cat "$OUT/session-bus")"
external_status() { timeout 2 playerctl -p vlc status; }
expect_external() {
    local wanted="$1"
    for ((i=0;i<60;i++)); do
        if [[ "$(external_status 2>/dev/null || true)" == "$wanted" ]]; then
            echo "PASS external player $wanted" | tee -a "$OUT/checks.log"
            return 0
        fi
        sleep .1
    done
    echo "FAIL external player did not become $wanted" >&2
    return 4
}
expect_external Playing
ID="$(ui windows | jq -r '.windows[]|select(.name=="Phosphor")|.id')"
printf 'IPC=%q\nWL=%q\nRT=%q\nID=%q\nAPP=%q\nSWAY=%q\n' "$IPC" "$WL" "$RT" "$ID" "$APP" "$SWAY" > "$OUT/rig.env"
ctl volume 0 >/dev/null
ctl capture on >/dev/null
expect '.capture.on == true and .player.track == null'
TARGET="$(probe | jq -r '.capture.target_id')"
for width in 980 640 480; do
    swaymsg -s "$IPC" "[con_id=$ID] resize set width $((width+4)) px height 644 px" >/dev/null
    sleep 1.3
    ui move "$ID" 450 300 >/dev/null
    ui screenshot "$ID" "$OUT/external-$width.png" >/dev/null
done
timeout 2 playerctl -p vlc metadata > "$OUT/metadata-first.txt"
ui click "$ID" 61 170 >/dev/null
expect_external Paused
sleep 1.3
ui move "$ID" 450 300 >/dev/null
ui screenshot "$ID" "$OUT/external-paused.png" >/dev/null
ui click "$ID" 61 170 >/dev/null
expect_external Playing
ui click "$ID" 96 170 >/dev/null
for ((i=0;i<60;i++)); do
    [[ "$(timeout 2 playerctl -p vlc metadata title)" != second* ]] || break
    sleep .1
done
[[ "$(timeout 2 playerctl -p vlc metadata title)" == second* ]]
timeout 2 playerctl -p vlc metadata > "$OUT/metadata-second.txt"
sleep 1.3
ui move "$ID" 450 300 >/dev/null
ui screenshot "$ID" "$OUT/external-next.png" >/dev/null
ui click "$ID" 27 170 >/dev/null
for ((i=0;i<60;i++)); do
    [[ "$(timeout 2 playerctl -p vlc metadata title)" != first* ]] || break
    sleep .1
done
[[ "$(timeout 2 playerctl -p vlc metadata title)" == first* ]]
echo 'PASS native external next and previous update real MPRIS metadata' | tee -a "$OUT/checks.log"
timeout 2 playerctl -p vlc stop
expect_external Stopped
sleep 1.3
ui move "$ID" 450 300 >/dev/null
ui screenshot "$ID" "$OUT/external-stopped.png" >/dev/null
ui click "$ID" 61 170 >/dev/null
expect_external Playing
ctl pause >/dev/null
expect_external Paused
ctl play >/dev/null
expect_external Playing
# A local file still owns the buttons even while capturing the external player.
ctl open "$OUT/first.wav" >/dev/null
expect '.player.track != null and .volume == 0'
ctl target "$TARGET" >/dev/null
expect '.player.paused and .capture.on'
ui click "$ID" 61 170 >/dev/null
expect '.player.paused == false and .player.track != null'
expect_external Playing
ui screenshot "$ID" "$OUT/local-ownership.png" >/dev/null
echo 'PASS local transport resumes local playback without pausing the external player' | tee -a "$OUT/checks.log"
