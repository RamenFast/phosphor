# Sourced. Private headless SwayFX (Ben's build) stage on the R9700, gles2.
#   stage_up   -> exports WAYLAND_DISPLAY, SWAYSOCK, XDISP; unsets DISPLAY
#   stage_down
A=/home/ben/.hermes/cache/scratch/phosphor-pass/a
UNIT=phos-stage-a

stage_down() { systemctl --user stop "$UNIT" 2>/dev/null || true; }

stage_up() {
  local before after pid sock= mark
  stage_down
  mkdir -p "$A/state"
  before=$(ls "/run/user/$UID" | grep -E '^wayland-[0-9]+$' | sort)
  systemd-run --user --quiet --unit="$UNIT" --collect \
    env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u DISPLAY -u SWAYSOCK \
    LD_LIBRARY_PATH=/opt/swayfx-nexus/lib/x86_64-linux-gnu \
    XDG_STATE_HOME="$A/state" \
    WLR_BACKENDS=headless WLR_RENDERER=gles2 WLR_RENDER_DRM_DEVICE=/dev/dri/renderD128 \
    WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 \
    /opt/swayfx-nexus/bin/sway --unsupported-gpu -c "$A/stage-sway.conf"
  for _ in $(seq 150); do
    pid=$(systemctl --user show -p MainPID --value "$UNIT")
    after=$(ls "/run/user/$UID" | grep -E '^wayland-[0-9]+$' | sort)
    WAYLAND_DISPLAY=$(comm -13 <(echo "$before") <(echo "$after") | head -1)
    if [[ -S /run/user/$UID/sway-ipc.$UID.$pid.sock && -n $WAYLAND_DISPLAY ]]; then
      sock=/run/user/$UID/sway-ipc.$UID.$pid.sock; break
    fi
    sleep 0.1
  done
  [[ -n $sock && $WAYLAND_DISPLAY != wayland-1 ]] || { echo "private stage did not come up"; return 1; }
  export SWAYSOCK=$sock WAYLAND_DISPLAY
  unset DISPLAY
  [[ $(swaymsg -t get_outputs) == *HEADLESS-1* ]] || { echo "not a headless stage"; unset SWAYSOCK WAYLAND_DISPLAY; return 1; }
  mark=$A/stage.display; rm -f "$mark"
  swaymsg exec "echo \$DISPLAY > $mark" >/dev/null
  for _ in $(seq 50); do [[ -s $mark ]] && break; sleep 0.1; done
  XDISP=$(cat "$mark"); export XDISP
  echo "private stage $UNIT: $WAYLAND_DISPLAY  xwayland $XDISP  (sway pid $pid)  ipc $SWAYSOCK"
}
