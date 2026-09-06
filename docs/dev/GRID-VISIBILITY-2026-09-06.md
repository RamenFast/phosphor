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

Verification and physical measurements are pending. No active desktop application or service changes are authorized by this correction.
