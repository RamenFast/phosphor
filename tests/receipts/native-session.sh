#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Shared native session setup. Source from a receipt script, do not run alone.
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
if [[ "${PHOSPHOR_TEST_EXTERNAL:-0}" == 1 ]]; then
    for command in cvlc playerctl; do
        command -v "$command" >/dev/null || { echo "Missing $command" >&2; exit 2; }
    done
    for name in first second; do
        ffmpeg -v error -f lavfi -i 'sine=frequency=440:sample_rate=48000:duration=120' -ac 2 \
            -metadata title="$name external track with a deliberately long metadata title that must not hide transport commands or player identity in a narrow native window" \
            -metadata artist='External artist with a long descriptive name' "$OUT/$name.wav"
    done
fi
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
    setsid dbus-run-session -- bash -c '
        printf "%s\n" "$DBUS_SESSION_BUS_ADDRESS" > "$2/session-bus"
        if [[ "${PHOSPHOR_TEST_EXTERNAL:-0}" == 1 ]]; then
            cvlc --intf dummy --extraintf dbus --aout adummy --no-video --no-one-instance \
                --no-media-library --no-metadata-network-access "$2/first.wav" "$2/second.wav" \
                > "$2/vlc.log" 2>&1 &
        fi
        exec "$1"
    ' _ "$BIN" "$OUT" > "$OUT/app.log" 2>&1 &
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
