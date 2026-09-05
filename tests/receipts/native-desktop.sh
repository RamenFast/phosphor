#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Native Wayland acceptance. No real desktop window or settings are used.
set -euo pipefail
BIN="$(realpath "${1:-target/debug/phosphor}")"
OUT="${2:?Pass a new receipt directory under task scratch}"
[[ ! -e "$OUT" ]] || { echo 'Use a new receipt directory.' >&2; exit 3; }
mkdir -p "$OUT/home/.config/phosphor"
OUT="$(realpath "$OUT")"
REAL_RT="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
RT="$(mktemp -d "$REAL_RT/phos-ui.XXXXXX")"
COMPOSITOR="${PHOSPHOR_TEST_SWAY:-/opt/swayfx-ux/bin/sway}"
for command in jq swaymsg desktop-ui ffmpeg dbus-run-session setsid timeout; do
    command -v "$command" >/dev/null || { echo "Missing $command" >&2; exit 2; }
done
APP='' SWAY='' IPC='' WL=''
cleanup() {
    if [[ -S "$RT/phosphor/ctl.sock" ]]; then
        PHOSPHOR_CTL_SOCKET="$RT/phosphor/ctl.sock" timeout 3 "$BIN" ctl quit >/dev/null 2>&1 || true
    fi
    if [[ -n "$APP" ]]; then
        for ((i=0;i<20;i++)); do
            kill -0 "$APP" 2>/dev/null || break
            sleep 0.1
        done
        # The private session includes portal and accessibility services.
        # Killing only dbus-run-session can orphan them on an early failure.
        kill -- "-$APP" 2>/dev/null || true
    fi
    [[ -z "$SWAY" ]] || kill "$SWAY" 2>/dev/null || true
    wait 2>/dev/null || true
}
trap cleanup EXIT
cat > "$OUT/sway.conf" <<'CONF'
output HEADLESS-1 mode 2560x1440
output * bg #18141e solid_color
xwayland disable
seat seat0 fallback true
focus_follows_mouse no
font monospace 12
for_window [app_id="phosphor"] floating enable, border pixel 2
CONF
printf '{"playback_volume":0,"renderer":"%s","cairo_resolution":1.0,"window_width":980,"window_height":640}' "${PHOSPHOR_TEST_RENDERER:-gl}" > "$OUT/home/.config/phosphor/settings.json"
env -u DISPLAY -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u SWAYSOCK \
    XDG_RUNTIME_DIR="$RT" WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    LD_LIBRARY_PATH=/opt/swayfx-ux/lib/x86_64-linux-gnu:/opt/swayfx-ux/lib \
    "$COMPOSITOR" -c "$OUT/sway.conf" > "$OUT/compositor.log" 2>&1 &
SWAY=$!
for ((i=0;i<100;i++)); do
    IPC="$RT/sway-ipc.$(id -u).$SWAY.sock"
    WL="$(find "$RT" -maxdepth 1 -type s -name 'wayland-*' | head -1)"
    [[ ! -S "$IPC" || ! -S "$WL" ]] || break
    kill -0 "$SWAY"
    sleep 0.1
done
export PHOSPHOR_CTL_SOCKET="$RT/phosphor/ctl.sock"
env -u DISPLAY -u WAYLAND_SOCKET -u LD_LIBRARY_PATH HOME="$OUT/home" \
    XDG_CONFIG_HOME="$OUT/home/.config" XDG_RUNTIME_DIR="$RT" WAYLAND_DISPLAY="$WL" \
    PIPEWIRE_RUNTIME_DIR="$REAL_RT" PULSE_SERVER="unix:$REAL_RT/pulse/native" \
    PHOSPHOR_NO_SINGLE_INSTANCE=1 PHOSPHOR_GEOM_LOG=1 \
    setsid dbus-run-session -- "$BIN" > "$OUT/app.log" 2>&1 &
APP=$!
ui() { desktop-ui --socket "$IPC" --wayland "$WL" "$@"; }
ctl() { "$BIN" ctl "$@" --json; }
probe() { "$BIN" probe --json; }
expect() {
    local filter="$1"
    for ((j=0;j<100;j++)); do
        if probe > "$OUT/state.json" 2>/dev/null && jq -e "$filter" "$OUT/state.json" >/dev/null; then
            printf 'PASS %s\n' "$filter" | tee -a "$OUT/checks.log"
            return 0
        fi
        sleep 0.1
    done
    printf 'FAIL %s\n' "$filter" >&2
    return 1
}
expect '.running == true'
ui check > "$OUT/preflight.json"
ID="$(ui windows | jq -r '.windows[]|select(.name=="Phosphor")|.id')"
printf 'IPC=%q\nWL=%q\nRT=%q\nID=%q\nAPP=%q\nSWAY=%q\n' "$IPC" "$WL" "$RT" "$ID" "$APP" "$SWAY" > "$OUT/rig.env"
ctl volume 0 >/dev/null
ctl capture off >/dev/null
expect '.capture.on == false and .volume == 0'
ui screenshot "$ID" "$OUT/initial.png" >/dev/null
# First focus and activation use actual native keyboard events.
ui key "$ID" Tab >/dev/null
ui screenshot "$ID" "$OUT/focus-live.png" >/dev/null
ui key "$ID" Return >/dev/null
expect '.capture.on == true'
ui key "$ID" space >/dev/null
expect '.capture.on == false'
ui click "$ID" 510 300 right >/dev/null
MENU=''
for ((i=0;i<100;i++)); do
    MENU="$(ui windows | jq -r '.windows[]|select(.name=="phosphor-menu")|.id')"
    [[ -z "$MENU" ]] || break
    sleep 0.1
done
[[ -n "$MENU" ]]
ui screenshot "$MENU" "$OUT/popup.png" >/dev/null
ui click "$MENU" 65 20 >/dev/null
expect '.capture.on == true'
[[ "$(ui windows | jq '[.windows[]|select(.name=="phosphor-menu")]|length')" == 0 ]]
ctl capture off >/dev/null
# Parser rejections must never turn into successful gestures.
set +e
ui click "$ID" 10 10 move > "$OUT/reject-click-move.json"; code=$?
set -e
[[ "$code" == 3 ]] && jq -e '.status=="error" and .fix' "$OUT/reject-click-move.json" >/dev/null
set +e
ui click "$ID" 999999 10 > "$OUT/reject-outside.json"; code=$?
set -e
[[ "$code" == 3 ]]
# Repeated rapid styles finish without a subsequent pointer nudge.
ctl theme Amber >/dev/null
ctl theme 'Ice Blue' >/dev/null
expect '.theme == "Ice Blue"'
sleep 1
ui screenshot "$ID" "$OUT/final-style.png" >/dev/null
for width in 980 640 480; do
    swaymsg -s "$IPC" "[con_id=$ID] resize set width $((width+4)) px height 644 px" >/dev/null
    sleep 0.3
    ui screenshot "$ID" "$OUT/layout-$width.png" >/dev/null
done
# Numeric edit keeps its identity across a responsive layout change.
ui click "$ID" 190 102 >/dev/null
ui type "$ID" -- '--json' >/dev/null
ui screenshot "$ID" "$OUT/literal-text.png" >/dev/null
ui key "$ID" Escape >/dev/null
ui click "$ID" 190 102 >/dev/null
ui type "$ID" 2.5 >/dev/null
swaymsg -s "$IPC" "[con_id=$ID] resize set width 644 px height 644 px" >/dev/null
ui key "$ID" Return >/dev/null
expect '.gain.setting == 2.5 and .window.mini == false'
# Muted local audio exercises the transport and long filename layout.
TRACK="$OUT/A long instrument recording with a filename that must not hide the seek controls.wav"
ffmpeg -v error -f lavfi -i 'sine=frequency=440:sample_rate=48000:duration=120' -ac 2 "$TRACK"
ctl open "$TRACK" >/dev/null
expect '.player.track != null and .volume == 0'
ctl pause >/dev/null
for width in 980 640 480; do
    swaymsg -s "$IPC" "[con_id=$ID] resize set width $((width+4)) px height 644 px" >/dev/null
    sleep 0.3
    ui screenshot "$ID" "$OUT/transport-$width.png" >/dev/null
done
# The final screenshot above locates the seek axis at y=236 in the 480px layout.
ui drag "$ID" 20 236 104 236 >/dev/null
expect '.player.position_seconds > 26 and .player.position_seconds < 34 and .player.paused'
ui drag "$ID" 104 236 276 236 >/dev/null
expect '.player.position_seconds > 85 and .player.position_seconds < 95 and .player.paused'
ui screenshot "$ID" "$OUT/seek-drag.png" >/dev/null
ctl gain auto >/dev/null
ctl play >/dev/null
expect '.gain.auto == true and .gain.effective > 3 and .gain.setting == 2.5'
ui screenshot "$ID" "$OUT/live-tone.png" >/dev/null
ctl pause >/dev/null
ui screenshot "$ID" "$OUT/auto-gain.png" >/dev/null
ui click "$ID" 320 400 right >/dev/null
MENU=''
for ((i=0;i<100;i++)); do
    MENU="$(ui windows | jq -r '.windows[]|select(.name=="phosphor-menu")|.id')"
    [[ -z "$MENU" ]] || break
    sleep 0.1
done
[[ -n "$MENU" ]]
ui screenshot "$MENU" "$OUT/auto-menu.png" >/dev/null
# A loaded WAV adds four 32px transport/export rows above AUTO.
ui click "$MENU" 14 460 >/dev/null
expect '.gain.auto == false and .gain.setting == 2.5'
ui screenshot "$ID" "$OUT/manual-gain-restored.png" >/dev/null
ui key "$ID" F11 >/dev/null
expect '.window.fullscreen == true'
ui key "$ID" F11 >/dev/null
expect '.window.fullscreen == false'
ui key "$ID" m >/dev/null
expect '.window.mini == true'
for ((i=0;i<80;i++)); do
    if ui inspect "$ID" | jq -e '.window.window_rect.width == 280 and .window.window_rect.height == 280' >/dev/null; then break; fi
    sleep 0.1
done
ui inspect "$ID" | jq -e '.window.window_rect.width == 280 and .window.window_rect.height == 280' >/dev/null
ui key "$ID" m >/dev/null
expect '.window.mini == false'
geometry_ok=0
for ((i=0;i<80;i++)); do
    if ui inspect "$ID" | jq -e '.window.window_rect.width == 480 and .window.window_rect.height == 640' >/dev/null; then
        geometry_ok=1
        break
    fi
    sleep 0.1
done
((geometry_ok)) || { echo 'FAIL mini restore did not recover actual 480x640 client geometry' >&2; exit 4; }
echo 'PASS native mini restores actual client geometry' | tee -a "$OUT/checks.log"
# Focused slider arrows and bare-scope camera arrows have separate owners.
ctl mode helix >/dev/null
ui click "$ID" 400 400 >/dev/null
ui key "$ID" Right >/dev/null
probe > "$OUT/camera-bare-before.json"
ui key "$ID" Right >/dev/null
probe > "$OUT/camera-bare-after.json"
jq -se '((.[1].camera.yaw - .[0].camera.yaw) - 0.1 | fabs) < 0.0001
    and .[0].gain == .[1].gain' "$OUT"/camera-bare-{before,after}.json >/dev/null
ui click "$ID" 190 102 >/dev/null
ui key "$ID" Shift+Tab >/dev/null
probe > "$OUT/camera-slider-before.json"
ui key "$ID" Left >/dev/null
probe > "$OUT/camera-slider-after.json"
jq -se '.[0].camera == .[1].camera and .[1].gain.setting < .[0].gain.setting' \
    "$OUT"/camera-slider-{before,after}.json >/dev/null
ui screenshot "$ID" "$OUT/arrow-focus.png" >/dev/null
echo 'PASS focused Gain arrow changes gain only, bare-scope arrow changes camera only' | tee -a "$OUT/checks.log"
ctl gain 2.5 >/dev/null
ctl mode xy >/dev/null
# A short normal window reserves scope space and exposes seek through a real wheel.
swaymsg -s "$IPC" "[con_id=$ID] resize set width 484 px height 244 px" >/dev/null
sleep 0.3
ui screenshot "$ID" "$OUT/short-before-scroll.png" >/dev/null
for steps in 0 101 -101 NaN 1.5; do
    set +e
    ui scroll "$ID" 250 90 "$steps" > "$OUT/reject-scroll-$steps.json"; code=$?
    set -e
    [[ "$code" == 3 ]]
done
ui scroll "$ID" 250 90 8 > "$OUT/scroll-down.json"
sleep 0.4
ui screenshot "$ID" "$OUT/short-after-scroll.png" >/dev/null
ui drag "$ID" 276 108 104 108 >/dev/null
expect '.player.position_seconds > 26 and .player.position_seconds < 34 and .player.paused'
ui scroll "$ID" 250 90 -8 > "$OUT/scroll-up.json"
sleep 0.4
ui screenshot "$ID" "$OUT/short-restored.png" >/dev/null
ui scroll "$ID" 250 90 1 >/dev/null
sleep 0.4
ui click "$ID" 444 96 >/dev/null
ui screenshot "$ID" "$OUT/short-settings-open.png" >/dev/null
ui click "$ID" 444 96 >/dev/null
ui scroll "$ID" 250 90 -8 >/dev/null
swaymsg -s "$IPC" "[con_id=$ID] resize set width 484 px height 644 px" >/dev/null
sleep 0.3
echo 'PASS real wheel reveals short-window seek, real drag seeks, reverse wheel restores acquisition' | tee -a "$OUT/checks.log"
if [[ -n "${PHOSPHOR_TEST_DESKTOP_TOGGLE:-}" ]]; then
    before_toggle_pid="$(probe | jq -r '.pid')"
    toggle() {
        env SWAYSOCK="$IPC" WAYLAND_DISPLAY="$WL" XDG_RUNTIME_DIR="$RT" \
            HOME="$OUT/home" XDG_CONFIG_HOME="$OUT/home/.config" \
            PATH="$(dirname "$BIN"):$PATH" "$PHOSPHOR_TEST_DESKTOP_TOGGLE" "$@" --json
    }
    toggle toggle > "$OUT/desktop-hide.json"
    jq -e '.action == "hidden" and .visible == false' "$OUT/desktop-hide.json" >/dev/null
    toggle status | jq -e '.visible == false' >/dev/null
    toggle toggle > "$OUT/desktop-show.json"
    jq -e '.action == "shown" and .visible == true' "$OUT/desktop-show.json" >/dev/null
    toggle status | jq -e '.visible == true' >/dev/null
    expect '.running == true'
    [[ "$(probe | jq -r '.pid')" == "$before_toggle_pid" ]]
    echo 'PASS existing desktop toggle hides and restores the same private instance' | tee -a "$OUT/checks.log"
fi
ui windows > "$OUT/final-windows.json"
printf 'JCODE_PROGRESS {"message":"Native desktop gestures passed. Screenshots need visual review.","percent":100}\n'
if [[ "${PHOSPHOR_TEST_HOLD:-0}" == 1 ]]; then
    echo "Private rig available: $OUT/rig.env"
    sleep 480
fi
