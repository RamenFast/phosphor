# Desktop pass, technical survey (2026-12-07)

Survey of the desktop app at `6ade74d` (branch `nexus/desktop-pass`), the
engineering underneath the design pass in `DESKTOP-PASS-2026-12.md`. No
source was edited. Every claim is marked **[seen]** (ran it, or read it at
the cited file:line, including winit's own source in
`~/.cargo/registry/src/*/winit-0.30.13`) or **[reasoned]** (follows from
what was seen, not run on a live compositor). Line numbers are at `6ade74d`.

## What I would do, in order

| # | What | Why | Size | Risk |
|---|---|---|---|---|
| 1 | Fix the two clippy errors in `phosphor-render-gpu/src/retained_frame.rs:218,344` | The `clippy -D warnings` gate has been red since `084f5d9` (2026-09-08); every commit since landed on a red gate | S | none |
| 2 | `cargo update -p serde_json -p crossbeam-epoch -p url -p webbrowser` | 7 RustSec advisories, 4 fixable without a semver break; the serde_json one (stack overflow on nested input) touches the ctl socket, `.phos` and `.phoskit` parsing | S | low |
| 3 | A backend-capability record (`can_position`, `can_stack`, `has_workarea`, `can_focus`) decided once at window creation, and every X11-only call routed through it | On native Wayland, pin, mini "always on top", Align, edge snap, ctl `raise` and the remembered positions are silent no-ops; two of them make a geometry goal that can never settle (§4) | S–M | low |
| 4 | One pure pointer router for the mini, and start WM move/resize grabs from egui's `drag_started()` instead of winit pre-dispatch | Ends the mini-press bug class that has come back four times (§3) | M | medium: needs stage receipts |
| 5 | First cut of the shell split: `MiniState`, `MenuState`, and an empty `OverlayState` slot as owned structs, no behavior change | Gives mini, menu and the coming overlay each one owner before the Wayland work lands in them | M | low–medium |
| 6 | Menu on Wayland: in-window egui menu when it fits; a layer-shell or xdg_popup surface for the mini | Today's menu is an X11 popup that Wayland turns into an ordinary floating toplevel (§3, §4) | M–L | medium |
| 7 | The overlay surface (route A in the design file) with sctk's `wlr_layer`, already in `Cargo.lock` | The only way above a fullscreen game on his desk; measure the game's frame cost first | L | medium–high |
| 8 | Instrument the 2.136 s stall with `WAYLAND_DEBUG=1` + `PHOSPHOR_GEOM_LOG=1` on the stage before touching code | The cause is not in this repo's code (§6) | S | none |
| 9 | Dependency train: egui 0.33→0.38 with wgpu 27→30 together; toolchain 1.96→current | A year behind egui; do it after 3–5, not before | L | medium |
| 10 | Release hygiene: build id in `--version`, a CI workflow running the four gates, a version decision for the stable checkpoint | Three different binaries all say `4.7.4`; the red clippy gate went unnoticed for three months | S–M | low |
| 11 | The open IMPROVEMENT-PLAN items (§1): `ctl gain` in usage/manpage/docs, icon alpha, ship `phoskit.schema.json`, SUN_LEN hint, C10 for bench/render | Small, each a few lines | S each | none |
| 12 | GPU init `expect`s → an error envelope and the CPU renderer as fallback | No Vulkan adapter is a panic today (§7) | S–M | low |

Items 3–7 are the order of work Ben set (pin, then right-click, then the
wider pass), with the structure in front of the fixes so the fixes have a
place to live.

---

## 1. IMPROVEMENT-PLAN.md (16 items) at HEAD

The plan's own header still says "Nothing here is implemented yet"
(`IMPROVEMENT-PLAN.md:6`); that is now false for 8 items. Checked against
`target/release/phosphor` built from HEAD, run with a private `HOME`,
`XDG_RUNTIME_DIR` and no display.

| # | Item | State | Evidence |
|---|---|---|---|
| 1 | bench/render exit codes | **done** | [seen] `phosphor render` → 3, `bench --seconds zzz` → 3, `render /nonexistent/in.wav out.mp4` → 3, all with envelope + fix |
| 2 | bench exit 1 on gate miss | **done** | [seen] `bench.rs:390,404` report returns the code; schema `verbs.bench.exit` = 0/3/4 with the "read all_gates_pass" note; `phosphor.1.scd:50-53` agrees |
| 3 | conformance derived from schema | **partly** | [seen] C5 now provokes render/bench (`conformance.sh:159-160,166`); C10's hostile list still omits them (`:258-262`); no generic schema-driven exit loop |
| 4 | `ctl gain` discoverable | **open** | [seen] in schema `verbs.ctl.verbs`; absent from `CTL_USAGE` (`agent.rs:328-335`), manpage, `docs/AGENTS.md`, `docs/MANUAL.md` (grep 0) |
| 5 | conformance isolation | **done** | [seen] `conformance.sh:44` pins an absent `PHOSPHOR_CTL_SOCKET`, `:43` private runtime, `:47-48` no display. `/tmp/phosphor-$UID` fallback still exists (`agent.rs:47`) but cannot be reached past the pin |
| 6 | `.deb` root 0700 | **done** | [seen] `packaging/build-deb.sh:31` `chmod 755` |
| 7 | probe/tap swallow flags; phantom `tap --frames` | **done** | [seen] `probe --nonsuchflag`, `tap --nonsuchflag`, `tap --frames 1` all exit 3 with a fix. `--frames` was rejected, not implemented |
| 8 | envelope duplication | **done** | [seen] one `base_envelope`, in `envelope.rs`; `error_envelope` `envelope.rs:55` |
| 9 | bench/render bare JSON | **done** | [seen] envelopes on every path; `tests/desktop_cli.rs` validates them against the published schema (10 tests pass) |
| 10 | 256 px icon lost alpha | **open** | [seen] `packaging/phosphor4-scope-256.png` IHDR colortype 2 (RGB); `assets/icon-64.png` is 6 (RGBA) |
| 11 | doc drift trio | **partly** | [seen] README now "Twelve rooms" (`README.md:79`); schema bench default is 4. Still: HANDOFF names 4.7.4 once, conformance.sh is named in none of README / docs/AGENTS.md / HANDOFF |
| 12 | `now()` shells out to `date` | **done for envelopes** | [seen] `envelope.rs:31` native. Same smell remains in `exports.rs:35` (`date +%Y%m%d-%H%M%S` for export filenames) |
| 13 | SUN_LEN diagnosis | **open** | [seen] no SUN_LEN/length check in `control.rs` or `agent.rs` |
| 14 | lock poisoning | **open** | [seen] `lock().unwrap()`: phosphor-audio `engine.rs` 38, `playback.rs` 9; app `control.rs:493,535` (connection threads), `shell.rs` 7, `mpris.rs` 7 |
| 15 | packaging odds | **open** | [seen] deb `Recommends: ffmpeg` (`build-deb.sh:75`) vs rpm hard `Requires` (`crates/phosphor-app/Cargo.toml` generate-rpm table); no postinst icon-cache trigger; `phoskit.schema.json` shipped in neither; no `.github/` |
| 16 | standing debt | **open, grown** | [seen] shell.rs 4488 → 4694 lines; `schema.verbs.schema` is still `{}`; `docs/dev/BENCH.md:7` still sends you to `python3 tests/bench/run_bench.py`; `feed.rs:30` `VALID_MODES` still lacks the "3D modes left out on purpose" comment |

One new CLI wrinkle [seen]: `phosphor nonsuchverb` piped prints the prose
usage on stdout, not an envelope. Exit 3 is right; a piped agent gets
nothing to parse. C5b does not check for it.

## 2. The gates, run for real

All niced and isolated (private `HOME` and `XDG_RUNTIME_DIR`, no
`PHOSPHOR_CTL_SOCKET`, no `DISPLAY`/`WAYLAND_DISPLAY`). Nothing opened a
window: the desktop CLI tests run the binary's offline verbs only
(`tests/desktop_cli.rs`), and conformance never starts the GUI
(`conformance.sh:13`). The engine's `pactl` calls are not exercised by any
test (`engine.rs` tests parse strings only).

| Gate | Result | Wall |
|---|---|---|
| `cargo build --release` | **pass** | 49.5 s |
| `cargo test --workspace` | **pass, 200 passed / 0 failed / 0 ignored** across 14 test binaries (app 98, desktop_cli 10, audio 30, beam 9, dsp 8+3+2, proto 16, render-cpu 4+1, render-gpu 6+6+4+3); doctests 0 | 62.2 s |
| `cargo clippy --workspace -- -D warnings` | **FAIL, 2 errors**, both `phosphor-render-gpu/src/retained_frame.rs`: `too_many_arguments` at `:218` (`present_retained`, 8/7) and `let_and_return` at `:344` | 19.4 s |
| same with `--all-targets --keep-going` | the same 2; nothing downstream can be checked past them | 0.4 s |
| same with those two lints allowed (`-A clippy::too_many_arguments -A clippy::let_and_return`) | **pass**: every other crate, phosphor-app included, is clippy-clean | 3.2 s |
| `scripts/conformance.sh target/release/phosphor --json` | **13/13** | 3.1 s |
| `scripts/conformance.sh /usr/bin/phosphor --json` | **13/13** | 2.5 s |
| `cargo audit` (cargo-audit built into scratch, not installed on PATH) | **7 vulnerabilities, 5 unmaintained, 2 unsound, 3 yanked** in 468 locked crates (§5) | 2.6 s |

[seen] Both clippy errors arrive with `084f5d9` / `3171e0f` (mobile
retained-frame work, 2026-09-08/09), after DESKTOP-VALIDATION.md's last green
clippy. [reasoned] They are trivial: an `#[allow]` or a small params struct,
and `source + include_str!(…)`.

[seen] The build command in the brief fails as written on this machine:
inside `systemd-run --user`, `PATH` is the system one, so bare `cargo` is
`/usr/bin/cargo` 1.75, which cannot parse `edition = "2024"`
(`failed to parse manifest … feature edition2024 is required`). Prefix
`PATH=$HOME/.cargo/bin:$PATH`. `packaging/build-rpm.sh` has the same trap
for its build step (it adds `~/.cargo/bin` only for `generate-rpm`).

## 3. Mini mode and the context menu

### What the code does

- `set_mini_mode` (`shell.rs:1885-1997`): banks normal geometry unless
  already banked, `set_decorations(false)`, `set_outer_position(mini_x,
  mini_y)`, one `request_inner_size`, and a `GeometryGoal` with a 5 s
  deadline that `about_to_wait` re-applies every 120 ms until size,
  surface size, presented size **and position** match (`:4253-4296`).
  Leaving reverses it, persisting `mini_x/mini_y` from `outer_position()`.
- `apply_window_level` (`:1873-1881`): `AlwaysOnTop` when pinned or mini.
- Mini left-press (`:3943-4015`): closes an open popup and returns; else
  `focus_window()`; returns if the press is not on the bare scope
  (`scope_hovered`, from the previous egui frame); else a 400 ms
  double-click restores, a press in the 26 px corner / 8 px edge zone starts
  `drag_resize_window`, anywhere else `drag_window`. Release clears
  `mini_drag_active`; a 180 ms settle (`:4323-4371`) re-squares and snaps to
  the work area, deferred while the menu is open or a drag is live.
- The menu: right-click on the scope (`:3330-3336`) stores a spawn point
  `window_origin + cursor`; after the frame, `open_menu_popup`
  (`:2138-2229`) creates a second OS window (560×840 transparent canvas, X11
  `PopupMenu` type, override-redirect, `AlwaysOnTop`, `with_position`) with
  its own egui context and wgpu surface; `render_menu_popup` (`:2244-2356`)
  paints `context_menu_items` (`chrome.rs:1755`) damage-paced from
  `about_to_wait`; popup events are routed at `:3731-3788`.
- `context_menu_items` takes a `compact` flag that every caller passes
  `false` (`shell.rs:2266` is the only call) [seen]: five `!compact`
  branches in `chrome.rs` are dead.

### Why the mini-press bug keeps coming back (#1, #5, #11, #19)

[seen in BUGLOG, reasoned as a class] One physical press has two owners
that run in sequence, and the first one decides blind:

1. winit's raw `MouseInput` arm runs **before** egui has laid out the frame
   that press lands in. Its gates (`menu_popup.is_some()`,
   `scope_hovered`) are facts about the *previous* frame.
2. The winit arm's action, a WM grab, **consumes the release** egui needs.
   So any wrong "this is mine" answer from step 1 kills an egui click
   outright: #1 (menu items in mini), #5 (focus never claimed), #19
   (postcard ✕, playlist pane).
3. The double-click gesture had owners on both sides (#11 mover 2).

Each fix added one more gate to the winit arm. The arm now carries four
(popup, focus, furniture, zone) and each new surface (kit editor, a future
overlay, an in-window menu) is a new question it must be taught. That is
why it returns.

**What would end it** [reasoned]: let egui see every press first and start
the WM grab only from egui's verdict.

- The scope's `Sense::click_and_drag()` response (`shell.rs:3320-3322`)
  already knows, with layer hit-testing, whether the press is on the bare
  scope. Start `drag_window()` / `drag_resize_window(zone)` on
  `scope_response.drag_started()`; restore on `double_clicked()`. A click
  that never moves is then a plain egui click everywhere; nothing eats a
  release. On Wayland the move request needs the latest button serial,
  which winit keeps, and the button is still held at drag start; on X11
  `_NET_WM_MOVERESIZE` needs the button held, also true. Verify both on the
  stage; this is the one assumption.
- Put the decision in a pure function, `route_press(mode, popup, hit,
  zone, since_last_click) -> PressOwner { Egui, WmMove, WmResize(dir),
  Restore, DismissMenu }`, table-tested like `keyboard.rs` already is. The
  winit arm then does only what the router returns.

### SHELL-DECOMPOSITION-PLAN.md: still the right plan?

The direction is right [reasoned]: pure reducers over explicit state, timers
inside states, effects executed after. Three things have moved under it:

- Its census is stale: it cites `shell.rs` at 4238 lines and line numbers
  that have all shifted; `Shell` now holds 96 fields (`shell.rs:424-628`,
  counted) [seen].
- It assumes X11. The Popup machine models an override-redirect OS window;
  the WindowMode machine treats position as something you can set and read.
  On Ben's desk neither is true (§4). The plan needs a capability input to
  its reducers, or the reducers will encode X11 behavior as law.
- It has no slot for a second kind of surface (the overlay, a layer-shell
  menu). Three surfaces is now the real shape.

It is also 8–10 days by its own estimate and has not started in two
releases. **Smallest first cut** [reasoned], one commit, behavior-preserving:

1. `MiniState` owning the 10 fields that are only about the mini
   (`is_mini`, `mini_settle`, `mini_resquare`, `mini_resize_axis`,
   `mini_pending`, `mini_drag_active`, `mini_entering`, `mini_last_click`,
   `forced_cursor`, `workarea_cache`; `shell.rs:483-564`) with
   `enter/leave/on_resized/on_moved/settle_due` methods; the settle timer
   lives inside it, so leaving mini drops it by construction (BUGLOG #11
   mover 3).
2. `MenuState` owning `menu_popup`, `menu_popup_spawn`,
   `context_menu_open`, `close_menu_request` with `open/close/request_close`
   and the wake effect on close.
3. A `Caps` value (from `window.xdg_toplevel().is_some()` at creation,
   already used at `shell.rs:2172`) passed into both.
4. An `OverlayState` slot, empty, so the overlay lane has a home.

Then the pointer router (item 4 above), then the Wayland fixes inside those
structs. That is Phase 0+1 of the plan reshaped around today's three
surfaces, and it leaves Phases 3–7 valid as later work.

## 4. Wayland honesty

Ben's desk runs native Wayland (BUGLOG #21; `phosphor-toggle` unsets
`DISPLAY`). Each row: the call, what winit 0.30.13's Wayland backend does
(source line), what it silently breaks.

| Call (site) | Wayland behavior [seen in winit source] | What breaks on his desk |
|---|---|---|
| `set_window_level(AlwaysOnTop)` (`shell.rs:1880`), `with_window_level` (`:2161`) | empty body (`wayland/window/mod.rs:430`) | **Pin above (P) and the menu's "Pin above"** change a setting and nothing else; the mini's "always-on-top square" tooltip (`chrome.rs:2061-2064`) is untrue. Looks like it works only because sway floats the window above tiled ones |
| `outer_position()` (`:1898,1909,1945,2042,4263`) | always `Err(NotSupported)` (`mod.rs:263`) | the mini's spot is never recorded on leave; snap never runs; **any geometry goal with a position can never settle** (below) |
| `set_outer_position` (`:1921,1976,2063,2080,4293`) | no-op (`mod.rs:273`) | mini returns to wherever sway puts it, not its spot; Align is dead |
| `with_position` (`:801` launch, `:2164` menu) | ignored at creation | the launch position and the **menu's position at the cursor** are both ignored; sway places them |
| `inner_position()` (`:3272`) | `Err` → `(0,0)` | the menu's "global" spawn point is window-relative; harmless only because it is ignored anyway |
| `with_x11_window_type(PopupMenu)`, `with_override_redirect` (`:2165-2166`) | X11-only attributes | the menu is an **ordinary xdg_toplevel** with app_id `phosphor` (`with_name`, `mod.rs:128-129`), so the sway rule floats it with a 2 px border around the full 560×840 canvas, and it takes focus |
| `xprop -root _NET_WORKAREA` (`:2003`) | not winit: no `DISPLAY`, the spawn fails; under XWayland sway publishes no work area | **Align (5 menu items)** and edge snap are dead; the failed lookup is not cached (`:2027-2031`), so every settle forks `xprop` again |
| `focus_window()` (`:1515,1641,1659,3961`) | empty body (`mod.rs:629`) | `ctl raise` answers `{"status":"ok"}` and does nothing; `ctl open` and MPRIS Raise don't raise; BUGLOG #5's "claim focus on every mini press" is a no-op (sway's click-to-focus covers it) |
| `set_minimized(false)` (`:1640,1658`) | logs a warning, returns (`mod.rs:436-441`) | same `raise` / `open` paths |
| `primary_monitor()` (`:2670`) | always `None` (`mod.rs:648`) | refresh probing relies on `current_monitor()`, which works once mapped; fine |
| `with_window_icon` (`:795`) | `set_window_icon` is empty (`mod.rs:433`) | icon comes only from the `.desktop` match on app_id; fine on his desk |
| `drag_window` / `drag_resize_window` (`:4002,4006`) | real (`mod.rs:381,580`) | work; the compositor keeps the release, so `mini_drag_active` is cleared by the settle belt (`:4338-4347`), as designed |
| `set_fullscreen(Borderless)` (`:1291`) | real (`mod.rs:486`) | works; the 140 ms staged fullscreen→mini (`:1252-1258`) is a Muffin timing guess, harmless here |
| `request_inner_size` (`:171`) | applies at once, returns `Some` (`mod.rs:313`) | handled since BUGLOG #29 |

**The never-settling goal** [seen in code, reasoned on the live desk]:
`about_to_wait` requires `position_ok` before a goal settles (`:4262-4270`),
and `position_ok` is `outer_position().is_ok_and(..)`, which is always false
on Wayland. A goal is created with a position at launch whenever
`window_x/window_y` are saved (`:817-829`) and on every mini entry whenever
`mini_x/mini_y` are saved (`:1927-1940`). Ben's settings carry both
(`window_x 1305, window_y 140, mini_x 1553, mini_y 108`, read-only `jq` on
his settings.json), left over from X11 sessions and never rewritten under
Wayland. So on every launch and every M, a goal runs to its 5 s deadline (or
1.2 s after a mismatched resize), re-issuing a no-op `set_outer_position`
and waking the loop every 120 ms. While it runs, a corner-skewed mini is not
re-squared (`:3873-3877`), the normal window's size is not persisted
(`:3886-3888`), and edge snap is skipped (`:4365`). Check on the stage:
`PHOSPHOR_GEOM_LOG=1`, enter mini with a settings file that has
`mini_x/mini_y`, and look for `goal ended: … pos_ok=false expired=true`.

**The fix shape** [reasoned]: a `Caps` record (§3). With
`can_position=false`: goals are size-only, positions are neither read nor
persisted (keep the X11 values in the file untouched for X11 sessions),
Align and snap are hidden, `ctl raise` returns an error envelope with a fix
(`swaymsg '[app_id="phosphor"] focus'`), and Pin and the mini's "always on
top" say plainly that on Wayland they need the overlay (or are hidden until
it exists).

## 5. Dependencies and platform

[seen, crates.io API 2026-12-07]

| Crate | Locked | Latest stable | Note |
|---|---|---|---|
| winit | 0.30.13 | 0.30.13 | current. 0.31 is in beta (beta.4, 2026-10-24); its Wayland backend adds a real **xdg_popup** with a `WindowPositioner` (`winit-wayland-0.31.0-beta.4/src/popup.rs`), the right primitive for the menu. No layer-shell; `set_window_level` is still empty there (`window/common.rs:182`) |
| egui / egui-winit / egui-wgpu | 0.33.3 (2025-12-11) | 0.38.0 (2026-12-01) | five minors behind. egui-winit 0.38 still needs winit ^0.30.13; egui-wgpu 0.38 needs **wgpu ^30** |
| wgpu | 27.0.1 | 31.0.1 | pinned to 27 on purpose: the egui-wgpu coupling (`Cargo.toml` comment; BUGLOG standing law "Version law"; `HANDOFF.md:597` "bump the quartet") |
| egui-phosphor | 0.11.0 | 0.15.0 | moves with egui |
| pipewire | 0.9.2 | 0.10.1 | minor break |
| symphonia | 0.5.5 | 0.6.1 | minor break |
| rubato | 0.16.2 | 5.1.0 | major rewrite upstream |
| rfd | 0.15.4 | 0.18.0 | |
| zbus | 5.16.0 | 6.6.0 | zbus 5's `zvariant`, `zvariant_derive`, `zbus_names` are flagged unmaintained |
| smithay-client-toolkit | 0.19.2 (winit), 0.20.0 (clipboard) | 0.21.1 | 0.19.2 has `shell/wlr_layer`: the overlay needs no new crate |

Nothing else is pinned for a stated reason: no `=` versions in any manifest
[seen]; only the wgpu/egui quartet carries a rationale.

**cargo audit** (468 crates) [seen]:

- Fixable inside semver with `cargo update`: `serde_json` 1.0.150 →
  ≥1.0.157 (RUSTSEC-2026-0650 stack overflow parsing untrusted `Value`;
  -0649 RawValue validation), `crossbeam-epoch` 0.9.18 → ≥0.9.20
  (-0204), `url` 2.5.8 → ≥2.5.9 (-0592), `webbrowser` 1.2.1 → ≥1.2.2
  (-0257, `BROWSER` argument injection, pulled in by egui-winit).
  [reasoned] serde_json matters most here: phosphor parses JSON from the
  control socket, `.phos` headers and `.phoskit` files, so a deeply nested
  kit someone hands Ben can crash the app.
- `quick-xml` 0.39.4 (-0194, -0195) is build-time only, via
  `wayland-scanner`; it needs a wayland-scanner release, not ours.
- Unsound: `event-listener` 5.4.1, `rustix` 1.1.4 (xattr path; reasoned unused
  here). Unmaintained: `paste`, `ttf-parser`, the zbus 5 trio. Yanked:
  `async-executor` 1.14.0, `clipboard-win` 5.4.1, `pin-project-lite`
  0.2.17 (lockfile refresh clears them).

**Toolchain** [seen]: `rust-toolchain.toml` pins 1.96.0 ("bump deliberately,
not accidentally"); current stable is 1.100.1. No `rust-version` (MSRV) is
declared in any manifest; edition 2024 implies ≥1.85. The pin is fine; the
missing MSRV and the `PATH` trap in §2 are the real gaps.

## 6. The 2.136 s resize stall (SERIOUS-TODOS)

**Not findable from this repo's code** [reasoned]. The delay is between the
app's `request_inner_size` and a *compositor* configure that arrives 2.136 s
later with a contradictory size (BUGLOG #29, DESKTOP-VALIDATION.md:47). The
app side does nothing for 2 s: `about_to_wait` wakes every 120 ms while a
goal is live (`shell.rs:4373-4376`) and re-requests the size
(`:4288-4291`). The receipts that held the geometry log
(`~/.jcode/scratch/phosphor-desktop-20260905/`) are gone [seen: path absent],
so the run cannot be re-read.

What the code does contribute, to test against:

- The 120 ms re-apply loop issues fresh `request_inner_size` commits while
  sway may still be mid-transaction for the previous one; each is a new
  client-side geometry. [reasoned] Whether sway answers a stale pending size
  late is the hypothesis to test.
- Leaving mini flips `set_decorations(true)` in the same tick as the resize
  (`:1961,1974`); on sway that is an xdg-decoration mode change plus the
  `border pixel 2` rule, a second configure source.
- In that native run the goal was size-only (fresh config, and Wayland
  never records a position), so §4's position bug is not this stall.

The cheapest real instrument needs no code change: run the stage with
`WAYLAND_DEBUG=1 PHOSPHOR_GEOM_LOG=1` and line up `xdg_toplevel.configure`,
`xdg_surface.ack_configure` and `wl_surface.commit` timestamps against the
geom log's `Resized`/`goal re-apply` lines. If the late configure follows a
commit by ~2 s, it is sway's transaction timing; if it follows nothing, it
is the compositor alone. Only then change the loop (for example, stop
re-requesting while a configure is unacked).

## 7. Other things a careful engineer would fix

- **Panics on the launch path** [seen]: `create_window(..).expect("window")`
  `shell.rs:809`, `create_surface(..).expect("surface")` `:833`,
  `request_adapter(..).expect("adapter")` `:839`, `request_device`
  `:850`, `GpuRenderer::new_for_surface(..).expect("scope renderer")`
  `:919`. A machine without a usable Vulkan/GL adapter gets a Rust panic,
  not an envelope, though a full CPU renderer exists.
- **Chrome damage lost on a surface error** [seen `:3058-3065`, reasoned
  effect]: `chrome_dirty` is cleared before `get_current_texture`; on
  `Err` it reconfigures and returns without restoring the flag, so a quiet
  scope can show stale chrome until the next event.
- **Popup teardown path** [seen `:2245,2297`]: `render_menu_popup` takes
  the popup out, and the `let Some(graphics) … else { return }` drops it
  without clearing `context_menu_open`. Unreachable today (graphics exists
  whenever a popup does); a trap for the split.
- **Duplicated logic** [seen]: the present-mode ladder and surface setup are
  written twice (`:856-862` and `:2189-2197`); `GeometryGoal { .. }` is
  spelled out three times with identical defaults (`:820,1927,1982`). Both
  belong in a constructor before the overlay adds a third surface.
- **Dead code** [seen]: `context_menu_items`' `compact` (always false);
  `archive/spike_shell.rs` is not compiled (fine, but the `archive/` dir
  sits at repo root beside live docs).
- **Settings migration** [seen `settings.rs:156`, `:543-546`]: saves are
  atomic (`fsio::write_atomic`) and unknown keys round-trip, which is good.
  There is no schema version and no notion of which backend wrote
  `window_x/mini_x`, which is exactly how X11 coordinates came to drive
  Wayland goals (§4). `XDG_CONFIG_HOME` is ignored (`default_path` is
  `$HOME/.config/...`); conformance and the CLI tests set it anyway, which
  isolates nothing. The catch-all save runs only on a clean
  quit (`:3826`, `:4092`, `:4236`; the comment at `:3824-3825` says most
  keys reach disk only there), so a crash loses those changes.
- **Version story** [seen]: `/usr/bin/phosphor` (sha256 `5d2472cb…`, dpkg
  4.7.4), the 2026-09-05 local build (`b01dd5c8…`, per
  DESKTOP-VALIDATION.md:90) and the published `v4.7.4` (`78fef80`) all print
  `phosphor 4.7.4 (v4)`. `origin/master` is `70a3109`, which already carries
  the 09-05 desktop work under the 4.7.4 number; HEAD is 9 past it and 19
  past the tag. Put `git describe` into `--version` and `probe` at build
  time, and give the stable checkpoint a real number (4.7.5) when it is
  published, so "which build is this" has an answer.
- **Release flow** [seen]: `packaging/build-deb.sh` builds from whatever
  tree it sits in, uncommitted edits included, and does not record the
  commit; no CI (`.github/` absent), so nothing ran clippy between
  2026-09-08 and today. One workflow with build/test/clippy/conformance is
  the highest-leverage fix in this section.
- **Packaging** [seen]: icon alpha, schema not shipped, Recommends/Requires
  split (§1, items 10 and 15).

---

*Nexus (Wren lane), 2026-12-07. Survey only: no source edits, no commits.
Scratch for every run above: `~/.hermes/cache/scratch/phos-tech/`
(`gates.summary`, `test.log`, `clippy*.log`, `audit.json`,
`conf-*.json`).*
