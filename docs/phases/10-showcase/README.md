# Phase 10 — Showcase and exploration (`v10-showcase`)

Validated on 2026-11-25. Live at https://temple-storm.pages.dev/v10-showcase/

## What was done

- **Intro**: one continuous 44 s flight through every feature: the storm and the tiny temple seen from high above, the valley and the hill with boulders let loose, the west corner where a boulder grazes the temple, a long slow pass low in the grass (8 s, west of the gate), the braziers in the rain, along the colonnade, lightning on a capital, the wide view. Lightning timed to light the key moments. Real-time clock (keeps its length at any frame rate). Automatic clipping check on 400 samples: no point within 0.6 m of the ground or 1.2 m of a temple stone (`__storm.introCheck()`); `__storm.introPreview(t)` for framing.
- **Column drums**: the scene left 11-33 mm joints between stacked drums; each drum is stretched slightly in height to meet its neighbours (top drum to the capital), colliders follow.
- **Menu**: collapsed by default, opens from the icon (top right) or `M`.
- **Endless land**: a mesh to ~1.5 km around the terrain, its inner edge on the terrain's boundary heights, near hills then ridged mountains from ~400 m, distant grass colour and rock, fading into the low sky beyond the froxel grid; world-edge veil lightened; camera far plane 2000 m. `C` compares with v09.
- **Free roaming**: WASD/ZQSD on the horizontal plane, arrows Up/Down for height, Shift to run; the camera stops against the temple's stones (Rapier shape test, sliding along walls), stays in the map and above the ground. Mouse drag turns the view (look around) instead of orbiting; wheel zooms. Density moved to `N`, grass and scars to `G`.
- **Fallen pieces**: they settle, then freeze; each is lowered onto its real visible support (fine terrain, or the true mesh of the stone below, by downward rays), embedded in soil (about a third of its underside in contact, at most 25 cm), exact contact on stone; soft contact shadows under each one.

## Measurements (reference Mac, published pages, back to back)

| | v09 | v10 |
|---|---|---|
| Low-angle shot | 38.1 FPS | 36.9 FPS |
| Wide shot | 38.5 FPS | 38.6 FPS |
| Ground level toward the plaza | 60.7 FPS | 60.4 FPS |

## Investigation log

| Finding | Fix |
|---|---|
| Intro path under the escarpment plateau (5-10 s) and through the gate (25 s) | Path raised and rerouted; automatic check |
| Intro slowed with the frame rate | Real-time clock |
| Opening shot looked at the ground | Aim raised: storm and tiny temple |
| Too little grass in the intro; gate pillar filling the frame | 8 s pass low in the grass routed west of the gate; check at 1.2 m from stones |
| Hovering fallen drum: frozen at its model position | Settle first, then freeze |
| Still hovering: the 81 cm physics heightfield smooths the 20 cm terrain | Lowered onto the fine terrain |
| Still hovering: pieces on stones rest on box colliders | Downward rays onto the true meshes, lowest piece first |
| Still reading as floating: one contact point on bumpy ground; no contact shadow at night | Embedding in soil; soft contact shadows |

## Decisions

Continuous flight; near hills and far mountains; the free camera stops against the temple's stones; drag turns the view.

## Known limitations

- Boulders and debris still roll on the coarse physics heightfield (a few cm above hollows at times).
- Performance carried from Phases 7-9 (about 37-39 FPS on grassy or wide shots on this Mac).

## Screenshots

- After: `after/v10-intro-opening.jpg`, `after/v10-intro-grass.jpg`, `after/v10-intro-brazier.jpg`, `after/v10-endless-land.jpg`, `after/v10-drums.jpg`, `after/v10-contact-shadows.jpg`
