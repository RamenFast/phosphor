# Remaining desktop verification

These are limits from the 2026-09-05 desktop refinement, not claims of completed acceptance.
The [validation report](dev/DESKTOP-VALIDATION.md) records completed checks.

- **Sustained compositor stalls:** one native run delayed resize handling by 2.136 seconds. Recovery now has a bounded correction window. Instrument surface acquisition, configuration, and presentation to locate that delay. Do not infer its cause from elapsed time alone.
- **Physical-display performance:** short per-process CPU and hardware GPU samples show comparable baseline and first-milestone cost. Measure sustained physical-display pacing and power before claiming a throughput or power improvement.
- **External transport:** bounded metadata passes actual egui geometry tests at 320/480/640/980 pixels. A live external-player command and metadata update need a native gesture receipt. Local transport now also passes real wheel and seek gestures at 480x240.
