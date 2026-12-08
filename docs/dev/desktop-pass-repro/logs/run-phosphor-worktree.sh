#!/bin/bash
# launched by the stage's `swaymsg exec`; isolated HOME, runtime dir, D-Bus. Worktree release build.
A=/home/ben/.hermes/cache/scratch/phosphor-pass/p
WD=${1:?absolute wayland socket}
TAG=${2:-run}
export HOME=$A/home
mkdir -p /run/user/1000/pp
export XDG_RUNTIME_DIR=/run/user/1000/pp
export WAYLAND_DISPLAY=$WD
export PIPEWIRE_RUNTIME_DIR=/run/user/1000
export PHOSPHOR_CTL_SOCKET=/run/user/1000/pp/phosphor/ctl.sock
export PHOSPHOR_GEOM_LOG=1
unset DISPLAY LD_LIBRARY_PATH XDG_STATE_HOME DBUS_SESSION_BUS_ADDRESS
cd "$A"
echo $$ > "$A/logs/phosphor.$TAG.pid"
exec dbus-run-session -- /home/ben/.local/bin/nexus-bg /home/ben/Dev/builds/wt/phosphor-pass/target/release/phosphor --fps-log \
  > "$A/logs/phosphor.$TAG.out" 2> "$A/logs/phosphor.$TAG.err"
