# Desktop pass, December 2026

The working file for the desktop design + technical pass Ben asked for on
2026-12-07. It holds his ask, what has been read off the code and his desk so
far, and the open questions. Findings are marked: **read** (seen in the bytes
or on the live tree), **reasoned** (follows from what was read, not yet run),
**open** (nobody has looked).

## The ask (Ben, 2026-12-07 22:02, verbatim)

> the desktop version of phosphor is looking like it's a bit out of date,
> really basically everything could use a design/technical pass. Could you
> work on that in the background?
>
> What I was trying to do is get the miniplayer working over arc raiders,
> would that be possible to get going? The pin button isn't working for some
> reason..
>
> Would like you on mythos high and using some opus5.5 soulfull help where
> possible to get the application tidyd up, right click is especially wonky
> in miniplayer
>
> this isn't the greatest feedback for the app, but in other words, just take
> a looksie over it and take full liberties in making it how you want <3 note
> the current release as a "stable" checkpoint

Order of work: (1) the mini floats over a fullscreen game, pin works;
(2) right-click in mini is right; (3) the wider design + technical pass.

## Ground

- Checkout: `~/Dev/ClaudeWorkspace/phosphor` is Ben's (branch
  `release/phosphor-mobile-2.0.0`, HEAD `6ade74d`). Nobody builds, branches or
  edits there. This pass lives in the worktree
  `~/Dev/builds/wt/phosphor-pass`, branch `nexus/desktop-pass`.
- Stable checkpoint: local tag `v4.7.4-stable` → `ea8f1da`, the commit the
  installed `/usr/bin/phosphor` was built from (deb 2026-09-29 22:53:48; the
  binary's schema has gain `0.1..20.0`, which lands in that commit). The
  published `v4.7.4` tag is `78fef80`, 19 commits older. Bytes archived at
  `~/Nexus/archive/🏮Nexus/2026-12-07/phosphor-stable-4.7.4/`. The tag is not
  pushed (origin is public).
- Earlier unmerged work of mine: worktree `~/Dev/builds/wt/phosphor-docs`,
  branch `nexus/agent-docs-drift` (`8d4cd94`), docs/AGENTS.md re-verified
  against 4.7.4.
- Stack: winit 0.30.13, egui 0.33.3, wgpu 27.0.1. smithay-client-toolkit
  0.19.2 and wayland-protocols-wlr 0.3.12 are already in `Cargo.lock`.
- His desk: SwayFX fork `swayfx 0.6` on sway 1.12 (`/opt/swayfx-nexus`),
  2560x1440. Phosphor runs **native Wayland** there: `phosphor-toggle`
  (Super+O) unsets `DISPLAY` on purpose, because winit's X11 xkb path
  double-freed the keymap (BUGLOG #21). Sway rule: `for_window
  [app_id="(?i)phosphor"] floating enable, border pixel 2`.
- Arc Raiders (seen live 22:06): `class=steam_app_1808500`, XWayland, Proton
  Experimental, `fullscreen_mode 1`, 2560x1440, workspace 3.

## Finding 1: pin does nothing on his desk (reasoned, strong)

`shell.rs:1873` `apply_window_level` calls
`window.set_window_level(WindowLevel::AlwaysOnTop)` when pinned or mini.
winit documents `set_window_level` as unsupported on Wayland: the protocol has
no always-on-top request for an xdg_toplevel. So on native Wayland P / "Pin
above" changes a setting and nothing else. On sway a floating window already
sits above tiled ones, so pin looked like it worked until something went
fullscreen.

## Finding 2: nothing floating can sit over a fullscreen window (reasoned)

Sway's scene layers, bottom to top: background, bottom, tiling, floating,
shell_top, **fullscreen**, fullscreen_global, **xwayland unmanaged**,
**shell_overlay**, popups. A floating toplevel is under a fullscreen game
whatever its level. Only two things are above it: an X11 override-redirect
window (not available, we run native Wayland) and a `wlr-layer-shell`
surface on the overlay layer.

Routes, to be weighed:
- **A. A layer-shell overlay surface in the app.** winit cannot make one.
  A small smithay-client-toolkit client inside the phosphor process could: its
  own wl connection, a layer surface on `overlay`, anchored to a corner,
  empty input region (click-through, never takes focus from the game),
  `keyboard_interactivity none`, a wgpu surface made from the raw Wayland
  handles on the shared device. It is display-only, so no egui input
  translation is needed; it is steered by `phosphor ctl` and a sway key.
  Works on any wlroots compositor, KDE too.
- **B. A SwayFX-fork rule** that lifts a marked floating window above
  fullscreen. Ours to patch, but lives only on this desk and needs a relog.
- **C. No code:** run the game tiled or borderless instead of fullscreen.
  Loses direct scanout / VRR, and changes his game setup.

Open: does the overlay cost frames in the game? A layer surface over a
fullscreen client ends direct scanout while it is mapped. Measure before
claiming.

## Finding 3: the right-click menu is an X11 design running on Wayland (read)

`shell.rs:2138` `open_menu_popup` builds a second OS window: 560x840
transparent canvas, `with_position(global cursor)`, X11 `PopupMenu` type,
override-redirect, always-on-top. On X11 that is a real menu. On Wayland every
one of those is ignored: the popup is an ordinary xdg_toplevel, so sway places
it (not at the cursor), floats it by the phosphor rule with a 2 px border
around an 560x840 mostly transparent canvas, and gives it focus (BUGLOG #25
already notes "Wayland also focuses an ordinary secondary toplevel").
`window.outer_position()` is also unavailable on Wayland, so the "global"
position the menu is asked to open at is not global. Open: reproduce on a
SwayFX stage and write down exactly what he sees in mini.

Routes: an in-window egui menu when it fits plus a layer-shell menu surface
when it does not; or a full-output transparent layer surface that takes the
pointer position on enter and draws the card there (how rofi-style menus do
it); or xdg_popup through raw wayland (winit has no popup API).

## The record (read 2026-12-07)

- `FEEDBACK.md`: `2x 2026-09-05 [ui]` "Refine the desktop application's
  design. Ben repeated that the UI needs design touch-ups." Also 09-05:
  performance, desktop-environment integration, edge-case bugs.
- `IMPROVEMENT-PLAN.md` (2026-08-03, at `78fef80`): 16 items. Some landed in
  the 09-05 work (`envelope.rs` exists now). Open: which are still open at
  HEAD.
- `docs/SERIOUS-TODOS.md`: a 2.136 s compositor resize stall, sustained
  pacing/power unmeasured, Spotify/browser MPRIS quirks.
- `shell.rs` is 4694 lines; `docs/dev/SHELL-DECOMPOSITION-PLAN.md` is
  unstarted; the mini-press bug class has recurred 4 times (BUGLOG #1, #5,
  #11, #19).
- Ben's earlier words kept in the code comments: "the right click should be
  able to be bigger than/expand outside of the actual player window", "right
  click glitches out a ton", "right click makes it run slow".

## Rules for anyone working this pass

- Never open a window on Ben's display. He is in a game. Private headless
  stage only (see the GUI rule in your brief).
- Never touch his live control socket or `~/.config/phosphor/settings.json`:
  isolated `HOME` and a short `XDG_RUNTIME_DIR`.
- Builds are niced: `systemd-run --user --wait --collect -p Nice=19 -p
  CPUWeight=20 …` from the worktree, one build at a time.
- `FEEDBACK.md` gets Ben's asks appended per its own rules; nothing acts
  autonomously *from* the ledger. This pass acts on his 12-07 words.
