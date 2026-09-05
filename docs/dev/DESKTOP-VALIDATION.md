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
| Arrow ownership | Unit checks reserve navigation arrows for focused widgets, but preserve bare-scope camera ownership and global shortcuts. Native 3D orbit comparison remains unverified. |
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
| Reusable UI control | Four pointer-helper unit tests and strict helper Clippy pass. Native tests verify click, keyboard, literal text, drag, and parser rejection. Every input receipt retains `ui_verified:false`. |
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

Final source gates passed in Jcode task `832251bgyy`: strict workspace Clippy and the complete workspace suite, including 95 app unit tests and 10 desktop CLI tests.
Task `824375d7os` passed the new delayed-resize regression and the complete debug native suite.
Task `4134022jtd` passed repeated installed acceptance and private-session teardown.
The final process scan found no processes using the owned native runtime directories. Both owned workers stopped.
Concourse doctor passed the Phosphor and Desktop UI probes. Its estate-wide result was 70 passes, five warnings, and two unrelated missing tools: Surveyor and LocalGeneration.
The initial combined release job hit its ten-minute harness cap after tests passed. A separate optimized build completed successfully.

## Deployment and rollback

Build local packages with `PHOSPHOR_DEB_OUTPUT_DIR` set to task scratch.
This keeps the published package, RPM, source archive, and checksums untouched.
The package builder now gives its staging root mode 0755 instead of packaging the temporary directory's 0700 mode.

Final local package: `final-package/phosphor_4.7.4_amd64.deb` under the receipt root.
Package SHA-256: `f0561817263132abb59c31f1272dbb15b3153bf21bafca591016c5bd7cd0bc99`.
Installed executable SHA-256: `c1154529739a67444d10cbc1af85ec8379fc91b97a3feb546c439116e739ffeb`.

The exact previous installed binary SHA-256 is:
`bb5068094eb456af2211a79be0bec1e981a22d1cd4fe90acc99af5cce9eac52a`.
The saved published package payload matches that hash.
Rollback uses `sudoplz sudo dpkg -i` with the saved `rollback/published-4.7.4.deb`.

Existing Phosphor desktop entry, icon, man page, Concourse node, and Greenhouse Super+O integration are preserved.
The new helper has assistant skill links for Claude, Agents, and Jcode. No unrelated Hermes or Prime skill sync occurred.
Spotify launch/use permission is saved in global memory, the computer-use skill, and the feedback ledger.
No Spotify purchase, account change, or playback action was performed for this permission update.

## Limits

The private compositor establishes native Wayland behavior, not real-desktop placement or hardware performance.
Geometry recovery remains bounded at five seconds. A compositor that stalls beyond that ceiling can still reject restoration.
External MPRIS transport layout was not redesigned. Audible Spotify playback was not part of the muted test suite.
See [remaining verification work](../SERIOUS-TODOS.md).
