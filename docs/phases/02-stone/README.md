# Phase 2 — Stone materials (`v02-stone`)

Validated on 2026-11-24. Live at https://temple-storm.pages.dev/v02-stone/

## What was done

The first version (a clean granite material) was reviewed as looking new and slick. The phase was widened at the review to make the ruins look millennia old:

- **Granite, baked in Blender.** A procedural grey granite (feldspar, quartz and biotite crystals, domain warping) baked to a seamless 2K tile: colour, roughness, height. Seamless by construction: the tile's two directions are walked around two circles in 4D noise space.
- **Eroded geometry** (`scene/erode.py`, part of the build). Every drum, block and plinth is subdivided and pushed inward only (pieces never grow, so the physics boxes stay valid): 1.5 cm edge rounding, steep chips, broken corners, broad hollows, pitting. Drums have real 20-flute profiles whose ridges crumble first.
- **Weathered surface** (viewer). Roughness 0.8–0.98, relief at two scales through a custom bump that accepts any height expression, warm patina, pale lichen, orange crustose spots, runoff streaks, exact edge wear from each stone's box or cylinder shape, grime from the baked AO. Patina, lichen and spots come from a small baked weathering texture.
- **Stone platform** (`scene/layout.py`). A hidden foundation and cores, two rings of tread blocks (front treads worn into a dish by footsteps), and 193 paving slabs: sunk, tilted, gapped, cracked and missing. Slabs under plinths and walls stay flat.
- **Limestone boulders** (`scene/boulders.py`). A library of 8 weathered boulders built in Blender (lumpy shapes, worn flats, bedding grooves, karst pits, cracks), with carved depth multiplied into the baked AO. The viewer spawns copies at random sizes and rotations. Fragments are angular, paler and procedural until Phase 8, which will fracture these same models.

## Measurements

Apple M1 Pro, Chrome, same window and camera protocol as Phase 1.

| | v01 | v02 |
|---|---|---|
| Stone close-up (−6.4, 2.2, 9.8 → −5.4, 3.0, 4.6) | 120 FPS | 96 FPS |
| Wide shot (26, 12, 30 → 0, 2.5, 0) | 120 FPS | 97 FPS |
| Dense impacts (two waves) | 90 FPS | 85 FPS, no frame over 50 ms |
| Triangles in the scene | 180,000 | 787,000 (+8 boulder templates) |
| Draw calls per frame (with shadows) | about 400 | 410 |
| Standalone page | 3.2 MB | 12.8 MB |

## Investigation log

| Finding | Fix |
|---|---|
| First granite looked like porous volcanic rock at viewing distance | Tile halved to 0.45 m, contrast pulled 30% toward the mean |
| Close-up fell to 83 FPS after the weathering shader (11 noise evaluations per pixel) | Patterns baked into a 512 px weathering texture: back to 120 FPS |
| Blender crashed while writing the viewer file, leaving it empty | Restored from Git, verified by fingerprint; all writes now go through a temporary file and an atomic rename |
| Colour textures saved through the AgX view transform (granite came out neutral grey, limestone lost contrast) | Bake scene set to the Standard view transform; colours re-saved and verified against the bake |
| A `//` comment inserted mid-line had disabled the warm-up rock | Fixed; warm-up fragment added |
| 1,040 draw calls, 7 ms of CPU per frame after the slab floor | 306 static stones merged into one mesh (each vertex keeps its stone's local position and normal for the shader): 410 draw calls, 3 ms |
| Scene file 21 MB | Draco compression: 5.5 MB; terrain grid checked complete after decoding |
| Frame spikes measured during the first wave | Caused by the browser extension's screenshots; clean runs show none |

## Decisions

| Decision | Reason |
|---|---|
| Weathered granite, eroded in geometry and shader | User review: an ancient temple must look rough, damaged and uneven |
| Limestone boulders from a Blender library | Raw rock from the heights, rounded by weathering; prepares Phase 8 |
| Slab floor, no vegetation in the joints yet | Vegetation belongs to Phases 3 and 9 |
| Static stones drawn as one merged mesh | Draw-call bound on the CPU |
| Draco-compressed GLB | Keeps the page under the 25 MB limit |

## Known limitations

- About 20 FPS below v01 on the reference Mac (still well above the 60 FPS budget). Next lever: simpler geometry for distant stones and the shadow pass.
- Reset takes about 250 ms (re-settling 493 pieces); 6–11 pieces settle visibly at load.
- `tools/phase02_patch.py` records the first half of the phase; later changes were committed directly to `web/viewer_template.html`.
- Only verified in Chrome on macOS.

## Screenshots

- Baseline: `baseline/v01-stone-shot.jpg`
- After: `after/v02-stone-shot.jpg`, `after/v02-steps-and-slabs.jpg`, `after/v02-limestone-boulder.jpg`
