# Desktop pass: design (2026-12-07)

How Phosphor 4.7.4 looks, reads and feels today, and what it should become.
Lane C of the desktop pass. The wiring (layer-shell, the pointer router, the
menu's surface) belongs to `DESKTOP-PASS-PLAN.md`; this file sets the look and
the content that wiring carries. No source was edited.

**How this was seen.** `/usr/bin/phosphor` 4.7.4 on a private headless stage of
Ben's own SwayFX build (`phos-stage-c`, 2560x1440, scale 1, gles2), isolated
`HOME`, own control socket, private D-Bus, volume 0, 60 fps cap. Real pointer
and keys through one long-lived `vinput`. Three synthetic stereo tracks with
tags and cover art fed the beam; a still Arc Raiders screenshot in a tiled mpv
stood in for the game. 80 PNGs, each one looked at.

`S` = `~/Nexus/archive/🏮Nexus/2026-12-07/phosphor-desktop-pass-design/shots`
(copied there from the stage's scratch on 2026-12-08; 40 MB of PNG, kept out
of git on purpose; it is on Ben's machine only). Names starting `_` are crops or strips cut from the numbered shots.
The small plant at the window's bottom-right corner in every shot is the
compositor's vine decoration, not the app. Look-notes written beside each
picture: `notes.md`, beside `shots/` in that archive folder.

Marks: **seen** (in a screenshot), **measured** (pixels or a computed ratio),
**read** (in the source), **reasoned** (follows, not yet run).

Line numbers are the worktree's source as it stood at 22:10 on 12-07, clean
against its HEAD then. The build has edited `chrome.rs` and `shell.rs` since:
where a number has moved, search for the name quoted beside it.

---

## 1. What it is for, and the one feeling

Phosphor is a picture of sound that is left on. Ben runs it while music plays
or while he is in a game, mostly as the small square. Nobody operates it for
long; it is tuned once and then watched.

The one feeling: **a lit instrument left on in a dark room.** The trace is the
only thing that is saturated and the only thing that moves. Everything else is
the engraving on the bezel: sharp, small, exact, there when you look for it
and gone from the picture when you do not.

Three rules follow, and the rest of this file applies them:

1. **The picture never changes size because of chrome.** Controls lie over the
   scope and fade; nothing docks, nothing pushes the figure sideways.
2. **Chrome is never brighter or more saturated than the beam.** Accent colour
   is for marks 2 px wide and lamps 8 px wide, never for a slab.
3. **Two surfaces, two rules.** What is drawn in the chrome uses the palette.
   What is drawn on the picture (track line, stats, the mini's menu) uses a
   black scrim and near-white text, whatever the palette, because what is
   behind it may be a game.

---

## 2. What is there now, screen by screen

### 2.1 Full window, default size (980x640)

`S/01-full-default-980x640-blossomdark.png`

- **The chrome takes a third of the window.** Toolbar, sliders, transport,
  filename and seek stack to 211 px of 640 (measured). The beam gets 429.
- **The loudest things are the boxes round the data.** MODE, SOURCE and the
  three readouts (`×1.53`, `30 %`, `×8`) wear a near-white 1 px frame; the
  buttons beside them wear a faint one. Cause in 2.10.
- **The track is named three times** and never well: the SOURCE combo shows
  the filename, a centred row shows the filename again, the overlay shows the
  tags. The transport prints `01 galore.flac` while it knows the title is
  "galore" by Oklou.
- **A row with one string in it.** The centred filename has a row to itself;
  the transport row above it is empty for more than half its width.
- `Gain` and `AUTO` wrap to two lines inside a 40 px label (`chrome.rs:2154`)
  and sit in the disabled grey: the first control on the row reads as broken.
- The volume slider at 0 is a hollow box glued to the skip button; its track
  cannot be seen.
- **The vacuum toggle draws a missing-glyph square** (seen 6x:
  `S/_zoom-vacuum-glyph.png`). `carved_toggle` lays its label out in the
  monospace family (`chrome.rs:1130`); `egui_phosphor::add_to_fonts` adds the
  icon font to Proportional only (read, its `lib.rs:9`); `player.rs:415`
  passes `icon::PROHIBIT`. The same crop shows three neighbouring buttons with
  three different top edges (carved is `galley + 10` tall, bevel `galley + 8`).
- A bare `▷` after the refresh button is the source-kind icon drawn as a label
  (`chrome.rs:263`). It looks like a play button and is not one.
- The settings pair (book, gear) hangs at the right end of the slider row,
  related to nothing on it.

### 2.2 Small windows

`S/10-full-small-480x360.png`, `S/11-full-640x480.png`, strip `S/_strip-small.png`

- At 480x360 the chrome wraps to six rows, 261 px (measured). The scope is
  99 px tall, and the seek row is sliced by the panel's bottom edge.
- At 640x480 it is 290 px of 480. No size class exists: nothing hides or
  folds, so the smaller the window, the less of it is the picture.
- The status line (`shell.rs:3288`) is one more row that comes and goes
  ("rendering snapshot…"), so the scope resizes each time a status changes
  (`S/48-playlist-docked-990x1054.png`).

### 2.3 Settings

`S/02-settings-top-980x640.png`, `S/_strip-settings-scroll.png` (scrolled x3),
`S/_zoom-ben-settings-panel.png`, `S/_zoom-ben-settings-panel-bottom.png`,
`S/_zoom-basalt-blossom-settings.png`

- **Control on the left, label on the right, every control a different
  width.** `ComboBox::from_label` sizes each combo to its current text and
  trails the label after it, so six combos have six widths and their labels
  start at six x positions. It reads as a debug inspector.
- Sliders: a 100 px track that is dark on dark, a hollow square thumb, a value
  box, then the label. Disabled `Glass tint` is a thumb floating with no
  track.
- The section rule is brighter than the section label (label: mono 11.5 in
  `muted`).
- At 980x640 only RENDERER and SCOPE fit; three sections need scrolling. The
  last row touches the bottom edge. The panel ends with no version line; the
  app shows its version nowhere.
- Order follows the code, not use. `Nerd HUD` sits above `Show FPS`, which it
  depends on. `Pin button` (hides a button) lives between Theme and Track
  notifications. `Beam` (a colour) and `Theme` (colours) sit together with no
  swatch on either closed combo. Renderer, a set-once choice, is first.
- Opening the panel narrows the scope and re-centres the figure: the picture
  jumps (`02`).
- The Custom beam block (three swatches, the gradient strip, Advance,
  Transition, undo/redo) is good content on six rows with four left edges.

### 2.4 Help

`S/06-manual-window-980x640.png`

- **No key opens help.** `keyboard.rs:88-115` binds Space, O, D, M, S, C, P,
  G, L, F, Q, F11, Esc. There is no `?`, `H` or F1 (read).
- The Manual is a floating egui window that opens over the toolbar and covers
  the transport. The KEYS table is under six paragraphs of prose.
- A wrong line: "Pick a display mode from the toolbar (or press M)". M is mini
  (`chrome.rs:1275`).

### 2.5 Right-click menu, full window

`S/07-menu-full-stage-crop.png`

- It maps at the centre of the output, not at the pointer, inside a 564x844
  transparent toplevel with sway's 2 px pink focus border drawn round the
  whole empty canvas. Focus leaves the scope. (Mechanics: the repro file.)
- **It is a ladder of buttons, not a menu.** 16 of the 22 rows are egui
  `Button`s, each with a frame hugging its own text, 16 widths. Checkbox rows
  have no frame and a different text x. No full-width hover row.
- Shortcuts are inline (`(O)`, `(F11)`), not a right column. Rows that open a
  submenu carry no mark.
- `Glass scope — transparent background` wraps to two lines at 230 px.
- A row's tooltip covers the row below it and spills outside the card.
- The first group is 11 rows mixing capture, file, transport, tracks, export,
  compose, playlist, snapshot and clip.

### 2.6 Right-click menu, mini (Ben's priority)

`S/25-mini-rightclick-menu-stage.png` (whole stage), `S/_strip-mini-menu.png`,
`S/26-mini-rightclick-menu-crop.png`, `S/27-mini-rightclick-submenu-displaymode.png`

- Right-click on a mini at the top-right corner (pointer at 2336,246): the
  menu's window maps at 998,298, its corner 1338 px left of the pointer, in
  the middle of the game, as a 564x844 pink-bordered empty rectangle with a
  242 px card in its corner.
- **25 rows, 812 px tall (measured), for a 308 px square.** The popup forces the
  long list (`shell.rs:2266` passes `compact = false`).
- In basalt, his theme, unchecked boxes are invisible: `Playlist panel`,
  `Grid` and `Pin above` look like indented plain text; the FPS squares are
  not there at all.
- What a mini menu is for (size, place, restore) is rows 19 to 24:
  `Mini size: Small / Medium / Large / Extra large` as four flat rows.
- `Pin above (P)`, `Play audio file…` and `Export signal postcard…` are
  offered in mini.
- The `Display mode` submenu opens on top of its parent and covers 11 rows,
  with 322 px of empty canvas beside it (`27`).
- The submenu's own rows are the one good list in the app: no frames, 24 px
  pitch, the current item marked. The whole menu should be built from that row.
- No track name, no transport: pause, next and previous are three text
  buttons.

### 2.7 Mini

`S/_strip-mini-glass.png` (22 quiet, 23 track change, 24 long title),
`S/_strip-mini-opaque.png` (36, 37), `S/_strip-mini-clear.png` (32, 33),
`S/_strip-mini-200.png` (34, 35), `S/_strip-mini-c.png` (30 HUD, 31 playlist),
`S/_strip-borderless.png` (51)

- **Opaque black mini is the best screen the app has** (`36`, `37`): a black
  square, the beam with its glow whole, art and title clean on black. Keep it.
- **On glass it is a box, not light.** Sway's 2 px pink border plus the app's
  own dashed outline (`shell.rs:3468`) frame the square twice (`22`, `32`).
- **Track-change text is cut mid-glyph.** `Lucid Dreams (Forget Me) - Rema`
  runs off the edge with no ellipsis; the subtitle too (`24`). At 200 px the
  title is `Lucid Dreams (For` (`34`).
- **Over a bright part of the game the text cannot be read.** White 16/12 px
  type with no plate lies across the game's own white text (`32`: "Oklou —
  choke enough" over "Crossplay: On").
- The block covers the top 56 px of a 308 px square, 18 %, across the figure's
  upper lobe. After its 4 s it is gone and nothing in the mini can recall it.
- **Stats and track text collide.** The nerd HUD plate is 170 px wide (24
  characters of mono 11 plus padding, from the format strings): 85 % of a
  200 px mini, where it lies over the title (`35`), and 55 % of a 308 px one
  (`30`).
- The playlist slide-over is a 200 px pane on a 308 px square with a
  16.5 px heading, a framed close button and rows of filenames (`31`).
- With clear glass the beam alone holds up over the game, but thin strokes
  lose their halo on bright ground (`33`). A dark field is what makes it look
  like phosphor.
- **The target look already exists by accident** (`51`): with sway's border
  removed and track text off, the beam floats over the game with nothing round
  it. At 35 % smoke the square shows as a hard-edged dark rectangle that dims
  the game's own corner HUD beneath it.

### 2.8 Stats (FPS, nerd HUD)

`S/09-nerd-hud-980x640.png`, `S/_zoom-nerd-hud.png`

- Five lines of mono 11, all in the accent colour, labels and numbers alike.
- Each line is right-aligned as a string, so the left edge is ragged and no
  column lines up.
- The content is right and dense. Only the setting is wrong.

### 2.9 Glass, full window (Ben's own configuration)

`S/20-ben-full-glass-basalt-over-game-stage.png`, `S/21-ben-full-glass-basalt-990x1054.png`

- The scope is smoked glass and the chrome above it is a solid dark slab
  (panel alpha 210 of 255, `chrome.rs:1003`). The window reads as a black box
  set on a pane; the glass stops where the controls start.

### 2.10 Palettes

`S/_grid-palettes-a.png` (paper, basalt, stonework95, amber),
`S/_grid-palettes-b.png` (amoled, chromacore, blossom, fable),
`S/13-palette-*-980x640.png`

- **Frames are drawn at full strength in eight palettes.** `theme.rs:48-50`
  builds `line` and `line_strong` with `Color32::from_rgba_premultiplied`
  from numbers written as straight alpha (`rgba(244, 233, 238, 82)`). With
  RGB above alpha the blend adds: blossom_dark's 32 % hairline is drawn as
  `#fff9ff` (measured: 635 px of exactly that value in `01`; 16.3:1 against
  the panel). Written as intended it would be `#6a5b63` (2.65:1). The same
  holds for dark, chromacore, afterglow, amoled, amber, fable. The light
  palettes land near their intent by luck, which is why paper and blossom look
  resolved and the dark ones look wired.
- **Basalt fails the other way.** Its lines are black at 43 % and 59 % on a
  `#222225` panel (`#0e0e0f`, 1.22:1): frames, unchecked boxes and slider
  tracks vanish. `muted` on its panel is 2.65:1.
- `muted` on the panel is under 4.5:1 in every palette but amoled (measured,
  2.65 to 4.42). It is used for the 11.5 px section labels.
- The seek bar's fill is the largest saturated shape in every palette: hot
  pink in amoled, cyan in chromacore, vermilion in paper. It outweighs the
  beam.
- In the light palettes a cream panel sits on a black scope.

### 2.11 The rest

- Fullscreen (`S/12-fullscreen-2560x1440.png`): nothing but the beam. Right.
  The one gap: nothing is reachable without leaving it.
- Toast (`S/_zoom-toast.png`): mono 12 on a small sharp plate, bottom centre.
  Right as it is.
- Combo lists (`S/_strip-combos.png`): clean, but at a 32 px pitch against 24
  in settings, and the current item's fill hugs the text. The source list says
  the kind twice (`APPLICATIONS` then `APP · …`), with heads at 10 px.
- Playlist, docked (`S/48-playlist-docked-990x1054.png`): pushes the scope
  right and re-centres the figure; filenames, not titles.
- Compose (`S/49-compose-mode-990x1054.png`): an empty scope; the only
  instruction is an 11.5 px muted line in the chrome.
- Kit editor (`S/43-kit-editor-window.png`): dense and legible; the settings
  panel's control order and frames again, nothing new.
- Tooltip (`S/46-tooltip-live.png`): plain and fine; it covers the row below.

Not seen, so not judged: the external-player (Spotify) transport and the
app-vacuum row (the private D-Bus had no players), the postcard dialog, the
photosensitivity prompt, the CPU renderer, any scale other than 1, a moving
game beneath the glass (a still stood in), and float mode itself, which does
not exist yet (`51` imitates it with `border none`).

---

## 3. Direction

### 3.1 Layout: picture, strip, rail, drawer

The scope rect is the whole window, always. Three things lie over it.

- **Strip** (top, 36 px, one row): `LIVE` · source chip · mode chip · three
  readout chips (GAIN, GLOW, BEAM) · gap · snapshot, clip, float, mini, help,
  settings.
- **Rail** (bottom, 40 px, one row, only while a track is loaded or a player
  is linked): art 28 · previous, play, next · `title — artist` (elided) ·
  time · volume chip · vacuum · shuffle · repeat · list. The seek bar is a
  hairline on the rail's top edge across the full width.
- **Drawer** (right, 320 px, over the scope): settings. The playlist is the
  same drawer on the left, 280 px. The manual is the right drawer with other
  content.

211 px of docked chrome becomes 76 px of overlaid chrome that goes away.

Size classes, by window width (height under 420 counts as the smallest):

| width | strip | rail |
|---|---|---|
| 900 and up | everything | everything |
| 560 to 899 | readout chips move to the drawer; source chip 140 px | volume, shuffle, repeat move to the menu |
| under 560 | LIVE, mode, mini, settings | play, title, time |

### 3.2 How chrome hides

- Strip and rail fade out 2.5 s after the pointer stops moving inside the
  window, while a signal is live. They return in 120 ms on any pointer motion.
- They stay while the pointer is over them, while a drawer, menu or popup is
  open, while a text field has focus, and while the scope is silent or paused
  (there is nothing to watch then).
- The cursor hides with them.
- Fullscreen does the same with a 2 s delay, so the transport is reachable
  without leaving. Entering shows `Esc leaves` in the toast once.
- One setting, `Controls: auto-hide | always`. Default auto-hide.
- With glass on, strip, rail and drawer are the same sheet as the pane, a
  little denser: fill = `surface` at alpha `clamp(tint + 0.25, 0.55, 0.94)`.
  Glass off: `surface` at 0.92.

### 3.3 Type

Four styles. Every other size in the code (10, 10.5, 11.5, 12 proportional,
13 mono, 14.5, 16.5) retires.

| style | face | px | colour | used for |
|---|---|---|---|---|
| label | JetBrains Mono, caps, +0.6 px letter spacing | 11 | `ink_2` | section heads, chip labels, stat labels |
| data | JetBrains Mono | 12.5 | `ink` (`ink_2` for shortcuts) | values, time, keys |
| body | IBM Plex Sans | 14 | `ink` | rows, field labels, tooltips |
| title | IBM Plex Sans Medium | 16 | `ink` | drawer title, the track title in the rail |

On the picture: body 13, data 11, in `on_scrim` (3.5).

### 3.4 Space

Unit 4 px. Control height 28 everywhere (today 26, 27, 30 and 32 coexist).
Row pitch 28; 24 on the mini's sheet below 240 px and on its pages. Window
inset 12. 8 between groups, 4 inside a group. Strip 36, rail 40, drawer 320,
menu card 248. Corners stay square.

### 3.5 Colour roles

Keep `Palette` and its 12 rooms. Change what the tokens are allowed to do.

- `line`, `line_strong`: frames and rules, built as straight alpha. A rule is
  never stronger than the label above it.
- `ink`, `ink_2`: text. Labels are `ink_2`. `muted` is for disabled only.
- `accent`: selection and "on", in three forms and no others: a 2 px bar, a
  lamp of 8 px or less, a fill at 22 % over the surface. The seek hairline's
  played part is `ink_2`, not accent.
- `stone`, `stone_hi`, `stone_lo`: the bevel, unchanged.
- New, the same in every palette, for anything drawn on the picture:
  - `scrim` = `#000000` at 65 % (`rgba(0, 0, 0, 166)`, straight). Text on it
    holds 5.76:1 over pure white and 7.73:1 over the game's PLAY-button yellow
    (`#ffbc13`, sampled from the still), computed for `#f5f5f5` at 92 %.
  - `on_scrim` = `#f5f5f5` at 92 %; `on_scrim_2` = `#f5f5f5` at 60 %.
- New: `beam` = the live beam colour, lent to chrome in exactly two places:
  the LIVE lamp and the current-row bar on the mini's sheet. Chrome never
  alters the beam itself.

### 3.6 Control vocabulary

Five kinds. Anything that is not one of these gets redrawn as one.

1. **Lamp toggle** (carved stone, 28 high): LIVE, vacuum. A 6 px square lamp
   left of the label: `beam` when on, `line_strong` when off.
2. **Icon button** (bevel, 28x28, 16 px glyph). On = face tinted 22 % accent
   plus a 2 px accent line along the bottom. One height, one top edge.
3. **Chip**, the readout that is the control: `GAIN ×1.42`. Label style then
   data style on a `surface_2` face, no frame at rest, `line_strong` frame on
   hover. Drag sideways or scroll to change, double-click to type (the
   existing `DragValue`). `GAIN` shows `AUTO` in `ink_2` while auto gain is
   on; a click on it turns auto off. The 100 px slider tracks in the main
   chrome go. A real scope prints `CH1 200mV` and you turn it; this is that.
4. **Row** (menus, lists): full width, 28 high, 10 px side padding. Body
   label left; right slot in data style `ink_2` holds the shortcut or the
   current value; a 12 px caret for a row that opens a page. Hover fills the
   whole row (`surface_2` toward accent, 14 %). Current item = 2 px accent bar
   at the left and `ink` text. A toggle shows an 8 px square in the right
   slot, filled accent when on, 1 px `line_strong` outline when off. No
   per-row frames, no icons, no tooltips.
5. **Field row** (drawer): label column 112 px on the left, control column
   176 px on the right, 28 high, so every control starts at one x. Combos fill
   the column. Sliders: 4 px track in `line_strong`, played part `ink_2`, a
   solid `ink` thumb 10x16, value in data style at the right. Segmented
   choices for 2 to 4 options (`Off | FPS | All`).

### 3.7 Motion

Opacity and position only; nothing scales or bounces.

| what | ms |
|---|---|
| hover, press, toggle face (exists) | 120 |
| drawer and pane slide (exists) | 150 |
| theme crossfade (exists) | 180 |
| chrome: in / out | 120 / 200 |
| menu card and page swap | 120 |
| track line: in / hold / out | 250 / 4000 / 600 |

### 3.8 The mini, and float over a game

One look, two carriers. The mini window is the interactive carrier; **float**
is the plan's layer-shell surface over a fullscreen game, with no input. Both
draw the same thing.

**At rest: the beam and nothing else.** No border, no outline, no plate.

- **Backing**, one setting with three values:
  - `Off`: clear.
  - `Vignette` (default): a round dark field with no edge to see.
    `alpha(r) = strength × (1 − smoothstep(0.62, 1.0, r))`, `r` = distance
    from the centre over half the side; strength 0.45, range 0 to 0.9. The
    corners reach zero, so no rectangle is drawn on the game. This replaces
    the hard smoke square of `51`.
  - `Solid`: the opaque black square of `36`. Still the best desktop look.
- **Opacity** of the whole float: 0.85 by default, 0.4 to 1.0.
- **Place**: a corner plus an inset. Default top-right, inset 24 px from the
  side and 96 px from the top, which clears the top bar in Ben's Arc Raiders
  lobby screenshot (about 86 px tall at 1440p, measured on the still behind
  `25`; the in-raid HUD was not looked at). Insets 0 to
  400, set apart. Sizes stay 200, 280, 380, 520.
- **Sway's border**: float has none (a layer surface). The mini window should
  lose it too. Until the plan's v2 makes the mini a layer surface, that is one
  line in the Greenhouse sway module keyed on a title the mini sets
  (`Phosphor · mini`). **reasoned**: sway re-runs `for_window` on a title
  change; prove it on a stage.

**A track change is one line at the bottom, and it is quiet.**

- Bottom-left, 8 px in. One line: art 24x24, 8 px gap, `title` in body 13
  Medium `on_scrim`, then ` — artist` in body 13 `on_scrim_2`.
- A `scrim` plate hugs the line (6 px sides, 4 px top and bottom). No frame.
- Elided with `…` at the square's width minus 16. Never clipped, never wrapped.
- Below 240 px the art is left out.
- In 250 ms, held 4 s, out 600 ms. No sound, no toast, no beam change.
- It is at the bottom because stats are at the top: the two cannot meet.
- In the mini window, the pointer entering brings the same line back for as
  long as it stays, with a 1 px `line_strong` outline of the square (solid,
  not dashed) so the edges can be found for drag and resize. Leaving removes
  both in 200 ms.

**Stats live at the top.**

- `FPS`: one value, top-right, 8 px in: `60` in data 11 `on_scrim`, ` fps` in
  `on_scrim_2`, on a hugging scrim plate.
- `All`: top-left, 8 px in, two columns on one scrim plate: labels
  right-aligned in `on_scrim_2`, values left-aligned in `on_scrim`, both data
  11, 14 px line pitch. Rows: `fps`, `cpu` (ms · p99), `gpu` (ms), `seg`
  (k/s · kHz), `px` (WxH · drops). No accent, no frame.
- Below 240 px, `All` shows three rows: fps, cpu, px.

**Pointer in the mini window**: drag moves, corners resize, double-click
restores, wheel is gain, right-click opens the sheet. No buttons are drawn in
the mini. Float takes no pointer at all; it is steered by `phosphor ctl float …`
and one sway key, as the plan says.

### 3.9 The context menu

One menu, inside the window, built from one row widget (3.6, kind 4). It has
two contents. Pages replace submenus everywhere: a page takes the card's
place with a `‹ Mode` row at its top, and it can never cover its parent.

**Full window**: a card at the pointer, 248 px wide, flipped at the edges.
Opaque `surface` (also with glass on), 1 px `line_strong`, 4 px padding top
and bottom, shadow 0/4 offset, 12 blur, black at 40 %. 14 rows:

```
galore — Oklou                  ⏮ ⏯ ⏭     track line + transport (or: Live ■  Space)
────────────────────────────────────────
Mode                 XY · goniometer  ›
Beam                          Custom  ›
Theme                         Basalt  ›
Grid                               G  ■
Glass                                 ■
Stats                   Off  FPS  All     segmented, F
────────────────────────────────────────
Open file…                         O
Compose                            D
Snapshot                           S
Save last 10 s                     C
────────────────────────────────────────
Mini                               M
Fullscreen                       F11
Quit                               Q
```

**Mini**: a sheet that fills the square. `scrim` at 80 % (`rgba(0,0,0,204)`)
over the still-running beam, text `on_scrim`, current-row bar in `beam`. It is
the scope's own on-screen menu, the kind a CRT monitor has. 10 rows at 28 px
is 280, which fits Medium (308) with no scrolling:

```
galore — Oklou                  ⏮ ⏯ ⏭
Mode                 XY · goniometer  ›
Beam                          Custom  ›
Backing             Off  Vignette  Solid
Size                     S   M   L   XL
Float over games                   P  ■
Stats                   Off  FPS  All
Snapshot                           S
Restore window                     M
Quit                               Q
```

- Below 240 px: 24 px pitch, and the Stats and Snapshot rows drop out (both
  have keys). 8 rows at 24 is 192, which fits Small (200).
- Pages use 24 px pitch: Mode is 12 rows, 288 px; Beam is 11.
- Closes on a second right-click, Esc, a choice, or the pointer outside the
  mini for 400 ms. While it is open every press belongs to the sheet; none
  starts a window move.

Gone from the mini: Play audio file, Export postcard, Tracks, Playlist panel,
Save last 10 s, Theme, Grid, Auto gain, Pin above, Align and the four
`Mini size:` rows (Size is one segmented row; float's corner is in settings
and `ctl`). Gone from both: tooltips on rows, `Auto gain` (it is the GAIN
chip), `Tracks` (it is the playlist, L), `Pin above` (it is Float), `Export
signal postcard…` (moves to the playlist drawer's foot).

### 3.10 Settings drawer

320 px, slides over the scope from the right in 150 ms. Header: `Settings` in
title style and one close icon button. Field rows throughout (3.6, kind 5).
Sections in the order they are used:

- **LOOK**: Beam (combo with a swatch), the custom-colour block (swatches and
  ±, the gradient strip at the control column's full width, Advance,
  Transition, undo/redo as two icon buttons on the block's head row), Theme
  (combo with the two chips), Glass (toggle), Glass tint (shown only while
  glass is on), Grid, Grid colour, Black ground (today "AMOLED scope").
- **SIGNAL**: Gain with Auto, Glow, Beam energy, Focus, Detail (sample rate),
  Kit, Apply kit, Kit editor….
- **WINDOW**: Controls (auto-hide | always), Track line, Track notifications,
  Stats (Off | FPS | All), Mini size (S | M | L | XL), then Float: corner
  (four cells), inset x, inset y, opacity, backing and strength.
- **ENGINE**: Renderer, GPU quality (GPU only), CPU resolution (CPU only),
  Max FPS.
- Foot: `phosphor 4.7.4 · keys ? · manual` in label style, 12 px below the
  last row.

`Pin button` goes: the float button is always in the strip.

### 3.11 Help

`?`, `H` and F1 open a keys card: centred, 520 px wide, `surface`, 1 px
`line_strong`, over a 40 % black wash on the scope. Two columns of `key` (data
style) and action (body), under four label-style heads: PLAY, VIEW, CAPTURE,
WINDOW. The same key or Esc closes it. Its foot points at the manual. The
Manual keeps its prose and opens as the right drawer.

---

## 4. Change list, ranked

Each item ships alone. Order: Ben's two priorities, then the cheap global
fixes, then layout. **[egui]** = chrome code only. **[wiring]** = waits on a
part of `DESKTOP-PASS-PLAN.md`.

### A. Mini and float

1. **[egui] Drop the dashed outline; outline on hover only.** Remove the
   block at `shell.rs:3468-3484`. While the pointer is inside the mini, stroke
   `content_rect().shrink(0.5)` with 1 px solid `line_strong`, alpha eased by
   `animate_bool_with_time(…, 0.12)`.
2. **[egui] Track line.** In mini replace the overlay block
   (`shell.rs:3372-3414`) with the bottom line of 3.8: anchor
   `rect.left_bottom() + (8, −8)`; art 24x24; text 13 px in `#f5f5f5` at 92 %
   and 60 %; plate `rgba(0,0,0,166)` padded 6/4; elide to `rect.width() − 16`
   with `…`. In the full window the same line sits in the rail (item 18);
   until then keep the top-left block but give it the plate and elide it to
   `rect.width() − 24`. Timings: `player.rs:153` hold stays 4 s; the fade
   steps at `player.rs:170` and `181` become 250 ms in and 600 ms out by
   elapsed time.
3. **[egui] Stats.** Rewrite `shell.rs:3487-3554` to 3.8: FPS is one value
   top-right; All is a two-column plate top-left. Data 11, 14 px pitch, scrim
   plate, no frame, no accent. Under 240 px wide: three rows.
4. **[egui] Recall on hover.** Pointer inside the mini shows the track line
   for as long as it stays (opacity 1, no timer).
5. **[wiring: plan A1, A3] Float's look.** Settings keys and defaults:
   `float_corner "tr"`, `float_inset_x 24`, `float_inset_y 96`, `float_size
   280`, `float_opacity 0.85`, `float_backing "vignette"`,
   `float_backing_strength 0.45`. `ctl float` gains `inset X Y` and `backing
   off|vignette|solid`. Float draws items 2 and 3 as the mini does.
6. **[wiring: renderer] Vignette backing.** In the scope composite, replace
   the flat glass clear with `alpha(r) = strength × (1 − smoothstep(0.62, 1.0,
   r))`, premultiplied, when backing is `vignette`. `Off` and `Solid` are the
   existing clear at alpha 0 and 1. The mini uses the same setting; the full
   window keeps the flat tint.
7. **[config] No sway border on the mini.** The mini sets its title to
   `Phosphor · mini`; Greenhouse module `35-phosphor` adds `for_window
   [app_id="(?i)phosphor" title="^Phosphor · mini$"] border none`. Prove on a
   stage that the rule fires on the title change.

### B. Context menu

8. **[egui] `menu_row()`.** One widget for the row of 3.6 kind 4: height 28,
   side padding 10, body 14 label, right slot data 12.5 `ink_2`, caret 12 px,
   toggle square 8 px, full-row hover, no frame. Rebuild
   `context_menu_items` (`chrome.rs:1755`) from it. Delete `fps_menu_row`.
9. **[egui] Two contents.** Replace `compact: bool` with `MenuKind::{Full,
   Mini}` and the two lists of 3.9. The mini list is used in mini (today the
   popup hard-codes the long one, `shell.rs:2266`).
10. **[egui] Segmented rows.** `Stats` (3 cells), `Size` (4), `Backing` (3):
    cells right-aligned, 28 px high, 8 px side padding each, current cell
    filled accent 22 % with `ink` text. They replace the FPS squares, the
    four `Mini size:` rows and `Align`.
11. **[egui] Header row.** Track line plus three 24 px icon buttons; with no
    track, `Live` with the toggle square and `Space`.
12. **[egui] Pages, not submenus.** `Mode`, `Beam`, `Theme` swap the card's
    content; the first row of a page is `‹ Name` and goes back. 120 ms
    crossfade. No `ui.menu_button` remains.
13. **[wiring: plan B] The card and the sheet.** Full window: `egui::Area` at
    the pointer, `Order::Foreground`, 248 wide, flipped inside the window,
    frame and shadow as 3.9. Mini: the sheet fills `content_rect()`,
    `rgba(0,0,0,204)`. No second OS window on any backend.
14. **[egui] No tooltips inside the menu.** Icon buttons elsewhere keep
    theirs, after a 600 ms delay.

### C. Colour and frames (small diffs, the largest visible gain)

15. **[egui] Straight alpha for hairlines.** `theme.rs:48-50`: `rgba()` calls
    `Color32::from_rgba_unmultiplied`. `lerp_rgba` (`theme.rs:453`) then
    mixes unmultiplied values the same way. Expect, on the panel:
    blossom_dark `#6a5b63`, dark `#4d4851`, amoled `#5c5c5c`, amber `#634303`,
    chromacore `#0a4350`, fable `#39574b`, afterglow `#373939`.
16. **[egui] Basalt's lines from its ink.** `line: rgba(219, 215, 206, 36)`,
    `line_strong: rgba(219, 215, 206, 77)` (`#3c3c3d` and `#5a5958` on the
    panel). `muted: #706d67` (3.09:1, was 2.65).
17. **[egui] Labels in `ink_2`.** `section()` (`chrome.rs:2116`) and every
    `.color(…muted)` on a live label. `muted` stays for disabled text.
18. **[egui] The vacuum glyph.** In `phosphor_fonts()` (`shell.rs:263`) append
    `"phosphor"` to the `Monospace` family as well. Give `carved_toggle` the
    bevel's height (`galley + 8`) so the row has one top edge.
19. **[egui] Sliders that can be seen.** Global style: rail 4 px in
    `line_strong`, trailing fill `ink_2`, handle 10x16 solid `ink`, no
    hollow thumb. Applies to settings, the kit editor and volume.
20. **[egui] Seek bar.** 2 px line, track `line_strong`, played part `ink_2`;
    6 px with an `ink` handle while hovered or dragged. Time in data style.
21. **[egui] Selected rows.** `selection.bg_fill` = accent at 22 % over the
    surface; selected text `ink`; a 2 px accent bar at the row's left edge;
    the fill spans the row. Combo and list pitch 28.

### D. Chrome layout

22. **[egui] Status line out of the panel.** Delete `shell.rs:3288-3295`.
    Passing states go to the toast. The compose instruction is drawn at the
    centre of the empty scope in data 12.5 `ink_2` and fades on the first
    stroke. Chrome height stops changing.
23. **[egui] The rail.** One 40 px row replaces the transport, filename and
    seek rows (`player.rs:338-471`), with the content of 3.1. Title from
    tags, filename as fallback. External players use the same rail.
24. **[egui] Chips for Gain, Glow, Beam.** Replace `data_slider`
    (`chrome.rs:2144`) in the main chrome with the chip of 3.6: 84 px wide,
    label then value, drag and scroll. Drop the `Gain\nAUTO` label.
25. **[egui] One strip.** Merge `ui_toolbar` and `ui_sliders` into the 36 px
    row of 3.1. The source-kind icon moves inside the source chip; the bare
    `▷` label goes. While a file plays the source chip reads `File`, not the
    filename. Add float and mini icon buttons. After items 22 to 25 the
    chrome is 76 px.
26. **[egui] Chrome over the scope, auto-hide.** Strip and rail become
    `egui::Area`s over the `CentralPanel`; the scope rect is the window. Fade
    rules and fills as 3.2. Setting `controls_autohide` (default true).
27. **[egui] Size classes** as the table in 3.1.
28. **[egui] Fullscreen reveal.** The same strip and rail on pointer motion,
    2 s delay, cursor hidden with them; `Esc leaves` in the toast on entry.

### E. Settings and help

29. **[egui] `field_row()`.** Label 112 px left, control 176 px right, 28
    high. Convert every `ComboBox::from_label`, slider and checkbox in
    `ui_settings_*`. Panel width fixed at 320.
30. **[egui] Regroup** into LOOK, SIGNAL, WINDOW, ENGINE as 3.10. Rows that
    do not apply are hidden, not disabled. Remove `Pin button`. Add the foot
    line with the version.
31. **[egui] Drawers over the scope.** Settings (right, 320) and playlist
    (left, 280) overlay instead of docking; the figure no longer jumps. The
    playlist shows titles from tags where known and carries `Export signal
    postcard…` at its foot. In mini the playlist is a page of the sheet.
32. **[egui] Keys card** on `?`, `H`, F1 (3.11): add the three to
    `key_command` (`keyboard.rs:88`) and to its pinned test.
33. **[egui] Manual.** Opens as the right drawer. Fix `chrome.rs:1275`: "(or
    press M)" comes out; M is mini.
34. **[egui] Source list.** Drop the `APP · `, `OUT · `, `IN · ` prefixes
    under their heads; heads in label style (11 px).

---

## 5. What stays, and why

- **The beam.** Renderer, glow, decay, the colour cycle, the resting dot and
  its `no signal · source` line. It is the reason the app exists, and nothing
  here touches it. Chrome borrows its colour in two places and never changes
  it.
- **Square corners, 1 px hairlines, no pills.** This is the house style and
  the reason the app does not look like a template. The fault was the
  strength of the lines, not their shape.
- **The stone bevel** on the few primary buttons. In basalt and stonework it
  is the best-made control in the app (`S/_zoom-ben-toolbar.png`).
- **The twelve palettes, their names, the 180 ms crossfade.** They are rooms,
  and they are his. Only basalt's three tokens change.
- **Plex Sans and JetBrains Mono, the Phosphor icon set.** Right faces. The
  scale shrinks from nine sizes to four; the faces stay.
- **Fullscreen as nothing but light.**
- **The opaque black mini** (`S/36`, `S/37`). It becomes `Backing: Solid`.
- **The toast.** Small, sharp, bottom centre, gone in 2.5 s.
- **The keyboard map**: single keys, no modifiers, the Esc cascade, the
  turtle. Three keys are added, none moved.
- **Mode names with `·`** and the hover cards on kits. They are the app's own
  voice.
- **The Custom beam block's content.** Laid out again, not cut.
- **`phosphor ctl` and `schema`.** Additions only.

Nexus 90% / 10% Ben *asread(by Nexus)
