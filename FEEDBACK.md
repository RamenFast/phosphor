# FEEDBACK.md — Phosphor session feedback ledger

<!-- DO NOT DELETE. Ben's permission is required to delete this file. -->
<!-- Scope: THIS repo only (Rust CRT oscilloscope (station node): probe/ctl/tap CLI, themes, packaging). Other projects carry their own
     FEEDBACK.md. -->

Every atomic claim, ask, correction, bugfix, feature request, and UI change Ben
gives in a session gets one line here, appended by the working agent as SOP.

Rules:
- One line per atomic item: `- YYYY-MM-DD [kind] description` where kind is one
  of `ask` · `correction` · `bugfix` · `feature` · `ui` · `claim`.
- On a duplicate/repeat: do NOT add a new line. Keep the existing line, tighten
  its wording if needed, and prefix a counter: `- 2x YYYY-MM-DD ...` (bump the
  counter, update the date to the latest occurrence). Repeats matter — they
  show what keeps breaking.
- Newest entries at the bottom of the ledger.
- No autonomous action is to be taken from this document. Ben mines it and
  updates AGENTS.md himself.

## Ledger

- 2026-07-18 [feature] Add a `phosphor ctl gain` verb so the Android relay companion can control desktop scope gain.
- 2026-07-18 [ask] Support `phosphor ctl gain 1.5`, clamping numeric gain to 0.1..6.0.
- 2026-07-18 [ask] Support `phosphor ctl gain auto` to enable auto-gain.
- 2026-07-18 [ask] Put both gain forms in `CtlRequest::EXAMPLES` so BUGLOG #16's real-socket round-trip test covers them.
- 2026-07-18 [correction] Keep ctl error `fix` strings executable positional syntax, never unsupported flag syntax.
- 2026-07-18 [ask] Numeric ctl gain must mirror GUI leave-auto semantics: store the clamped gain, disable auto-gain, and snap effective/computer gain immediately.
- 2026-07-18 [ask] Auto ctl gain must mirror GUI enter-auto semantics: enable auto-gain and reset the tracked auto-gain peak.
- 2026-07-18 [correction] Publish ctl gain through the existing `computer.gain` and `effective_gain` flow required by BUGLOG #13; do not add a channel.
- 2026-07-18 [ask] Persist ctl gain changes through `UiAction::SaveSettings` and its atomic-save path.
- 2026-07-18 [bugfix] A ctl gain change must trigger Theme's restyle repaint mechanism so an idle or paused scope redraws under BUGLOG #14.
- 2026-07-18 [ask] Bump the workspace version from 4.7.0 to 4.7.1.
- 2026-07-18 [ask] Gate the gain verb with workspace clippy at `-D warnings`, the full workspace test suite, and the specific ctl real-socket round-trip test.
- 2026-07-18 [correction] Do not touch the running scope's real ctl socket; use only an isolated instance or the test harness.
- 2026-07-18 [correction] Leave the implementation uncommitted and unpushed for orchestrator review.
- 2026-07-18 [ask] Write the gain-verb implementation report, including line refs and verbatim gate outputs, to the requested scratchpad path.
- 2026-07-22 [ask] Perform a final cleanup pass in the Phosphor repository after Nexus Mobile, preserving existing work and validating before commit and push.
- 2026-07-27 [bugfix] Phosphor's window "disappears for seemingly no reason" mid-session (Ben, via Greenhouse). Root cause: the Wayland surface offers Rgba16Unorm first on RADV, and the non-sRGB surface-format preference selected it; egui then built its pipeline against a 16-bit-norm target requiring TEXTURE_FORMAT_16BIT_NORM, a device feature never requested, so create_render_pipeline panicked. Fixed by only selecting surface formats whose required_features the device actually has.
- 2026-09-05 [ask] Add shared audio preflight validation so invalid mobile folder entries fail before replacing the audible source. Preserve desktop behavior and version.
- 2026-09-05 [ask] Verify existing shared playback events for the mobile metadata repair: path-bearing TrackStarted follows ready metadata, failed open never reports a start, and explicit stop never reports natural end. Keep shared runtime behavior and desktop version unchanged.
- 2026-09-05 [ask] Inspect this directory as the Phosphor desktop application.
- 2026-09-05 [claim] Another Jcode session is working on the mobile application. Preserve that session's work.
- 2026-09-05 [ask] Autonomously improve the desktop application.
- 2026-09-05 [ask] Test the desktop application and find and fix edge-case bugs.
- 3x 2026-12-07 [ui] Refine the desktop application's design. Ben repeated that the UI needs design touch-ups (12-07: "looking like it's a bit out of date, really basically everything could use a design/technical pass").
- 2026-09-05 [ask] Improve desktop application performance.
- 2026-09-05 [ask] Integrate Phosphor into Ben's desktop environment.
- 2026-09-05 [ask] Use deeper control and inspection of the desktop UI during this improvement work.
- 2026-09-05 [ask] Improve or create a computer-use skill for that deeper UI control.
- 2x 2026-09-05 [ask] Spend time investigating available UI-control mechanisms and continue autonomously. Ben confirmed proceeding after the pause.
- 2026-09-05 [ask] Compress this project's agent context without information loss. Exclude Nexus's home and exclusive files.
- 2026-09-05 [ask] Save this standing rule: agents may always launch and use Ben's Spotify through Thorium or the desktop app without separate launch/use approval.
- 2026-09-05 [claim] Ben approves the completed desktop improvement work.
- 2026-09-05 [ask] Merge all completed work into the repository's main branch.

- 2026-09-05 [ask] Push the merged master branch to GitHub. Ben explicitly approves publication.
- 2026-09-05 [ask] Reclaim main-drive space from old expendable files, with permission to inspect outside this repository.
- 2026-09-06 [ask] Support centered Xy45 grid rotation in the shared CPU/GPU renderers for the mobile consumer, preserving zero-angle desktop output and uniform layout. Keep brightness coefficients unchanged until the required physical visibility experiment. Source and offscreen checks are recorded in [the grid receipt](docs/dev/GRID-ANGLE-2026-09-06.md), not as physical display acceptance.
- 2026-09-06 [correction] The existing grid remains too faint in physical use. Raise only shared minor and axis coefficients, preserve CPU/GPU parity and beam output, and require measured low-brightness display evidence before claiming visibility acceptance.
- 2026-09-08 [ask] Support the approved mobile R13 HOLD/BLACK and inspection workflow through additive shared GPU retention APIs. Preserve the actual submitted beam image across resize and app/HUD/PiP transfer, keep alpha/format provenance truthful, bound resources, and preserve desktop behavior and version. Mobile source, private host gates, and separate device acceptance own the proof. Do not record or export images/audio.
- 2026-12-07 [ask] Give the desktop app a full design and technical pass in the background, with full liberties ("take full liberties in making it how you want").
- 2026-12-07 [bugfix] The pin button does not work: the miniplayer does not stay above other windows.
- 2026-12-07 [feature] The miniplayer should be usable over Arc Raiders (a fullscreen game).
- 2026-12-07 [bugfix] Right-click is especially wonky in the miniplayer.
- 2026-12-07 [ask] Note the current release as a "stable" checkpoint before the pass.
- 2026-12-07 [ask] Do the pass on Mythos high, with Opus 5.5 help where possible.
- 2026-12-07 [ask] After seeing the float on the stage ("it's beautiful"): "165fps would be ideal". The float should pace at his monitor's 165 Hz.
- 2026-12-08 [ui] (14:41, on 4.12.x) "I would like the play/pause/prev/next and album art to stay in the top left". The transport and cover go back to the top-left.
- 2026-12-08 [ui] "The controls don't have to have that much dead space to the right of them, they can hang down and then leave the rest of the scope open" (sketch: ~/Pictures/Snips/2026-12-08-empty2zright.png, an arrow from the bottom rail to a small box hanging under the strip's left end, "Empty 2 right").
- 2026-12-08 [regression] "right click autogain on/off was a pretty useful feature". The menu card dropped the auto-gain toggle the old right-click had.
- 2x 2026-12-08 [ask] "I still don't see title bar controls". First asked 12:59 as "when floating could we have our window boarders?" (picture: another window's ^ and X above Phosphor's bare 2 px frame); read then as the placing frame, which was a different ask of his.
- 2026-12-08 [ui] "fps and more detailed stats, they should be in the same corner not swap corners upon toggle, let's go with top middle for the stats/fps values".
- 2026-12-08 [question] "I set max fps to 480 and it seems fixed and 165, is this a technical limitation?"
- 2026-12-08 [bugfix] Glass does not work in fullscreen ("glass wasn't working in fullscreen, seems to work otherwise").
- 2026-12-08 [ui] (15:14, on 4.13.0) "I actually agree with your origional style choice of having the playback on the bottom now, this just isn't looking quite right... seems like a block that's out of place in the top left... I'll leave the design of that totally up to you. other stuff working well though". The transport goes back to the bottom rail; the rest of 4.13.0 stays.
- 2026-12-26 [ask] README facelift: "it looks like my github, especially the phosphor and phosphor mobile-dev and phosphos-web repos could use a facelift/updated screenshots."
