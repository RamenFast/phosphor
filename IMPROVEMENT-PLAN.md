# Phosphor — Improvement Plan

*Compiled 2026-08-03 at `78fef80` (v4.7.4) from two independent high-reasoning
reviews: Fable 5 and Opus 5, both read-only, both running the real binary in
private `XDG_RUNTIME_DIR` sandboxes. Merged by the coordinating agent; cited
files/lines spot-checked. Nothing here is implemented yet.*

**The shared through-line, found independently by both models:** the 4.7.4
round taught `schema` about `bench`/`render`, but `scripts/conformance.sh`
never provokes those verbs. The schema grew; the gate did not. Item 3 is the
structural fix. Items unique to one model marked `[F5]` / `[O5]`.

---

## P1 — contract contradictions (all verified live)

### 1. `bench`/`render` exit codes contradict the schema 4.7.4 just published *(both)*
- `phosphor render` (bad args) exits **2**; schema says 3
  (`crates/phosphor-app/src/render.rs:356-363` vs `agent.rs:842-843`).
- `phosphor bench --seconds zzz` exits **2**; schema says 3
  (`bench.rs:245-272` vs `agent.rs:829-830`).
- `[O5]` `render.rs:364-367` returns **4** for a missing input file, which is
  an argument problem (3).
- **Fix:** usage arms → 3; missing-input → 3; keep 4 for decode/encode failure.
- **Verify:** `phosphor render; echo $?` → 3; same for bench; gated by item 3.

### 2. `bench` exits **1** on a gate miss — outside the 0/2/3/4 contract *(both)*
`bench.rs:399` `if all_pass { 0 } else { 1 }`, while the schema's own note
says "exit 0 means the bench ran, NOT that the gates passed — read
`all_gates_pass`". `docs/phosphor.1.scd:52` documents the violation as
intended. One story must win.
- **Fix (recommended by both):** honor the schema — exit 0 when the bench ran,
  verdict lives in `all_gates_pass`; fix the manpage line. If Ben wants a CI
  gate-fail exit, make it 4 and declare it in schema + manpage.
- **Verify:** deliberately failing gate run exits within 0/2/3/4.

### 3. Make conformance derive its assertions from `schema` *(both — the structural fix)*
C5's exit table covers only schema/probe/ctl/kit/tap
(`scripts/conformance.sh:147-156`); C10's hostile list omits bench/render
(`:243-247`); C8 checks that `outputs` has keys, never that declared exits are
true (`:220-223`). The two verbs 4.7.4 added are the two verbs the harness
does not execute.
- **Fix:** add a generic C5c loop that reads `schema.verbs[*].exit` and
  provokes each declared exit, so future verbs are covered on arrival; add
  bench/render to C10's hostile array.
- **Verify:** harness goes red before items 1-2 land, green after —
  red-then-green proves teeth.

### 4. `ctl gain` (Ben's 2026-07-18 ask) is invisible in every human surface *(both)*
In schema (`agent.rs:776-777`) and the wire (`protocol.rs:216-240,321-344`),
but absent from `CTL_USAGE` (`agent.rs:372-379`), the manpage verb list
(`docs/phosphor.1.scd:61-71`), and `docs/AGENTS.md` / `docs/MANUAL.md`
(grep → 0). Ben's own ask is the least discoverable verb in the tool.
- **Fix:** one line each in CTL_USAGE, phosphor.1.scd, docs/AGENTS.md.
- **Verify:** `[O5]` add a conformance check that every key in
  `schema.verbs.ctl.verbs` appears in bare `phosphor ctl` usage — kills the
  class, not the instance.

### 5. Conformance isolation is incomplete `[O5]`
`conformance.sh:43-46` sets only `XDG_RUNTIME_DIR`, but `socket_dirs()`
unconditionally appends `/tmp/phosphor-$UID` (`agent.rs:107-114`) and
`socket_override()` honors ambient `PHOSPHOR_CTL_SOCKET` (`agent.rs:118-125`).
If Ben's scope ever fell back to `/tmp`, the harness would drive his live
window — the exact hazard FEEDBACK.md 2026-07-18 records.
- **Fix:** `unset PHOSPHOR_CTL_SOCKET` in the harness; consider a
  `PHOSPHOR_SOCKET_DIR` override so isolation is one lever.
- **Verify:** run harness with `PHOSPHOR_CTL_SOCKET` pointing at a real socket
  path; every check must still report "not running".

## P2

### 6. The `.deb` ships its filesystem root as `drwx------` — house-wide bug `[O5]`
`dpkg-deb -c` shows `./` as 0700 because `packaging/build-deb.sh:29` uses
`mktemp -d` (0700) as the staging root. Latent on Ben's machine, real in
container builds / `dpkg-deb -x` staging. **sysmon and cartograph have the
same idiom** — fix belongs in all three.
- **Fix:** `chmod 755 "$staging_directory"` after the mktemp line.
- **Verify:** `dpkg-deb -c packaging/dist/*.deb | head -1` → `drwxr-xr-x`.

### 7. `probe`/`tap` silently swallow unknown flags `[O5]`, and conformance tests a phantom `tap --frames` *(both)*
`phosphor probe --nonsuchflag` → exit 0 ok-envelope (`agent.rs:249-268`
ignores unknowns; `run_tap` likewise `:527-540`), while `main.rs:181-185` got
the strict door in 4.7.4. Separately, `conformance.sh:155,246` test
`tap --frames`, a flag no code parses (`grep -rn '\-\-frames' crates/` → 0) —
the checks pass only because the isolated GUI is down.
- **Fix:** reject unknown flags with exit 3 + usage envelope; then either
  implement `tap --frames N` (bounded capture, genuinely useful for agents —
  both models independently endorsed it) or drop it from the harness.
- **Verify:** `phosphor probe --nonsuchflag; echo $?` → 3 with a `fix`.

### 8. Envelope machinery duplicated between `agent.rs` and `kit.rs` *(both)*
`kit.rs:25-67` re-implements `now()/wants_json()/base_envelope()/emit_json()`
from `agent.rs:26-95`. `[O5]` sharper point: kit.rs has no `error_envelope`,
so the "an error without a fix is a bug — the type forbids it" guarantee does
not exist on the kit path; C4 passes by inspection, not construction.
- **Fix:** extract an `envelope` module with the five helpers + fix-required
  `error_envelope`; use from agent.rs, kit.rs, and (item 9) bench/render.
- **Verify:** `grep -c "fn base_envelope" crates/phosphor-app/src` → 1.

### 9. `bench`/`render` emit bare JSON, no envelope, errors without `fix` *(both)*
`bench.rs:384-395`, `render.rs:495-506`; every error path is a bare
`eprintln!`. Schema publishes the payload shapes honestly, so this is
declared-but-nonconformant. Two lawful resolutions:
- **Fix (preferred, [O5]):** wrap both in the shared envelope from item 8 and
  route errors through `error_envelope`; update `schema.outputs.*` to match.
- **Fix (cheaper, [F5]):** add an explicit `"note": "bare report shape,
  declared exception"` to their schema entries, like `feed` has
  (`agent.rs:823-826`).
- **Verify:** extend C1/C4 loops to bench/render.

### 10. Shipped 256px icon lost its alpha channel `[O5]`
`packaging/phosphor4-scope-256.png` is colortype 2 (RGB), while the embedded
`assets/icon-64.png` is RGBA. The SVG is transparent; flattening happened at
render time. Violates the phosphor-icon skill's compose-on-transparency law;
hard black box on light docks.
- **Fix:** re-render with `rsvg-convert -w 256 -h 256`, re-run the skill's
  guard-band checks. Bonus: a `packaging/build-icons.sh` so the SVG→256→64
  chain stops being manual-only.
- **Verify:** PNG IHDR parse shows colortype 6.

### 11. Doc drift trio *(both)*
- `HANDOFF.md:3` still headlines v4.7.3; `grep -c '4\.7\.4' HANDOFF.md` → 0
  while the tag exists and README claims it thrice.
- `[O5]` palette count: `theme.rs:56` has 12; `README.md:44` says 11,
  `HANDOFF.md:524` says "Eleven".
- `[O5]` `scripts/conformance.sh` — the release gate — is unnamed in HANDOFF,
  README, and docs/AGENTS.md.
- `[F5]` schema says bench `--seconds` default 5 (`agent.rs:827`); code
  defaults 4 (`bench.rs:246`).
- **Fix:** 4.7.4 section atop HANDOFF; counts → 12; one docs/AGENTS.md line
  naming conformance.sh as the gate; schema default → 4.
- **Verify:** the greps above invert.

## P3

### 12. `now()` shells out to `date -Is`; fallback emits bare epoch `[F5]`
`agent.rs:33-50` (and the kit.rs copy). On a date-less system the ts violates
R1 and C2 would fail. Fold into item 8: format RFC3339 in pure Rust.

### 13. SUN_LEN documented but never diagnosed at bind failure `[F5]`
`docs/AGENTS.md:131` and `BUGLOG.md:722` carry the ~108-byte lesson, but
`control.rs` spawn (379-425) prints the raw OS error. Add the SUN_LEN
diagnosis + "use a shorter XDG_RUNTIME_DIR" when the path exceeds ~100 bytes.

### 14. Lock-poisoning hardening in phosphor-audio *(both)*
100+ `.lock().unwrap()` in `phosphor-audio/src/engine.rs` (realtime spine) and
~45 each in `engine.rs`/`control.rs`; `[O5]` notes `control.rs:485` runs on a
connection thread, so one panic turns every future `probe` into a thread
panic. Cheap: `lock().unwrap_or_else(|e| e.into_inner())` where poison
recovery is safe. No rewrite.

### 15. Packaging odds and ends *(merged)*
- deb Recommends ffmpeg vs rpm hard-Requires — pick one policy
  (`packaging/build-deb.sh:73` vs Cargo.toml generate-rpm metadata) `[F5]`.
- No postinst `gtk-update-icon-cache` trigger — the exact stale-cache gotcha
  the icon skill documents `[F5]`.
- `docs/phoskit.schema.json` referenced by `schema.verbs.kit.schema` but not
  shipped in deb/rpm — dead pointer for installed agents `[O5]`.
- No CI (`.github` absent; HANDOFF `:557` queues it). conformance.sh +
  cargo test + clippy are already the manual gate; one workflow makes it
  unskippable. Highest-leverage P3 `[O5]`.

### 16. Standing debt, re-surfaced not re-litigated *(both)*
- `shell.rs` is 4488 lines; decomposition plan
  (`docs/dev/SHELL-DECOMPOSITION-PLAN.md`) unstarted for two releases; the
  mini-press bug class has recurred 4× (BUGLOG #1, #5, #11, #19).
- `agent.rs:846` — `"schema": {}` is the only verb entry with no
  self-description `[F5]`.
- `docs/dev/BENCH.md:1` still opens with the historical python baseline
  instruction (HANDOFF flags it at `:559-561`) `[O5]`.
- FEEDBACK.md: 15 of 16 entries from one day, no repeat counters, and the
  4.7.3/4.7.4 sessions left no lines. Observation for Ben only — the file's
  own rules forbid autonomous action `[O5]`.
- Applet `VALID_MODES` (`crates/phosphor-app/src/feed.rs:30`) omits
  `xyz_takens`/`helix` from `Mode::ALL` — probably deliberate, one comment
  line would make it look intentional `[O5]`.

---

## Verified healthy (both reviewers)
The typed `CtlRequest` shared by both socket halves (`protocol.rs`) with
`every_verb_round_trips_over_a_real_socket` (`control.rs:790`) and
`every_wire_fix_is_an_executable_cli_command` (`protocol.rs:457` — "best test
in the repo"). Escape cascade encoded and unit-tested (`keyboard.rs:117-136`,
`:296-304`). XDG/PIPEWIRE gotchas accurately documented and honored by
`tests/receipts/*.sh`. C5b mutation-proven. All three kits validate. Workspace
dependency table disciplined. rpm pipewire auto-detect correct.

## Suggested order
1+2+3 in one commit (code fix + conformance clause together, the C5b
pattern) → 4 (+ its class-killing check) → 5 → 8+9+12 (one envelope module) →
7 → 6 (and report to sysmon/cartograph) → 10, 11 → P3s as touched.
