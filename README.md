# Temple of the Storm

Ancient ruins in a storm: a scene built and baked in Blender, rendered in real time in the browser with three.js and the Rapier physics engine.

Boulders roll down the hillside, crater the terrain and shatter; lightning strikes the temple; rain, dust, embers and mist are particle systems; the image is finished with bloom, grain, vignette and a color grade.

## Layout

| Path | What it is |
|---|---|
| `scene/layout.py` | Pure-Python description of the scene: terrain heights and colors, every ruin piece, mesh generators. Shared by Blender and the test tools. |
| `scene/build_scene.py` | Blender script: builds the `StormRuins` scene, bakes ambient occlusion into vertex colors, exports `build/storm_ruins.glb`. |
| `web/viewer_template.html` | The three.js viewer, with a `__GLB__` placeholder where the scene is embedded. |
| `tools/embed_glb.py` | Embeds a GLB into the template to produce a standalone HTML file. |
| `tools/make_test_glb.py` | Builds a stand-in GLB in the same format as the Blender export, to test the viewer without Blender. |
| `docs/PLAN.md` | The detailed step-by-step improvement plan. |
| `docs/STATE.md` | Where the work currently stands. |
| `site/` | The public website: home page, illustrations, and one frozen folder per version (`site/vNN-name/index.html`). |
| `.github/workflows/deploy.yml` | Deploys `site/` to Cloudflare Pages on every push to `main` that touches it. |

Generated files (`build/`, `.blend` backups) are not committed.

## Build

```bash
# 1. In Blender: run scene/build_scene.py  ->  build/storm_ruins.glb
# 2. Embed it into the viewer:
python tools/embed_glb.py build/storm_ruins.glb build/storm_ruins.html
```

The viewer needs an internet connection (three.js and Rapier load from a CDN). Serve it over HTTP rather than opening it as a local file, for example `python -m http.server` in the `build/` folder.

## Website

The `site/` folder is deployed to Cloudflare Pages (project `temple-storm`) by GitHub Actions, using the `CLOUDFLARE_TOKEN` repository secret. An optional `CLOUDFLARE_ACCOUNT_ID` secret pins the account if the token can see several. The home page lists every version; its data is the JSON block at the bottom of `site/index.html`.

## Versions

Work proceeds one plan step at a time. Each validated step is a commit tagged `vNN-name` (for example `v00-base`, `v01-webgpu`), matching the folders `temple_storm/vNN_name/` that hold the `.blend` file and exports.

| Version | Content |
|---|---|
| `v00-base` | Baked scene, physics, craters, shattering boulders, storm, flythrough, sound, lightning strikes on the temple. |
| `v01-webgpu` | WebGPU renderer (three.js r187), TSL shaders, GPU compute particles (10× denser), heightfield terrain collider, no impact stalls. |
| `v02-stone` | Weathered granite (eroded geometry, Blender-baked textures), uneven slab floor, limestone boulder library. |
| `v03-ground` | Mountain ground (four Blender-baked surfaces, terrain masks, sculpted 20 cm terrain), escarpment with simulated talus, mud in craters. |
| `v04-baked-light` | Light baked in Cycles per source (moon, sky, each brazier), scaled live; static temple; version folders. |
| `v05-living-lights` | Storm night lit by living fire: bronze braziers modelled in Blender, simulated flames, real-time and computed shadows, fine sparks, smoke and steam. |
| `v06-lightning` | Lightning that forms like the real thing (stepped leader, return stroke, restrikes) and strikes the temple: chips, sparks, steam and a lasting Lichtenberg burn. |
| `v07-atmosphere` | Volumetric fog lit by the fires and the lightning (froxels), rain at every distance that splashes where it lands, wet stone, puddles with reflections. |
| `v08-fracture` | Boulders that break into pieces of themselves, from real contact forces, with continuous motion, fresh broken faces and a second rupture; debris stays until Reset. |
| `v09-impacts-grass` | A storm-blown prairie that matches the ground and is flattened by rolling boulders; the temple stands and keeps the scars of every impact. |
| `v10-showcase` | A continuous cinematic flight through every feature, an endless land under the storm, and free roaming with the keyboard and mouse. |
| `v11-daybreak` | The morning after: a 20 s sunrise that clears the storm (pink dawn, lifting mist, sun shafts, braziers dying out), and a sunset that brings it back. |
| `v12-native-metal` | The whole scene as a native macOS app on Metal (Rust, Rapier native): fog per pixel, GPU-culled grass, 2-3× the frame rate. Download for Apple silicon Macs. |

## Controls

Drag to orbit, scroll to zoom, double-click to drop a boulder. Keys: **B** release boulders, **L** lightning, **T** strike the temple, **R** reset the ruins, **Esc** skip the intro.
