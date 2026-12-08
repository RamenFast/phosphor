#!/bin/bash
# launched by the stage's `swaymsg exec`; isolated HOME, runtime dir, D-Bus.
A=/home/ben/.hermes/cache/scratch/phosphor-pass/a
WD=${1:?absolute wayland socket}
TAG=${2:-run}
export HOME=$A/home
export XDG_RUNTIME_DIR=/run/user/1000/pa
export WAYLAND_DISPLAY=$WD
export PIPEWIRE_RUNTIME_DIR=/run/user/1000
export PHOSPHOR_CTL_SOCKET=/run/user/1000/pa/phosphor/ctl.sock
unset DISPLAY LD_LIBRARY_PATH XDG_STATE_HOME DBUS_SESSION_BUS_ADDRESS
cd "$A"
echo $$ > "$A/logs/phosphor.$TAG.pid"
exec dbus-run-session -- /usr/bin/phosphor --fps-log \
  > "$A/logs/phosphor.$TAG.out" 2> "$A/logs/phosphor.$TAG.err"
