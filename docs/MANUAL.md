# Phosphor 4.0 — the manual

Everything the instrument does, in the order you'll meet it. The
essentials also live inside the app: the book icon, left of the gear,
opens them in a drawer, and `?` shows the keys.

## The window

The scope is the whole window. Two things lie over it:

- **The strip** (top): the LIVE lamp, the source chip, the MODE chip,
  the GAIN / GLOW / BEAM chips, then snapshot, clip, float, mini, the
  manual and settings.
- **The deck card** (4.13; hanging under the strip's left end, while a
  track is loaded or another player is linked): the cover, previous /
  play / next, then volume, vacuum, shuffle, repeat and the playlist;
  under them title — artist and the time. The seek line is the card's
  bottom edge: click or drag it. Everything right of the card and under
  it is the scope's (through 4.12 this was a rail along the whole bottom
  edge).

On a desk that draws title bars, the window wears one: Phosphor asks for
no frame of its own outside the mini.

While a signal plays, both fade 2.5 s after the pointer rests and come
back on any motion; the pointer hides with them. They stay while the
pointer is on them, while a drawer, menu or list is open, and while the
scope is silent or paused (there is nothing to watch then).
Settings → Window → *Controls: Always* keeps them up.

Narrow windows keep what fits, on purpose. Under 900 px the readout
chips leave the strip (Settings → Signal has them too) and the card's
volume, shuffle and repeat move to the right-click menu. Under 560 px,
or under 420 px tall, the strip is LIVE, mode, mini and settings, and
the card is the cover, previous / play / next, the title and the time.

**Right-click** on the scope opens the menu: the transport, Mode, Beam,
Theme, **Auto gain**, Grid, Glass, Stats, then open, compose, snapshot,
clip, mini, fullscreen, quit. Toggles leave it open, so you see the
change where you made it.

**Drawers** lie over the scope and leave the picture where it is:
settings on the right, the playlist on the left (`L`, or the list
button), the manual in the right drawer. Settings come in four
sections, LOOK, SIGNAL, WINDOW and ENGINE; a row that doesn't apply
isn't drawn. **`?`**, `H` or F1 shows the keys card. **Esc** closes
what lies over the scope first, then leaves compose, fullscreen and the
mini; in the plain window it quits.

## What to scope

The source chip in the strip picks the source (so does the Source row,
first in Settings → Signal), grouped:

- **OUTPUTS** — everything playing on a sink (its monitor).
- **APPLICATIONS** — one program's audio, captured natively by stream
  serial. What you pick is what the beam hears, nothing else.
- **MICROPHONES** — line/mic inputs.

Picking a source **starts scoping it immediately** — even from idle.
If a file was playing, it pauses (press Space to take the beam back).
The chip always names **what actually feeds the beam**; when a silent source has been quiet past the sleep window the
scope says `no signal · <source>` instead of leaving you a black
mystery. The **LIVE** lamp toggles capture; off costs ~0% CPU. With
a track loaded, LIVE pauses it and scopes the source; play on the
deck card takes the beam back.

**Mix several apps** ("Mix several apps…" at the bottom of the source
list):
tick running apps and every stream folds into one beam — solo the
synth, keep the game, lose the call. Agents:
`phosphor ctl target mix:app:one+app:two`.

### The light (vacuum mode)

The ⊘ controls play sound as **light only**: the track (transport ⊘)
or a whole app (right-click → *Vacuum this app*) is routed into a
silent sink, plays full-tilt, and arrives only on screen. Sound can't
cross a vacuum; a CRT is a vacuum tube. Preview loud things at 3 a.m.,
scope a muted game, watch a second player silently. **The restore path
is sacred**: releasing the vacuum — or crashing, or killing Phosphor
with -9 — always puts the stream back where it was (every launch
sweeps stale vacuum sinks).

*The runner-up name for this mode was "pantomime" — sound acting out
its shapes with the volume stripped away. It lost to physics, but it
was too good to leave undocumented.*

## The player

Open a file (`O`, the folder button, drag-and-drop, or
`phosphor song.flac` from anywhere — a second launch forwards the file
to the running window and focuses it). The folder becomes a playlist:
**gapless** transitions, shuffle, repeat off/all/one, seek with a
250 ms debounce, per-stream volume (cubic taper, % readout), embedded
cover art on the deck card, artist/title fading in on the scope.

Space is play/pause — and it arbitrates the beam: resuming a track
takes the beam back from capture; picking a capture source pauses the
track. One source of truth, no double-feeds.

**When the beam scopes another player** (Spotify, a browser tab…), the
deck card shows *that* player's cover, title and artist (hover names the
player) and its buttons **drive it** over MPRIS. On whole-output capture it links
whoever is actually playing.

**MPRIS both ways**: media keys drive Phosphor; other apps see stable
track ids, real Seeked signals, a writable Volume.

**Track notifications**: a systemwide toast with the album art on
every track change — your files (embedded art) and the scoped player
(fetched art). Settings → Window → *Notifications*.

## Eleven modes

The MODE chip: **XY (scope art)** · **XY · goniometer**
(the 45° mid/side rotation — stereo width lives here) · **XY · swirl**
(slow rotation) · **XY · dots** (unconnected samples) · **Waveform**
(triggered) · **Ring** (oscillogram on a circle) · **Spectrum** ·
**Spectrum · radial** · **Spectrum · tunnel** (breathing depth) — and
two true-3D views: **3D · attractor** (Takens delay-embedding, τ
chasing the dominant pitch — pure tones are tilted ellipses, chords
weave tori) and **3D · time helix** (the XY figure extruded into the
past). Drag orbits the 3D views, scroll dollies, arrows nudge; left
alone they drift. Depth dims the beam like far phosphor.

## Sliders — real units

- **Gain** — deflection scale, `×1.00` is unity. Scroll on the scope
  does the same. The `auto` tag means auto-gain is breathing it.
- **Glow** — phosphor persistence, in %.
- **Beam** — brightness budget, `×N`: higher keeps fast strokes
  visible (a faster beam is dimmer, like the real tube).
- **Focus** (Settings → Signal) — beam width in px.
- Gain, Glow and Beam ride in the strip as chips and in
  Settings → Signal as rows. Every readout is mono and draggable; a
  click on a chip opens it for typing, Enter gives it back.

## Beam colors — the cycle

The scope's phosphor is a **Beam** preset (P7 Green, Amber…) or
**Custom**. Custom grew a cycle in 4.1: up to **three colors** that
crossfade into each other on a **transition timer** (default 3 s per
leg, eased so the beam lingers on your picks before gliding on). One
color stays static, two ping-pong, three walk the ring. The
**Advance** control (4.2) picks the rhythm: **On a timer** cycles
continuously; **Every song** takes one eased color step per track
change — yours or the scoped player's — and rests in between, for
listeners who want each song to own a color. Flash and
background derive from the moving beam, the grid stays your pick, and
chrome accents that follow the beam (Blossom Dark, Afterglow) ride
along. Snapshots, clips, and `phosphor render` reproduce the cycle
exactly — exports re-live the colors you watched. Agents can poll it:
`phosphor probe` carries `beam_cycle.current` while it runs.

Setting the transition **below 1 s** asks for an explicit
photosensitivity confirmation first — rapid whole-scope color flashing
can trigger seizures in people with photosensitive epilepsy. The timer
holds at 1 s unless you accept; accepting is remembered permanently
(across launches and upgrades), and anyone who never accepts keeps
the guard. The Custom section also carries **undo/redo** for your
last five appearance changes, and a live gradient strip previewing
the ring.

## Compose — draw your own oscilloscope music

`D` (or right-click → Compose): draw on the scope; release and the
shape **is** audio, looping until you leave. Scroll retunes the pitch
(80–400 Hz, constant-speed traversal so corners stay corners).
Right-click → *Export drawing as WAV (10 s)* writes a file any scope
on earth can play. Esc leaves.

## Kits & postcards

A **`.phoskit`** is ~300 bytes of JSON: a chain of signal transforms —
`rotate · midside · ringmod · wobble · matrix · chandelay` — applied
live before every display mode. Drop one on the window to wear it.
The **kit editor** (Settings → Signal → Kit) builds chains against the
running beam; Save writes a postcard you can send. Three starters
ship: `haunt`, `heartbeat`, `orbit`. Kits are validated on the way in
— a broken kit toasts its error and never lands.

A **`.phos`** is the scope itself, recorded: export the playing track
as a signal postcard (with your credit) and a friend drops it on their
Phosphor — it plays at *your* detail rate, "trace by you" fading in.

## Mini, glass, fullscreen

- **M** — mini: a square, undecorated scope. Drag to
  move (edges snap to the work area), 8-zone edge/corner resize,
  double-click or Esc restores. Right-click opens the menu: since
  4.8 it is a sheet drawn inside the mini (no second window), with
  Align and size presets. M in fullscreen goes straight to the
  mini. On X11 the mini stays above other windows; a native
  Wayland window cannot ask for that, which is what the float is for.
  Its frame (4.11) is its own, like the float's: lit for a moment when
  it opens and while it is dragged or sized, a faint glow under the
  pointer, gone once it is set. On Sway the mini takes Sway's border
  off while it is the mini and gives it back when it leaves.
- **P** — float (4.8): the scope alone on an overlay layer, above
  everything, a fullscreen game included. It takes no clicks and no
  focus, so the game under it keeps every key. P again (or the pin
  button, or `phosphor ctl float off`) brings it back. Wayland
  compositors with wlr-layer-shell (Sway, Hyprland, KDE, …) and
  Vulkan; elsewhere P says why it can't. On X11, P pins the window
  above instead. The float is measured from the screen's edges; a
  panel's reserved space does not push it.
- **The float's backing** (settings, or the mini's right-click sheet):
  Off is the beam alone; Soft dims a soft-edged square behind it;
  Solid dims all of it; Trace (4.12) dims only near the beam, so the
  dark follows the shape and the rest of the screen stays as it is.
  Strength sets how dark.
- **Placing the float** (4.10): `phosphor ctl float place` (or a key
  bound to it) puts the float in your hand. For that moment it takes
  the keyboard, so a game holding the pointer lets it go, and a clear
  sheet over the screen catches every click, so none lands in the
  game. Drag it anywhere, nothing snaps; pull an edge or a corner, or
  turn the wheel over it, to size it (140 to 1000 px). Esc, Enter, a
  click beside it, a right click or the same request again sets it,
  and it comes back there. A thin frame shows while you place it
  (with the size while you change it), for a moment when the float
  first appears, and fades once it is set.
- **Glass** (Settings → Look) — the pane goes translucent: the beam draws
  over whatever is behind the window. Tint per theme, 1% steps.
  Pairs dangerously well with mini.
- **F11** — fullscreen: the same strip and deck card, fading 2 s after
  the pointer rests, so the transport is a nudge away. Esc leaves. Glass
  shows nothing behind a fullscreen window on Sway: the compositor
  paints black under it.

## Exports

- **S** — snapshot PNG (offline re-render of the last frames: exactly
  what you saw, at full quality) → `~/Pictures/Phosphor/`.
- **C** — the last 10 s as mp4 **with sound** (ffmpeg muxes the
  original audio).
- `phosphor render input.flac out.mp4 [--rate N]` — headless
  full-track render; `.phos` files render too.

## Performance & the nerd HUD

`F` cycles: off → **fps** → **the nerd HUD**: cpu frame ms + p99,
**gpu ms** (real timestamp queries), raster ms (the CPU renderer runs
on its own worker thread — a heavy raster never drags the chrome),
segments/s, scope rate, renderer, resolution, dropped frames.
`--fps-log` prints JSON lines including `{"dip":…}` events for any
frame past 2× the pacing period. `phosphor bench` runs the permanent
regression gates.

Settings → Engine: Renderer, GPU quality (supersampling) or CPU
resolution, Max FPS (Monitor follows the panel — 165 Hz means 165).

## Settings reference

`~/.config/phosphor/settings.json` — every key survives round-trips,
foreign keys are preserved, v3 files migrate untouched. Highlights:
`ui_style` (12 ids — see the picker), `theme_name` (beam phosphor
color; `Custom` + RGB), `custom_beam_color_2`/`_3` +
`beam_cycle_count` + `beam_cycle_seconds` + `beam_cycle_mode`
(`timer`/`track` — the color cycle; removed slots keep their picks),
`scope_sample_rate` (up to 384 kHz
reconstruction), `renderer` (`gl`/`cairo`), `max_fps` (0 = monitor,
-1 = uncapped; on Wayland a window is shown once per refresh of its
display, so a cap above the monitor shows the monitor's rate),
`track_notifications`, `show_fps_detail`,
`glass_tints` (per-style), `vacuum_enabled`, `kit_path`/`kit_enabled`,
`controls_autohide` (`false` = *Controls: Always*).

## Keys

| Key | Does |
|---|---|
| Space | play/pause · capture toggle (the beam arbiter) |
| O | open audio file |
| M | mini view |
| F11 | fullscreen scope |
| D | compose (draw) |
| S / C | snapshot / 10 s clip |
| G | graticule (one division is the same amplitude at any gain, as on the phone) |
| F | stats at the top middle of the picture: fps → all → off |
| right-click | the menu: transport, mode, beam, theme, auto gain, grid, glass, stats |
| L | playlist drawer |
| P | float over everything, a fullscreen game too (Wayland) · pin above (X11) |
| while placing the float: drag · wheel or an edge · Esc / Enter | move it · size it · set it |
| ← → ↑ ↓ | orbit a 3D view |
| ← / → on a focused slider | step it |
| ? / H / F1 | the keys card |
| Esc | close the keys card or a drawer → leave compose → fullscreen → mini → quit |
| Q | quit |

**From the desk, on a Greenhouse Sway session** (the compositor's own
chords, so they work with a game in front; the keys card lists them
there):

| Chord | Does |
|---|---|
| Super+O | show or hide Phosphor |
| Super+Ctrl+P | the float, from anywhere; again takes it away |
| Super+Ctrl+O | place the float by hand (`phosphor ctl float place`) |

(One or two others are for you to find.)

## The agent surface

One binary, station-grade: JSON everywhere, exit codes `0` ok ·
`2` unavailable · `3` bad arguments · `4` runtime, every error with a
`fix`. The GUI serves a control socket at
`$XDG_RUNTIME_DIR/phosphor/ctl.sock` (NDJSON).

- `phosphor probe [--json]` — one-shot live state, including
  `source` (what actually feeds the beam: capture/mix/player/silent).
- `phosphor ctl <verb>` — `play pause toggle stop next previous seek
  volume mode theme ui capture target open raise float snapshot clip quit`;
  `float on|off|toggle` hangs the scope over everything, a fullscreen
  game included, without taking clicks or focus (`float corner br`,
  `size 320`, `opacity 0.7`, `inset 24 96`, `backing off|vignette|solid|trace`,
  `strength 0.5`; bare `float` reads its state; `float place
  on|off|toggle` puts it in the hand, above);
  `target mix:app:a+app:b` folds apps; `snapshot`/`clip` replies wait
  for the file and return its path.
- `phosphor tap` — NDJSON beam stream: per-frame mode, segment count,
  bbox, centroid, peak, a decimated polyline; `tick` heartbeats while
  quiet.
- `phosphor feed` — the applet's segment stream (locked protocol).
- `phosphor kit validate|inspect a.phoskit…` — errors small models
  repair in one round-trip; `docs/phoskit.schema.json` ships.
- `phosphor schema` — the whole surface, machine-readable.
- `phosphor --background` — a full headless GUI on a private display
  (Xvfb): renders, serves the socket, steals nothing.

The worked guide: [AGENTS.md](AGENTS.md).

## The applet

Cinnamon 6.x panel vectorscope, engine-free (it spawns
`phosphor feed`). GNOME/KDE can't load it — the main app runs
everywhere regardless. [applet/README.md](../applet/README.md).

## Troubleshooting

- **Black scope, capture on** → read the on-scope label: the source is
  silent. Pick the output that's actually playing (or the app itself).
- **GPU renderer unavailable** → install Vulkan drivers
  (`libvulkan1`/RADV/etc.); the CPU renderer works meanwhile
  (Settings → Engine → Renderer).
- **No mp4 clips / no artUrl covers** → install `ffmpeg` / `curl`
  (Recommends in the deb).
- **A vacuumed app lost its sound after a crash** → launch Phosphor
  once; the startup sweep restores every stray stream. That's the law.
- **Media keys fight another player** → both own MPRIS; the desktop
  routes keys to the most recent. Phosphor's deck card drives the
  *scoped* player either way.

---

*Phosphor is GPL-3.0-or-later. Built by Ben & Claude — TURTLE VECTOR.
The beam remembers.*
