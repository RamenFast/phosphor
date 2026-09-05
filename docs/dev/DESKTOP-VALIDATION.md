# Desktop validation, 2026-09-05

## Scope and result

Desktop hardening and design refinement on `release/phosphor-mobile-2.0.0`.
The shared audio, DSP, protocol, and renderer libraries remain unchanged by this work.
Workspace version remains 4.7.4. This is a local working-tree build, not a new public release.

The final local package is installed at `/usr/bin/phosphor`. Its payload hash matches the installed executable.
Installed CLI conformance passes 13 of 13 checks. The installed native suite also passes, including desktop hide and summon.

## Reproduce

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p phosphor-app
scripts/conformance.sh target/release/phosphor --json
cargo test --locked --manifest-path tools/desktop-ui/pointer/Cargo.toml
cargo clippy --locked --manifest-path tools/desktop-ui/pointer/Cargo.toml --all-targets -- -D warnings
tests/receipts/native-desktop.sh target/release/phosphor /path/to/new/task-scratch/native
tests/receipts/native-external.sh target/release/phosphor /path/to/new/task-scratch/external
PHOSPHOR_TEST_RENDERER=cairo tests/receipts/native-desktop.sh target/release/phosphor /path/to/new/task-scratch/cpu
PHOSPHOR_TEST_DESKTOP_TOGGLE="$HOME/.local/bin/phosphor-toggle" tests/receipts/native-desktop.sh /usr/bin/phosphor /path/to/new/task-scratch/installed
```

The native suite requires the installed `desktop-ui` helper, SwayFX, `swaymsg`, `wtype`, `grim`, `jq`, FFmpeg, and a D-Bus launcher.
It creates a private compositor, configuration, control socket, and D-Bus session. Test playback stays muted.
It does not focus the real desktop or use its Phosphor control socket.
The exact SwayFX library path is machine-specific. See [the native UI skill](../../tools/desktop-ui/SKILL.md).

## Requirement-to-evidence map

| Requirement | Check and observed result |
|---|---|
| Reachable narrow controls | Native screenshots at 980, 640, and 480 client pixels. Complete calibration groups wrap. Manual and settings remain visible. |
| Long source names | Real egui geometry test uses a very long source label and checks the refresh/status rectangles. Native long-file labels truncate. |
| Stable numeric editing | Actual click and typing set Gain to 2.5 across a 480 to 640 resize. Probe confirms 2.5 and no mini shortcut. |
| Literal option text | Native typing of `--json` succeeds after the wrapper terminator. Parser no longer strips that text. |
| Keyboard activation | Native Tab then Enter enables capture. Global Space disables it exactly once while a button has focus. Focus rims appear in screenshots. |
| Arrow ownership | Native Shift+Tab focuses Gain in Helix. Left changes only gain. Bare-scope Right changes only camera yaw by 0.1 radians. Probe exposes camera state and both comparisons pass. |
| AUTO gain | Native tone playback raises effective gain above 3 while remembered gain stays 2.5. AUTO displays the effective value. A real menu click restores manual 2.5. |
| Seek interaction | Actual press, paced motion, and release move a paused 120-second file to approximately 30 and 90 seconds. Probe confirms both positions. |
| Transport geometry | Native long filename screenshots and egui layout tests cover 480, 640, and 980 widths. Time-format tests cover hour and digit boundaries. |
| Popup reliability | Native right-click opens the secondary surface. Clicking Resume capture changes probe state and closes the menu without the RADV panic. |
| Fullscreen and mini | Native F11 and M gestures change state. Compositor checks verify a 280-square mini and restoration to the actual 480 by 640 client. |
| Late native resize | A stronger test exposed a 2.136-second delay before a wrong configure. The old deadline abandoned recovery. The new pure regression checks the correction window and overall ceiling. |
| CPU final restyle | Worker tests preserve generation markers and reject stale completion. A paused native CPU run ends with the blue grid after rapid Amber then Ice Blue changes, without a pointer nudge. |
| Pacing | Unit checks pin unknown monitor refresh to 60 Hz. Pending CPU restyles use paced wakeups. No real-GPU throughput improvement is claimed. |
| X11 isolation | An actual background launch exits successfully despite invalid inherited `WAYLAND_DISPLAY` and `WAYLAND_SOCKET`. |
| CLI errors and schema | Ten desktop integration tests cover parsing, required schema fields, real rendering, error exits, partial benchmark reports, and subprocess cleanup. Isolated conformance passes 13 of 13 checks. |
| FFmpeg failure cleanup | The installed baseline hung beyond six seconds on encoder failure. The repaired debug binary exits 4 with actionable JSON. Tests exercise stderr backpressure and child reaping. |
| Reusable UI control | Five pointer-helper unit tests and strict helper Clippy pass. Native tests verify click, keyboard, Shift+Tab, literal text, drag, signed wheel input, and parser rejection. Every input receipt retains `ui_verified:false`. |
| Desktop discovery | `desktop-ui` is on PATH and registered in Concourse. Its probe returns `ok`. The computer-use index points to the versioned skill. |
| Desktop summon | The installed Greenhouse toggle hides and shows the private native window. Status checks confirm visibility changes, and the process ID remains unchanged. |

## Receipts

Local receipt root: `~/.jcode/scratch/phosphor-desktop-20260905/`.
The path resolves to the station scratch archive, not the repository.

- `native-final-debug-3/`: final debug gesture suite, including AUTO restoration and actual mini geometry. All assertions passed.
- `native-installed/`: final installed gesture suite and desktop toggle checks. All assertions passed in task `216112asph`.
- `native-installed-cleanup/`: repeated installed acceptance passed after the harness gained private process-group cleanup.
- `native-final-cpu/`: the complete final CPU gesture suite passed. Its live-tone image shows the blue beam and effective AUTO readout.
- `native-final-debug-2/`: useful red receipt for the delayed resize deadline. AUTO and seek passed before geometry failed.
- `native-final-debug/`: useful red receipt for stale test coordinates. A loaded track adds four menu rows above AUTO.
- `native-cpu/final-style.png`: visually checked blue grid after the idle CPU restyle sequence.
- `native-design-d/light.png`: visually checked light-theme layout. No clipped calibration or transport controls at 640 pixels.
- `native-final-debug-2/manual-gain-restored.png`: visually checked 480-pixel transport and restored 2.5 gain.
- `x11-isolation/run.log`: actual Xvfb launch with both invalid Wayland routes removed.
- `installed-conformance.json`: 13 successful checks on the final installed executable.
- `rollback/`: previous installed binary, matching published Debian package, and Concourse registry backup.

Initial milestone source gates passed in Jcode task `832251bgyy`: strict workspace Clippy and the complete workspace suite, including 95 app unit tests and 10 desktop CLI tests.
Task `824375d7os` passed the new delayed-resize regression and the complete debug native suite.
Task `4134022jtd` passed repeated installed acceptance and private-session teardown.
The final process scan found no processes using the owned native runtime directories. Both owned workers stopped.
Concourse doctor passed the Phosphor and Desktop UI probes. Its estate-wide result was 70 passes, five warnings, and two unrelated missing tools: Surveyor and LocalGeneration.
The initial combined release job hit its ten-minute harness cap after tests passed. A separate optimized build completed successfully.

## Deployment and rollback

Build local packages with `PHOSPHOR_DEB_OUTPUT_DIR` set to task scratch.
This keeps the published package, RPM, source archive, and checksums untouched.
The package builder now gives its staging root mode 0755 instead of packaging the temporary directory's 0700 mode.

Final local package: `followup-package/phosphor_4.7.4_amd64.deb` under the receipt root.
Package SHA-256: `7c49d5efee637a2047c9810c8785639d565b7121cb32aabe739cad5f763fc943`.
Installed executable SHA-256: `b01dd5c8bcf25ade63cdc50ef48ccf284d5bdc18e81dfce7d3c5211a324bc93e`.
The first milestone package remains in `final-package/` as an additional rollback point.

The exact previous installed binary SHA-256 is:
`bb5068094eb456af2211a79be0bec1e981a22d1cd4fe90acc99af5cce9eac52a`.
The saved published package payload matches that hash.
Rollback uses `sudoplz sudo dpkg -i` with the saved `rollback/published-4.7.4.deb`.

Existing Phosphor desktop entry, icon, man page, Concourse node, and Greenhouse Super+O integration are preserved.
The new helper has assistant skill links for Claude, Agents, and Jcode. No unrelated Hermes or Prime skill sync occurred.
Spotify launch/use permission is saved in global memory, the computer-use skill, and the feedback ledger.
No Spotify purchase, account change, or playback action was performed for this permission update.

## Limits

The private compositor establishes native Wayland behavior, not real-desktop placement or physical-display pacing. The resource sample below measures app hardware counters only.
Geometry recovery remains bounded at five seconds. A compositor that stalls beyond that ceiling can still reject restoration.
External MPRIS metadata passes both egui geometry checks and native VLC gestures at 480/640/980 pixels. The real-player test uses dummy audio on a private D-Bus session. Spotify-specific behavior and audible playback are not claimed.
See [remaining verification work](../SERIOUS-TODOS.md).

## Follow-up hardware resource sample

The first installed milestone was compared with the preserved installed baseline on the same Ryzen 5 3600 and AMD RADV GPU.
Each run used an isolated 980x640 native application on a private 2560x1440 SwayFX pixman output.
The application used hardware rendering. Unique per-process DRM client IDs and engine counters confirmed this, independent of the software compositor.
An eight-second idle sample followed a three-second settle. An eight-second muted 440 Hz stereo file sample followed another three-second settle.
CPU values are percentages of one CPU core. GPU values are this process's graphics-engine busy time, not whole-device utilization.

| Build and FPS setting | Idle CPU % | Playing CPU % | Playing GPU % | Playing RSS MiB | Final instantaneous FPS |
|---|---:|---:|---:|---:|---:|
| Preserved baseline, monitor/0 | 0.12 | 11.75 | 1.56 | 121.75 | 58.77 |
| First milestone, monitor/0 | 0.00 | 11.99 | 1.50 | 121.71 | 58.55 |
| Preserved baseline, 60 | 0.00 | 11.87 | 1.63 | 121.54 | 57.20 |
| First milestone, 60 | 0.12 | 12.25 | 1.54 | 121.82 | 55.82 |

All four idle graphics-engine samples were zero. Raw JSON and the measurement script are in `profile-{baseline,installed}-{0,60}/` and `measure-process.py` under the receipt root.
These single short samples show comparable resource cost, not a demonstrated speedup. They do not establish physical-display frame pacing or power savings.
The earlier statement that a software compositor cannot provide any hardware GPU measurement was too broad. It cannot substitute for physical-display acceptance.


## Short-window and keyboard follow-up

The first milestone was installed before a deeper height check reproduced clipped transport at 480x240.
The follow-up adds a bounded instrument scroll viewport, read-only camera state, external metadata bounds, real wheel input, and explicit Shift+Tab support.

- `native-followup/short-480x240.png` is the installed first-milestone red receipt: seek clipped and no scope area.
- `native-scroll-a/` and `native-scroll-b/` retain failed candidates. egui's remembered panel height constrained the new scroll area and its touch-drag background consumed the first Tab.
- `native-followup-final/` passed the expanded debug suite in task `1015541ko1`, including genuine focused-slider arrows, short-window wheel input, seek drag, reverse scrolling, and all earlier gestures.
- `native-followup-final/short-restored.png` was inspected visually. Acquisition is visible again and the scope keeps a separate area.
- `native-scroll-c/short-after-scroll.png` was inspected visually. The seek axis and time are visible above the scope after scrolling.
- `instrument_scroll_grows_after_resize_and_keeps_widget_ids` passes a 640 to 240 to 640 sequence in one egui context.
- `external_metadata_leaves_transport_inside_narrow_panels` checks long artist, title, and identity text using the actual helper. It does not claim a live MPRIS player receipt.
- Task `125909y0e9` passed strict workspace Clippy and the full workspace suite, including 97 app unit tests and 10 CLI integration tests. Five helper tests and strict helper Clippy also passed.

The computer-use and background-GUI skills now distinguish native Wayland acceptance from historical X11 recipes.
They no longer infer software rendering from a software compositor. The native helper remains registered in Concourse with its wheel verb.

The expanded CPU suite passed in `native-followup-cpu/` before its intentional inspection hold.
At 480x240, one wheel detent exposed the settings gear. A real click opened the Settings panel, confirmed visually in `short-settings-open.png`.

Task `444826y5e4` built and installed the follow-up package, verified its exact payload hash, passed 13 CLI conformance checks, and passed both Concourse node probes.
The installed native suite passed all expanded gestures and the existing desktop hide/summon integration in `native-followup-installed/`.
Its `short-settings-open.png` and `short-after-scroll.png` were inspected visually: settings opens, seek remains readable, and the scope keeps its own area.
The final scan found no processes using this task's owned native runtime directories.


## External-player follow-up

A real VLC session exposed BUGLOG #31: whole-output Pause removed the entire transport row, leaving no resume button.
The installed baseline reproduces this in `native-external-resume/external-paused.png`. The image was inspected and VLC remained Paused after a second click.
The repair retains the last linked bus while paused or stopped. It does not choose unrelated idle players, override a loaded local deck, or change overlay ownership.

`tests/receipts/native-external.sh` uses the installed VLC MPRIS implementation, not a protocol stub.
It disables network metadata and uses dummy audio, with both applications on a private D-Bus session and native compositor.
Common startup and owned process-group cleanup live in `tests/receipts/native-session.sh`, shared with the normal desktop suite.

Task `100659q7xo` passed actual pause/resume, next/previous metadata updates, stopped-player recovery, and local ownership.
In `native-external-fixed/`, the paused transport and updated next-track images were inspected visually.
The pure ownership regression covers retained paused/stopped buses, an absent bus, unrelated paused players, explicit app matches, playing-player priority, and a loaded local deck.

The retained external suite fails against the old installed binary at resume, then passes with the repair.
Task `449684bkoq` also passes the real-player suite on the CPU renderer in `native-external-cpu/`.
Task `872625ksi2` passes final strict workspace Clippy, the full workspace test suite, and 13 of 13 installed CLI conformance checks.
The app suite contains 98 unit tests. This does not replace the native gesture receipts.

Task `855006evpm` installs the final 4.7.4 package and verifies the installed executable against its exact package payload hash.
Both installed native suites pass in `native-external-installed/` and `native-desktop-external-installed/`.
The installed paused transport screenshot was inspected at 480 pixels: Play, Previous, Next, metadata, and player identity remain visible.
The old local package remains in `followup-package/phosphor_4.7.4_amd64.deb` under the receipt root.
Rollback is `sudoplz sudo dpkg -i "$HOME/.jcode/scratch/phosphor-desktop-20260905/followup-package/phosphor_4.7.4_amd64.deb"`.
The current desktop session was not restarted. Fresh isolated launches verified the installed executable without touching Ben's live scope.

Task `01210568w6` passes the installed desktop suite with actual hide/summon in `native-desktop-external-toggle/`.
The same private process survives both actions. Its 480x240 settings screenshot was inspected: the panel opens and a separate scope area remains visible.
An orphaned dummy-audio VLC from the earlier red receipt was identified by its exact test HOME, runtime, and session group, then terminated.
The final `/proc` environment scan found no processes in any recorded owned native-test runtime.
