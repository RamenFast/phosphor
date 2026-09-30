---
name: desktop-ui
description: "Sway windows, screenshots, clicks, keys; GUI tests without focus theft (private compositor, Xvfb). Verify via app state."
---

# Native desktop UI control

Read [[ben-context-standards]] and [[computer-use]] first. This capability belongs to the root coordinator.
The versioned source lives at `phosphor/tools/desktop-ui`. `install.sh` installs its PATH entry and assistant skill links.
`concourse-node.json` defines its Concourse card. Register that node in the existing registry without replacing other entries.

## Vision

Operate the real interface, identify the exact target, and verify what changed. A screenshot alone does not prove a button works.
Use app semantics for setup and state checks. Use actual gestures when testing the human interaction path.

## Choose the surface

1. Discover the current desktop and running compositor. Do not assume Cinnamon or the first `sway` binary on PATH.
2. Read the application skill and schema. Phosphor has [[phosphor]], `probe`, `ctl`, and `tap`.
3. Use the compositor tree for window IDs, app IDs, focus, client geometry, and fullscreen state.
4. Use an accessibility tree when the application exposes one through AT-SPI. egui does not expose widgets merely because Sway can see its window.
5. For missing widget semantics, capture the target and use relative client coordinates. Verify the resulting app state.
6. Do not duplicate the planned project semantic interface. Phosphor Action Lens owns domain actions.

## Contract

`desktop-ui schema` describes the installed helper. Every response is JSON with `{status,tool,version,ts}`.
Errors include `error` and `fix`. Exits are 0 completed, 2 unavailable, 3 bad arguments, and 4 runtime failure.

The helper requires an explicit Sway IPC socket. Input and screenshots also require the matching Wayland socket.

It verifies that both sockets belong to the same compositor process. It removes inherited `WAYLAND_SOCKET` before Wayland client commands.
Input targets an exact container ID, never an ambiguous title. Coordinates are logical client pixels, not decorated-window coordinates.

Input focuses that target. It does not silently refocus some other window afterward.

```bash
desktop-ui windows --socket "$SWAYSOCK"
desktop-ui check --socket "$IPC" --wayland "$WL"
desktop-ui inspect 5 --socket "$IPC"
desktop-ui screenshot 5 /path/new-before.png --socket "$IPC" --wayland "$WL"
desktop-ui click 5 34 16 left --socket "$IPC" --wayland "$WL"
desktop-ui drag 5 20 236 276 236 --socket "$IPC" --wayland "$WL"
desktop-ui scroll 5 250 90 6 --socket "$IPC" --wayland "$WL"
desktop-ui key 5 Tab --socket "$IPC" --wayland "$WL"
desktop-ui key 5 Shift+Tab --socket "$IPC" --wayland "$WL"
desktop-ui key 5 Return --socket "$IPC" --wayland "$WL"
desktop-ui type 5 '1.5' --socket "$IPC" --wayland "$WL"
desktop-ui --socket "$IPC" --wayland "$WL" type 5 -- '--json'
```

Put global flags before `--` when typing option-like text.
Scroll steps are signed wheel detents: positive scrolls down, negative scrolls up. Each command accepts 1 through 100 detents.

`IPC` and `WL` above are selected live sockets. `5` is an example, not a remembered target.
Screenshot PNGs have scale 1 and a JSON sidecar with SHA-256 and target geometry. Existing files are not overwritten.
A crop can contain an overlapping window. Inspect the image before treating it as the intended surface.

An input acknowledgment carries `ui_verified:false`. After each meaningful gesture:

1. Check the semantic postcondition, such as `probe.mode == "helix"`.
2. Capture the rendered result if the claim is visual.
3. Re-read window IDs and geometry after menus, resize, mini, fullscreen, or focus changes.
4. If the postcondition fails, inspect events and source before repeating the gesture.

## Native isolation

Use a private headless Sway instance for Wayland acceptance. Xvfb proves X11 behavior, not Wayland behavior.
Do not load the full desktop compositor config into a test instance. It can start desktop services and bind physical devices.

A minimal test config:

```text
output HEADLESS-1 mode 2560x1440
output * bg #18141e solid_color
xwayland disable
seat seat0 fallback true
focus_follows_mouse no
for_window [app_id="phosphor"] floating enable, border pixel 2
```

Select a short private runtime directory under `/run/user/$UID`. Keep settings, captures, logs, and build artifacts in task scratch.
Start the exact compositor binary with `WLR_BACKENDS=headless`, `WLR_LIBINPUT_NO_DEVICES=1`, and `WLR_RENDERER=pixman`.
Unset `DISPLAY`, `WAYLAND_DISPLAY`, `WAYLAND_SOCKET`, and `SWAYSOCK` in that compositor child.
The installed SwayFX build needs its own `/opt/swayfx-ux/lib/x86_64-linux-gnu:/opt/swayfx-ux/lib` library path. Verify this from the running process.
Do not inherit the Jcode library path into an X11 test. It can interfere with keyboard libraries.

For a Phosphor child, isolate `HOME`, `XDG_CONFIG_HOME`, and `XDG_RUNTIME_DIR`. Use a private D-Bus session.
Return `PIPEWIRE_RUNTIME_DIR` and `PULSE_SERVER` to the actual audio server. Set test volume to zero before loading a track.
Pin every `ctl`/`probe` to the private control socket. Runtime-directory isolation alone does not disable fallback discovery.

Track owned PIDs and exact sockets. Stop only these. The harness can cap a background command at ten minutes, so recheck liveness before input.
Start each private app and D-Bus launcher in a separate process group. After graceful app exit, stop that owned group.
Stopping only the launcher can leave portal and accessibility services running. Check the private runtime for leftover processes.
Compositor timing does not measure physical display performance. The app can still use hardware GPU rendering under a software compositor.
Check its adapter and per-process DRM engine counters before describing a measurement as software or hardware rendering.

## Traps established by investigation

- `--background` on an older Phosphor inherits Wayland access. Xvfb `DISPLAY` does not override the Wayland preference in winit.
- Sway cursor IPC can acknowledge a click without delivering it when a headless seat has no pointer capability.

- A short-lived virtual pointer can send its click before the target binds `wl_pointer`. Motion must precede press.
- The private Rust pointer helper keeps one connection through capability setup, motion, separate press/release frames, and delivery. Drag uses the same connection through its final release.
- Those waits are bounded input transport timing, not proof of application readiness. A busy app can still miss a gesture.
- `ISO_Left_Tab` alone does not press Shift. Use the explicit `Shift+Tab` command for reverse navigation.
- A new virtual keyboard also needs time for capability binding before the first key press. The wrapper waits before sending it.

- A real menu-selection check must click an item. Opening the menu alone misses focus loss, stale coordinates, and swallowed releases.
- A Wayland secondary window is not an X11 override-redirect popup. The compositor owns its position and focus.
- Phosphor scope snapshot omits desktop chrome. Use the compositor screenshot for menu, toolbar, focus-rim, and window-placement claims.

## X11 and the live desktop

Xvfb proves the X11 path, not Wayland. Strip inherited Wayland routes so toolkit selection cannot escape to Ben's desktop:

```bash
env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET xvfb-run -a -s "-screen 0 2560x1440x24" <app>
```

Capture the private display explicitly. An unscoped screenshot can capture Ben's active desktop. Keep test audio muted: changing the display does not isolate audio.

Do not change global focus policy or move Ben's windows to hide a test. A launch followed by refocusing can still interrupt a fullscreen game. If isolation cannot exercise the requested behavior, record that limit before choosing a live-desktop action.

## Recovery and limits

This helper does not reset passwords, send messages, delete data, or alter global compositor policy.
Do not type into another session's window. Do not start duplicate workers to get physical UI access.
No widget-level accessibility or generic semantic invocation is claimed by this helper.

**Blocked:** name the missing protocol, dead socket, or inaccessible target. **Evidence:** retain the error and selected socket paths.
**Best current result:** report the verified window or application state. **Next step:** repair that prerequisite or use the application semantic interface.
