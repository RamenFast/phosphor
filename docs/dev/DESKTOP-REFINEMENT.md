# Desktop refinement specification

Date: 2026-09-05. Scope: desktop app and native UI test tooling only.
Shared audio, DSP, render libraries, mobile code, and workspace version stay unchanged.

## Outcome

Phosphor remains a CRT instrument with Blossom Dark chrome, sharp corners, and carved primary controls.
The desktop UI must remain usable at 980, 640, and 480 logical pixels wide.
Mini and fullscreen retain their existing hidden-toolbar behavior.

## Design requirements

- Acquisition, display mode, source selection, and export controls form stable groups in left-to-right keyboard order.
- Groups wrap intact. A label must not separate from its control at a line break.
- Source text truncates inside its allotted width. Its tooltip retains the complete source name.
- Gain, Glow, and Beam keep fixed-width numeric readouts. AUTO shows effective gain without overwriting remembered manual gain.
- Transport commands stay above a full-width seek axis. The track name truncates and exposes its full name on hover.
- Keyboard focus remains visible. Tab moves focus and Enter activates the selected control.
- Space belongs to the app outside text editing. It must not also click a focused button.
- UI spacing uses palette tokens and existing typefaces. No new ornamental containers or rounded status badges.
- At 480x240, the instrument chrome scrolls vertically and leaves a visible scope area. Seek and settings remain reachable by gestures.
- External metadata truncates within the space after transport buttons. Full title and player identity remain available on hover.
- Focused sliders own navigation arrows in 3D modes. Bare-scope arrows move the camera. The read-only probe exposes camera angles and distance for verification.

## Reliability requirements

- Main and popup surfaces select only formats supported by the actual device.
- Native Wayland menu focus must not close the menu before selection.
- An old CPU restyle completion cannot clear a newer pending generation.
- Idle CPU restyle polling is paced. Unknown monitor refresh means 60 Hz, not unlimited work.
- Background X11 launch removes both inherited Wayland routes.
- CLI failures produce actionable envelopes and bounded subprocess cleanup.
- Whole-output transport retains its last linked external player while paused or stopped. A currently playing player still takes priority.
- An unrelated paused player never inherits those controls. Loaded local audio keeps transport ownership, and the overlay follows audible players only.

## Checks

Run workspace tests and strict clippy. Run CLI conformance in private display, config, and runtime paths.
Use a private 2560x1440 native SwayFX output for actual pointer and keyboard checks.
Check popup selection, Tab/Enter, Space, text editing, mini, fullscreen, long source names, and narrow layouts.
Capture chrome with compositor screenshots. Phosphor's scope snapshot does not include chrome.
Check CPU restyle generations with bounded worker tests and paused native rendering.
Install the checked build with a recoverable copy of the previous installed binary.

## Native UI capability

`tools/desktop-ui` owns the reusable skill and scoped compositor helper.
The helper selects explicit matching IPC and Wayland sockets, uses exact window IDs, and refuses stale targets.
Every gesture acknowledgment says `ui_verified:false` until the caller checks the application postcondition.
Its parser must preserve literal option-like text after `--` and reject a move disguised as a click.
Wheel input uses bounded signed detents and the same exact-target validation as pointer gestures.
Update the computer-use skill index without bulk-syncing unrelated skills.

## Honest stopping condition

Record passed checks and failures in the desktop validation report.
A missing real gesture receipt is not replaced by a compile, a screenshot, or a protocol acknowledgment.
