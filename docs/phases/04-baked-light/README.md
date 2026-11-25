# Phase 4 — Baked lighting (`v04-baked-light`)

Validated on 2026-11-25. Live at https://temple-storm.pages.dev/v04-baked-light/

## What was done

- **Static temple**: drums, capitals, beams, plinths, cella and hill walls are fixed bodies, merged per 5 m cell. Fallen drums, loose stones, boulders and fragments stay dynamic. Lightning on the temple is visual only (damage comes back in Phase 9).
- **Lightmap UVs** (`scene/lightmap_uv.py`): 478 static pieces unwrapped together and packed into one 2048 atlas (45% fill, about 3.2 cm per texel). The terrain's lightmap is mapped from world position, like its masks.
- **Light rig** (`scene/light_rig.py`) matching the viewer, **calibrated against three.js** with a test bake: point light 2.2268 measured for 2.2282 expected, sun 0.3501 for 0.3501.
- **Bakes** (`scene/bake_light.py`, `scene/bake_runner.py`): four sources baked one at a time in Cycles on the GPU, in a background Blender process (about 50 minutes in total). Moon and braziers: bounce light only (direct light stays real-time); sky: direct + bounce (replaces the flat hemisphere light on baked surfaces). Stored as log-encoded JPEGs, decoding ranges in `lightmaps.json`.
- **Viewer**: each lightmap scaled live by its source (brazier flicker, lightning flash), cool fill x1 and warm brazier bounce x4 (user's choice), dynamic objects lit by the terrain lightmap beneath them. `C` toggles baked light; `B` in the colonnade demo toggles the braziers.
- **Version folders** (`tools/build_version.py`): from v04 a version is `index.html` + `assets/` (25.5 MB in total, largest file 8.5 MB), instead of one self-contained file.

## Measurements (reference Mac, published pages, back to back in one session)

| | v03 | v04 |
|---|---|---|
| Colonnade (1.35, 2.0, 1.2 -> 0.6, 1.2, 12) | 79 FPS | 74 FPS |
| Ground shot | 97 FPS | 105 FPS |
| Wide shot | 58 FPS | 68 FPS |
| Stone close-up | 71 FPS | 86 FPS |
| Dense impacts | 60 FPS | 73 FPS, no frame over 50 ms |
| Draw calls | 276 | 136 |

Absolute figures vary from session to session on this machine (v03's wide shot measured 58 to 84 FPS on the same day): only back-to-back comparisons are meaningful.

## Investigation log

| Finding | Fix |
|---|---|
| First lightmap bake blocked Blender's connection (over 4 min) | Bakes run in a background Blender process; progress in a file |
| UV packing filled 7% of the atlas | Explicit pack with scaling and concave shapes: 45% |
| Baked surfaces invisible: 17 textures per shader (limit 16) | Ask the adapter for its real limit (up to 32) |
| 9 vertex buffers (limit 8) on the merged temple | Drum flag moved into `aHalf.w` |
| 17 samplers per shader (Apple's hard limit 16) | Both terrain brazier maps (luminance) and the hollows mask packed into one texture |
| Baked light barely visible at x1 | Pipeline checked at x30 (no seams or bleeding); separate cool/warm gains |
| Wide shot apparently 20 FPS slower | Not v04: v03's own code measured the same under the same conditions |

## Decisions

Static temple from Phase 4; one lightmap per brazier; high-resolution lightmaps; version folders; GPU texture compression deferred; cool fill x1, warm bounce x4; terrain-lightmap bounce for dynamic objects instead of a probe grid.

## Known limitations

- GPUs limited to 16 textures per shader cannot show the baked ground.
- Dynamic objects take only the light from the ground beneath them (no probe grid).
- Lightning flashes scale the baked moon and sky; the flash's colour shift is not baked.
- Rebaking takes about 50 minutes.

## Screenshots

- Baseline: `baseline/v03-colonnade-shot.jpg`
- After: `after/v04-colonnade.jpg`, `after/v04-colonnade-braziers-out.jpg`, `after/v04-brazier-ground.jpg`, `after/v04-lightmaps-x30-seam-check.jpg`
