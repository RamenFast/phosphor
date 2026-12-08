# BUGLOG — the regression ledger

Read this BEFORE touching UI, input, menu, playlist, or window-mode
code. Every entry is a bug that shipped (or nearly shipped) because a
session didn't know what an earlier session learned. Code comments cite
entries as `BUGLOG #N` — keep the numbers stable, append only.

The contract for adding an entry: **symptom in the user's words · root
cause · the law that prevents reintroduction · the receipt that proves
the fix**. A fix without a receipt is not fixed. A receipt that doesn't
exercise the USER's actual gesture (a real click on a real item, not
just "the menu opened") is not a receipt — #1 shipped broken precisely
because v4.0.1 receipted menu *geometry* but never *clicked an item*.

---

## #1 — Context-menu items don't respond; hotkeys work (v4.0.1 → fixed v4.0.2)

**Symptom (Ben):** "Selecting items from the right click menu doesn't
work, hotkeys still do."

**Root cause, two independent eaters:**
1. The v4.0.1 dismiss patch closed the menu when a left-press arrived
   while a `context_menu_hovered` flag was false — but the flag was
   measured with `ui_contains_pointer()` at the TOP of the menu
   closure, before any items were laid out. `Ui::ui_contains_pointer`
   tests `min_rect()`, which is ~empty at that point, so the flag was
   ~always false: EVERY press (including on an item) queued a close,
   and the next frame closed the menu before the button could see its
   release. Whether the user noticed depended on frame timing: when
   the press+release batched into ONE egui frame the click fired
   before the close honored (why normal-window testing looked fine);
   when they split across frames the item died (fullscreen, real
   mice).
2. In mini, the winit `MouseInput` handler ate ALL left-presses while
   the menu was open (dismiss + return), and otherwise started a WM
   drag whose grab swallows the release egui needs — menu items could
   never fire in mini at all.

**The law:** any manual "close on press outside" logic must test the
press position against the layer under it: the menu AND its submenus
live on `egui::Order::Foreground` (`ctx.layer_id_at(pos)`); close only
when the press lands on a lower layer. Never a hovered-flag, never a
rect captured pre-layout, never an unconditional winit-side eat. And
`pointer.press_origin()` is `None` when the release arrived in the
same input batch (fast clicks, xdotool) — always fall back to
`interact_pos()`.

**Receipts (2026-07-07, Xvfb :99, isolated instance):** submenu click
changed mode xy→helix (probe); Grid root-item toggled (screenshot);
fullscreen "Next track" advanced Acid Rain→Artifact (probe); mini
submenu click set xy45 (probe); outside-press dismissed in all three
modes (screenshots).

## #2 — Fullscreen playlist opens as a floating window (fixed v4.0.2)

**Symptom (Ben):** "Playlist in fullscreen view pops out into a
window, not the left pane slide out."

**Root cause:** `ui_playlist_panel` gated the docked `SidePanel` on
`!(is_mini || is_fullscreen)` — fullscreen took mini's floating-window
branch.

**The law:** fullscreen is a CHROME-hiding mode, not a
LAYOUT-shrinking mode — panels the user summons explicitly (L) dock
exactly as they do windowed. Only mini (200–520 px square) is
physically too small to dock and floats.

**Receipt:** fullscreen + L → docked left pane, 53 folder tracks,
current highlighted; row click switched the playing track (probe).

## #3 — External open leaves the playlist empty (fixed v4.0.2)

**Symptom:** `phosphor ctl open x.wav` (also file-manager forwards and
MPRIS OpenUri) played the track but the playlist stayed empty — bare
panel, dead next/previous, no gapless.

**Root cause:** those paths pushed `UiAction::PlayPath` →
`play_file(path, rebuild_playlist: false)`, and the not-in-playlist
case did nothing.

**The law:** in `play_file`, a path NOT found in the current playlist
means it came from outside the list — build the folder-sibling
playlist (file-dialog law). Drag-drop stays single-track by seeding
its list BEFORE calling (its path is always found). Don't "fix" the
`false` at the playlist-row/Tracks-submenu call sites — rebuilding
there would destroy a seeded list.

**Receipt:** ctl open Acid Rain → 53-row playlist, gapless next
queued, fullscreen pane populated.

## #4 — Every dropdown wears a scrollbar despite acres of room (fixed v4.4.0)

**Symptom (Ben):** "Selecting scope art isn't fully expanded when
there's plenty of room… theme selector and scope selector, why are
they squished and needing a scrollbar?? … you need to be testing this
app in a higher resolution. Universal UI principles."

**Root cause:** egui's `Spacing::combo_height` defaults to a fixed
200 px — every ComboBox popup (mode, beam, theme, source, max-fps)
scroll-caged at 200 px regardless of available space. Separately, the
context menu gated content on `is_mini` (a 520 px mini hid what a
280 px mini can't fit) and receipts were taken on a 1600×1000 Xvfb.

**The law:** popups grow until the WINDOW is the limit —
`combo_height` tracks `content_rect().height()` per frame; content
gates key off measured space (`compact = height < threshold`), NEVER
off a window-mode flag. **And receipts run at Ben's resolution:
2560×1440 Xvfb** — a popup that fits a test rig proves nothing about
a squish law.

**Receipt:** mode/beam/theme combos fully expanded at 2560×1440 and
980×640; 520 px mini shows the full menu, 280 px mini still cages.

## #5 — F dead in mini; right-click FPS can't reach the nerd HUD (fixed v4.4.0)

**Symptom (Ben):** "f hotkey doesn't work in Mini player but works in
fullscreen and normal… right click doesn't toggle through nerd mode…
options like FPS are just missing from the right click menu."

**Root cause, three parts:** (1) the mini's left-press handler starts
a WM `drag_window()` on ANY interior press — the click that would
give the undecorated window keyboard focus becomes a move-grab, so
the mini rarely HOLDS focus and plain-character keys land elsewhere;
(2) the menu's FPS entry was a bare `show_fps` checkbox — no path to
`show_fps_detail` (the HUD cycle lived only in the F key);
(3) the entry was `compact`-gated and compact == is_mini (see #4).

**The law:** the mini press handler calls `focus_window()` BEFORE
starting any WM grab; UI affordances that mirror a hotkey share the
hotkey's exact state machine (one `cycle_fps()`, two callers).

**Receipt:** F cycles off→counter→HUD inside a focused mini; the
menu's `FPS: <state> (F)` row walks the same three states.

## #6 — M in fullscreen doesn't reach the mini (fixed v4.4.0)

**Symptom (Ben):** "When clicking M from fullscreen, it doesn't go to
miniplayer, have to exit fullscreen first."

**Root cause:** `MiniToggle` called `set_mini_mode` while the window
was still fullscreen — the WM ignores resize/undecorate requests on a
fullscreen surface, so the mini geometry never landed.

**The law:** mode transitions COMPOSE: entering mini from fullscreen
un-fullscreens first (one gesture, both steps), same as the Escape
cascade walks one layer at a time deliberately.

**Receipt:** F11 → M lands directly in a square mini; M again
restores; fullscreen state fully cleared.

## #7 — Glass scope dead on the CPU renderer (fixed v4.4.0)

**Symptom (Ben):** "Glass scope doesn't work on CPU mode."

**Root cause:** `RasterJob` never carried `scope_alpha`, so the
worker's `CpuRenderer` stayed at its constructor default 1.0 — the
shared composite law (`alpha = scope_alpha + (1−scope_alpha)·b·2`)
always emitted A=255 and the frame painted opaque over the correctly
tinted surface. Two secondary eaters: the frame uploaded as
UNmultiplied (double-premultiply once alpha existed) and the chrome
pass re-cleared with the tinted background under the frame (pane
stacking: `T + T(1−T)` instead of `T`).

**The law:** ONE glass-alpha resolution (`live_glass_alpha()`) feeds
surface clear + GPU compositor + raster jobs; CPU frames premultiply
in gamma space (bit-identical to the GPU glass shader's output form);
offline paths never touch `scope_alpha` — 1.0 is the identity, and
the goldens are the gate that proves it.

**Receipt:** unit tests (bytes identical at 1.0; background alpha
exactly 128 at 0.5 with the beam surviving), goldens 3/3 + snapshots
5/5 byte-held, live smoke on Xvfb. Compositor-visual check on a real
desktop still owed (Xvfb composites nothing).

## #8 — Escape with a dropdown open quit the whole app (fixed v4.4.0)

**Symptom:** pressing Escape to close a combo popup in a plain normal
window fell through to the leave-cascade's last step — Close — and
quit Phosphor. Found when the 4.4.0 receipt rig killed itself.

**The law:** Escape belongs to an open popup first: if
`Memory::any_popup_open()` (combos; ComboBox registers there) or our
`context_menu_open` is true, the window-level handler stands down and
egui closes the popup with that same press. The cascade only ever
sees a CLEAN Escape.

**Receipt:** combo open → Escape → popup closed, `running:true`;
plain window → Escape → quit (cascade intact).

Also fixed in passing (caught BY the hover-card receipt): kits listed
twice when the repo `kits/` and the installed
`/usr/share/phosphor/kits` both resolve — rows now dedupe by file
stem, earliest dir wins.

## #9 — The mini wanders; resize grows past the screen (fixed v4.5.0)

**Symptom (Ben):** "switching in/out of m, the window starts moving
around on its own / not remembering its place… resizing the
miniplayer is a bit glitchy, bottom extends out a bit."

**Root cause, three independent movers:** (1) entering mini FROM
FULLSCREEN banked the fullscreen dims as `normal_geometry`, so
mini-leave "restored" to 2560×1440@0,0; (2) mini-leave applied
`set_outer_position` while the WM was still re-adding decorations —
frame insets shifted the client a few px EVERY round trip;
(3) the re-square used `max(w,h)` (an edge drag could never shrink
the mini) and nothing kept the grown square inside the work area
(bottom extended past the screen near the lower edge).

**The law:** geometry banks at the moment it is TRUE —
FullscreenToggle banks normal geometry on the way in, set_mini_mode
never clobbers an existing bank, plain F11-out drops it (the WM
restores itself); position restores get ONE deferred re-assert
(~160 ms) after the frame is back; the re-square follows the axis
the user dragged and the settle clamps the square inside the work
area. Glass minis wear a dashed hairline so an undecorated
transparent square has visible edges.

**Receipt (1440p):** three M round-trips position-stable to the
pixel (300,200 ↔ 2100,1000); F11→M→M chain restores the banked
normal geometry, not fullscreen dims; dotted outline screenshot.
Frame-inset drift + work-area clamp need a real WM — Ben's final
round covers them.

## #10 — The menu was jailed inside the window (fixed v4.6.0)

**Symptom (Ben):** "the right click should be able to be bigger
than/expand outside of the actual player window" — an egui popup
physically cannot: it draws on the window's own surface.

**The fix:** the context menu is a real OS window now (`MenuPopup`):
X11 `PopupMenu`-typed, override-redirect, always-on-top, transparent
canvas (submenus flare into the spare space), its own egui
context/surface on the shared wgpu device, spawned at the global
cursor after the frame (window creation needs the event loop).
`context_menu_items` is the single menu body, `request_menu_close`
closes both hosts (egui submenu + the popup window).

**Laws learned building it:** (1) winit's per-window RedrawRequested
never arrived for the override-redirect popup — it renders from
about_to_wait on a ~16 ms wake instead; (2) an override-redirect
window NEVER holds focus: winit reports `Focused(false)` at creation
and closing on it killed the menu one frame in — close on main-window
press/focus-loss/Escape/item-click, never on the popup's own focus
events; (3) fullscreen→mini must be STAGED (un-fullscreen, then enter
mini ~140 ms later once the WM lands the restore) — a same-tick
shrink lost the race and cost a second M press.

**Receipt (1440p):** the menu towers over a 280 px mini (screenshot);
submenu click switched mode ring + closed the popup; FPS row clicked
twice walking ■□→■■ with the menu staying open; Escape closed it with
the app alive; F11→one M→mini probe-verified.

## #11 — The mini toggle flaps; the window forgets itself (fixed v4.6.2)

**Symptom (Ben):** "Window behavior is very buggy — not remembering
last location; miniplayer on/off toggle switches location/bugs out."

**Root cause, FOUR independent movers** (each receipted live on a
nested Muffin 6.6.3 rig — see the receipt):

1. **X11 synthetic key events reached the shortcut table.** X11
   synthesizes key events around focus changes; the WM re-decorating
   on a mode switch IS a focus dance, and winit forwards the noise
   flagged `is_synthetic`. A synthetic M-Pressed re-delivered ~7 ms
   after the real press re-toggled the mini in the very next drain —
   leave + instant re-enter, reading as "M does nothing / flashes".
   Non-deterministic (focus-timing dependent), which is why receipts
   kept passing while Ben kept hurting.
2. **Two owners for the double-click-in-mini gesture.** The winit
   press handler detects it (it must — it runs before the WM move
   grab), and the egui scope response ALSO pushed MiniToggle on
   `double_clicked() && is_mini`. One physical double-click = two
   toggles. Latent since #1's fix stopped eating mini presses (the
   egui path could never fire before that).
3. **The settle machinery outlived the mini.** The re-square/snap
   settle had no `is_mini` ownership at fire time: the first click of
   a double-click (or any drag release) armed it, the second click
   left mini, and ~180 ms later the settle SNAPPED THE RESTORED
   NORMAL WINDOW to a work-area edge and stamped its position into
   `mini_x/mini_y`. The next M then opened the mini at the normal
   window's spot — "the toggle switches location".
4. **Persistence recorded half-truths.** `window_width/height` were
   read at launch but never written back (any resize was forgotten on
   quit); `Moved` events during mode-switch convergence recorded the
   WM's transients as "the last location"; the mini's own spot only
   reached settings at snap time, so a quit or a fast M inside the
   180 ms settle window lost the drag.

**The laws:**
- Synthetic key events are state-sync noise, not keystrokes: the
  shortcut table takes only `!is_synthetic` presses.
- ONE owner per gesture — double-click-in-mini belongs to the winit
  press handler alone; egui never mirrors a winit-owned gesture.
- The settle/re-square/snap machinery is mini-ONLY: cleared inside
  `set_mini_mode(false)`, guarded again at fire (`!is_mini` → drop).
- Geometry persistence records only settled user truth: never while
  a GeometryGoal converges or a staged switch is pending; sizes
  persist exactly like positions; the mini's spot follows its drags
  directly. The LAUNCH placement converges through the same
  GeometryGoal as mode switches (a one-shot `with_position` is still
  a timing guess).
- `PHOSPHOR_GEOM_LOG=1` ships in release builds: every geometry
  decision to stderr. When a WM race survives to a real desktop, the
  log IS the receipt — no more guessing.

**Receipt (2026-07-07):** `tests/receipts/w2-wm-geometry.sh` — a
REAL reparenting WM inside the rig (Xvfb 2560×1440 + dbus-run-session
`muffin --x11`, Ben's actual WM), 10/10: relaunch restores client
position AND size to the pixel; 3 mini round-trips under a
SIGSTOP-pulsed (hitching) Muffin, client-stable to the pixel;
double-click restore = exactly one toggle; drag-then-instant-M leaves
the restored window untouched; the next M returns the mini to its
dragged spot; F11 → ONE M → square mini → M → banked normal; quit
from mini relaunches normal with the mini spot surviving. The
synthetic-key delivery was caught live in the geom log
(`state=Released synthetic=true` during a mode switch).

## #12 — Menu-popup clicks act a beat late (fixed v4.6.2)

**Symptom (Ben):** "The ui takes a bit of time to update, slow when
switching fps view."

**Root cause:** the context menu became its own OS window in 4.6.0
(#10) — so a click on the FPS row mutated settings and queued
actions, but NOTHING woke the main window: no input event, no
repaint request. The change sat queued until the main window's next
natural frame — imperceptible with the beam advancing, a visible
beat (or "until I move the mouse") with the scope quiet-asleep. The
F key never lagged because key input repaints by itself; only the
popup path was starved.

**The law:** any action pushed by the menu popup's frame wakes the
main window immediately (`chrome_dirty = true` + `request_redraw()`),
mirroring the key-press path exactly. Every menu row pushes an
action, so the wake needs no per-row wiring — and hover-only popup
frames wake nothing (no idle cost).

**Receipt (2026-07-07, quiet-asleep scope on the Muffin rig):** FPS
row clicked in the popup → the fps plate is on the main window in
the +350 ms screenshot (988 px changed in the corner crop);
two more clicks walked ■■ then □□ with the menu staying open;
Escape closed the popup with the app alive (#8 law re-receipted).
Also in this release: the squares moved to the row's LEFT, sitting
in the same column as the sibling checkbox boxes (Ben: "moved to
the left with the other boxes").

## #13 — Local playback plays but no sound; the live volume slider is dead (fixed v4.6.2)

**Symptom (Ben):** "The local music playback functionality is
broken… it plays the audio but doesn't output to speakers."

**Root cause, two layers:**
1. **WirePlumber memorizes per-app stream volume and re-applies it at
   connect.** Ben's `~/.local/state/wireplumber/restore-stream` held
   `application.name:Phosphor:channelVolumes=0.125;0.125` — every new
   playback stream came up at 12.5% (near-silent) regardless of what
   the app asked for.
2. **Volume changes couldn't fix it live.** `set_volume` rode
   `pw_stream_set_control(SPA_PROP_volume)`. That is honored only
   BEFORE `connect`; after connect it is a silent no-op (PW 1.0.5 +
   pipewire-rs 0.9.2 — receipted: the slider moved, the stream volume
   didn't). So the app couldn't override WirePlumber's memory.

**The law:** Phosphor OWNS its playback volume — the stream's data
callback multiplies samples by an atomically-published gain
(`AtomicU32` of `f32::to_bits`, one load per RT cycle, lock-free).
Nothing external (WirePlumber, pavucontrol memory) can silence it,
and the change is instant. The stream also sets `state.restore-props
= false` so WirePlumber stops re-applying its soft-volume memory at
connect. The scope ring is fed UPSTREAM of the gain — the beam always
draws the full signal regardless of listening volume. (Deliberately
NOT `state.restore-target = false`: that made session-manager
re-routes bounce back to the default sink within a second — the
playback stream never targets the vacuum sink anyway.)

**Receipt (2026-07-08):** the process callback's gain, traced via the
new `PHOSPHOR_AUDIO_LOG=1`, followed `ctl volume` live
(0.729→0.001…) with a stable Arc pointer; the audible stream's PW
volume stays 100% (WirePlumber memory inert); the beam is unaffected.
The isolated-rig monitor capture read false negatives through the
nested-PipeWire isolation (the phosphor skill's known audio gotcha) —
Ben's real machine is the acceptance receipt.

**Diagnostic that ships:** `PHOSPHOR_AUDIO_LOG=1` — the audio sibling
of `PHOSPHOR_GEOM_LOG`, tracing the volume/stream story to stderr.
Audio bugs are the hardest to receipt headlessly; the log is the
receipt on a real machine.

## #14 — Theme/glass changes don't apply on the CPU (cairo) renderer (fixed v4.6.2)

**Symptom (Ben):** "The theme isn't applying to cpu mode, it just
stays in amoled when it's on glass tint, the glass isn't tinted with
the theme."

**Root cause:** the GPU renderer re-reads the theme + glass alpha
EVERY frame (they ride the composite uniforms). The CPU raster worker
only produced a new frame when new SEGMENTS arrived — a `RasterJob`
was submitted solely inside the `advancing` branch. So on a paused or
silent scope (no new segments) the last-composited frame stayed on
screen forever: toggling glass or switching beam color did nothing
until audio moved again. The stale frame kept whatever theme/alpha it
was baked with — "stuck in AMOLED".

**The law:** the CPU path re-composites on a STYLE change even when
the scope is idle. A `RasterStyle` tuple (theme, glass alpha, grid,
grid spacing, beam focus, persistence, display scale, w, h) is
stamped each advancing frame; when it changes with no advancing
frame, the shell submits a **restyle-only** job (`advance: false`) —
the worker re-composites the EXISTING energy planes under the new
style without advancing decay (advancing would decay/erase the
picture). A pending flag keeps the redraw loop alive one extra tick
so the recomposited frame lands past the idle early-out.

**Receipt:** unit test `restyle_job_recomposites_without_advancing`
(raster_worker) — a restyle job carries the new theme + glass alpha
(pane A < 255) while the deposited energy survives (max A > 200,
i.e. NOT decayed). Live: on a paused cairo+glass scope, `ctl theme`
repaints the beam in the new color (GPU path was always correct —
it re-reads per frame).

## #15 — The Cinnamon applet "crashed" on a scope-view change; stale icon (fixed applet 2.1.0)

**Symptom (Ben):** "The cinnamon applet crashed when I changed scope
views… and the icon for the applet is the old version in the applet
picker."

**Root cause (crash):** the applet spawns `phosphor feed` and, by the
original v3-verbatim design, did NOT respawn it if it died — "power-
cycle recovers". When the feed process is killed out from under the
applet (an app relaunch, a `pkill -x phosphor` — its comm is
"phosphor", a documented foot-gun; a feed crash), the applet froze on
its last frame forever and only a manual power-cycle brought it back.
That reads as "the applet crashed". (Reproduction proved the feed
itself is clean through every mode, exit 0, and the applet JS never
throws on `_setMode`/`_paint` — verified live via Cinnamon Eval. The
failure is the un-respawned dead feed.)

**Root cause (icon):** the applet-picker (cinnamon-settings) resolves
its icon as `icon.png` in the applet dir — and that file overrides
the metadata `icon` field (ExtensionCore.py: the icon.png branch runs
last and wins). The shipped `icon.png` was the OLD all-green 4-panel
icon, pre-dating the v4.2 four-color-quadrant icon.

**The laws:** (1) the applet self-heals — an unexpected feed EOF/error
(distinguished from OUR intentional stop by a `_feedStopping` flag)
schedules ONE restart with backoff (0.8s→3.6s), giving up after 5
rapid failures with a tooltip so a truly-missing binary can't spin a
respawn storm; a healthy line resets the counter. (2) the paint
handler can NEVER throw to Cinnamon's applet-unload boundary — the
`repaint` body is wrapped, logs on error, and disposes the Cairo
context exactly once in `finally`. (3) the applet icon.png is
regenerated from the current `packaging/phosphor4-scope.svg` (RGBA)
whenever the app icon changes; metadata `icon` points at
`phosphor-scope` (the deb's hicolor icon) for consistency.

**Receipt (2026-07-08, Ben's live Cinnamon via Eval):** killed the
feed → `proc=null restartTimer=pending restartCount=1` → 2.5s later a
NEW feed pid, `proc=alive frames=10 fps=60 restartCount=0`. The
applet survived every mode cycle with the popup open. Installed
icon.png md5-matches the repo (RGBA, four colors).

---

## #16 — The ctl client and server spoke different dialects (fixed 2026-07-10)

**Symptom:** `phosphor ctl target 42` failed with "target needs an
'id'" even though the schema advertises `integer|string`; every server
error's `fix` suggested flag syntax (`--seconds`, `--name`, `--path`)
the positional CLI parser rejects; `phosphor schema` published types
the runtime never emits (`duration_seconds` non-nullable vs
`Option<f64>`, `vacuum.file` string|null vs bool, `capture.target_id`
integer|string|null vs `Option<String>`); the tap `hello` was
fabricated client-side before any server byte, and a dead server was
indistinguishable from a clean stop (both exit 0, no end marker).

**Root cause:** client (agent.rs `build_ctl_message`) and server
(control.rs `parse_verb`) each kept a private copy of the verb
grammar, and the schema was a third hand-authored `json!` literal —
three representations of one fact, each free to drift. Server tests
even asserted the wrong fix syntax (`--path`), locking the drift in.

**The laws:** (1) ONE typed representation (`protocol.rs::CtlRequest`)
that the CLI builds and the server parses — a verb round-trips by
construction, and `CtlRequest::EXAMPLES` drives a 6-step round-trip
test (CLI text → typed request → real socket framing → server parse →
validate → response) for every verb plus a schema-coverage check.
(2) Every server `fix` string is executable verbatim — a test re-parses
each `phosphor ctl …` fix through the CLI parser. (3) The probe schema
must validate a serialized `StatusSnapshot::default()` (nullability
included) — the snapshot-vs-schema test kills silent type drift.
(4) The tap handshake is SERVER-emitted (protocol version, app
version, pid, socket path — it names who answered), and the client
ends the stream with an `end` event carrying a reason; a server that
vanished before any line is exit 4, a consumer hangup stays 0.
(5) `--socket <path>` / `PHOSPHOR_CTL_SOCKET` pin one instance when
several are up.

**Receipt:** `cargo test -p phosphor-app` — 77 tests green, including
`every_verb_round_trips_over_a_real_socket` (22 CLI examples over real
UnixListener sockets), `tap_first_line_is_the_server_hello`,
`every_wire_fix_is_an_executable_cli_command`,
`default_status_snapshot_validates_against_the_probe_schema`, and
`schema_ctl_verbs_match_the_shared_protocol_exactly`. The applet feed
protocol (frozen v3) is untouched.

---

## #17 — Scoping Spotify makes the paused local track unreachable (fixed 2026-07-10)

**Symptom (Ben):** "No audio on local playback (music files) when
switching to spotify; and if a track is playing and you try to mix it
with spotify, then switch back to the local player — no sound."

**Root cause:** picking a target correctly PAUSES the local track
(double-feed law) — but the transport then followed the beam
completely: `ui_transport` swapped the ENTIRE local row for the
external player's controls the moment `linked_player` matched, and
`apply_external_command` routed media keys the same way. The paused
local file kept only Space and playlist clicks — invisible paths. So
pressing the visible play button steered SPOTIFY (or nothing, if its
MPRIS entry was stale), and the local track sat paused forever = "no
sound." The mix face was worse: `BeamSource::Mix` passes a None
app-key and `linked_player(None)` falls back to "whoever is Playing" —
ANY playing external player hijacked the transport during a mix.
The engine was proven innocent first:
`examples/pause_resume_probe.rs` walks play→pause→capture→resume,
track-switch-under-capture, and the empty-mix round-trip against the
REAL PipeWire server — all stages pass at the stream level.

**The law:** the loaded local track owns the transport (buttons AND
media keys), playing or paused; the beam's player gets the controls
only on an empty deck. One predicate says who owns the deck —
`transport_player` (pure, tested) / `Shell::transport_external_player`
— and the transport row + `apply_external_command` both use it. The
now-playing overlay deliberately does NOT: it follows the beam via
`linked_external_player` regardless of the deck.

**Receipts:** `loaded_local_track_owns_the_transport` (mpris_client)
pins all four faces: app-key match + loaded deck → local; mix/None +
loaded deck → local; both → external on an empty deck.
`pause_resume_probe` = the engine-layer receipt (7/7 stages, real PW).
Ben's machine is the acceptance for the felt gesture (rig audio is
false-negative — skill gotcha).

## #18 — The open menu halves the scope; clicking out takes multiple tries (fixed 2026-07-10)

**Symptom (Ben):** "When the scope is playing, right click makes it
run really slow… even left clicking out of the right click menu takes
multiple tries. Are things getting stuck on the same thread?"

**Root cause, two independent movers (and yes — one thread):**
1. **A second vsync'd surface presented on every loop pass.** The
   popup rendered unconditionally from `about_to_wait` (every wake,
   ≥ once per scope frame), AND self-perpetuated via `request_redraw`
   after every paint — on a surface configured `PresentMode::Fifo`.
   Every popup present BLOCKED the one thread until the popup's
   vblank, serialized behind the scope's own present: the scope lost
   a vblank-wait per frame the whole time the menu was open.
2. **The invisible canvas swallowed dismissal clicks.** The popup
   window is a 560×840 canvas so submenus can flare, but the visible
   card is ~230 px wide — the rest is transparent void that still
   OWNS input. A "click outside the menu" that landed inside the
   canvas reached neither the main window (whose press is the
   dismissal path) nor any egui widget: it did nothing. Whether
   dismissal worked depended on whether the click fell inside an
   invisible rectangle — Ben's "very inconsistent".

**The laws:**
- The popup surface uses the SAME present-mode ladder as the main
  window (Mailbox → Immediate → Fifo last resort). Never put a
  second Fifo surface on the render thread.
- The popup repaints on DAMAGE only: input events over it (egui
  `repaint`, RedrawRequested excluded — the main window's own trap),
  egui's animation deadline (floored at ~60 fps; a menu never needs
  the scope's rate), and any drained action (menu rows mirror live
  state). Idle menu = zero renders; the wake scheduler sleeps on
  exactly those terms.
- A press on the popup's canvas that hits neither the visible card
  rect nor a flared submenu area (`Order::Foreground` areas — the #1
  law's layer test, popup-side) is a DISMISSAL.

**Receipt:** `tests/receipts/menu-behavior.sh` (nested-Muffin rig,
2560×1440, silent tone): fps with the menu open held 93.0 against a
96.1 baseline (was a collapse); void-click dismissed on the FIRST
try and 10/10 round-trips; main-window-press dismissal re-receipted;
hover highlight live under damage pacing (screenshot leg).

## #19 — Stale cursors ride mode switches; the postcard dialog drags the window (fixed 2026-07-10)

**Symptom (Ben):** "The cursor regularly gets very messed up when
switching views (mini to regular, regular to fullscreen to mini)…
When I open the Export signal postcard, the window moves around with
my mouse making it impossible to hit the x."

**Root cause, two movers:**
1. **Our direct `set_cursor` calls bypass egui_winit's cursor cache.**
   The mini's resize-hint handler sets NwResize/EResize/… straight on
   the winit window; egui_winit only re-sets the cursor when EGUI's
   own icon changes, and its cache still said Default — so nothing
   ever restored the arrow. A resize cursor grabbed near a corner
   survived M/F11 into the next mode and stuck there.
2. **Every interior mini press became a WM move-grab** — including
   presses on egui furniture (the postcard dialog, the playlist
   slide-over, kit cards). Aiming at the dialog's ✕ started
   `drag_window()` instead: the whole window chased the mouse, and
   the grab swallowed the release egui needed (the #1-era pattern,
   fourth appearance).

**The laws:**
- Whoever bypasses egui's cursor cache must also restore it: forced
  cursors are tracked (`forced_cursor`), set only on change, and
  reset to Default by `set_mini_mode` (both directions) and
  fullscreen toggles. Hints show only over the BARE scope.
- The mini's WM-grab machinery (move, resize, double-click restore)
  fires only when the press lands on the bare scope —
  `scope_hovered`, the occlusion-aware gate the wheel already uses
  (NOT `wants_pointer_input`, the standing-law trap). Focus is still
  claimed on every press (#5). Presses over egui furniture reach
  egui.

**Receipt:** `tests/receipts/mini-furniture.sh` (Muffin rig, 1440p):
drag over the playlist pane → window stationary AND zero new
WM-grab lines in the geom log; pane row click switched the track
(probe, a-tone→b-tone); bare-scope press still reached the WM-grab
path (drag law intact); mini leave clean. Cursor-icon staleness has
no headless introspection — the reset code paths are the receipt,
Ben's desktop is the felt acceptance.

---

## #20 — `phosphor schema` published a contract without its own envelope (fixed 2026-07-22)

**Symptom:** `phosphor schema --json` emitted the complete machine map but omitted
`status` and `ts`, even though Phosphor's own module contract, agent guide, and the
workspace `AGENT-CLI-STANDARD` require every one-shot, including discovery, to carry
`{status,tool,version,ts}`.

**Root cause:** `run_schema` deliberately treated discovery as an exception and
`schema_document` hand-authored only `tool` and `version`. The exception survived even
after workspace ruling R5 named Phosphor's missing fields as a known hole.

**The law:** discovery is a one-shot, not a side channel. Its machine map may remain
always-JSON and pretty-printed, but the top-level document wears the same complete
envelope as every other one-shot. A schema regression test pins all four fields and a
nonempty timestamp.

**Receipt:**

```bash
cargo test -p phosphor-app agent::tests::schema_doc_parses_with_live_nonempty_enums
cargo run -q -p phosphor-app -- schema --json \
  | jq -e '.status == "ok" and .tool == "phosphor" and (.version | length > 0) and (.ts | length > 0)'
```

---

## #21 — The native Wayland window disappears on AMD/RADV (fixed v4.7.3)

**Symptom (Ben):** Phosphor's window "disappears for seemingly no reason" during a
Sway session. The Xwayland workaround also crashed in winit's X11 keyboard path.

**Root cause:** RADV advertised `Rgba16Unorm` before the ordinary 8-bit surface
formats. Phosphor's non-sRGB preference selected it without checking
`TextureFormat::required_features()`. egui then created a render pipeline that
needed `TEXTURE_FORMAT_16BIT_NORM`, although the device did not enable that
feature, so pipeline creation panicked and the process exited.

**The law:** the non-sRGB preference applies only after the selected format's
required features are a subset of the requested device features. If the device
cannot render any non-sRGB choice, Phosphor selects another renderable advertised
format. Surface-format ordering is a tested input, not an adapter assumption.

**Receipts:** `surface_format_skips_unsupported_radv_rgba16` replays RADV's
`Rgba16Unorm`-first order with no 16-bit-norm feature and selects `Bgra8Unorm`.
`surface_format_falls_back_to_renderable_srgb` proves the compatible sRGB fallback.
The 2026-07-27 live Sway receipt from commit `885b2da` removed the X11 bridge,
mapped the native 984×644 window, rendered the beam, and stayed alive.

```bash
cargo test -p phosphor-app shell::tests::surface_format_
```

---

## Standing laws (older repeat families — one line each, don't relearn)

- **Focus trap:** egui 0.33 `wants_keyboard_input()` ==
  `focused().is_some()` and clicked buttons KEEP focus. Keyboard gate
  is OUR `text_focus_ids` registry; every text-capable widget must
  register each frame or typing s/g/f in it fires shortcuts.
- **Scope wheel gate:** `wants_pointer_input()` counts the
  CentralPanel itself — gate wheels on the scope response's
  occlusion-aware `hovered()`, stored per frame.
- **Menu vs mini settle:** never re-square/snap the mini while
  `context_menu_open` — the window sliding under an open menu was
  "right click glitches out a ton".
- **Escape** walks the leave-cascade (compose → fullscreen → mini →
  **Close**): in a plain normal window Escape QUITS THE APP (v3 law).
  It is not a popup closer — never send it casually in receipts (it
  killed a test instance mid-receipt on 2026-07-07).
- **Version law:** egui 0.33 ↔ egui-wgpu 0.33 ↔ wgpu 27 ↔ winit 0.30.
  The glue defines the set; egui-phosphor 0.11 matches egui 0.33.
- **sRGB double-encode:** prefer a non-sRGB surface; else set the
  `hw_encode` uniform so the shader skips its gamma pow. Offline path
  stays 0/false or goldens break.
- **Repaint law:** honor `viewport_output.repaint_delay` via
  `next_frame_due`; `Resized` must set `chrome_dirty` or exposed
  regions band black.
- **Resolution law:** UI receipts run on a **2560×1440** Xvfb (Ben's
  panel) — space bugs (scroll cages, hidden options, squished popups)
  are invisible on small test screens. Windowed AND the tight cases
  both get receipts; "fits on my rig" is not a receipt.
- **Receipt tooling:** winit DROPS xdotool `--window` synthetic keys —
  focus the window (`windowfocus` on WM-less Xvfb, `windowactivate`
  otherwise) and send XTEST. `xdotool click 4` = TWO LineDelta events.
  Keep synthetic-input windows short on Ben's real display.
- **Process hygiene:** `pkill -x phosphor` kills the applet's feed
  (comm is "phosphor"); `pkill -f` self-matches the shell — use
  patterns like `phospho[r]`.
- **Isolated instances:** own `XDG_RUNTIME_DIR` (short path, SUN_LEN
  ~108B) + hand back `PIPEWIRE_RUNTIME_DIR=/run/user/1000` +
  `PULSE_SERVER` or it goes deaf; `PHOSPHOR_NO_SINGLE_INSTANCE=1`;
  fakehome so Ben's settings.json is untouched; `ctl volume 0` before
  loading tracks or the test plays on his speakers.
- **Bench fixtures:** `noise`/`scene` cuts are NOT in the repo and not
  Rust-regenerable; after a /tmp wipe recover
  `tests/bench/signals.py` from git history (`git show
  5a33b59^:tests/bench/signals.py`) and regenerate the 240 s cut into
  /tmp/phosphor-bench (SHA-verified against v3-baseline.json).
  "signal unavailable" is environmental, not a perf regression.

---

## #22 — A typo'd verb opened the scope instead of failing (v4.7.3 → fixed v4.7.4)

**Symptom (found by conformance, not by a user):** `phosphor nonsuchverb`
did not fail. On a desktop it fell through to the FILE path and **raised
the scope window** — an agent's typo stealing focus on Ben's screen.
Headless it died inside winit ("neither WAYLAND_DISPLAY nor
WAYLAND_SOCKET nor DISPLAY is set") and **exited 0**, so a script could
not even tell that anything went wrong.

**Root cause:** `main`'s match ended with `_ => launch_gui(&arguments)`.
Every unmatched word was therefore treated as a track to open. This is
the hole AGENT-CLI-STANDARD §4 poked at this tool ("the bare `[FILE]`
fallback swallows typos and steals focus"), still open four releases
later because nothing re-checked it.

**The law:** a bare word that is not a verb and **is not an existing
file** is a typo. It exits 3 with `unknown command` and the usage.
Existing files still route to the GUI, so `phosphor track.wav` is
untouched — the check is `Path::new(name).exists()`, not a guess about
shape.

**The receipt:** `scripts/conformance.sh` C5b asserts exit 3, that the
message says "unknown command", that usage is shown, and that the
output contains no winit/GUI trace. Mutation-proven: deleting the arm
drops the suite from 13/13 to 11/13 and names `[exit-4]`,
`[does-not-say-unknown-command]`, `[shows-no-usage]`. C5 independently
holds the exit code at 3.

**Also closed in the same pass:** `phosphor kit` with no verb, `kit`
with a verb but no file, and `kit <unknown-verb>` all printed usage to
stderr and left **stdout empty** — correct exit 3, nothing for a piped
agent to parse. They now emit the error envelope with a `fix` when
JSON is wanted. C4 covers it.

**Known non-bug, so it stops being rediscovered:**
`phosphor-render-cpu`'s `timing_noise_workloads` asserts a
2.0 s/frame ceiling. It passes alone (~50 s) but can fail under a
parallel `cargo test --workspace --release` on a loaded machine, where
the CPU is contended by other test binaries. Verified both ways on
2026-08-02 with and without the changes above. It is a load-sensitive
performance sanity check, not a regression detector.


## #23 · Background launch retained a native Wayland route (2026-09-05)

**Symptom:** Xvfb isolation could still launch the app on the real Wayland desktop.
**Cause:** winit prefers inherited `WAYLAND_DISPLAY` or `WAYLAND_SOCKET` over the new X11 `DISPLAY`.
**Law:** the background child removes both Wayland routes before `xvfb-run` starts the GUI.
**Check:** `background_launch_removes_both_wayland_routes` checks the actual command environment and arguments.
The native UI skill distinguishes X11 isolation from native Wayland acceptance.

## #24 · CLI error paths, incomplete reports, and encoder deadlock (2026-09-05)

**Symptom:** invalid options reached work or connection setup. Render and benchmark responses lacked the agent envelope.
An encoder failure could leave the render command blocked forever.
**Cause:** parsers accepted incomplete input, benchmark failures lost partial results, and ffmpeg pipes were drained serially.
A decoder blocked on its stdout while the parent waited for it after the encoder exited.
**Law:** reject invalid arguments before work. Keep partial benchmark results and return actionable runtime errors.
Drain bounded stderr concurrently. On encoder failure, kill the decoder, drop its stdout, and reap both children.
Shared envelope timestamps use native UTC formatting instead of a `date` subprocess.
**Checks:** `desktop_cli` exercises real short renders, invalid rates/dimensions, encoder failure, stderr backpressure, child reaping, and schema requirements.
The installed baseline timed out after six seconds on encoder failure. The repaired debug build returned exit 4 immediately.
`scripts/conformance.sh` isolates config/runtime/display state and replaces its accidental GUI-launch check with parser rejection.

## #25 · Native menu repeated the RADV format crash (2026-09-05)

**Symptom:** an actual right-click crashed the installed app while creating the secondary GPU surface.
**Cause:** only the main surface used the feature-filtered selector from #21. The popup still accepted unsupported `Rgba16Unorm`.
Wayland also focuses an ordinary secondary toplevel, unlike an X11 override-redirect popup.
**Law:** every surface uses the same device-feature filter. Parent focus loss must not destroy a newly focused native menu.
**Check:** a native SwayFX pointer gesture opened the repaired popup. Clicking Resume capture changed `probe.capture.on` from false to true and closed it.
Escape and explicit click-away retain dismissal ownership.

## #26 · Keyboard focus was erased and shared keys had two owners (2026-09-05)

**Symptom:** toolbar buttons could not retain Tab focus. Custom-painted controls did not show their focused state.
**Cause:** every frame surrendered non-text focus. Removing that purge exposed duplicate Space activation and camera-arrow ownership.
**Law:** retain focus and paint its rim. Outside text editing, only the application consumes Space.
Focused widgets own navigation arrows. The bare scope keeps camera arrows. Global F/M shortcuts remain available.
**Checks:** native Tab then Enter toggled capture. Space toggled it once, not twice.
Real numeric text editing survived a native resize and changed only gain to 2.5.
Pure routing tests cover focused slider, popup, bare scope, Space, and M cases.
Follow-up native acceptance uses Shift+Tab from the numeric Gain readout to the Gain slider in Helix.
Left reduces gain without changing camera state. Bare-scope Right changes yaw by 0.1 radians without changing gain.
A pointer adjustment alone does not prove keyboard focus. A keysym named `ISO_Left_Tab` does not supply the Shift modifier.

## #27 · Idle CPU restyle polls spun and stale completions ended them (2026-09-05)

**Symptom:** a pending restyle requested immediate redraws. An older style completion could clear a newer pending job.
Headless monitors reporting 0 Hz also selected unlimited rendering accidentally.
**Cause:** pending state used a boolean without submission identity. Unknown refresh and explicit unlimited mode shared zero.
**Law:** pace restyle checks at 16 ms. Carry a generation through each worker job and completion.
Only the matching restyle clears pending state. Reset the stamp when rebuilding the renderer.
Unknown refresh falls back to 60 Hz. Explicit unlimited mode remains available.
**Checks:** bounded worker tests preserve zero, maximum, and successive generation markers. Frame-cap tests cover unknown, explicit, and monitor modes.
Native paused theme switching has a screenshot receipt. Software compositor timing is not a GPU performance benchmark.

## #28 · Narrow chrome overflowed and AUTO showed remembered gain (2026-09-05)

**Symptom:** toolbar and transport controls clipped at narrow widths. AUTO could display manual gain while the beam used effective gain.
**Cause:** nonwrapping rows and minimum-only combo widths let long names consume the row.
**Law:** wrap complete semantic groups with stable widget IDs. Bound the source combo in its own cell.
Keep refresh and settings reachable. AUTO displays effective gain without overwriting the remembered manual value.
Transport time receives its own seek row. Operational status remains visible, not hover-only.
**Checks:** actual 980/640/480-pixel native screenshots, long source and filename cases, real egui wrap/ID tests, and native numeric editing.
An early candidate still clipped because `push_id` surrounded allocation. A later candidate wrapped unnecessarily because it used full width instead of remaining row width.
Both failed visual checks and were corrected before installation.

## #29 · Native mini geometry completed before its surface caught up (2026-09-05)

**Symptom:** `probe.window.mini` became false while the compositor still showed a 276x276 client instead of 480x640.
**Cause:** winit can return `Some(applied_size)` from `request_inner_size` without sending `Resized`.
The app discarded that return, kept its old GPU surface size, and cleared its goal from `inner_size()` alone.
Late decoration configures could then reverse the apparent result.
**Law:** synchronous applied sizes and resize events share surface configuration. A geometry goal requires matching window, surface, and presented sizes.
Keep the existing bounded retry. Require 240 ms without mismatch before completion. Reset settlement after a contradictory size.
Ignore queued events from other or destroyed window IDs after popup routing.
**Checks:** native logs show late 484x644 and 276x276 configures followed by recovery to 280x280 mini and 480x640 normal clients.
The compositor tree verifies actual restored dimensions. A pure timing test rejects immediate and interrupted settlement.
The stronger transport suite exposed a second case: the first contradictory configure arrived after 2.136 seconds, beyond the old 1.2-second deadline.
That path abandoned restoration without one corrective request. A first mismatch now gets a 1.2-second correction window within a five-second overall ceiling.
Repeated mismatches cannot extend either budget. A pure regression replays the observed delay and checks both limits.

## #30 · Short normal windows clipped transport below the surface (2026-09-05)

**Symptom:** a 480x240 normal window showed a clipped seek row and no scope area.
**Cause:** responsive groups increased chrome height, but the top panel had no bounded vertical viewport.
An initial scroll-container repair inherited the panel's remembered height and trapped even a tall window at 64 content pixels.
Its touch-drag background also added an unwanted Tab stop.
**Law:** budget chrome from the current client height before panel allocation. Offer that budget to the scroll area, not the panel's old height.
Let content shrink when it fits. Preserve a visible scope area when it does not. Desktop wheel and scrollbar input must not add a touch-drag focus target.
**Checks:** `instrument_scroll_grows_after_resize_and_keeps_widget_ids` exercises 640 to 240 to 640 height in one egui context.
Native wheel input reveals the seek axis in a 480x240 client. A real drag seeks the paused file from about 90 to 30 seconds.
Reverse wheel input restores acquisition controls. Tall-window Tab, numeric editing, seek, popup, fullscreen, and mini checks remain in the same native suite.


## #31 · Pausing an external player removed its resume controls (2026-09-05)

**Symptom:** with an empty local deck and whole-output capture, clicking Pause stopped VLC but removed Phosphor's transport row.
A second click at the old Play position could not resume the external player.
**Cause:** whole-output selection accepted only players whose MPRIS status was Playing. Transport reused that audible-only overlay selector.
**Law:** transport remembers the last linked bus and retains it while Paused or Stopped. A currently Playing player takes priority.
Do not choose an arbitrary idle player when the remembered bus disappears. An explicit app key and a loaded local deck keep their existing ownership.
The now-playing overlay remains audible-only. The remembered bus is session state, not a saved setting.
**Checks:** native VLC on a private D-Bus session with dummy audio reproduces the disappearing row in the installed baseline.
The repaired native buttons pause, resume, advance, and return tracks. Real MPRIS metadata confirms both track changes.
Play also recovers a stopped VLC. A loaded local file resumes through its own button without pausing VLC.
Pure tests cover paused/stopped retention, disappeared buses, unrelated paused players, explicit app keys, playing-player priority, and local ownership.
`tests/receipts/native-external.sh` retains the real-player regression and shares isolated startup/cleanup with the existing desktop suite.

## #32 · Every quit on Wayland ended in SIGSEGV (found 2026-12-07, fixed in 4.8.0, `7449062`)

**Symptom:** after the log's last line, each quit left a core dump: `wl_proxy_destroy` under `smithay_clipboard::worker`. 4.7.4 does it too.
Nothing visible broke, so nobody had looked; `coredumpctl` had been collecting them.
**Cause:** egui-winit's clipboard runs a worker thread on winit's `wl_display`. `run_app` drops the event loop, which disconnects the display,
before the Shell and the Clipboard inside its Graphics are dropped. The worker then destroys its selection proxies on a freed display.
**Law:** whatever holds a proxy on winit's display is dropped in `ApplicationHandler::exiting`, the last callback with the connection alive.
The float surface and the Graphics go there. A new owner of Wayland objects joins them.
**Checks:** on the headless SwayFX stage the dump count stayed the same across six quits (`ctl quit` from full twice, from the mini, with the float on,
a compositor close, after playing a file). The last build before the fix added one on its quit (30 → 31). Not tried: X11, a tray quit, a session logout.

## #33 · The full window came back mini-sized after a quit from the mini (found 2026-12-08, fixed in 4.8.0, `632b6cb`)

**Symptom:** quit while in the mini, launch again: the full window opened as a 314x314 square with its chrome crammed in.
**Cause:** not ours alone. swayfx-nexus remembers floating geometry per app (`floating-memory.tsv`) and hands a relaunch the last window's size.
The last window was the mini. The app accepted whatever size the compositor configured.
**Law:** `launch_size_fix`: within 1.5 s of launch, a square of exactly `mini_size` that is not the saved window size gets one request for the saved size.
Nothing else is corrected: a user who saved the full window at that square keeps it. Position stays the compositor's (a Wayland client cannot place itself).
**Checks:** stage, twice: quit from the mini, relaunch, window rect 1100x700. A pure test covers the square, other sizes, a saved square, a late event, and no launch time.

## #34 · A snapshot at rest never answered (found 2026-12-08, fixed in 4.9.0, `675a0db`)

**Symptom:** with no track and no capture, `ctl snapshot` timed out after 10 s with the PNG already on disk; the next call answered `export already running`,
and the `saved …` toast never showed.
**Cause:** with nothing playing the event loop sleeps. The export thread sent its result into a channel the loop reads only when it wakes, and nothing woke it.
**Law:** a worker that hands the loop a result also sends the loop's proxy event. Snapshot, clip and postcard do.
**Checks:** stage, three of three: `ctl snapshot` at rest answered with its path in 0.15 s and the toast showed. Not run: clip and postcard at rest;
4.8.0 (the poll was unchanged since, so the bug is likely older).

## #35 · `ctl target` did not record its pick (found 2026-12-08, fixed in 4.9.0, `a2c48de`)

**Symptom:** pick a source with `ctl target`, open a track, press LIVE: the scope went back to the old source.
**Cause:** only the strip's chip wrote `settings.target_id`. `ctl target` started the capture without recording it, and the next start from settings used the old pick.
**Law:** the pick is recorded in the `TargetPicked` handler, one place for the chip and for ctl.
**Checks:** stage: after a ctl pick, a track, a pause and LIVE, the source chip was pixel-identical to the one right after the pick
(0 pixels differ; 841 against the default's chip). Not seen: a mix pick (`StartMix` is another path), the pick surviving a restart.

## #36 · The rail kept a scoped player's old state while the scope slept (found 2026-12-08, fixed in 4.12.2, `2f3165e`)

**Symptom:** scoping a player over MPRIS (whole-output capture), the player paused on its own: the rail kept its pause bars, 6 s and more,
and turned to a play triangle only when the pointer crossed the window. A new title with the now-playing card off would have stayed old the same way.
**Cause:** the rail draws the transport player's status, title and cover, but nothing marked the chrome dirty when they changed. With the
capture quiet the scope sleeps and `frame()` early-outs unless the chrome is dirty; only a title change with the card on set it.
**Law:** the shell keeps the player the rail last drew; any difference marks the chrome dirty (and wakes a stopped loop).
`ExternalPlayer` carries no position, so the ~1 Hz roster refresh is not a change.
**Checks:** stage, silent mock player (`mock-mpris.py` (kept out of the repo by the language law: `~/Nexus/archive/🏮Nexus/2026-12-08/phosphor-deck-card/`)) on the private bus, scope asleep, no pointer:
Pause over the bus → play triangle 3 s later; Play → pause bars 3 s later. 4.12.1 on the same steps stayed stale. Not seen: Spotify on Ben's desk.
