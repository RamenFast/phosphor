# Phosphor

<p align="center">
  <img src="docs/readme/window.webp" width="900" alt="The Phosphor window: a swallow drawn in green light by a stereo audio file, one thin strip of controls above it and the playback rail below"><br>
  <em>A GPU oscilloscope for everything your PC plays.</em>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPLv3-blue.svg"></a>
  <a href="https://github.com/RamenFast/phosphor/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/RamenFast/phosphor"></a>
  <img alt="Platform: Linux" src="https://img.shields.io/badge/platform-Linux-555">
  <img alt="Language: Rust" src="https://img.shields.io/badge/rust-one%20engine-b7410e">
</p>

That bird is a sound file. In XY mode the left channel moves the beam
sideways and the right channel moves it up and down, so music written for an
oscilloscope draws its hidden pictures on screen, and any stereo track has a
shape worth watching.

The beam behaves like a real P7 CRT. It dims as it moves faster, and the
phosphor decays in two layers: a blue-white flash where the beam lands, and
a colored glow that lingers. One Rust engine draws all of it, on the GPU at
your monitor's refresh rate, from native PipeWire audio. What you export is
rendered by that same engine.

[Install](#install) · [Manual](docs/MANUAL.md) · [For agents](#for-agents)

## Drawn by sound

<p align="center">
  <img src="docs/readme/song.webp" width="640" alt="Sixteen seconds of one song on the scope: a swallow beats its wings, folds into a turning rosette, and becomes a lamb"><br>
  <sub>Sixteen seconds of one stereo file, <i>Shchedryk</i>, rendered with <code>phosphor render</code>. There is no video track: the notes are the drawing.</sub>
</p>

<p align="center">
  <img src="docs/readme/figure-heart.webp" width="205" alt="A heart traced by the beam">
  <img src="docs/readme/figure-snowflake.webp" width="205" alt="A snowflake traced by the beam">
  <img src="docs/readme/figure-rosette.webp" width="205" alt="An eight-petalled rosette traced in ice blue">
  <img src="docs/readme/figure-knot-cyan.webp" width="205" alt="A knot traced in cyan">
</p>

## The window

The scope is the whole window. A thin strip of controls lies along the top,
playback along the bottom, and both fade out while something plays.

<table>
  <tr>
    <td width="50%"><img src="docs/readme/settings.webp" alt="The settings drawer open on the right, over the running scope"></td>
    <td width="50%"><img src="docs/readme/menu.webp" alt="The right-click menu over a heart: mode, beam, theme, gain, grid, glass, stats"></td>
  </tr>
  <tr>
    <td align="center"><sub>Settings slide over the picture and leave it where it is.</sub></td>
    <td align="center"><sub>Right-click for everything you change while watching.</sub></td>
  </tr>
</table>

### Float it over your work, or a game

<p align="center">
  <img src="docs/readme/float.webp" width="860" alt="The scope floating with no window over a terminal, where phosphor's own commands have just been run"><br>
  <sub>Press <b>P</b>, or run <code>phosphor ctl float on</code>. The scope hangs above everything, a fullscreen game included, and never takes a click or the focus.<br>Needs Wayland with wlr-layer-shell; on X11, P pins the window on top instead.</sub>
</p>

## Eleven ways to see sound

<p align="center">
  <img src="docs/readme/modes.webp" width="860" alt="All eleven display modes at the same moment of the same track"><br>
  <sub>The same moment of the same track, eleven ways: XY · goniometer · swirl · dots · Takens attractor · time helix · waveform · ring · spectrum · radial · tunnel. The attractor and the helix are true 3D; turn them with the mouse.</sub>
</p>

## The beam's colors

<p align="center">
  <img src="docs/readme/beams.webp" width="560" alt="The same rosette in nine phosphors: green, amber, ice blue, white, vaporwave, red, ultraviolet, solar gold and cyan">
  <img src="docs/cycle-demo.gif" width="290" alt="A custom beam crossfading from green to ice blue to pink while it draws"><br>
  <sub>Nine phosphors, and a tenth you mix yourself: up to three colors that crossfade on a timer, or step once per song.</sub>
</p>

## Twelve rooms to see it in

<p align="center">
  <img src="docs/readme/rooms.webp" width="860" alt="Six of the twelve themes: Blossom Dark, Stonework 95, Paper, CRT Amber, Chromacore and Fable"><br>
  <sub>Blossom Dark (default) · Stonework 95 · Paper · CRT Amber · Chromacore · Fable. Also Blossom, Light, Dark, AMOLED, Basalt, and Afterglow, whose chrome takes the color of the beam.</sub>
</p>

## What it does

- **Scope anything** — whole outputs, one application, a microphone, or
  **several apps folded into one beam** (the light-streams panel), all
  native PipeWire. Capture off costs ~0% CPU.
- **Play music in it** — gapless playlists, shuffle/repeat, seek, cover
  art, per-stream volume; full **MPRIS both ways** — media keys drive
  Phosphor, and when the beam scopes another player with no local
  track loaded, **Phosphor's transport drives that player** (a loaded
  track always keeps the deck — resuming takes the beam back).
- **Float over a game**: size it, place it by hand and choose its backing.
  `phosphor ctl float toggle` binds it to any key.
- **Tell you what's playing** — a systemwide notification with the album
  art on every track change (yours or the scoped player's). Toggleable.
- **A real beam** — analytic Gaussian beam integral, linear-light
  compositing, two-layer P7 decay, a graticule whose division is one amplitude
  at any gain (as on mobile); GPU (wgpu) and
  SIMD-CPU renderers sharing one beam model, byte-compared in CI-grade
  tests. The CPU raster runs on its own worker thread.
- **Beam color cycle** — the Custom phosphor takes up to
  **three colors** that crossfade on your timer (one stays static, two
  ping-pong, three walk the ring) — or advance **one color
  per song** (yours or the scoped player's) and rest in between.
  Exports re-live the exact colors; chrome that follows the beam
  follows the cycle. Sub-second timer transitions sit behind an
  explicit photosensitivity confirmation.
- **The nerd HUD** — F cycles fps → full panel: cpu/gpu frame times
  (real GPU timestamps), p99, dropped frames, segments/s, resolution.
- **Compose mode** — press D, draw a shape, hear it immediately; export
  the drawing as a WAV any oscilloscope on earth can play.
- **Signal postcards** — export a track's trace as `.phos` (plays at
  your detail rate with "trace by you" fading in) or send a `.phoskit`:
  a transform chain (rotate, widen, ring-mod, delay…) that bends into
  whatever the receiver is listening to, live. Kit editor included;
  three starter kits in the box.
- **Vacuum mode** — sound as light only: the track (or a whole app)
  plays full-tilt into a silent sink and arrives only on screen. The
  restore path is sacred — sound always comes back, even after a crash.
- **Exports** — snapshots and 10-second clips with sound, re-rendered
  offline so they look exactly like the screen did; plus
  `phosphor render song.flac out.mp4`, a headless full-track render.
- **An agent surface** — see below; a 7B model can drive the scope.

## Install

Packages are on the [latest release](https://github.com/RamenFast/phosphor/releases/latest)
page. The pictures above are version 4.13; if the newest package there is
older, build from source to get this window.

**Debian · Ubuntu · Mint (.deb)**, or double-click it:

```bash
sudo apt install ./phosphor_*_amd64.deb
```

**Fedora · openSUSE (.rpm)** *(built on Mint and checked with `rpm --test`; reports welcome)*:

```bash
sudo dnf install ./phosphor-*.x86_64.rpm
```

**From source** (any Linux, Rust 1.96+):

```bash
git clone https://github.com/RamenFast/phosphor.git && cd phosphor
# build deps, Debian/Ubuntu/Mint:
sudo apt install build-essential pkg-config libclang-dev libpipewire-0.3-dev
# Fedora:  sudo dnf install gcc pkgconf clang-devel pipewire-devel
cargo build --release
sudo install -m755 target/release/phosphor /usr/local/bin/phosphor
```

It runs on PipeWire (any modern distro). The GPU renderer needs Vulkan
drivers and `libvulkan1`; the CPU renderer works without them. `ffmpeg`
makes the mp4 clips and turns any audio file into a `.phos`.

**Check that it breathes:**

```bash
phosphor --version
phosphor             # the scope; a second launch focuses this one
```

## The panel applet (Cinnamon only)

A live vectorscope in your Cinnamon panel, fed by `phosphor feed` —
zero engine code of its own. GNOME/KDE: the applet can't load there
(it's Cinnamon's applet API), but the main app runs everywhere.

```bash
applet/install.sh    # then add "Phosphor Scope" from Menu → Applets
```

Details: [applet/README.md](applet/README.md).

## For agents

Phosphor is drivable without pixels — one binary, JSON everywhere,
exit codes 0/2/3/4, every error carries a `fix`:

```bash
phosphor probe --json                    # live state in one shot
phosphor ctl mode xy45                   # drive the running scope
phosphor ctl target mix:app:a+app:b      # fold two apps into the beam
phosphor tap | jq .bbox                  # per-frame geometry stream
phosphor kit validate mykit.phoskit      # errors a 7B model can fix
phosphor schema                          # the whole machine-readable map
```

The full guide (patterns, gotchas, the feed protocol):
[docs/AGENTS.md](docs/AGENTS.md).

## Where development is

The wire protocol is typed end to end (the CLI and the app share one
grammar, so they can't drift apart) and settings saves are atomic and
self-quarantining (a crash mid-write can't eat your config; a corrupt
file is preserved as evidence, never silently reset). The queue of
planned work — time-correct phosphor decay, lock-free audio transport,
and a new scope mode with memory, *Recurrence Bloom* — lives in
[docs/dev/](docs/dev/), with [HANDOFF.md](HANDOFF.md) as the map.

## Things to try

- Jerobeam Fenderson — *How To Draw Mushrooms*; whole albums at
  [oscilloscopemusic.com](https://oscilloscopemusic.com)
- Any normal song in **XY · goniometer** and watch the stereo image dance.
- Hit `D` and draw something. It plays.
- Scope Spotify, then press pause — *in Phosphor.*
- Load the **haunt** kit on a mono podcast and watch voices grow shapes.

The [manual](docs/MANUAL.md) covers everything in detail — there's a
copy inside the app too (the book icon, left of the gear).

## Where it came from

<details>
<summary>v3 was Python and GTK, v4 is all Rust. What changed, measured in July 2026.</summary>

| | v3.5 (Python/GTK) | v4.0 (Rust) |
|---|---|---|
| Live ceiling, 2560×1440 | 163 fps (GTK frame clock) | monitor-locked; 3,400 fps uncapped |
| CPU renderer on noise | 3 fps | ~26 fps engine, on its own thread — the UI stays at panel rate |
| Signal engines | two (Python + Rust core, kept in parity) | **one** |
| Audio | pactl/parec subprocesses | native PipeWire (capture, playback, gapless, vacuum) |
| Mix several apps into one beam | — | ✅ the light-streams panel |
| Control another player (Spotify…) | watched titles only | **watches and drives** — the transport controls whatever the beam scopes |
| Track notifications with album art | — | ✅ systemwide |
| Agent surface | none | `probe · ctl · tap · feed · kit · schema` over a control socket |
| Single instance | GTK gave it for free | ✅ second launch focuses the first, files forward |
| Chrome | 7 GTK styles | 11 token-driven looks, IBM Plex + JetBrains Mono type |
| Studio scene compiler | ✅ v3.5 | returns in Rust after 4.0 ([#1](https://github.com/RamenFast/phosphor/issues/1)) |
| Render-ahead precompute | ✅ | retired by design — the GPU reconstructs in realtime ([#2](https://github.com/RamenFast/phosphor/issues/2)) |

</details>

## License & credits

GPL-3.0-or-later — see [LICENSE](LICENSE). Free as in phosphorescence:
use it, read it, change it, share it; derivatives stay free too.

Bundled type: IBM Plex Sans & JetBrains Mono (OFL).

<p align="center"><sub>Designed and built by Ben with <b>Claude</b> —
v1→v3 with Claude Fable 5 & Opus 4.8; v4.0, the full-Rust rewrite,
shipped in one long night with Fable 5, camera rolling.<br>
Signed, as always: <b>TURTLE VECTOR</b> 🐢⚡📼</sub></p>
