# Phase 12 — Native Metal port (`v12-native-metal`)

In progress. See `docs/PLAN.md`, Phase 12, and `baseline/`.

## 12.1 Toolchain and skeleton

**Toolchain.** Xcode 27.2 (27B52) with the Metal toolchain 27.2 (downloadable component); Rust 1.100.0 stable (rustup, `~/.cargo`). Crates: `winit` 0.30.13, `objc2` 0.6.5, `objc2-metal` / `objc2-quartz-core` / `objc2-app-kit` / `objc2-foundation` / `objc2-core-foundation` 0.3.2, `raw-window-handle` 0.6.2.

**Investigation log.**
- `xcodebuild` and Xcode.app failed to load (`Symbol not found: _XPCTypeBool` in `CoreDevice`): the system packages were still those of Xcode 16.1 (Nov 2024). Fixed by installing the four packages from `Xcode.app/Contents/Resources/Packages` with `installer` (XcodeSystemResources now 27.2).
- The first native run never drew: winit did not deliver a first `RedrawRequested`. Fixed by requesting a redraw in `resumed` and in `about_to_wait`.

**Skeleton.** `native/` opens a 1280×720 window backed by a `CAMetalLayer` (BGRA8, framebuffer-only), clears it every frame, and shows FPS, CPU frame time and GPU time (command buffer `GPUStartTime`/`GPUEndTime`) in the title. `Esc` quits. `TEMPLE_EXIT_AFTER=N` quits after N s and prints a JSON summary.

**Device report (M1 Pro).** Apple7 yes, Apple8/Apple9 no, Metal3 yes, ray tracing supported (no dedicated unit), argument buffers tier 2, 1024 threads per threadgroup.

**Measurement.** Empty frame: 121.9 FPS (display at 120 Hz, vsync), GPU 0.044 ms.

## 12.2 Scene and baked lighting

**Scene file.** The native viewer reads plain glTF: `scene/undraco.py` decodes the Draco GLBs in a background Blender and re-exports them uncompressed (`storm_ruins_raw.glb` 49 MB, `boulders_frac_raw.glb` 3.3 MB, in the version folder). Checked against the originals: same 508 and 191 nodes, same transforms and attributes; 9 meshes gain 2 to 3 split vertices and bounds differ by at most 1 mm (fragments gain up to 25 vertices, seams split at re-export).

**Loading.** `native/src/scene.rs`: one vertex buffer (position, normal, colour, lightmap UV, 48 bytes) and one index buffer; meshes classified by name with the web viewer's rules. 500 meshes, 928,407 vertices, 1,609,500 triangles (481 temple, 12 loose, 1 terrain, 6 brazier parts; the boulder library is kept for 12.4). Load time about 0.27 s.

**Rendering.** `native/shaders/scene.metal`, compiled ahead of time by `build.rs` (`xcrun metal -O3`, Metal 3.1) into a `.metallib`: no shader compilation at run time. Scene pass into an RGBA16Float target with reverse-Z depth (memoryless), then three.js ACES filmic tone mapping (exposure 1.3) into the sRGB drawable.
- Temple: granite triplanar (0.45 m tile, same tint and contrast as v11) × the four temple lightmaps, log-decoded with `lightmaps.json`, at the v11 night values (moon 0.08/1.1, sky 0.3/0.8, braziers 1, cool gain 1, warm gain 4), plus the hemisphere light.
- Terrain: baked base colour × AO from the vertex colours × the two terrain lightmaps (sampled flipped, as in three.js).
- Loose stones and braziers: half the terrain light below them; exponential fog (density 0.017) towards the v11 fog colour.

**Not yet.** Ground, stone and bronze materials (12.3); real-time brazier lights and shadows, moon, rain, fog volume, sky, hills (12.5); bloom. The native image is therefore darker on the ground around the braziers, which v11 lights in real time.

**Comparison.** Same framing as v11 on the wide shot (same camera, fov 38°): see `after/12.2_wide_native.png`.

**Measurements** (2560×1440, display 120 Hz, nothing else on the GPU). Each shot at the 120 Hz cap.

| Shot | FPS | GPU ms |
|---|---|---|
| Rain | 122.8 | 5.07 |
| Brazier | 122.1 | 5.05 |
| Wide | 122.8 | 5.45 |
| Stone | 121.1 | 4.88 |
| Low | 121.9 | 4.55 |
| Field | 121.8 | 4.04 |
| Plaza | 123.1 | 3.21 |
| Wave | 121.9 | 3.13 |

With the v11 page running in Chrome at the same time, the native app drops to 101-109 FPS: measurements must be taken with Chrome idle.

**Keys and options.** `1`-`8` measurement shots; `TEMPLE_SHOT`, `TEMPLE_CAPTURE=file.png` (saves the frame at 2 s and quits), `TEMPLE_EXIT_AFTER`, `TEMPLE_ASSETS`.
