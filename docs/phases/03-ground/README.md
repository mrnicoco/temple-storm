# Phase 3 — Ground (`v03-ground`)

Validated on 2026-11-25. Live at https://temple-storm.pages.dev/v03-ground/

## What was done

- **Four ground surfaces baked in Blender** (`scene/ground_textures.py`): sparse alpine grass, trampled dirt (clumps, dirt-coated stones), two-size scree, limestone bedrock (strata, cracks, lichen). Seamless 1K colour and roughness/height sets.
- **Masks from the terrain itself** (`scene/ground_masks.py`, computed from the analytic height): rock on steep ground broken by ledges, scree on moderate slopes and talus, dirt in hollows, a worn ring around the platform, the boulder path and the gateway; grass elsewhere, thinning with altitude. RGB splat + greyscale hollows (no alpha: browsers premultiply it).
- **Ground shader**: height-based blending of the four sets, a 4.3x larger scale fading in with distance, large-scale brightness and dryness from the baked patina pattern, wet darkened mud in hollows and fresh craters, sideways rock projection on steep faces driven by the true face normal.
- **Sculpted fine terrain** (`scene/terrain_fine.py`): 641 x 641 (20.3 cm, exactly 4x the physics grid), turf raised, worn dirt and hollows sunk. Physics reads every 4th vertex. Craters update only the vertices in reach, with local normals; a coarse shadow proxy casts the terrain's shadows.
- **Escarpment** (`scene/layout.py`): an 8-18 m step across the valley behind the temple, plateau above, ravine for the boulders. **Talus simulated by thermal erosion** (34 deg repose, bedrock immovable) buries the wall's foot; its map drives the scree mask.

## Cliffs: what was tried

| Attempt | Outcome |
|---|---|
| Rock stacks placed on the slope (block, then stacked strata slabs) | Rejected: objects on a smooth hill, not cliffs |
| Procedural face along the escarpment (beds; then fractured facets) | Rejected: pillowy, then staircase edges |
| Poly Haven CC0 scans bent onto the wall | Rejected: coastal boulder piles, gappy undersides |
| Continuous face sewn into the talus and plateau | Rejected at review |
| **Simulated talus against the bare rock wall** | **Kept**: the junction reviewed as right |

The scans (72 MB) stay outside the repository in `assets/polyhaven/` with `SOURCES.md`. `cliffs.py`, `cliff_face.py` and `cliff_scans.py` remain in `scene/` for reference; the build no longer uses them.

## Measurements (reference Mac, standalone page)

| | v02 | v03 |
|---|---|---|
| Ground shot (9, 1.9, -9 -> -3, 4.5, -38) | 120 FPS | 120 FPS |
| Stone close-up | 96 FPS | 96 FPS |
| Escarpment view (6, 7, 22 -> 0, 12, -45) | - | 105 FPS |
| Wide shot | 97 FPS | 77 FPS |
| Dense impacts | 85 FPS | 87 FPS, no frame over 50 ms |
| Draw calls | 410 | 252 |
| Standalone page | 12.8 MB | 20.2 MB |

## Investigation log

| Finding | Fix |
|---|---|
| First ground bake had no grass and no stones | 4D-noise distances are larger than 2D: thresholds re-calibrated on cell-edge distance |
| Dirt read as terrazzo | Fewer, dirt-coated stones, clumps and ruts |
| Wide view 70 FPS after the fine terrain | Same mesh with the old material ran at 120: lighter ground shader (top-down rock, colour-only far scale, baked macro), 90 FPS |
| Steep faces stayed streaked | Vertex normals smoothed with the flat ground: steepness from the true face normal (screen derivatives) |
| Talus raised the ground under the terrace wall, toppling 6 blocks | Simulation kept above y = 37.5 m |
| Blender connection stalled twice on large calls | Writes are atomic; state checked before any retry; large scripts sent in parts |

## Decisions

Mountain valley, balanced cover, no water before Phase 7; relief from geometry on a 641 grid with coarse physics; escarpment with simulated talus and the bare rock wall (see the attempts above).

## For Phase 9

Average grass texture colour (for distant terrain under the grass): sRGB `#86836d`, linear (0.238, 0.228, 0.152).

## Known limitations

- Page at 20.2 MB, close to the 25 MiB limit: later phases must compress or share textures.
- The escarpment face is plain rock texture up close.
- Wide view about 20 FPS below v02.

## Screenshots

- Baseline: `baseline/v02-ground-shot.jpg`
- After: `after/v03-ground-shot.jpg`, `after/v03-escarpment.jpg`, `after/v03-trampled-ground.jpg`, `after/v03-crater-mud.jpg`
