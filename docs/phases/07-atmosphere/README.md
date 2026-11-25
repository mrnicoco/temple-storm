# Phase 7 — Atmosphere and rain (`v07-atmosphere`)

Validated on 2026-11-25. Live at https://temple-storm.pages.dev/v07-atmosphere/

## What was done

- **Volumetric fog on a froxel grid** [Wronski 2014; Hillaire, Frostbite 2015]: 128 x 72 x 64 cells aligned with the camera, exponential slices 0.5-80 m, two compute passes per frame (scattering per cell; energy-conserving integration per column), applied through `scene.fogNode` (`colour x T + S`). Density = exponential height fog + local rain mist around the temple + a world-edge ring (42-62 m) that veils the far ground and the low sky through the same volume (no horizon line). Light from both braziers and the lightning, Henyey-Greenstein phase, visibility marched through a baked occupancy grid (`scene/occ3d.py`): shafts between the columns. Temporal reprojection (golden-ratio depth jitter, ping-pong history, 12%, 50% during lightning). The sky is veiled through the grid; the ground reads it per vertex (16-sampler limit); additive materials take only its transmittance. `?vscat` (0.6), `?vmist` (0.08), `?fogd ?fogf ?fogv`.
- **Rain**: near camera-facing streaks with motion blur, backlit by the braziers (forward scattering) and lit by lightning; far drops 14-70 m with the same speed, wind and lighting; no rain under the architraves (`scene/rain_occ.py`, top-down occlusion map); every near drop **splashes where it reaches the ground or a stone top** (terrain height texture + occlusion): flat spreading ring, crown spikes, droplets in parabolas, fixed at the impact point, lit like the drops; drips from 143 baked points under beams and capitals (`scene/drips.py`).
- **Wet surfaces**: stone darker and glossy, dry where sheltered, vertical run-off streaks; ground and limestone lighter.
- **Puddles**: ground hollows and flat dirt, open slabs; procedural rain ripples; **screen-space reflections** (three.js `SSRNode`) through an MRT reflectivity channel written only by puddle materials (Fresnel-weighted), mixed by that mask.
- `?demo` opens on the backlit brazier in the rain; `C` compares fog and rain with v06 (dry, old fog); `J` the v05 lightning; `F` the v04 fire.

## Measurements (reference Mac, published pages)

| | v06 | v07 |
|---|---|---|
| Rain / demo (3.6, 2.1, 1.4 -> 4.8, 1.5, 14) | 63.5 FPS | 49.7-58.3 FPS |
| Brazier shot | 57.4 FPS | 47.1-50.1 FPS |
| Wide shot | 55.5 FPS | 44.8-52.7 FPS |
| Stone close-up | 65.0 FPS | 51.7-60.3 FPS |
| Dense impacts | 71.6 FPS | 32.9 FPS, freezes of 783 and 483 ms |

Froxel grid ~0.5-1.1 ms; rain and fog layers ~0.25 ms; SSR the largest cost (multi-target pass). About 4 ms more than v06 on fixed shots, accepted by the user. Impact freezes and slowdown deferred to Phase 8 (the boulders change).

## Investigation log

| Finding | Fix |
|---|---|
| A fog boundary turning with the camera (user screenshots) | Additive rain layers and flames received the scene fog, which ADDS the fog colour behind them; they now take only the fog transmittance (classic artefact, see the research notes) |
| Earlier guesses (darker fog, terrain edge fade, sky blend) | Reverted after the real cause was found |
| Fog appeared lit only in a thin layer; no shafts | Local rain mist around the temple; dosage scat 0.6 / mist 0.08 |
| Horizon line where the 130 m world ends | World-edge ring in the volume; sky through the grid |
| 17 samplers in the ground shader (froxel lookup) | Ground reads the grid per vertex |
| SSR mask empty | Puddle threshold too strict (checked with ?ssrdbg) |
| SSR white blotches | Mixed by the Fresnel mask instead of replacing the colour; weaker ripples in normals |
| Splashes: random disc of white dots | One splash per drop at its impact; ring flat on the surface; stays at the impact; lit like the drops |
| Parallax curtains: wrong speed, wind, thickness | Replaced by far drops |
| `FB` already declared; `braziersOn` used before declaration | Renamed; initialisation moved |

## Hotfix after publication

The published page logged WGSL errors ("structures must have at least one member: OutputType"): materials carrying the SSR mask (`mrtNode`) were also compiled for passes without a multi-target setup (brazier shadow maps), where a material-only MRT matches no target. The mask is now given only while a multi-target pass is active. Fixed on `main` after the `v07-atmosphere` tag; the site serves the fixed page.

## Research notes

Additive materials must not receive the fog colour (OpenGL, Unity and Irrlicht forums); exponential height fog (Unreal); froxel volumetrics (Wronski SIGGRAPH 2014, Hillaire SIGGRAPH 2015, Godot 4, The Last of Us Part II, a WebGPU port on the three.js forum).

## Decisions

Ray-marched volumetric light (froxels), fixed resolution, SSR on puddles despite the cost, marked volumetric dosage, splashes per drop and clearly visible, far rain as real drops.

## Known limitations

- 60 FPS is no longer held on this Mac; impacts freeze and slow down (Phase 8).
- Transparent objects still write into the SSR targets.
- The ground reads the fog per vertex.
- The splash crown is a little regular up close.

## Screenshots

- Baseline: `baseline/v06-backlit-brazier.jpg`
- After: `after/v07-backlit-brazier.jpg`, `after/v07-wide.jpg`, `after/v07-shafts.jpg`, `after/v07-puddles-splashes.jpg`, `after/v07-wet-stone.jpg`, `after/v07-dry-stone-v06.jpg`
