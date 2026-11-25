# Phase 5 — Living lights (`v05-living-lights`)

Validated on 2026-11-25. Live at https://temple-storm.pages.dev/v05-living-lights/

## What was done

- **Living fire signal** (one per brazier): breathing, variations, crackle and random flares (lively, user's choice). It drives the light's intensity, colour (deep red to yellow) and position, the flames, sparks, coals, bloom and the baked brazier glow.
- **Storm night** (5.1): moon hidden (faint glow 0.08, still boosted by lightning), dark sky 0.3, braziers as the main light (50). `?moon= ?sky= ?fire=`.
- **Antique bronze braziers** modelled in Blender (5.2, `scene/brazier.py`): lathed bowl with lip, beads, boss and hammered dents, ring handles, lion-paw tripod, coal bed; AO and soot mask (`BrMask`). Viewer bronze shader (polished bronze, verdigris in hollows, soot inside) and coals glowing through their cracks.
- **Shadows**: both braziers cast real-time shadows (256 px, soft PCF, 14 m reach, updated in turn). The **bowl's shadow is computed** from the flame (a sphere) and the lip (a disc): all penumbra, darkest under the bowl, breathing with the fire; the stand sits inside it and casts none.
- **Flames from a Blender fire simulation** (5.3, `scene/fire_sim.py`): Mantaflow, resolution 96, moving hot spots and turbulence, rendered to a 64-frame looping 8 x 8 flipbook (R flame, G heat). Two camera-facing planes per brazier, bent by the wind, stretched by flares, blackbody colour.
- **Fine particles** (5.4): sparks as thin velocity streaks born on the whole coal bed, cooling each at its own rate, most low and short, about 4% climbing; dark smoke; steam in the rain; heat shimmer.
- `C` compares with v04's simple flicker; `B` (demo) toggles the braziers; `K` toggles the baked light.

## Measurements (reference Mac, published pages)

| | v04 | v05 |
|---|---|---|
| Brazier shot (8.5, 2.6, 13.5 -> 2.8, 0.8, 5.0) | 71.5 FPS | 55-60 FPS |
| Colonnade | 75.6 FPS | 57 FPS |
| Ground shot | 105 FPS | 84-87 FPS |
| Wide shot | 64 FPS | 53-58 FPS |
| Stone close-up | 79 FPS | 63-69 FPS |
| Dense impacts | 67 FPS | 54-63 FPS, no frame over 60 ms |

About 2 ms more per frame than v04, accepted by the user. Brazier shadows were the largest cost (about 2 ms before optimisation); flames, smoke and bronze share the rest. Figures vary by about 5 FPS between runs on this machine.

## Investigation log

| Finding | Fix |
|---|---|
| Brazier shadows invisible | Not a bug: the moon lit the scene as strongly as the fire (diagnosed with braziers only); storm-night balance |
| Ground disappeared: 17 samplers (limit 16) with the brazier shadows | Terrain moon + sky lightmaps merged (weights 6% / 94%) |
| Lightmap metadata served stale | `lightmaps.json` fetched with no-cache |
| Hard black disc under each bowl | Bowl shadow computed (sphere/disc overlap); first version darkened distant ground (ellipse approximated as a circle), fixed in the disc's frame |
| Stand lit and shadowing under the bowl | Stand in the computed penumbra, no shadow |
| Preview material showed copper inside the bowl | Blender 5.3 Mix node sockets by identifier; also flipped bowl normals |
| Fire sim looked like a cloud | Slower burning, flame vorticity, finer turbulence, moving hot-spot texture, resolution 96 |
| Sparks: too many, too thick, too high, no visible cooling | Fewer and thinner, born on the coal bed, no upward acceleration, cooling ramp in a displayable range (HDR values saturated to white) |
| Shimmer error at load (canvas format) | Shimmer enabled after the warm-up |
| 550 ms freezes at the first impact | Brazier shadow shaders compiled at warm-up; shadows updated in turn, 14 m reach |

## Decisions

Both braziers cast shadows; lively fire; storm night with the moon hidden; braziers modelled in Blender in antique bronze; flames from a Blender fire simulation; performance accepted at about 60 FPS.

## Known limitations

- Flames are camera-facing planes: flat when seen from above.
- The braziers cast no shadow from the other brazier or from lightning; the bowl's shadow is computed on the ground only.
- During a lightning flash the bowl casts no shadow.
- Lightmaps were baked before the bronze braziers existed (no occlusion by them).
- About 60 FPS on the main shots: little headroom for Phase 7.

## Screenshots

- Baseline: `baseline/v04-brazier-shot.jpg`
- After: `after/v05-brazier-shot.jpg`, `after/v05-fire-close.jpg`, `after/v05-column-shadows.jpg`, `after/v05-bowl-penumbra.jpg`, `after/v05-diagnosis-braziers-only.jpg`, `after/v05-spark-cooling-test.jpg`, `after/brazier_preview_1.png`, `after/brazier_mask.png`
