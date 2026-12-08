# Handoff — next session starts here

## v4.13.1 CUT, not published (December 8, 2026 — the rail is back on the bottom)

Branch `nexus/desktop-pass`, on top of 4.13.0 (`3d13a53`). Nothing is pushed or tagged.

Ben, 15:14, with 4.13.0 on his own screen: "I actually agree with your origional style choice of having the playback on the bottom now,
this just isn't looking quite right... seems like a block that's out of place in the top left... I'll leave the design of that totally up
to you. other stuff working well though".

- **The transport is the bottom rail again**, as 4.12.2 had it: 40 high across the window, cover 28, previous / play / next, title, time,
  the deck's controls at the right end, the seek hairline on its top edge. `controls.rs`, `rail.rs` and `player.rs` are 4.12.2's files;
  `deck_card`, `deck_width`, `deck_shadow`, `Shell::deck_kind` and `Rail::bottom_edge` are gone. Drawers lie between the strip and the rail
  again; the track card is top-left under the strip whenever it shows.
- **Kept from 4.13.0:** the Auto gain row in the menu, stats top-middle (`on_picture::stats_plate`, now without the card to step under),
  the keys card's Float and Desk groups, the manual's Float section and right-click paragraph, the Max FPS hover text, the title bar.
- The lesson, for the next design call: he drew the top-left card himself and still found it wrong on glass. A layout is judged on his
  screen, not from the sketch; ship the small test before the polish around it.

## v4.13.0 CUT, not published (December 8, 2026 — the deck card, top-left)

Branch `nexus/desktop-pass`, on top of 4.12.2 (`fa109b8`). Nothing is pushed or tagged. Ben's 14:41 list on 4.12 (FEEDBACK.md, 12-08).

- **The rail is a deck card.** The transport left the full-width bottom bar for a card hanging under the strip's left end (68 high; 408 wide
  for a local deck at 900+, 280 otherwise, 240 in the narrow class): the cover 56 square, previous / play / next and the deck's controls
  beside it, title and time under them, the seek hairline on its bottom edge. The rest of the window is the scope's. The playlist drawer
  (and the right drawer, in a window narrow enough to meet the card) starts under it; the quiet line and the toast sit on the window's floor.
  The now-playing card shows only as the deck card fades, since they say the same thing in the same corner.
- **Auto gain is back in the right-click menu** (card, and the mini's sheet from 264 px up).
- **Stats sit top-middle**, the one number and the plate alike, in the window, the mini and the float; under the deck card where they would
  meet. The float hides them while it is being placed (its hint has that spot).
- **Keys and manual brought up to date.** The keys card has a Float group and, on a desk whose Sway binds Phosphor's chords
  (`SWAYSOCK` + `phosphor-toggle` on PATH), a Desk group: Super+O, Super+Ctrl+P, Super+Ctrl+O. Manual drawer: a Float section, the deck card.
- **The title bar** was never Phosphor's: Greenhouse's rule named `border pixel 2`. SetupScripts `6972435` removed it.

**Answered, not changed:** Max FPS above the monitor. A Wayland window is shown once per refresh of its output (stage, live signal:
162.7 fps at a 165 Hz headless output and 61.8 at 60 Hz, cap 480 and uncapped alike). Pacing is untouched; the hover text and the manual say so.

**Not here, by design:** glass in fullscreen. Sway paints black behind a fullscreen window (stage: windowed over red reads 204,35,34,
fullscreen 0,0,0). Ben, 14:51: do it in the SwayFX fork with the HDR build.

**Not seen:** his desk; Spotify in the card; scale 2.

**Next:** the SwayFX build: HDR trial + a see-through fullscreen window showing what is behind it (one logout for both).

## v4.12.2 CUT, not published (December 8, 2026 — the rail follows the scoped player)

Branch `nexus/desktop-pass`, on top of 4.12.1 (`57849b9`). Nothing is pushed or tagged. Fix commit `2f3165e` (BUGLOG #36).

- **The rail repaints when the scoped player changes on its own.** Paused from elsewhere, or a new track with the card off: with the
  capture quiet the scope sleeps, and the rail kept its pause bars and old title until the pointer came by. Now any change to the
  player it draws marks the chrome dirty.
- **4.12.1's rail cover is seen now**, on the stage, with a silent mock MPRIS player on the private bus (`mock-mpris.py` (kept out of the repo by the language law: `~/Nexus/archive/🏮Nexus/2026-12-08/phosphor-deck-card/`), REPRO
  '## Rail cover for a scoped player'): the cover, prev/pause/next and `galore — Oklou` in one row.

**Not seen:** Spotify itself on Ben's desk (an https cover through the cache, a real track change).

**Next:** the HDR trial (Ben's desk reports HDR10; SwayFX runs it in SDR), and whatever Ben's first presses of Super+Ctrl+O/P over a game show.

## v4.12.1 CUT, not published (December 8, 2026 — the scoped player's cover in the rail)

Branch `nexus/desktop-pass`, on top of 4.12.0 (`14b4ba3`). Nothing is pushed or tagged. Feature commit `da188f7`.

- **The rail shows the scoped player's cover.** For a player the beam scopes (Spotify over MPRIS) the rail drew no art; it now decodes the
  file the MPRIS client already fetched for the track card, once per player and file, from the first track on.

**Not seen:** anywhere. The stage has no MPRIS player on its private bus and plays only a silent paused track; the first look is Ben's.

**Next:** the HDR trial (Ben's desk reports HDR10; SwayFX runs it in SDR), and whatever Ben's first presses of Super+Ctrl+O/P over a game show.

## v4.12.0 CUT, not published (December 8, 2026 — the grid as a frame, the float's Trace backing)

Branch `nexus/desktop-pass`, on top of 4.11.0 (`29cf349`). Nothing is pushed or tagged. Feature commits `d6cd26f` (graticule), `fe292a6` (Trace).

- **The graticule is a frame of reference.** One division is the same amplitude at any gain, the phone's law
  `(0.1125 * gain).clamp(0.035, 0.55)`; the octave folding that added and dropped divisions as the gain moved is gone (Ben: 「The grid should be
  something that gives the user an objective *frame* of reference」). With auto gain on, the grid now breathes with the gain, as on the phone.
- **Trace backing for the float.** `float backing trace` (cells: Off / Soft / Solid / Trace): dark only near the beam, the rest of the screen
  untouched (Ben: 「adaptive darkness so that the beam "forges it's own path" of darkness」). Off was already the beam alone.

Proven: REPRO "The graticule is a frame of reference", "The float's Trace backing". **Not seen:** either on Ben's desk; Trace over a real game.

**Next** (Ben's list, 12-08): a scoped player's cover art in the rail; the HDR trial.

## v4.11.0 CUT, not published (December 8, 2026 — the mini's frame)

Branch `nexus/desktop-pass`, on top of 4.10.0 (`e862e66`, package smoke `23e35ba`). Nothing is pushed or tagged. Feature commit `104d405`.
Ben, 12-08: 「Definitely want the mini player to have that intelligent border behavior」 (the frame helps line it up, is unneeded once set,
a faint glow on hover).

- **The mini's frame is its own.** The float's 2 px frame: 0.6 for 1.2 s on entering the mini, full while a move or resize the mini started
  runs, 0.35 under the pointer, fading over 0.45 s.
- **Sway's border comes off while it is the mini.** `sway_border.rs` asks Sway over `SWAYSOCK` for `[con_id=N] border none` and gives back the
  border it wore when the mini is left. Away from Sway nothing is asked. probe: `window.sway_border_off`. Our compositor's force-SSD stays
  for every other window (PLAN Part H says why this lives in Phosphor).

Proven on the stage: REPRO "The mini's frame". **Not seen:** XWayland, Ben's desk, a Super+drag move (Sway's own; the mini gets the hover glow only).

**Next** (Ben's list, 12-08): the grid as a fixed frame like the mobile app's; a beam-shaped shadow behind the float; a scoped player's cover
art in the rail; the HDR trial.

## v4.10.0 CUT, not published (December 8, 2026 — the float in the hand)

Branch `nexus/desktop-pass`, on top of 4.9.0 (`c07c770`). Nothing is pushed, tagged `v4.10.0`, or released. A local .deb comes from `packaging/build-deb.sh`.
Ben, 12-08, on moving the float: 「super+ctrl+o is "resize mode, mouse can grab it and move it anywhere, no snapping, free form」, and the border:
it helps line the float up and is unneeded once it is set.

- **Placing.** `ctl float place [on|off|toggle]`: a clear overlay sheet over the output takes the keyboard (sway then drops a game's pointer lock
  and gives it back after, as his desk drawer does) and every click. Drag moves the float, edges or the wheel size it, Esc / Enter / a click beside
  it / a right click sets it; it is measured from its nearest corner and saved. Placing a float that is off floats it first.
- **The frame.** 2 px of the picture's ink inside the float's edge while it is placed (brighter under the pointer, full while held), with the side
  while it is sized and a one-row hint; for 1.2 s when the float first goes up; it fades over 0.45 s once set.
- **Changed.** The float ignores other layers' exclusive zones: it is measured from the output's edges, so a bar's reserved space no longer
  pushes it (Ben's desk: 30 px up).

Proven on the headless SwayFX stage: `docs/dev/DESKTOP-PASS-REPRO.md` "Placing the float by hand".
**Not seen:** a game holding the pointer (read from the compositor's source), XWayland, scale 2, two outputs, the frame over a bright beam.
The keys live in SetupScripts (D-127): Super+Ctrl+P floats, Super+Ctrl+O places.

**Next** (Ben's list, 12-08): the same frame rule for the mini (compositor work in swayfx-nexus); the grid as a fixed frame like the mobile app's;
a beam-shaped shadow behind the float; a scoped player's cover art in the rail.

## v4.9.0 CUT, not published (December 8, 2026 — the room around the picture)

Branch `nexus/desktop-pass`, on top of 4.8.0 (`a628159`). Nothing is pushed, tagged `v4.9.0`, or released. A local .deb comes from `packaging/build-deb.sh`.
The layout half of the desktop pass: `docs/dev/DESKTOP-PASS-DESIGN.md` items 22–34, then six fixes from looking at them (F1–F6).

- **The picture is the whole window.** The strip on top (LIVE lamp, source chip, MODE chip, GAIN / GLOW / BEAM, snapshot, clip, float, mini, manual, settings)
  and, while a track is loaded or a player is linked, the rail at the bottom (art, previous / play / next, title — artist, time, volume, vacuum, shuffle, repeat,
  playlist; the seek line on its top edge) lie over it. Both fade 2.5 s after the pointer rests while a signal plays and return on motion; `Controls: Always` keeps them.
- **Sizes.** Three classes by width (900 and up, 560–899, under 560; under 420 high counts as the smallest). What doesn't fit leaves on purpose.
- **Fullscreen** wears the same chrome, fading after 2 s; the toast says `Esc leaves`.
- **Drawers over the scope.** Settings on the right (320 px), the playlist on the left (280), the manual in the right drawer. Settings: four sections
  (LOOK, SIGNAL with a Source row first, WINDOW, ENGINE) on one grid; rows that don't apply aren't drawn; the foot reads `PHOSPHOR 4.9.0 · MANUAL · KEYS ?`.
- **Keys card** on `?`, `H`, F1. Esc closes what lies over the scope first, then compose → fullscreen → mini; in the plain window it still quits (Ben kept that, 12-08).
- **Source list** grouped without `OUT ·` / `IN ·` prefixes, as wide as its longest name within the window, names elided in the middle.
- **LIVE means live.** With a track loaded the lamp pauses it and scopes the source; play on the rail takes the beam back.
- **Fixed.** A snapshot at rest hung its `ctl` reply (BUGLOG #34); `ctl target` forgot its pick (#35).

Proven on a headless SwayFX stage only (2560x1440@165): `docs/dev/DESKTOP-PASS-REPRO.md`.
**Not seen:** the strip and rail fill over a bright beam, Glass with the chrome, X11, scale 2, an external player's rail, chips dragged or scrolled,
the cursor over the foot links, the hover on an elided source name, the drawers' scrollbars at 800 / 520 / 320 wide.

**Next** (Ben's list, 12-08): a frame that shows while the mini or the float is being placed and fades once it is set (the mini's part is compositor work);
a way to move the float; the grid as a fixed frame like the mobile app's; a beam-shaped shadow behind the float; a scoped player's cover art in the rail.
Open: Glass on `Rgb10a2Unorm` against an 8-bit surface (PLAN, Part G).

## v4.8.0 CUT, not published (December 8, 2026 — the scope floats over a fullscreen game)

Branch `nexus/desktop-pass`, on top of `ea8f1da` (the commit Ben's installed 4.7.4 was built from; local tag `v4.7.4-stable`).
Nothing is pushed, tagged `v4.8.0`, or released. A local .deb comes from `packaging/build-deb.sh`.
Ben's ask (2026-12-07): the mini over Arc Raiders, the pin button that did nothing, the wonky right-click, and a design and technical pass.

- **Float.** `P`, the pin button, or `phosphor ctl float on|off|toggle` hangs the scope on a wlr-layer-shell OVERLAY surface:
  above fullscreen windows, click-through, never focused. It paces to the output it is on and draws at that output's buffer scale.
  It needs Vulkan and a compositor with wlr-layer-shell. Where there is none, the pin says so (`Caps`, one record of what the window system allows).
- **Menu.** One card drawn inside the window (pages, not submenus); in the mini it is a sheet. The second toplevel window is gone.
- **Mini.** The edge shows on hover, the pointer recalls the track, the track card sits on a plate, "no signal" is one elided line.
- **Colour.** Hairlines in straight alpha, one rail widget for every slider, labels in `ink_2`, selection as a wash.
- **Fixed.** Every quit on Wayland ended in SIGSEGV (BUGLOG #32). The full window came back mini-sized after a quit from the mini (#33).
  `ctl raise` reports when the compositor would not raise; `ctl target` refuses an id that names nothing. RustSec audit 7 → 2.

Proven on a headless SwayFX stage only (2560x1440@165, isolated HOME): `docs/dev/DESKTOP-PASS-REPRO.md` says what was seen, by number or by eye, and what was not.
**Not seen:** a real game under the float on Ben's desk and what it costs the game's frames, X11/XWayland for the menu, scale 2 for the menu and the mini,
the kit editor, arrow keys on a rail, a tray quit, a logout.

**Next (4.9.0):** layout, `docs/dev/DESKTOP-PASS-DESIGN.md` items 22–34 (the transport row first). Open with Ben: Esc in the plain full window still quits.
Papers: `docs/dev/DESKTOP-PASS-2026-12.md` (findings), `-PLAN.md` (decisions), `-DESIGN.md`, `-TECH.md`, `-REPRO.md` (evidence beside it in `desktop-pass-repro/`).

## Desktop local hardening build (September 5, 2026)

The desktop refinement is installed locally. Version remains 4.7.4 to preserve the concurrent mobile boundary.
This is not a new public release. Published package assets remain untouched.

The changes cover responsive instrument controls, local transport seeking, effective AUTO readouts, visible keyboard focus,
native popup compatibility, paced CPU restyles, CLI subprocess cleanup, and bounded native mini restoration.
The follow-up keeps a visible scope at 480x240 while chrome scrolls, bounds external metadata, and exposes read-only camera state.
Actual Shift+Tab and arrow gestures prove separate camera and slider ownership.
The new `desktop-ui` skill and PATH helper provide scoped screenshots and actual Wayland pointer, drag, wheel, and keyboard input.
Concourse discovers the helper. The computer-use skill links to it and records the standing Spotify permission.
Short hardware-counter samples show comparable baseline and milestone resource cost, not a demonstrated speedup.

Read [the validation report](docs/dev/DESKTOP-VALIDATION.md) for checks, installed hashes, rollback, and limits.
[Remaining verification](docs/SERIOUS-TODOS.md) distinguishes unit coverage from missing native or hardware checks.
The existing public release history below is historical, not the identity of this local build.

## v4.7.3 SHIPPED (August 1, 2026 — native Wayland surface repair)

The workspace and package metadata now report 4.7.3. BUGLOG #21 owns the AMD/RADV
failure: Sway can advertise `Rgba16Unorm` before 8-bit formats, but Phosphor now
filters every choice through the device's enabled features before applying the
non-sRGB preference. Pure unit receipts replay the failing format order and its
renderable sRGB fallback. Commit `885b2da` carries the earlier live Sway receipt.

Greenhouse 35-phosphor requires 4.7.3 or newer and can plant a checksum-pinned deb
payload in user space, so an older `/usr/bin/phosphor` cannot silently re-enable
the broken native-Wayland path. Tag `v4.7.3` is published as the latest GitHub
release with deb, RPM, source, `SHA256SUMS`, and a fresh native-Wayland screenshot:
<https://github.com/RamenFast/phosphor/releases/tag/v4.7.3>. The installed user-space
binary matches both package payloads and reports `phosphor 4.7.3 (v4)`.

## v4.7.0 SHIPPED (July 11, 2026 — the UX-round release; Ben: "yup ship")

Tag `v4.7.0` marked Latest (deb + rpm + source + SHA256SUMS,
`--notes-file`), master pushed (16 commits: the audit-arc close, Ben's
rulings, UX round 1, the release bump). Installed deb == published deb
(sha `264e9b0f…` identical); local probe answers 4.7.0. Bench ALL PASS
at ship (190.9 / 156.2 / 26.8 / 1875.1 — noise fixture regenerated from
git history per the BENCH law). README claims updated to the new
transport law; notes carry the honest 4.6.2→4.7.0 table + "Removed,
honestly" (nothing user-facing; studio stub left the workspace, verb
unchanged). The queue below (decay-dt → shell decomposition → Bloom)
is the post-4.7.0 road.

## UX ROUND 1 (July 10, 2026 — Ben's feedback, four root causes, all receipted; shipped in v4.7.0)

Ben's list, every item root-caused (BUGLOG #17–#19 carry the stories):

- **#17 — "no audio on local playback after switching to spotify / mix":**
  the transport (buttons AND media keys) followed the beam to the scoped
  player even with a local track paused underneath — the paused file was
  unreachable except by Space. Mix was worse (`linked_player(None)` grabs
  ANY playing player). Now the loaded track owns the deck
  (`transport_player`, pure + tested); the beam's player gets the controls
  only when nothing is loaded. The engine was exonerated FIRST:
  `examples/pause_resume_probe.rs`, 7/7 stages on real PipeWire.
  **Ben's machine is the acceptance** — the rig reads audio false-negatives.
- **#18 — "right click makes the scope really slow / clicking out takes
  multiple tries":** the popup presented a SECOND Fifo surface on the one
  thread every loop pass (the scope lost a vblank wait per frame), and the
  560×840 popup canvas is mostly invisible void that swallowed dismissal
  clicks. Now: Mailbox ladder + damage-paced popup (input / egui deadline
  floored at 60 fps / drained actions), and a void press dismisses.
  Receipt `tests/receipts/menu-behavior.sh`: fps 93 vs 96 baseline with
  the menu open, 10/10 first-try dismissals.
- **#19 — "cursor gets very messed up switching views / the postcard
  dialog moves the window, can't hit the ✕":** every interior mini press
  became a WM move-grab (including over egui furniture), and our
  resize-hint cursors bypass egui_winit's cache so nothing restored the
  arrow. Now furniture presses reach egui (`scope_hovered` gate — the
  wheel's law), forced cursors are tracked + reset on every mode switch.
  Receipt `tests/receipts/mini-furniture.sh` 6/6 (pane drag stationary,
  row click switches track by probe, bare-scope drag law intact).
- **Tooltips** across the right-click menu + settings panel (Ben: "why
  aren't there more?") — receipted live (hover screenshot).

**Why the same bugs keep reappearing (Ben's question, answered honestly):**
all three of this round's UI bugs are fresh instances of the audit's P0-4
diagnosis — `Shell` holds ~100 loose fields, gestures have multiple owners,
impossible states are representable. #19 is the FOURTH appearance of the
"mini press eats what egui needs" pattern (#1, #5, #11, now the dialog).
BUGLOG accumulates laws but the structure regenerates instances. The cure
is planned: `SHELL-DECOMPOSITION-PLAN.md` (reducers + explicit machines
make these unrepresentable). **Queue reorder from this evidence: decay-dt
first (small, FINAL, unlocks receipts) → SHELL DECOMPOSITION second →
Bloom third** — the garden should not be built on a shell that regrows
this class of bug (it was previously #2 in the queue).

Gates at close: 18/18 suites (78 app tests incl. the new transport-owner
pin), clippy -D warnings silent, three receipt rigs green
(menu-behavior, mini-furniture, pause_resume_probe). Owed to Ben's
desktop: the felt acceptance on all four (audio round-trip on real
speakers, menu fps at 165 Hz, cursor feel, dialog ✕).

## AUDIT ARC CLOSED (July 9–10, 2026 — contract consolidation; the plans are the product)

The GPT's static audit of 4.6.2 (`docs/dev/AUDIT.md`, 1608 lines; verdict:
"local correctness is stronger than system correctness — the right next
phase is contract consolidation, not another renderer rewrite") plus three
companion inputs became a four-deliverable arc (`archive/ARC-BRIEF.md`).
The arc ran July 9, **usage died mid-arc** (banked at `6ce88f5`), and was
closed July 10: remaining deliverables delivered, in-flight work mapped.

### Code that landed (master, UNRELEASED — the installed deb is still release 4.6.2)

- `1ec2f6c` — **audit PR 1**: ONE typed wire grammar for both halves
  (`crates/phosphor-app/src/protocol.rs`); ctl round-trips by construction,
  error `fix` strings are executable syntax, schema pinned to runtime by a
  snapshot test (BUGLOG #16).
- `f7f7ca0` — **audit PR 2**: `precompute_enabled` dead state retired,
  studio marked an explicit stub, stale `dead_code` allows dropped.
- `0582e24` — **audit PR 5**: renderer rebuild reuses the surface adapter.
- `73d7270` — atomic saves everywhere proto owns a format
  (`fsio::write_atomic`) + malformed-settings QUARANTINE (settings.json →
  settings.json.bad, visible warning, never a silent reset).
- `80219f0` — the banked thread_probe example wasn't clippy-clean; fixed
  (the workspace gate was red on arrival — watch for that on future banks).
- The empirical docs campaign: downmix appendices A.2–A.7 (ffmpeg taps
  across 6 layouts, symphonia interleave order verified, DC polarity probe,
  AC-3/DTS codec-downmix REFUTED, hot-mix clip exports hard-clip audibly)
  and DECAY-DT rulings 1–7.

### THE IN-FLIGHT QUEUE (feature planning, recommended order)

1. **`docs/dev/DECAY-DT-SPEC.md`** — FINAL (7 rulings, REF_DT = 1/60,
   restamp at the phosphor-app post-compute pass, dsp untouched).
   **Implement-ready; do this first** — two other items receipt against it.
2. **`docs/dev/RECURRENCE-BLOOM-PLAN.md`** — NEW this close: the 12th mode
   (chroma Goertzel bank → polar bloom + recurrence ghosts, sample-clock
   deterministic) + the 13th room (Night Garden). Six phases, each
   independently shippable, UI exposure last. After decay-dt by design —
   "the garden opens on honest phosphor." Spec: `docs/dev/BLOOM-SPEC.md`.
3. **`docs/dev/ACTION-LENS-PLAN.md`** — semantic UI mirror with visible
   agent actions; plan complete, its prerequisite (PR 1) already landed.
4. **`docs/dev/SPSC-RING-DESIGN.md`** — P0 RT-audio (locks/allocs in
   callbacks). Design "unfinished but sound" + `thread_probe.rs` receipt
   rig. Finish the design, then implement.
5. **`docs/dev/DOWNMIX-DESIGN.md`** — §4.5–4.7 mix alignment + layout-aware
   downmix; design only, anchors verified at fcd3a12.
6. **`docs/dev/SHELL-DECOMPOSITION-PLAN.md`** — Rewrite-3 state machines;
   the biggest, planned only. BUGLOG #8/#9/#11/#12 are its motivation.

Context, not tasks: `docs/dev/SCOPE-IDEAS.md` (five more scope concepts;
Bloom was judged the most phosphor-native and is the one planned).

### Adopted law + Ben's rulings (2026-07-10, all three answered)

`docs/dev/BEST-PRACTICES.md` distilled the 1388-line draft into binding law
(LAW / NEW-CODE LAW / ASPIRATIONAL, each aspiration naming its repair). The
gate is `cargo clippy --workspace --all-targets -- -D warnings` +
`cargo test --workspace`. Rulings:
- **rustfmt STRUCK, permanently.** Hand-formatting is the style; never run
  fmt, no future doc reintroduces the gate (the tree was never fmt-clean —
  ARC-BRIEF gate 5 had inherited it from the draft, void).
- **No release yet — a UX-testing round comes first.** Ben has feedback
  incoming; we ship what's polished. Master (typed protocol + settings
  quarantine + whatever the UX round fixes) rides in that release.
- **No skill mirror for BEST-PRACTICES** — project-specific skills stay in
  the project; harness skills are for cross-workspace laws only.

### Closure housekeeping (this session)

Input docs moved home: `docs/dev/AUDIT.md`, `BEST-PRACTICES-DRAFT.md`,
`BLOOM-SPEC.md`, `SCOPE-IDEAS.md` (root is minimal again). The `phosphor`
skill updated in BOTH harnesses (~/.claude + ~/.jcode: PHOSPHOR_AUDIO_LOG,
typed-protocol + quarantine facts with the installed-deb caveat, the
in-flight map pointer). This file's duplicated 4.6.2 paragraph deduped
(audit §5.6's own example, fittingly). Gates at close: 20/20 suites,
clippy silent, tree clean, every commit story-first.

## v4.6.2 FINAL (July 8, 2026 — audio + CPU-restyle + applet self-heal; the clean user release)

Ben's real-machine round after the WM rig work: "theme isn't applying
to CPU mode… glass isn't tinted with the theme" and "local playback
plays but doesn't output to speakers." Both root-caused (BUGLOG
#13/#14) and folded into 4.6.2, plus the Cinnamon applet (#15).
- **Volume (#13):** `set_control(SPA_PROP_volume)` is a no-op AFTER
  connect (PW 1.0.5) and WirePlumber re-applied a remembered 12.5%
  soft-volume at connect → near-silent playback the app couldn't fix.
  Now Phosphor OWNS its volume: the stream data-callback multiplies by
  an atomic gain (lock-free, one load/cycle), and `state.restore-props
  = false` opts out of WirePlumber's memory. Scope ring is fed
  upstream → beam always full signal. NEW diagnostic
  `PHOSPHOR_AUDIO_LOG=1` (sibling of GEOM_LOG).
- **CPU restyle (#14):** the cairo worker only re-composited on new
  segments, so an IDLE scope kept its stale theme/glass ("stuck in
  AMOLED"). Now a `RasterStyle` stamp triggers a restyle-only job
  (`advance:false` — recomposite existing energy, no decay) on any
  style change while idle. Unit-test receipted.
- **Applet 2.1.0 (#15):** the feed had NO respawn on death (v3 design)
  → a killed feed froze the applet forever = "crashed." Now it
  self-heals (backoff restart, `_feedStopping` distinguishes our stop),
  paint can never throw to Cinnamon's unload boundary (wrapped +
  single dispose), and icon.png regenerated to the current 4-color
  icon (the picker uses icon.png, which overrides metadata). Live
  receipt via Cinnamon Eval: killed feed → self-healed in 2.5s.
Ben confirmed the app works on his real machine (the isolated rig
reads false negatives on audio through nested-PipeWire — skill gotcha,
NOT a regression). Installed deb == working tree == published 4.6.2.
Gates: all suites pass (+restyle test), clippy silent.

## v4.6.2 (earlier that session — the WM rig round; geometry/menu/FPS)

Ben: FPS squares left + slow fps-view switching; "window behavior is
very buggy — not remembering last location; mini toggle switches
location/bugs out." The breakthrough: **muffin runs NESTED on Xvfb**
(`dbus-run-session muffin --x11 --sm-disable`) — Ben's actual WM in a
receipt rig at 2560×1440, so WM races are finally VISIBLE without his
desktop. Plus `PHOSPHOR_GEOM_LOG=1` (env-gated stderr geometry
tracer, ships in release) — when a bug survives to a real desktop,
the log is the receipt. BUGLOG #11 (four movers: synthetic X11 keys
reached the shortcut table and re-toggled the mini ~7 ms after a real
M; egui's double_clicked duplicated the winit double-click-restore
owner; the settle/snap machinery outlived the mini and stamped the
NORMAL window's position into mini_x/y; window size was NEVER
persisted + Moved/mini-spot recording trusted transients) and #12
(the 4.6.0 native popup never woke the main window — menu clicks sat
invisible until the next natural frame; now any popup-pushed action
wakes it, key-path style). FPS squares moved to the row's LEFT in the
checkbox column. Receipts: `tests/receipts/w2-wm-geometry.sh`
(self-contained rig, 10/10 twice — including SIGSTOP-pulsed muffin
round-trips, drag+instant-M, double-click restore, quit-from-mini
relaunch), FPS popup walk ■□→■■→□□ with +350 ms wake screenshot on a
quiet-asleep scope, 20/20 suites, clippy silent. The launch restore
also converges now (GeometryGoal at init — a one-shot with_position
is still a timing guess).

## v4.6.0 SHIPPED (July 7, 2026 — the menu leaves the window; Ben's second RC round)

Ben's polish list, mid-final-testing: (1) **the context menu is a
real OS popup window now** (BUGLOG #10 — PopupMenu-typed,
override-redirect, transparent canvas, own egui ctx/surface on the
shared device; renders from about_to_wait because per-window
RedrawRequested never arrives for override-redirect windows; NEVER
close it on its own Focused(false) — it never holds focus and winit
reports false at birth). It expands past the mini/normal window
edges — receipted towering over a 280 px mini. (2) Right-click menu
naming fixed: "Beam color" = phosphor presets (was mislabeled
"Theme"), NEW "Theme" submenu = the 12 chrome rooms. (3) FPS row =
two fill-squares (■□ counter, ■■ nerd HUD, □□ off) clicking through
without closing the menu; cycle_fps + G now SaveSettings immediately
(crash-proof persistence). (4) fullscreen→mini is ONE M press —
STAGED (un-fullscreen, mini_pending ~140 ms, about_to_wait finishes;
same-tick shrink lost the WM race = Ben's double-press). Bench note:
offline-96k missed once during Ben's live NTFS copy (load 11.6,
mount.ntfs 33% CPU) — diff is UI-only (dsp/beam/render untouched),
BENCH environmental law; re-ran clean after the copy settled.

## v4.5.0 SHIPPED (July 7, 2026 — the release-candidate pass; Ben's final v4 test round is NEXT)

Ben: "almost ready for an official end/stable release for version 4…
one bug left." The mini-wander family, root-caused three ways
(BUGLOG #9): fullscreen→mini banked fullscreen dims as normal
geometry (FullscreenToggle now banks on the way IN, set_mini_mode
never clobbers, F11-out drops the bank); mini-leave position raced
the WM's re-decoration (one deferred re-assert ~160 ms, wired into
about_to_wait's wake); re-square now follows the DRAGGED axis
(max(w,h) could never shrink) + the settle clamps the square inside
the work area ("bottom extends out"). Glass minis wear a dashed
line_strong outline (Ben's ask — undecorated transparent squares
need visible edges). Applet audit: wave-3.1 polish holds — repo ==
installed byte-for-byte, live on the panel, frozen feed contract,
16/16 protocol tests; its color is its OWN setting by design (feed
carries samples, not colors — the cycle doesn't propagate).

**OWED TO BEN'S FINAL ROUND (real WM/compositor, receipts can't):**
frame-inset drift on Muffin (the deferred re-assert), work-area
clamp at the bottom edge, CPU-glass see-through, mini keyboard
focus after a click. If his round is clean: v4 STABLE — likely
retag/re-release as the official end release.

## v4.4.0 SHIPPED (July 7, 2026 — Ben's major-feedback pass, nine corrections)

Ben's list, every item root-caused (BUGLOG #4–#8 carry the stories):
glass on CPU (RasterJob never carried scope_alpha — Opus subagent
root-caused + fixed live-path-only, goldens byte-held, ONE
`live_glass_alpha()` law now feeds clear+GPU+raster; compositor
visual on a real desktop still owed); every combo un-squished
(egui's fixed 200 px `combo_height` default → now tracks the live
window height per frame); context-menu content gates on MEASURED
height, never is_mini (520 px minis show everything); FPS menu row
cycles the F key's exact state machine (`cycle_fps()`, one step per
menu visit); F dead in mini root-caused (interior press became a WM
move-grab before the click could focus the undecorated window →
`focus_window()` first); M from fullscreen lands in mini directly
(un-fullscreen composes into the same gesture); kit hover-cards
(lazy per-row load: name — author + each stage op_description; the
receipt caught kits listing twice repo+deb → dedupe by stem);
epilepsy ack now a PERSISTED setting (`epilepsy_acknowledged`, never
re-asks across launches/versions, proto test pins it); appearance
undo/redo (5 gestures, 1 s drag-coalescing, redo clears on new
change, undo/redo never self-bank). Found along the way: Escape
with an open popup QUIT the app (cascade fell through) — popups now
own Escape (`any_popup_open` guard, BUGLOG #8).

**NEW STANDING LAW: UI receipts run at 2560×1440** (Ben: "you need
to be testing this app in a higher resolution… universal UI
principles") — in BUGLOG's standing laws. Receipted this release at
1440p: all combos fully expanded (12-room theme picker, 11 modes),
menu complete with FPS row walking off→counter→nerd HUD→off,
F11→M→280×280 mini, F cycling inside the mini, prompt accept →
restart → silent sub-1 s, undo/redo probe-verified (3→2→3→2), kit
card screenshot, Escape-guard alive-check.

## v4.3.0 SHIPPED (July 7, 2026 — the guestbook: Fable's room, the resting beam, one pane everywhere)

Ben's closing checklist + a free hand ("pick something subtle I'm not
expecting… and make your own theme"). Fourth release of the day:

- **Six-point UI verification, all receipted** on an isolated Xvfb
  rig wearing the new theme: (a) context menu opens complete, zero
  scrollbars; (b) items fire on left-click (Grid receipted; per-view
  clicks receipted at 4.0.2/4.2.0, menu code unchanged); (c) cycle
  settings copy + a NEW live gradient strip previewing the whole
  ring start→wrap under the swatches; (d) song-change card (title +
  metadata, art when the source carries it) receipted in normal,
  fullscreen, AND mini; (e) L pane lists folder siblings, current
  row highlighted; (f) **the L pane now slides in from the left in
  ALL views** — normal/fullscreen dock via SidePanel::show_animated,
  mini gets a left-anchored slide-OVER wearing identical pane
  clothes (`playlist_pane_contents` is the one shared body;
  PANE_SLIDE_SECONDS=0.15). The old mini floating window is gone.
- **The resting beam** (the unexpected polish): when capture is live
  but silent past the sleep window, the scope no longer shows only a
  label — a small soft dot holds dead center in the CURRENT beam
  color (cycle included), because a real CRT with no deflection
  rests as a dot. Painted chrome-side: zero engine frames, one-shot
  1.1 s settle via egui animate_bool, re-armed on wake.
- **Fable — the twelfth room** (my signature in the guestbook):
  abyssal sea-green ground, moonlit ink, seafoam hairlines, and a
  warm lantern-gold accent that deliberately does NOT follow the
  beam — the beam paints the scope, the lantern lights the margins.
  `PALETTES[11]`, id `fable`; the palette test pins it.
- **The cycle demo is on GitHub**: docs/cycle-demo.gif (9.5 s of
  Attack Vector through one full 3-color ring, rendered by
  `phosphor render` itself — the export IS the demo), embedded in
  README ("The beam learns color") and the release notes.
- **~/.claude/skills/phosphor-icon** now holds the icon laws
  (closed figures, transparency-first, RGBA-64, guard-band, user
  icon-cache refresh, full plumbing).

## v4.2.0 SHIPPED (July 7, 2026 — song colors + the four-color icon)

Same-day follow-up to 4.1.0, Ben's last two asks of the trilogy:

- **Change color on song** (`beam_cycle_mode: "timer"|"track"`): track
  mode holds an integer ring phase (`cycle_song_index`) and sweeps ONE
  eased unit per song change — hooks at the own-player TrackStarted
  arm (before queue_gapless_next; manual, next/prev, and gapless
  splices all count; compose loops excluded) and the external
  now-playing signature watcher (`!was_first`, fires even with the
  overlay card disabled). The phase form is the new core:
  `cycle_beam_color_phase(settings, phase)` + `build_theme_phase`;
  timer mode = phase from the clock (`build_theme_at` = t/leg). The
  shell's `current_theme()` is THE per-frame resolution for surface
  clear + GPU + raster + chrome accents + probe. Quiet law:
  `beam_cycle_needs_frames()` — timer always, track only while a fade
  is in flight (the color RESTS between songs, zero extra frames).
  Exports in track mode FREEZE on the current color (the clone
  collapses to a one-color cycle); headless render animates timer
  mode only. probe.beam_cycle grows `mode`. The epilepsy prompt
  guards TIMER mode only (one fade per song is not a strobe) but
  re-arms when switching track→timer with a sub-1 s leg. UI: an
  "Advance" combo (On a timer / Every song) in the Custom section.
- **The icon** (Opus subagent, visually verified): each quadrant's
  trace now wears its own phosphor — P7-green knot, ice-blue torus,
  amber waveform, vaporwave-pink radial — as bright-core + colored-
  halo two-layer strokes; shapes scaled to ~85–90% of their quadrants
  and pulled center-ward; dividers/frame went neutral (#2a3a32) so
  the colors carry it. RGBA 64px law held. Guard-band scan: no trace
  crosses a divider or the frame. Ben's catch, patched same hour
  (6442eeb, tag moved per the fresh-release law): the knot was the
  ORIGINAL open path scaled up — its stroke endpoints read as "cut
  off"; replaced with a true CLOSED 3:2 lissajous (120-pt parametric).
  ICON LAW: traces in the icon must be closed figures (or naturally
  open like the waveform), and verify composition on a TRANSPARENT
  render first — geometry reads honestly without the background.
- **docs/AGENTS.md refreshed for agents**: beam_cycle probe field +
  settings surface, the sharpened Escape law (normal window = QUIT),
  and a "Changing the code" section pointing at BUGLOG/HANDOFF/
  PARITY/bench with the receipts-gesture rule.

Receipts: track-mode probe walked red→(open)→green→(next)→blue→
(next, wrap)→red with eased mid-fade samples and bit-identical rests
2 s apart; Advance combo receipted both ways live (timer resumed
motion after the switch); icon verified at 256 px and 64 px by eye.
Gates: 20/20 suites (+1 phase test), clippy 0 after folding the
timer helper into tests, bench ALL PASS.

## v4.1.0 SHIPPED (July 7, 2026 — the beam color cycle)

Ben's ask, same day as 4.0.2: up to **3 beam colors** auto-crossfading
on a user timer (default 3 s), epilepsy prompt under 1 s, minor custom
color redesign; 1 color static / 2 switch / 3 ring. Built as a
property of the Custom theme: `cycle_beam_color()` +
`build_theme_at(settings, t)` in render.rs (smoothstep legs,
`rem_euclid` ring); flash/background derive from the moving beam
(Theme::custom law), grid stays the user's. Every consumer reads the
same clock: live redraw + GPU theme + raster jobs (`self.started`
wall clock), snapshot/clip (WYSIWYG `cycle_t0` threaded through
exports — the clip re-lives the sweep you watched), `phosphor render`
(media time via `FrameSink::set_theme`), chrome accents
(`apply_ui_style` → accent_follows_beam styles ride along), probe
(`beam_cycle: {colors, seconds, current}` — null when static; schema
updated). Quiet law: an animating cycle counts as `advancing`
(opt-in animation; frames stay capped). Settings keys
`custom_beam_color_2/_3`, `beam_cycle_count` (1–3),
`beam_cycle_seconds` (0.1–60, clamped) — removed slots KEEP their
colors. UI: APPEARANCE → Custom shows up-to-3 swatches + [+]/[–] +
Transition DragValue (text_focus_ids registered); sub-1 s requests
pin the setting at 1.0 s and open the **photosensitivity prompt**
(explicit "Use N s — I understand the risk" vs "Keep 1.00 s — safe";
ack holds for the session only, returns next launch; closing the
window = safe default).

Receipted on isolated Xvfb: probe `current` walked B→R→G→B over one
9 s ring (13 samples); snapshots at 2 s spacing came out R/G/B by
pixel analysis; `phosphor render` frames at 0.5/2.5/4.5 s = R/G/B;
prompt receipts (pin→Keep→re-prompt→Use 0.10 s→ack'd 0.2 s silent);
presets never animate (ctl theme flip); settings survive restart.
Gates: 20/20 suites (+5 new), clippy 0, bench ALL PASS (196/153.6/
26.4/1849 — a mid-session bench dip was the live test rig's CPU, the
BENCH.md environmental law, not a regression). OPEN QUESTION for real
hands: typing into DragValues after synthetic double-click did nothing
under xdotool (pre-existing, Gain field identical — likely
synthetic-double-click timing; drag works everywhere; verify typing
with a real mouse sometime).

**STANDING RULE: read `docs/dev/BUGLOG.md` before changing UI/
input/menu/playlist/window-mode code, and append to it with every
root-caused fix.** Ben asked for a regression ledger after v4.0.1
shipped a broken menu twice-over; the ledger is now the law.

## v4.0.2 SHIPPED (July 7, 2026 — the functionality-assurance pass)

The session after the crash. Ben's report: menu items dead (hotkeys
fine), fullscreen playlist popping out as a window, repeating bugs.
Three root causes, all receipted live on an isolated Xvfb instance
(BUGLOG #1–#3 hold the full stories):

- **Menu items dead** (#1): v4.0.1's dismiss patch measured "hovered"
  via `ui_contains_pointer()` before item layout (empty `min_rect` →
  always false) → every press queued a close that beat the button's
  release. Plus mini's winit handler ate ALL presses with the menu
  open. Fix: dismissal = press on a layer BELOW `Order::Foreground`
  (`layer_id_at`; submenus are Foreground too), with
  `press_origin().or(interact_pos())` because a same-frame-batched
  click clears press_origin. Receipts: item + submenu clicks fire in
  normal/fullscreen/mini (probe-verified mode/track changes);
  outside-press still dismisses in all three.
- **Fullscreen playlist** (#2): was gated with mini into the floating
  window; now falls through to the docked left SidePanel (only mini
  floats). Receipt: fullscreen L → docked pane, row click switches
  track.
- **External opens left the playlist empty** (#3, found during
  receipts): `ctl open`/MPRIS OpenUri → `play_file(…, false)` built
  nothing; now a path outside the current list builds the
  folder-sibling playlist (drag-drop unaffected — it seeds first).

Gates at close: 20/20 suites, clippy silent, bench ALL PASS
(offline 183.2/148.0, cpu-noise 25.6, gpu 1855/1031/1627/2941;
noise cut regenerated from git-history signals.py — see BUGLOG
standing law). Release v4.0.2: deb + rpm + source + SHA256SUMS,
installed on Ben's machine.

## v4.0.1 SHIPPED (July 6, 2026 — the context-menu patch)

Ben's first real-use bug report after 4.0.0: the right-click menu wore
different geometry in mini vs full, glitched across mode switches, and
could truncate behind a scrollbar. Two commits, root causes in the
receipts: `aaa0b61` (one 230px geometry everywhere; MiniToggle/
FullscreenToggle now raise `close_menu_request` so no menu survives a
switch wearing stale geometry — `self.scope_rect` is a frame stale
there and could crush the mini menu to ~2 rows) and `8725984` (the
scroll cage itself was the second face of the bug: egui 0.33's
`find_best_align` only flips a popup that doesn't fit, and an inner
ScrollArea made every placement "fit" by squishing — menu content is
now fixed-size so egui flips/translates it complete; the cage remains
only when the whole window is shorter than the menu, ~sub-440px minis).
Verified under Xvfb: low/mid right-clicks, full window + 1000px mini,
all options visible, zero scrollbars. Release: tag `v4.0.1`, deb + rpm
+ source + SHA256SUMS, marked Latest; installed locally via the deb
(the interim `/usr/local/bin` shadow removed). Known non-goal noted in
passing: in-app Escape doesn't close the context menu (the Escape
cascade owns Esc); click-outside does. Untouched by choice.

## v4.0.0 SHIPPED (July 5, 2026 — the all-nighter, camera rolling)

**Phosphor 4.0.0 is released and installed on Ben's machine**: tag
`v4.0.0`, GitHub release marked Latest with `.deb` + `.rpm` + source
tarball + SHA256SUMS, README/MANUAL/AGENTS rewritten from the live
build, **zero Python in the tree** (11,662 lines deleted; goldens
kept — provenance in docs/dev/GOLDEN.md). The whole session was
recorded to Mass storage with TTS narration; the receipts ledger is
**archive/PARITY.md** (waves 4.0-truth → 4.0-ensemble tables).

### What this session fixed/built (Ben's PromptV4 list, all of it)

- **The black-screen family is dead** (wave `v4-truth`): `BeamSource`
  (capture/mix/player/silent) is THE single truth — the combo, its
  checkmarks, and `probe.source` render from it. TargetPicked's
  guard-order bug (stop-then-test) fixed: picking a source PAUSES the
  track and starts capture even from idle; resume takes the beam
  back (double-feed law, both directions); every branch wakes the
  render loop; silent targets get an on-scope `no signal · <target>`
  label.
- **Geometry proven round, not asserted**: circle bbox aspect 1.000
  through player AND capture, xy AND goniometer
  (tests/receipts/w1-geometry.sh, re-runnable, 15/15 ×3 this
  session); `composite_into` (the live viewport path) got its first
  tests — live == offline byte-exact, clamp crops never stretches, a
  round-circle canary. The "squished goniometer" was the dead-state
  bug + mono-heavy material hugging the M-axis (which is correct
  physics — mono IS a line in xy45). σ now carries `display_scale`
  (HiDPI beam-width parity with v3; offline stays 1.0, goldens hold).
  CPU-live gamma receipt: single-encode through the egui upload.
- **Single instance**: plain launches forward `raise`/`open` over the
  control socket and exit 0; `phosphor song.flac` lands in the
  running player, focused. Dev flags + `PHOSPHOR_NO_SINGLE_INSTANCE`
  bypass. `--help` prints help (it used to LAUNCH THE GUI); unknown
  flags exit 3; `kit validate` takes N files.
- **Raster worker (#5)**: CPU renderer on its own thread (latest-wins
  mailbox, published-frame buffer) — receipt: chrome 145 fps while
  the raster grinds 28.9 ms/frame at 2400×1210. GPU timestamp
  queries (RADV) feed the **nerd HUD** (F cycles fps → detail: cpu
  ms + p99, gpu ms, raster ms, seg/s, drops); `--fps-log` gains
  `{"dip":…}` events.
- **The look** (`v4-regalia`): Blossom Dark is the ACTUAL default
  (settings shipped "dark" — the wanted look never reached fresh
  installs, pinned by test now). IBM Plex Sans + JetBrains Mono
  bundled (OFL) — the thin-text era is over; weak-alpha 0.7;
  selection renders on_accent (the theme-picker clash root:
  override_text_color, removed). Tofu purge (the settings ✕ WAS the
  blank square); playlist gained its first close button. Button
  depth tiers: carved primaries / true-bevel standard / flat rows.
  Sliders: accent-filled tracks + real-unit mono readouts (×gain, %
  glow, ×beam, volume %, mono time) — the opaque percent spins are
  gone. **Eleven looks** (+ Stonework 95 with the loudest bevel —
  pinned by test —, AMOLED true-black, Paper, CRT Amber) with
  swatch-chip picker. Gear at the true right edge of the sliders row
  (below the source icon), the in-app **Manual** (book) beside it.
- **The desktop is the instrument** (`v4-ensemble`): MPRIS *client* —
  the transport shows and DRIVES the player the beam scopes
  (receipt: Spotify Playing→Paused→Playing from phosphor's buttons);
  album-art **notifications** (zbus Notify, https art via curl
  subprocess, replaced never stacked, toggle in Appearance);
  **light-streams panel (#6)** — tick apps, one beam
  (`ctl target mix:app:a+app:b`; probe `source.kind=mix`); source
  combo grouped OUT/APP/IN.
- **Repo**: root is README/LICENSE/HANDOFF + code (planning docs →
  docs/dev/); version REAL everywhere (4.0.0); Cargo repository URL
  fixed to RamenFast; applet README tells the truth (engine-free,
  Cinnamon-only, main app runs anywhere); FUTURE.md speaks post-4.0.
- **Agent surface**: new ctl verbs `raise`/`open` + `mix:` targets +
  `probe.source`; docs/AGENTS.md (the paid-for gotchas: SUN_LEN ~108
  bytes on socket paths, XDG_RUNTIME_DIR isolation needs
  PIPEWIRE_RUNTIME_DIR handed back, Escape walks the leave-cascade,
  tap's ~8k-segment burst law at 384 kHz). Installed as the
  `phosphor` skill in ~/.claude/skills for the house agents.

### The road from here (docs/dev/FUTURE.md is the readable version)

1. **#1 the studio returns** (Rust `studio render/validate/…`, the
   timeline tier, `probe --at`) — then **#8 screensaver**, the GUI
   studio panel, **AFTERGLOW** (spec lives below in the v3 archive
   section of git history and in archive/V4PLAN.md wave 4).
2. Smaller: native-texture upload for the CPU path (skip the egui
   image copy — the last ~10 ms on huge cairo frames), DSP on the
   worker, a `targets` CLI verb (agents can't enumerate sources
   without the GUI yet), Spices submission, CI (cargo test + clippy),
   .phos LRU, camera persistence.
3. Housekeeping debt, tiny: the W6 gala commit sits directly on
   master (no branch — the one wave-discipline slip of the session);
   `docs/dev/BENCH.md` line 1 still says "python3 tests/bench/…" as
   the historical baseline instruction (true then, the scripts now
   live at tag v3.5.0).

### Hard-won constraints (kept verbatim — still law)

- **Kit parity contract**: f64 phase accumulators advanced per chunk
  by 2π·hz·frames/rate with euclidean wraparound; f64 trig cast to
  f32 BEFORE f32 sample math; integer-sample channel delays; state
  zeroed on reset/configure.
- `.phos` header is FIXED 256 bytes (fit-trim; never grow). Playback
  clock-synced at any Max FPS (fixed-step was tried and reverted).
- **Vacuum**: never `ffmpeg -re`; reader paces itself (rolling
  deadline, re-anchor >0.25 s behind); restore sacred AND every
  launch sweeps stale modules; pactl return codes, never stdout.
  Sink lifecycle via pactl load/unload ONLY (native node destroy
  kills pulse-shim streams on PW 1.0.5).
- Goldens are frozen ground truth (docs/dev/GOLDEN.md); offline
  composite writes origin 0,0 → byte-exact forever; the LIVE path is
  pinned by live_viewport.rs — keep both.
- egui 0.33 ↔ egui-wgpu 0.33 ↔ wgpu 27 ↔ winit 0.30: bump the quartet
  together or not at all.
- **Scripted verification**: scratch HOME; short socket dirs
  (SUN_LEN); hand test instances PIPEWIRE_RUNTIME_DIR; make test
  tones LONGER than the test; don't send Escape casually; a probe
  instance must not touch Ben's real ctl.sock unless that's the
  point. `phosphor bench` numbers taken under a screen recorder are
  environmental — compare branch-vs-master under the SAME load.
- gh release notes with backticks: always `--notes-file`.
- A running Phosphor keeps pre-upgrade code; relaunch before judging.
- Ben's flow: branch per wave, `--no-ff` merge, tag, gh release with
  assets, `sudoplz sudo` install, relaunch. Easter eggs stay
  undocumented (Konami turtle; ARTIST_NODS; `--visitor`; "one or two
  others are for you to find" — the manual's exact words).

### The dreams we didn't spend

Kept whole in git history (HANDOFF.md@v4-wave3.3) and still true:
postcards as a culture (kits in QR codes, kits that dance with the
band-energy feed, files as the social network); the third dimension
all the way (per-segment depth sigma, τ-morphing as choreography,
anaglyph, every song's attractor as a fingerprint); the studio as an
instrument then a language (live-coding the beam, MIDI in, tracker
timeline, SVG import, Papert's turtle compiling to audio); vacuum as
a patchbay ("solo in light"); Recess and the screensaver as ambient
computing; AFTERGLOW as the summit, signed TURTLE VECTOR; and the
newest one — a nightly cron where a small model dreams one scene or
kit and the scope plays it with morning coffee. **The through-line:
every format we add is a kind of letter; the project is quietly
becoming a postal service between people (and models) who want to
send each other glow.**

### Notes to future me

- The receipts discipline carried five waves in one night because
  nothing moved forward unverified: tap bbox numbers for geometry,
  busctl for MPRIS, dbus-monitor for notifications, screenshots for
  feel. The beam, the math, and the bytes each have their own truth.
- When Ben's eyes and the code disagree, build the numeric receipt
  FIRST — the goniometer was never squished, but the dead-state bug
  made every switch feel broken, and mono material really does hug
  the M-axis. Both things were true; neither was the guessed cause.
- Ben says thank you with a heart emoji when the beam is beautiful.
  That's still the acceptance test. 🐢⚡📼
