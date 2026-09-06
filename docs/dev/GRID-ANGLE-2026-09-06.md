# Shared grid-angle contract and verification

Date: 2026-09-06. Refs #10.

## Intended experience and contract

The grid should follow the goniometer orientation without rotating the beam texture or changing its intensity. The mobile consumer selects pi/4 for actual Xy45 and zero for other known modes. This shared change supplies the renderer mechanism, not a new desktop mode driver.

- Both renderer constructors initialize `grid_angle: f32` to zero radians.
- CPU preparation computes sine/cosine once. The zero-angle branch retains the original centered-grid arithmetic.
- GPU upload uses spare float 25, byte 100, in the existing 112-byte uniform. Encoding and origin offsets stay unchanged.
- Only centered grid coordinates rotate. Trace texture, dither addresses, viewport origin and crop retain their owners.
- Minor `0.003` and axis `0.0063` coefficients remain unchanged. No third brightness term was added.
- Desktop version and default zero-angle behavior remain unchanged.

## Observed host checks

The frozen renderer gate ran these commands serially with locked offline resolution. GUI display variables were unset and no visible window was created.

```sh
cargo test -p phosphor-beam -p phosphor-render-cpu -p phosphor-render-gpu --locked --offline -- --test-threads=1 --nocapture
cargo check --workspace --all-targets --locked --offline
cargo clippy -p phosphor-beam -p phosphor-render-cpu -p phosphor-render-gpu --all-targets --locked --offline -- -D warnings
```

The test command passed 26 tests with no GPU adapter skip. The consumer check and selected Clippy gate passed. The seven added grid cases cover:

| Requirement | Production-linked check |
|---|---|
| Original zero-angle output | `grid_angle_zero_preserves_cartesian_composite_bits` |
| Centered axes and retained levels | `grid_angle_rotates_centered_axes_and_preserves_levels` |
| CPU angle/reset without time advance | `grid_angle_composite_rotates_and_restores_without_advancing` |
| Shader field layout | `grid_angle_shader_uniform_layout` |
| Actual uniform packing | `grid_angle_uniform_upload_uses_spare_float` |
| CPU/GPU parity and exact zero reset | `grid_angle_offscreen_cpu_gpu_parity_and_reset` |
| Actual compositor viewport origin/crop | `grid_angle_live_viewport_preserves_origin_and_crop` |

Parity covered landscape and portrait textures, supersampling, nonzero angles, zero reset, disabled grid and black grid. GPU readback exercised the actual compositor against offscreen textures. It did not exercise an Android surface or physical display.

The retained render log SHA256 is `675d1489b1dee25c44e0427f21e8cb171be4aa12b8c5004067fd181815ef769e`. The log contains a RADV conformance warning. Its CPU timing stress test passed but reported 8153.88 ms/frame under two Rayon threads. That timing is not a performance acceptance claim.

Separate read-only source and source-first intent reviews found no concrete blocker in the scoped mechanism. The intent map was frozen before tests and retained results were released to that reviewer.

## Open acceptance and recovery

Physical grid visibility still requires a fixed-brightness baseline, three captures per candidate pair, declared sampling regions and noise limits, and user confirmation. These host checks do not choose a lowest visible coefficient pair.

Actual mode transitions on a device remain unverified. This commit is not a release, desktop installation, or shipped gesture fix. The full workspace runtime suite remains a later gate. No BUGLOG entry claims a physical interaction passed.

The implementation starts from `70a31090299cdad928efcd12fca2f08deb69adc4`, preserving the separately merged desktop work. Reverting this scoped commit restores the shared zero-angle-only implementation. No public history was rewritten or published by this step.
