# Phase 8 — Realistic rock destruction (`v08-fracture`)

Validated on 2026-11-25. Live at https://temple-storm.pages.dev/v08-fracture/

## What was done

- **Pre-fracture in Blender** (`scene/fracture.py`, run in a background Blender by `scene/fracture_runner.py`, 3.8 s): five boulders of the Phase 2 library (A-E) cut into 18 Voronoi cells (seeds denser in a cone towards a nominal impact zone); cells larger than 9% of the volume cut again into 6 for the second rupture (12-24 sub-fragments per boulder). Cells are the boulder clipped by the bisector planes towards every other seed, each cut closed by a face (flat, sharp border) flagged as broken in the `FracMask` colour (R = AO, G = broken face). Origins at the exact centre of volume. Exported to `boulders_frac.glb` (1.3 MB, Draco): `Boulder_A_whole`, `Boulder_A_frag_00`, `Boulder_A_frag_03_sub_00`… Fragment volumes add up exactly to the boulder's (checked after export). Cell Fracture is not installed in this Blender 5.3; the scripted fracture is the plan's fallback.
- **Viewer**: whole boulders spawned from the variants (random turn, scale 1.1-2.1); rupture from **Rapier 0.14 contact-force events** (threshold 30 x weight; large fragments 45 x, active after 0.08 s); fragments take the boulder's place and orientation and its velocity at their offset (v + w x r) plus an outward kick scaled by the force; convex hulls computed once per fragment shape at load (three.js ConvexHull); continuous collision detection only for fast fragments; dust, gravel, shake and sound at the rupture; **all debris stays until Reset** (beyond 260 moving pieces the oldest resting ones become fixed bodies); broken faces in fresh, lighter stone with a crystalline sparkle; fragment shader compiled at warm-up.
- `?demo` (fracture): a boulder thrown at the terrace wall (z ~ -6) every 8 s, seen from the side, slow motion near the impact, lit by a lightning flash. `C` = v07 random chunks, `O` = slow motion, `H` = fog and rain comparison (moved from C).

## Measurements (reference Mac, published pages, back to back)

| | v07 | v08 |
|---|---|---|
| Rain shot | 45.4 FPS | 44.6 FPS |
| Wide shot | 41.8 FPS | 43.1 FPS |
| Stone close-up | 48.7 FPS | 47.9 FPS |
| Three-boulder wave | 53.3 FPS, worst 33 ms | 42.4 FPS, worst 55 ms |
| Physics during the wave | 0.75 ms avg, 1.09 peak | 2.61 ms avg, 4.82 peak (budget 3 / 5) |

The 654 ms freeze at the first rupture (fragment shader compile) is removed by the warm-up.

## Investigation log

| Finding | Fix |
|---|---|
| `hasattr(bpy.ops.object, ...)` is always true: Cell Fracture was not installed | Scripted Voronoi fracture (bisect + fill) |
| Background export failed on object selection | Selection removed (export takes the work scene) |
| Boulder D had no fragment above 12% | Threshold 9% |
| 654 ms freeze at the first rupture | Fragment material compiled at warm-up |
| Demo: slow boulders resting against the wall kept the slow motion on; camera behind columns; impact invisible at night | Faster throws, slow motion only for a fast approach, stale boulders removed, camera at 14 m, lightning at the approach |
| Shared fragment geometries disposed on removal / Reset | Never disposed (`b.frac`) |

## Decisions

Fresh crystalline broken faces; large fragments break once more; all debris stays until Reset.

## Known limitations

- The dense zone of the fracture is fixed in the boulder's frame, not oriented towards the actual contact.
- The impact point is estimated from the pre-impact velocity, not read from the contact manifold.
- Physics peak 4.8 ms during a wave, close to the 5 ms budget; it grows with accumulated debris until fixed.
- Still carried from Phase 7: 60 FPS not held on this Mac (SSR); transparent objects write into the SSR targets.

## Screenshots

- After: `after/v08-wall-impact.jpg`, `after/v08-fragments.jpg`, `after/v08-slow-motion.jpg`
