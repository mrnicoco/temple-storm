# Phase 9 — Impacts and grass (`v09-impacts-grass`)

Validated on 2026-11-25. Live at https://temple-storm.pages.dev/v09-impacts-grass/

## What was done

- **Grass**: tufts of 3 thin curved blades (8 mm at the base, width held to 60% of the height), 20-50 cm with ~4% tall tufts. A compute pass per frame and per tuft (not per vertex) computes position on the fine 20 cm terrain relief, the ground mask (grass, edges of dirt and scree), exclusion of stone (rain occlusion map), height, distance fade, dry patches, trample and the ground's own grass colour (same texture, tint and macro patches) into storage buffers; the vertex stage shapes the blades and animates the **storm wind** (strong rest lean downwind, gust waves at 3.2 and 5.5 m/s, per-tuft flutter, sideways whip). Two world-anchored grids around the camera (tufts every 8.5 cm to 16 m, every 22 cm from 14 to 35 m) cross-faded by shrinking. Trample texture (256 x 256 over the terrain) stamped by boulders and fragments, recovering in ~12 s. Grassy ground stays matte and puddle-free under the rain.
- **Scars**: impacts on the temple kept in world space (centre, radius; up to 96, until Reset; nearby impacts merge) and drawn by the stone shader: fresh lighter core with a ragged edge, dust halo, dented relief; chips, dust and sound. Detected from Rapier contact-force events (6 x weight; fragments 10 x), with the exact contact point from the contact manifold (now also used as the rupture point of Phase 8). Events are collected first and processed after the queue is drained (no nested Rapier call).
- **Temple frozen**: fallen drums and blocks are fixed bodies in v09; boulders chip and bounce or shatter, nothing topples.
- `?demo` (impacts): low in the grass, a boulder rolls through the prairie and grazes the west front corner every 9 s. `C` = grass and scars vs v08 (drums mobile again), `X` = fracture vs v07, `H` = atmosphere, `O` = slow motion.

## Measurements (reference Mac, published pages)

| | v08 | v09 |
|---|---|---|
| Low-angle shot (-15, 0.7, 13 -> -5, 1.6, 2) | 47.1 FPS | 38.3 FPS (42.3 with C off) |
| Three-boulder wave, physics | 2.6 ms avg (Phase 8 run) | 1.1 ms (fallen pieces fixed) |

A first v09 run read exactly 30 FPS on every shot: a browser throttling episode, discarded. Grass ~2.5 ms (compute and vertices; shading is small); the remaining gap to v08 (~3 ms) is attributed to the scar loop in the stone shader, partly within machine fluctuation.

## Investigation log

| Finding | Fix |
|---|---|
| First grass: 5 ms and spiky wide blades | Per-tuft compute pass into storage buffers; tufts of 3 thin blades (~0.8-1.2 ms) |
| `hash2` already declared | Renamed `grassHash` |
| Grass did not move | Wind moved to the vertex stage (travelling gust waves, flutter), then stronger for the storm |
| Grass colours unrelated to the ground; shiny smooth ground under the grass | Tufts sample the ground's grass colour; grassy ground matte and puddle-free |
| Tiny scars filled the slots | Fragments need 10 x weight, minimum 10 cm, nearby impacts merge, 96 slots |
| "recursive use of an object... unsafe aliasing" in Rapier | Events collected during the drain, processed afterwards |
| Demo boulders stopped or broke on landing | Rolled from close above the ground at 10 m/s, path beside a fixed fallen drum |

## Decisions

Grass 20-50 cm with tall tufts, denser twice after review, storm-strength wind; temple frozen; no optimisation pass first. Scars in world space instead of lightmap-UV painting (no bleeding across atlas islands); the Phase 6 lightning burns stay decals as validated then.

## Known limitations

- 38 FPS on the low-angle shot on this Mac; the scar loop and the grass density are the first levers.
- Grass reads the terrain heights once (and the trample texture), not the craters made afterwards until a refresh.
- Scars beyond 96 replace the oldest.
- Carried: SSR cost and transparent objects in the SSR targets (Phase 7); fracture dense zone fixed in the boulder's frame (Phase 8).

## Screenshots

- Baseline: `baseline/v08-low-angle.jpg`
- After: `after/v09-storm-grass.jpg`, `after/v09-grass-braziers.jpg`, `after/v09-low-angle.jpg`, `after/v09-boulder-in-grass.jpg`, `after/v09-scars.jpg`
