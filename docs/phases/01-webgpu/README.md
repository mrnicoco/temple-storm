# Phase 1 — WebGPU foundation (`v01-webgpu`)

Validated on 2026-11-24. Live at https://temple-storm.pages.dev/v01-webgpu/

## What was done

- **Renderer**: three.js r187 `WebGPURenderer`, WebGPU only (a clear message is shown when WebGPU is unavailable).
- **Shaders ported to TSL**: sky dome (MaterialX fractal noise clouds, lightning glow), rain (vertex-computed streaks), particles, and the final grade. No GLSL remains.
- **Post-processing**: node `RenderPipeline` (the r183+ name of `PostProcessing`): scene pass, bloom node, explicit `renderOutput` (ACES tone mapping), then a TSL grade (chromatic aberration, desaturation, cool shadows, contrast, flash lift, vignette, grain).
- **GPU particles** (`GPUParticles` class): per system four `vec4` storage buffers (position+age, velocity+life, color+alpha, size start/end). The CPU writes only new particles into a staging buffer; a compute pass copies them into a ring buffer and a second compute pass integrates every live particle. Sprites read the storage buffers directly. Gravel collides with a terrain height texture sampled in the compute shader.
- **Terrain collider**: Rapier heightfield instead of a trimesh. Orientation verified numerically: rows along Z, heights stored column by column (`hs[ix * N + iz]`). Rebuild cost 16.6 ms → 0.28 ms, so craters update the collider almost immediately.
- **Warm-up**: every render and compute pipeline is compiled during loading (`compileAsync` with a hidden rock and bolt, one dummy emission per particle system).
- **Tools for later phases**: stats panel (`P`), before/after density toggle (`C`), `?demo` shot, debug flags `?nosoft`, `?nobloom`, `?nopost`, and a development mode that fetches `../build/storm_ruins.glb` when no scene is embedded.

## Measurements

Apple M1 Pro, Chrome, 1452 × 772 CSS px at device pixel ratio 2 (renderer capped at 1.75), 120 Hz display. Demo shot: camera (16, 9, −16) looking at (−1, 4, −33), two boulder waves, 6 s window.

| | v00 | v01 |
|---|---|---|
| Idle | not measured reliably | 119 FPS |
| Impact, v00 particle density | 97.7 FPS, p95 9.1 ms, worst 625 ms | 97.5 FPS, p95 16.8 ms, worst 18 ms |
| Impact, dense | n/a | 89.9 FPS, p95 23.1 ms, worst 27 ms |
| Live particles during a wave | about 4k | 10k to 28k |

### Investigation log

| Step | Dense impact FPS | Finding |
|---|---|---|
| First WebGPU run | 14.7 (44k particles) | Sprites had no screen-size limit; v00's GL points were silently capped by the GPU. Dust and mist near the lens became full-screen quads. |
| Screen-size cap, near-lens fade, dense = many small particles | 65 | Overdraw fixed. |
| `?nosoft` | 80 | Depth-reading soft particles cost about 15 FPS. |
| `?nopost` | 70 | Post-processing is not the bottleneck (within noise). |
| Dust faded by height above terrain instead of depth, soft particles kept for mist only | 90 | Final. |

## Decisions

| Decision | Reason |
|---|---|
| three.js r187 pinned | Latest release older than two weeks. |
| WebGPU only | Agreed before the phase. |
| "Dense" = 10× small particles, 3× dust clouds | Ten times the large dust sprites is fill-rate bound; small grit, sparks and splashes carry the density at little cost. |
| Dust softened by terrain height, not scene depth | Same visual result where dust meets the ground, at per-particle instead of per-pixel cost. |
| `PCFShadowMap` | `PCFSoftShadowMap` no longer exists in the WebGPU renderer. |

## Final parameters

| System | Buffer | Dense multiplier | Notes |
|---|---|---|---|
| Dust | 40,000 | ×3, size ×0.7, alpha ×0.5 | Ground fade 0.35 × size; screen cap 0.3 × distance |
| Gravel | 24,000 | ×10 | Color darkened to 0.08 / 0.075 / 0.07; collides with the height texture |
| Splashes (rain, strike sparks) | 16,000 | rain ×6, sparks ×10 | Additive |
| Fire | 4,000 | 10 per frame (4 at v00 density) | Additive |
| Embers | 4,000 | ×4 | Additive |
| Mist | 256 | — | Soft particles (depth), screen cap 0.6 × distance |

## Known limitations

- The hero shot of the flythrough (around 20 s) has an object blocking part of the frame (also present in v00).
- During dense impacts the 95th-percentile frame is 23 ms (CPU-side crater normal recomputation and staging uploads). Acceptable now; revisit if later phases add CPU load.
- Headless testing on software WebGPU works for errors but captures a black canvas; visual checks need a real GPU.
- Only verified in Chrome on macOS.

## Screenshots

- Baseline: `baseline/v00-demo-before-impact.jpg`, `baseline/v00-demo-after-impact.jpg`
- After: `after/v01-demo-impact-dense-1.jpg`, `after/v01-demo-impact-dense-2.jpg`
