# Current state

Short, living status of the project. Update it every time a phase starts or closes (see `docs/PLAN.md`, section 4).

## Where we are

| | |
|---|---|
| Latest validated version | `v12-native-metal` (tag), folder `~/blender_bake_demo/temple_storm/v12_native_metal/`; app in `native/`, release asset `TempleOfTheStorm-macOS-arm64-v12.zip` |
| Phase in progress | None |
| Next phase | — |
| Open decisions for the next phase | To be asked at the start of Phase 8 |
| Public site | https://temple-storm.pages.dev (Cloudflare Pages project `temple-storm`, deployed from `site/` by `.github/workflows/deploy.yml`) |

## Versions

| Version | Folder | Site | Phase record |
|---|---|---|---|
| `v00-base` | `temple_storm/v00_base/` | `/v00-base/` | — |
| `v01-webgpu` | `temple_storm/v01_webgpu/` | `/v01-webgpu/` | `docs/phases/01-webgpu/README.md` |
| `v02-stone` | `temple_storm/v02_stone/` | `/v02-stone/` | `docs/phases/02-stone/README.md` |
| `v03-ground` | `temple_storm/v03_ground/` | `/v03-ground/` | `docs/phases/03-ground/README.md` |
| `v04-baked-light` | `temple_storm/v04_baked_light/` (published from `page/`) | `/v04-baked-light/` | `docs/phases/04-baked-light/README.md` |
| `v05-living-lights` | `temple_storm/v05_living_lights/` (published from `page/`) | `/v05-living-lights/` | `docs/phases/05-living-lights/README.md` |
| `v06-lightning` | `temple_storm/v06_lightning/` (published from `page/`) | `/v06-lightning/` | `docs/phases/06-lightning/README.md` |
| `v07-atmosphere` | `temple_storm/v07_atmosphere/` (published from `page/`) | `/v07-atmosphere/` | `docs/phases/07-atmosphere/README.md` |
| `v08-fracture` | `temple_storm/v08_fracture/` (published from `page/`) | `/v08-fracture/` | `docs/phases/08-fracture/README.md` |
| `v09-impacts-grass` | `temple_storm/v09_impacts_grass/` (published from `page/`) | `/v09-impacts-grass/` | `docs/phases/09-impacts-grass/README.md` |
| `v10-showcase` | `temple_storm/v10_showcase/` (published from `page/`) | `/v10-showcase/` | `docs/phases/10-showcase/README.md` |
| `v11-daybreak` | `temple_storm/v11_daybreak/` (published from `page/`) | `/v11-daybreak/` | `docs/phases/11-daybreak/README.md` |
| `v12-native-metal` | `temple_storm/v12_native_metal/` + `native/` (macOS app, GitHub release) | `/v12-native-metal/` (download page) | `docs/phases/12-native-metal/README.md` |

## Decisions taken

| Date | Phase | Decision |
|---|---|---|
| 2026-11-24 | 1 | Pin three.js **r187** (`three@0.187.0`). |
| 2026-11-24 | 1 | WebGPU only, no WebGL fallback. |
| 2026-11-24 | 1 | "Dense" particles: 10× small particles (grit, sparks, splashes), 3× dust clouds, measured at 90 FPS during impacts. |
| 2026-11-24 | 1 | Dust softened by height above terrain; depth-based soft particles only for mist. |
| 2026-11-24 | site | Home page hero framing kept as is. |
| 2026-11-24 | 2 | Bake strategy A: a seamless granite texture set baked in Blender, applied with triplanar projection. Edge wear computed exactly in the shader from each piece's box or cylinder shape; baked AO stays in the vertex colors. |
| 2026-11-24 | 2 | Grey granite. |
| 2026-11-24 | 2 | Review feedback: the granite reads as new and slick. Temple stays **weathered granite**, eroded in **both** real geometry (Blender: chipped corners and edges, uneven faces) and the shader (pitting, erosion relief, high roughness, lichen, runoff stains). |
| 2026-11-24 | 2 | **Boulders become raw limestone**, rounded by weathering (own Blender material and rounded shapes), no longer granite. |
| 2026-11-24 | 2 | **Platform floor rebuilt as uneven paving slabs**: raised, sunk and tilted slabs, gaps, cracked and missing slabs, steps worn in the middle. No vegetation in the joints at this stage. |
| 2026-11-24 | 3 | **Mountain valley**: sparse alpine grass, grey-brown dirt, grey scree, bare limestone rock. Ground sets: grass, dirt, scree, rock; mud is wet darkened dirt in hollows and craters. |
| 2026-11-24 | 3 | **Balanced** grass, dirt and rock. **No standing water** before Phase 7. |
| 2026-11-25 | 3 | Review: terrain too smooth. **Relief comes from geometry**: terrain sculpted from the masks on a **641 × 641 grid (20.3 cm, exactly 4× the physics grid)**; turf raised, worn dirt and hollows sunk. **Physics stays on the 161 × 161 grid.** |
| 2026-11-25 | 3 | **Limestone cliffs and outcrops** as separate Blender meshes (near-vertical faces, bedding ledges, joints), **a mix of low outcrops (2–5 m) and tall cliffs (8–20 m)**, static colliders. |
| 2026-11-25 | 3 | Cliffs, after several rejected attempts (stacks on the slope, procedural faces, scans): the junction was the problem. Now: an **escarpment in the terrain**, a **continuous near-vertical face sewn into it**, **talus simulated by thermal erosion** burying its foot, and the **cliff's own look blending into the ground near its base**. No overhangs. |
| 2026-11-25 | 4 | **Temple static** from Phase 4: columns (drums), capitals, beams, plinths, cella and hill walls are fixed; fallen drums, loose stones, boulders and fragments stay dynamic. |
| 2026-11-25 | 4 | **One lightmap per brazier** (independent flicker), plus moon and lightning flash. |
| 2026-11-25 | 4 | **High-resolution lightmaps**; from v04 a version is **a folder** (`index.html` + asset files, 25 MiB per file) instead of one self-contained HTML file. GPU texture compression deferred. |
| 2026-11-25 | 5 | Both braziers cast real-time shadows (512 px); lively fire character. |
| 2026-11-25 | 5 | After review: storm night with the **moon fully hidden** (faint diffuse glow); **braziers are the main light**; braziers **modelled in Blender**; flames from a **Blender fire simulation flipbook**; Phase 5 extended in steps 5.1 to 5.5 (docs/PLAN.md). |
| 2026-11-25 | 6 | Temple struck about every 20 s; burns kept until Reset (at most 20); automatic slow motion on `T` strikes. |
| 2026-11-25 | 7 | **Ray-marched volumetric light** (shafts between columns, 2-4 ms accepted), **fixed resolution** (no dynamic scaling), **screen-space reflections** on puddles. Work in steps 7.1 (fog, rain) to 7.5, each reviewed. |
| 2026-11-25 | 7 | Volumetric light rebuilt on a **froxel grid** (Wronski/Hillaire) after the fog-boundary review; dosage scat 0.6, rain mist 0.08. **SSR kept** for puddles despite ~7.5 ms (MRT cost), user's choice over a planar or analytic fallback. |
| 2026-11-25 | 8 | Broken faces in **fresh, lighter, crystalline granite**; **large fragments break once more**; **all debris stays until Reset** (sleeping bodies, oldest frozen out of the simulation beyond a cap). |
| 2026-11-25 | 9 | Grass **20-50 cm with occasional tall tufts**; **temple frozen** (boulders chip and bounce, nothing topples); **no optimisation pass first** (grass directly). |
| 2026-11-25 | 10 | Intro as **one continuous flight** (<45 s, no clipping); beyond the map **near hills and far mountains**; free camera (WASD, arrows) **stops against the temple's stones**, kept in the map and above the ground. |
| 2026-11-25 | 11 | Day: **morning after the storm** (wet ground, puddles, lifting mist, clearing clouds); **~20 s sunrise** (night, pink dawn, day) and **sunset then storm** back; braziers **die out with rising smoke**; **calm by day** (no automatic lightning or waves); toggle in the menu and `Y`. |
| 2026-11-25 | 12 | **Native port on Metal**, for maximum quality on this Mac (M1 Pro). Host **Rust + `objc2-metal`**, **Rapier native**; keep everything (effects and physics). |
| 2026-11-25 | 12 | Code in **`native/` in this repository**, as Phase 12. **Xcode installed** (with GPU frame capture) once the user has freed disk space (12 GB free at start). |
| 2026-11-25 | 12 | Real-time lights and shadows **moved before the grass** (from 12.5 to 12.3b): without them the native image could not be compared with v11. |
| 2026-11-26 | 12 | Clean back-to-back measurements **dropped**: the orders of magnitude already measured are enough. |
| 2026-11-26 | 12 | Public release: **downloadable macOS app**, built on this Mac. **Mac only**: the renderer is Metal; Windows and Linux would need a wgpu port; the v11 web version stays the cross-platform one. |
| 2026-11-26 | 12 | Hosting: **Cloudflare R2** (free tier: 10 GB, free egress), else a GitHub release (the user will make the repository public later). **Ad-hoc signature** (first launch: right-click > Open). |

## Working setup

- **Local clone** of the repository on the Mac: `~/blender_bake_demo/temple_storm/repo`. Work happens there, on a branch `phase/NN-name`; commits and pushes use git with the GitHub CLI as credential helper.
- **Development page**: `http://localhost:8765/temple_storm/repo/web/viewer_template.html` (append `?demo` for the demo shot). With no scene embedded, it loads `repo/build/storm_ruins.glb`.
- **Viewer tools**: `P` stats panel, `C` before/after toggle (Phase 1: particle density), `?demo`, debug flags `?nosoft`, `?nobloom`, `?nopost`; `window.__storm` and `window.__perf` for scripted checks.
- **Benchmark protocol**: demo camera (16, 9, −16) → (−1, 4, −33); 3 s warm-up, 3 s idle, then two `release()` waves measured over 6 s with a requestAnimationFrame frame-time recorder; report average FPS, 95th percentile and worst frame. Do not take screenshots during a measurement.

## Closing a phase: website steps

In addition to `docs/PLAN.md` section 4.5:

1. Copy the validated standalone HTML to `site/vNN-name/index.html` (frozen, never edited afterwards; must stay under 25 MiB).
2. In `site/index.html`, set the version's entry to `"status": "live"`, and the next phase's entry to `"next"`. The main call to action always points to the latest live version.
3. Optionally add or refresh illustrations in `site/assets/` (captured from the real scene in Chrome).
4. Push to `main`; the workflow deploys automatically. Check the run and the live page.

## Environment notes

- Serve pages over HTTP: start the Blender-hosted server (`127.0.0.1:8765`, root `~/blender_bake_demo`). The Chrome extension cannot open `file://` URLs.
- The server and the Blender connector stop when Blender quits; restart the server after relaunching Blender.
- GitHub: push with git/`gh` from the Mac (`/opt/homebrew/bin/gh`, signed in as mrnicoco on github.com, scopes `repo`, `workflow`, `read:org`, `gist`). The Claude GitHub MCP Connector app has access to this repository only and cannot write workflow files.
- The GitHub CLI also holds an expired login for `github.advanced-schema.com`; unrelated to this project.

## Known issues carried forward

- Hero shot of the flythrough partly blocked by an object close to the lens (since v00).
- v02 runs about 20 FPS below v01 on the reference Mac (787k triangles); Reset takes about 250 ms.
- Blender's bake scene must keep the Standard view transform, or colour textures are altered on save.
- From v04 a version is a folder (`tools/build_version.py SRC OUT`): 25 MiB limit per file, not per version.
- Rebaking lightmaps: background runner `scene/bake_runner.py` on a saved copy of the scene, about 50 min for four sources at 128 samples.
- The baked ground needs a GPU with more than 16 textures per shader (requested from the adapter); samplers are capped at 16.
- Fire flipbook: `scene/fire_sim.py OUT RES` in a background Blender (about 2.5 min at resolution 96).
- About 60 FPS on the main shots after Phase 5: little headroom; brazier shadows are the largest single cost.
- Poly Haven scans (unused, CC0) in `~/blender_bake_demo/temple_storm/assets/polyhaven/`, outside the repository.
- See also `docs/PLAN.md` section 1 and the limitations in each phase record.
- Phase 7 leaves ~50-58 FPS on fixed shots (SSR) and 33 FPS with freezes during impacts: to address in Phase 8.
- Phase 8: physics peak 4.8 ms in a three-boulder wave (budget 5); fracture dense zone fixed in the boulder's frame.
- Phase 9: 38 FPS on the low-angle shot (grass ~2.5 ms, scar loop ~3 ms); first levers for a performance pass, with SSR and transparent objects in the SSR targets.
