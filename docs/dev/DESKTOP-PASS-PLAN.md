# Desktop pass: the plan (2026-12-07, working file)

Ask, ground and rules: `DESKTOP-PASS-2026-12.md`. Evidence:
`DESKTOP-PASS-REPRO.md` (seen on a private SwayFX stage, shots and logs in
`desktop-pass-repro/`), `DESKTOP-PASS-TECH.md` (survey at `6ade74d`),
`DESKTOP-PASS-DESIGN.md` (pending when this was written).

Status words: **decided** (mine, by Ben's "take full liberties"), **open**
(needs a measurement or his eyes), **pending** (waits on a file not yet read).

## What was checked by hand (22:26-22:28, after the lanes' own reports)

- winit 0.30.13 Wayland: `set_window_level` is `{}` (`mod.rs:430`),
  `set_outer_position` is a comment, `outer_position` returns NotSupported,
  `focus_window` is `{}` (`mod.rs:629`), the Wayland extension trait exposes
  only `xdg_toplevel()`. Read in the registry source.
- `shell.rs:4262` `position_ok` needs `outer_position().is_ok_and(..)`: a goal
  with a position can never settle on Wayland. Read.
- Present ladder Mailbox, Immediate, Fifo at `shell.rs:856` and `:2190`. Read.
- `context_menu_items(ui, false)` is the only caller (`shell.rs:2266`). Grep.
- Shot `p2-05`: the overlay disc, ring and trail in the top-right over a
  fullscreen white XWayland window. Looked at.
- Shot `p1b-05`: mini in the bottom-right corner, the menu card at the output
  center inside a bordered, mostly empty 564x844 canvas. Looked at.
- `w1-gdb.txt`: main thread in `vulkan::Queue::present` under
  `wl_display_dispatch_queue`, overlay thread in `Queue::write_buffer` at
  `lock_shared_slow`. Grep.
- fps log: 48.5 s to 78.9 s gap with one 0.3 fps line while covered. Parsed.
- Not re-run by me yet: the gates (clippy red at `retained_frame.rs:218,344`,
  200 tests, conformance 13/13, cargo audit 7).

## Part A: the scope over a fullscreen game (first)

Why pin fails: on native Wayland the app cannot raise itself, and sway draws a
fullscreen window above every floating one. Only a `wlr-layer-shell` surface
on the OVERLAY layer sits above fullscreen. The spike proved it on SwayFX over
both a Wayland and an XWayland fullscreen window, click-through, with the
game's keyboard focus untouched.

Decided:

1. **Float mode** = a layer-shell OVERLAY surface owned by the app. Own
   thread, own `wl_display` connection, sharing the main
   `instance/adapter/device/queue`. Corner anchor + margins + size + opacity
   from settings. Input region empty: it never takes a click or a key.
2. **P means something true.** Where layer-shell exists (sway, Hyprland, KDE),
   P and "Pin above" toggle float mode. On X11 P keeps `AlwaysOnTop`. Where
   neither works (GNOME Wayland) the item is disabled and says why.
3. **Control without a pointer**: `phosphor ctl float on|off|toggle`,
   `ctl float corner tl|tr|bl|br`, `ctl float size N`, `ctl float opacity N`,
   plus one sway binding in Greenhouse module `35-phosphor` so it toggles from
   inside the game.
4. **The scope keeps running while covered.** Today the render loop and the
   ctl drain both hang on the main window's frame callbacks (seen: 30 s gap,
   `ctl quit` timed out). In float mode the beam is driven by the overlay's
   frame callbacks at the overlay's size; ctl is drained from a timer or a
   proxy wake, never from a redraw. The ctl fix ships even without float.
5. **No Fifo anywhere on the shared queue** while float is on (seen deadlock).
   Ladder for both surfaces: Mailbox, else Immediate with deadline pacing. If
   neither exists, float is refused with a plain message.
6. Format through `select_surface_format` (the spike's `Rgba16Unorm` panic).
   Alpha PreMultiplied. Teardown: wgpu surface, then `wl_surface`, thread
   joined before the device drops; a quit test on the stage for this path.
7. Later, same surface kind (**v2**): the mini itself becomes a layer surface
   on wlroots compositors (TOP layer = a real pin above normal windows,
   OVERLAY when floating), with an input region and an sctk-to-egui pointer
   bridge. That gives the mini a position the app owns (drag, remembered spot,
   no off-screen restore) and removes sway's border and focus from it. Float
   v1 ships first because it needs no input bridge.

Open:

- **Cost to the game.** An overlay above a fullscreen client ends direct
  scanout and adds a composite pass; VRR and tearing behavior under SwayFX is
  not known. Measure on his desk with the MangoHud logs arc-boost already
  writes: float off and on, same scene, only when he says go.
- His real desk has floating memory per app_id; the stage did not.

## Part B: right-click (second)

Seen: the menu is a second OS window that sway centers on the output, borders
and focuses; it ignores the cursor; a submenu covers the card's own rows.

Decided:

1. One menu, **inside the window**, on every backend. No second OS window, so
   no placement, border or focus problem, and one code path instead of two.
2. In the full window it opens at the cursor, flipped at the edges.
3. In the mini it is a compact sheet sized to the mini (the dead `compact`
   flag in `chrome.rs` becomes real): the handful of things a mini wants
   (size, float, glass, display mode, restore, quit), scrolling if the mini
   is Small. Submenus open in place as a second page, never over their parent.
4. In float mode there is no pointer and so no menu; control is ctl and keys.

Pending: the design file may change the menu's content and look.

## Part C: structure under A and B (from the tech survey, accepted)

In this order, each its own commit, gates green before the next:

1. Fix the two clippy errors (gate red since 2026-09-08).
2. `cargo update` for the four RustSec fixes without a semver break.
3. `Caps` record decided once at window creation (`can_position`,
   `can_stack`, `has_workarea`, `can_focus`, `has_layer_shell`); size-only
   geometry goals when `can_position` is false; Align and snap hidden there;
   `ctl raise` answers honestly.
4. `MiniState`, `MenuState`, `OverlayState` as owned structs, no behavior
   change.
5. One pure pointer router for the mini; WM grabs start from egui's verdict.
6. Part B, then Part A.

Then: build id in `--version`, the open IMPROVEMENT-PLAN smalls, GPU init
errors as an envelope with the CPU renderer as fallback, the 2.136 s stall
instrumented before any change, and the egui/wgpu train last.

## Part D: design (decided 2026-12-07, after the 22:40 Caps stage proof and before 22:42:52; read `DESKTOP-PASS-DESIGN.md` first)

Checked by hand before accepting: `theme.rs` `rgba()` really is
`from_rgba_premultiplied` fed straight values (its item 15); the dashed mini
outline exists (now `shell.rs` ~3513); `S/_strip-mini-menu.png` looked at: a
25-row card in a pink-bordered transparent toplevel, as it says.

Accepted whole: the feeling (a lit instrument left on in a dark room) and its
three rules. 1: the picture never changes size because of chrome. 2: chrome is
never brighter than the beam. 3: what is drawn on the picture uses a black
scrim and near-white text in every palette, because a game may be behind it.

What it changes in the parts above:

- **Part B.3 is replaced.** The mini's menu is a sheet that fills the square
  (scrim 80 %, the beam still running under it), 10 rows, pages instead of
  scrolling: track + transport, Mode ›, Beam ›, Backing, Size, Float over
  games (P), Stats, Snapshot, Restore window, Quit. Below 240 px, 24 px pitch
  and 8 rows. Full window: the 14-row card of its §3.9. One `menu_row()`
  widget builds both; `compact: bool` becomes `MenuKind::{Full, Mini}`.
- **Part A.1 gains its look**: backing `off | vignette | solid` (vignette is
  the default: a round dark field whose corners reach zero, so no rectangle is
  drawn on the game), opacity 0.85, top-right with insets 24 / 96, sizes 200,
  280, 380, 520, the quiet track line at the bottom and stats at the top.
  `ctl float` gains `inset X Y` and `backing …`.
- **`Pin above` is gone as a name.** It is `Float over games` wherever
  layer-shell exists; `show_pin_button` stays readable in old settings files
  and is ignored.

Mine, changed from the design:

- **Build order: float first.** Part C.6 said menu, then float. Float is what
  he was trying to do tonight and it depends on neither the router nor the
  menu; the menu's `Float over games` row depends on float. So: `OverlayState`
  + float (A, design items 5-6), then `MenuState` + router + menu (B, items
  8-14), then mini look (items 1-4) and colour (15-21).
- **Two releases.** 4.8.0 = float, menu, mini look, colour and frames. 4.9.0 =
  the layout change (strip, rail, drawers over the scope, auto-hide; items
  22-34). The layout is the largest visible change and each item ships alone;
  it should not hold the float back.
- **Float inset 96 px is a lobby measurement.** The in-raid HUD was not looked
  at. It stays the default and is two settings and one `ctl` away; he places it.

Waits for him to be out of the game (his live sway config, no reload under a
match): the `border none` rule for the mini (item 7) and the float key in
Greenhouse module `35-phosphor`. Both are proven on a stage first.

## Rules for the build

- Work only in `~/Dev/builds/wt/phosphor-pass`, branch `nexus/desktop-pass`.
- Every build, test and render goes through `nexus-bg` while Ben is in a game.
  Inside `systemd-run` the PATH is the system one: `/usr/bin/cargo` is 1.75
  and cannot parse edition 2024, so the toolchain path is named explicitly.
- Prove each step on a private SwayFX stage before it is called working.
  A stage process that presents must be frame-paced (the lane's unpaced
  Mailbox run hit 5,000-7,000 fps on the shared GPU for about 15 s).
- Version 4.8.0. Rollback: tag `v4.7.4-stable` (`ea8f1da`) and the archived
  deb. Install only when he is out of the game or says go.

## Part E: what the build changed in Part A (2026-12-07 23:03)

- **Who draws.** The spike drew on the overlay's own thread. The build keeps
  one renderer: the main thread draws and presents to the float surface, and
  the `phosphor-float` thread only dispatches Wayland events for it. Proven
  on the stage (REPRO, "Float slice 1 proof").
- **Pacing.** The float follows the app's deadline (`cap_hz`, else monitor,
  else 60), not the overlay's frame callbacks, with a floor so nothing can
  ask for more.
- **Backend.** Float needs the Vulkan renderer. The wgpu instance is now
  Vulkan-first for everyone, which also drops six threads at startup.
- **Alpha.** The float asks for `Bgra8Unorm` or `Rgba8Unorm` first
  (`overlay::float_format`), because the main window's pick on Sway + RADV,
  `Rgb10a2Unorm`, has two bits of alpha: four steps, too few for a vignette.
  The main window keeps `Rgb10a2Unorm`. Its Glass tint therefore also has
  only those four steps of transparency to the desktop; nobody has compared
  that with an 8-bit surface yet. Open for 4.9.0: look at Glass on both.

## Part F: 4.9.0, what changed before the layout (2026-12-08 01:24)

- **Item 7 (no Sway border on the mini) is not built.** A `for_window` rule
  runs once per window, so the full window would lose its border after the
  first mini visit; and the border is there because our compositor keeps
  server-side frames on floating windows by design (68ff16f2), which is
  Ben's spec. Evidence in REPRO, "Item 7". His call whether the mini is an
  exception; if yes, the exemption belongs in the compositor, not in a rule
  and not in Phosphor.

## Part G: the 4.9.0 cut (2026-12-08)

- **Item 7 is answered.** Ben, 12-08 12:59, on the mini and the float alike: the frame helps while placing, is unneeded once set; show it while the window
  is new, moving or resizing, a faint glow on hover, and let it fade when set. That is a rule for after 4.9.0. The mini's frame is drawn by our compositor,
  so its part is compositor work; the float has no frame of its own and would paint one.
- **Glass on `Rgb10a2Unorm` is still not compared with an 8-bit surface.** It moves to the HDR trial, which has to choose the main window's surface
  format anyway: the desk's monitor reports HDR10 (PQ, BT.2020, about 400 nits) and the compositor runs it in SDR today.

## Part H: the mini's frame (2026-12-08, after 4.10.0)

- **Item 7 is built, and not in the compositor.** Part F leaned on a compositor exemption; on a second read the mini knows
  more than the compositor does: when it becomes the mini, when it leaves, when its own drag or resize starts. So the mini
  asks Sway over its IPC socket for `[con_id=N] border none` while it is the mini and gives back the border it wore when it
  leaves (`sway_border.rs`, one worker thread, nothing asked away from Sway), and it draws the float's frame
  (`on_picture::place_frame`): 0.6 for 1.2 s on entering, full while a move or a resize it started is running, 0.35 under
  the pointer, fading over 0.45 s. No login, no fork change. The force-SSD rule (68ff16f2) stays for every other window.
- Known gap: a move Sway starts by itself (Super+drag) never reaches the mini, so it gets only the hover glow.

## Part I: the deck card (4.13.0, Ben's list of 2026-12-08 14:41)

Supersedes design 3.1's bottom rail and item 23's row. His words: "I would like the play/pause/prev/next and album art to stay in the top left";
"The controls don't have to have that much dead space to the right of them, they can hang down and then leave the rest of the scope open"
(sketch kept in the archive, `2026-12-08/phosphor-deck-card/ben-sketch-empty2zright.png`).

- The transport is a card under the strip's left end, `controls::deck_card`: 68 high, the cover both rows high, the seek on its bottom edge.
  Width by class and by who owns it (`deck_width`). It fades with the strip.
- What was laid out against the rail now reads the window's floor (`uncovered`), and the card's corner is `deck_shadow`:
  the track card and a stats plate that would meet it step under it; drawers that would lie on it start under it.
- Stats are one place, top middle (`on_picture::stats_plate`). Auto gain is a menu row again (`toggle_auto_gain`, one path for the chip and the row).
- Not done: a transport in the mini (its sheet has none); the card on the right for right-handed layouts; art larger than 56.

## Part J: the rail returns (4.13.1, Ben 2026-12-08 15:14)

Part I's deck card shipped at 15:07 and he looked at it on his own screen: "this just isn't looking quite right... seems like a block
that's out of place in the top left"; "I actually agree with your origional style choice of having the playback on the bottom now";
"I'll leave the design of that totally up to you. other stuff working well though".

- Design 3.1's bottom rail and item 23's row stand again, byte for byte as 4.12.2 had them (`controls.rs`, `rail.rs`, `player.rs` from `fa109b8`).
  The full width is the seek line's: that is what the room to the right of the buttons is for.
- Part I's other lines stay: stats top middle, the Auto gain row, the keys card's groups, the manual.
- Not done, on purpose: a second redesign of the rail in the same hour. If the room right of an external player's three buttons still
  reads as dead to him, the next try is the transport centred in the rail, shown to him as a picture first.
