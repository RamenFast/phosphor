# Remaining desktop verification

These are limits from the 2026-09-05 desktop refinement, not claims of completed acceptance.
The [validation report](dev/DESKTOP-VALIDATION.md) records completed checks.

- **Native 3D arrow ownership:** unit tests cover key routing. Add an actual focused-slider versus bare-scope camera comparison in Helix.
- **Sustained compositor stalls:** one native run delayed resize handling by 2.136 seconds. Recovery now has a bounded correction window. Instrument surface acquisition, configuration, and presentation to locate that delay. Do not infer its cause from elapsed time alone.
- **Hardware performance:** compare idle CPU/GPU usage and frame pacing on the real desktop before claiming a throughput or power improvement. Software compositor timing is not that benchmark.
- **External transport and short windows:** local transport passed 480-pixel width checks at 640-pixel height. External MPRIS layout and very short normal windows have not received equivalent gesture coverage.
