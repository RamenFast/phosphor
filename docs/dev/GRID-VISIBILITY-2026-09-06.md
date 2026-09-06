# Shared grid visibility correction

Date: 2026-09-06. Refs #10.

## Intended result

The grid must remain readable at low display brightness without brightening the backdrop or reducing beam distinction. Physical feedback rejected the prior minor 0.003 and axis 0.0063 coefficients. A measured clear display region peaked at only 24 of 255 in its strongest channel, against background 1 or 2.

## Bounded change

Set the shared minor coefficient to 0.035 and the additional axis coefficient to 0.08. Change the CPU compositor and GPU shader together. Keep colors, line geometry, antialiasing, tone conversion, beam energy, grid-off behavior and angle selection unchanged. Zero-angle regression now compares the same updated Cartesian law, not obsolete brightness.

## Required checks

- Run beam, CPU and GPU tests including actual offscreen parity and grid-off cases.
- Rebuild the consuming Android artifact and verify installed bytes and signer.
- Compare three fixed-brightness clear-region captures against the retained baseline. Require line-core contrast of at least 35 sRGB code values in the strongest channel.
- Do not claim user visual approval or lowest passing coefficients from one candidate.

## Observed verification

Renderer library suites passed 15 tests. The actual GPU integration suites passed 10 tests, including CPU/GPU angle/reset parity and viewport/crop behavior. Selected strict Clippy passed. The unrelated CPU timing benchmark was interrupted and is not counted as passed.

The consumer artifact was installed with matching bytes and signer. Three matched old/new captures used an idle Cartesian scene, fixed low display brightness and unchanged palette/gain. In a clear off-axis region, the strongest-channel minor core rose from 9 to 44 while background median stayed 1. Contrast therefore rose from 8 to 43, passing the 35-code target in every capture. A wider region containing an axis rose from 20 to 80 at its measured high percentile. The selected statistics were identical across all three captures.

These measurements establish a substantial contrast improvement, not the lowest viable pair or user visual approval. Only coefficients and matching test references changed. The active desktop application and services were not replaced or restarted.
