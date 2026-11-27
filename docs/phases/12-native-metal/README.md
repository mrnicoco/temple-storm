# Phase 12 — Native Metal port (`v12-native-metal`)

**Result.** The whole v11 scene runs as a native macOS application on Metal (Rust host with `objc2-metal`, Rapier native, shaders compiled ahead of time): baked light, living fire, materials, grass, physics and fracture, rain, particles, froxel fog, lightning, SSR, daybreak. Published as a download (`site/v12-native-metal/`, GitHub release `v12-native-metal`), Apple silicon, macOS 14+, ad-hoc signed.

**Orders of magnitude** (M1 Pro, 2560×1440, other applications running; the user chose to keep these rather than take clean back-to-back measurements): 70-120 FPS on the measurement shots against 37-60 for v11 in Chrome; physics 0.2-0.8 ms on average during waves (v11 2.6 ms); SSR ~1-1.5 ms (v11 ~7.5 ms); grass about free (v11 ~2.5 ms); fog read per pixel everywhere (v11: per vertex on the ground).

**Limitations.** Mac only (Metal; Windows and Linux would need a wgpu port; the web version stays cross-platform). Not ported: sound and thunder, camera shake, soft particles, the cinematic intro, the per-mode demos and comparison keys of the web page, SSR roughness blur, the exact v11 rule for lowering fallen pieces (6 of 12 lowered, v11 8), stone collision of the free camera (it is only kept above the ground and within ±58 m). Mist sprites are drawn at full resolution (costly). The baked light is still the night bake by day (as v11). Intel Macs are not supported (arm64 build only).

See `docs/PLAN.md`, Phase 12, and `baseline/`.

## 12.1 Toolchain and skeleton

**Toolchain.** Xcode 27.2 (27B52) with the Metal toolchain 27.2 (downloadable component); Rust 1.100.0 stable (rustup, `~/.cargo`). Crates: `winit` 0.30.13, `objc2` 0.6.5, `objc2-metal` / `objc2-quartz-core` / `objc2-app-kit` / `objc2-foundation` / `objc2-core-foundation` 0.3.2, `raw-window-handle` 0.6.2.

**Investigation log.**
- `xcodebuild` and Xcode.app failed to load (`Symbol not found: _XPCTypeBool` in `CoreDevice`): the system packages were still those of Xcode 16.1 (Nov 2024). Fixed by installing the four packages from `Xcode.app/Contents/Resources/Packages` with `installer` (XcodeSystemResources now 27.2).
- The first native run never drew: winit did not deliver a first `RedrawRequested`. Fixed by requesting a redraw in `resumed` and in `about_to_wait`.

**Skeleton.** `native/` opens a 1280×720 window backed by a `CAMetalLayer` (BGRA8, framebuffer-only), clears it every frame, and shows FPS, CPU frame time and GPU time (command buffer `GPUStartTime`/`GPUEndTime`) in the title. `Esc` quits. `TEMPLE_EXIT_AFTER=N` quits after N s and prints a JSON summary.

**Device report (M1 Pro).** Apple7 yes, Apple8/Apple9 no, Metal3 yes, ray tracing supported (no dedicated unit), argument buffers tier 2, 1024 threads per threadgroup.

**Measurement.** Empty frame: 121.9 FPS (display at 120 Hz, vsync), GPU 0.044 ms.

## 12.2 Scene and baked lighting

**Scene file.** The native viewer reads plain glTF: `scene/undraco.py` decodes the Draco GLBs in a background Blender and re-exports them uncompressed (`storm_ruins_raw.glb` 49 MB, `boulders_frac_raw.glb` 3.3 MB, in the version folder). Checked against the originals: same 508 and 191 nodes, same transforms and attributes; 9 meshes gain 2 to 3 split vertices and bounds differ by at most 1 mm (fragments gain up to 25 vertices, seams split at re-export).

**Loading.** `native/src/scene.rs`: one vertex buffer (position, normal, colour, lightmap UV, 48 bytes) and one index buffer; meshes classified by name with the web viewer's rules. 500 meshes, 928,407 vertices, 1,609,500 triangles (481 temple, 12 loose, 1 terrain, 6 brazier parts; the boulder library is kept for 12.4). Load time about 0.27 s.

**Rendering.** `native/shaders/scene.metal`, compiled ahead of time by `build.rs` (`xcrun metal -O3`, Metal 3.1) into a `.metallib`: no shader compilation at run time. Scene pass into an RGBA16Float target with reverse-Z depth (memoryless), then three.js ACES filmic tone mapping (exposure 1.3) into the sRGB drawable.
- Temple: granite triplanar (0.45 m tile, same tint and contrast as v11) × the four temple lightmaps, log-decoded with `lightmaps.json`, at the v11 night values (moon 0.08/1.1, sky 0.3/0.8, braziers 1, cool gain 1, warm gain 4), plus the hemisphere light.
- Terrain: baked base colour × AO from the vertex colours × the two terrain lightmaps (sampled flipped, as in three.js).
- Loose stones and braziers: half the terrain light below them; exponential fog (density 0.017) towards the v11 fog colour.

**Not yet.** Ground, stone and bronze materials (12.3); real-time brazier lights and shadows, moon, rain, fog volume, sky, hills (12.5); bloom. The native image is therefore darker on the ground around the braziers, which v11 lights in real time.

**Comparison.** Same framing as v11 on the wide shot (same camera, fov 38°): see `after/12.2_wide_native.png`.

**Measurements** (2560×1440, display 120 Hz, nothing else on the GPU). Each shot at the 120 Hz cap.

| Shot | FPS | GPU ms |
|---|---|---|
| Rain | 122.8 | 5.07 |
| Brazier | 122.1 | 5.05 |
| Wide | 122.8 | 5.45 |
| Stone | 121.1 | 4.88 |
| Low | 121.9 | 4.55 |
| Field | 121.8 | 4.04 |
| Plaza | 123.1 | 3.21 |
| Wave | 121.9 | 3.13 |

With the v11 page running in Chrome at the same time, the native app drops to 101-109 FPS: measurements must be taken with Chrome idle.

**Keys and options.** `1`-`8` measurement shots; `TEMPLE_SHOT`, `TEMPLE_CAPTURE=file.png` (saves the frame at 2 s and quits), `TEMPLE_EXIT_AFTER`, `TEMPLE_ASSETS`.

## 12.3 Materials (first part: stone, ground, bronze, coals)

Ported from the v11 node materials into `native/shaders/scene.metal`, one function per material returning albedo, normal, roughness, metalness and emission:
- **Granite** (temple and loose stones): triplanar granite, roughness/height and weathering sets (three.js TriplanarTexturesNode weights and planes), exact edge wear from each piece's box or cylinder (`ext`), grime from the baked AO, patina, lichen, crust, runoff; per-stone tint from a hash of its name; wet stone with the rain shelter map, streaks, water films with rain ripples on flat open slabs.
- **Ground**: the four Blender sets (grass, dirt, scree, rock) blended by the splat with height-based transitions, far scale, rock projected sideways on steep faces, macro variation, mud in hollows, puddles with ripples, wetness; AO from the vertex alpha.
- **Bronze** and **coals**: verdigris and soot from the vertex colours, glowing cracks (cellular noise).
- MaterialX `mx_noise_float` and `mx_worley_noise_float` replaced by Perlin gradient noise and cellular noise in MSL (same role and range, not bit-identical patterns).
- Images that three.js loads with `flipY` are sampled with V flipped, so world-mapped textures (splat, shelter map, terrain lightmaps) line up exactly.

**No 16-sampler limit.** The scene shader binds all 22 textures at once (two samplers). The ground no longer needs the packed workaround of v11 except where the data is already packed.

**Optimisation.** The ground samples only the layers present at each pixel, the far scale only beyond 18 m, the steep-face rock only on steep faces, and the ripples only in puddles, with explicit gradients since the branches are per pixel. Wide shot: 9.9 → 6.8 ms GPU.

**Measurements** (2560×1440, Chrome idle): rain 5.7 ms, brazier 7.2, wide 6.8, stone 7.0, low 6.4, field 6.5, plaza 6.5, wave 6.5 ms GPU; 115-123 FPS.

**Finding.** Side by side with v11, the materials read the same (grain, wear, lichen, wet slabs), but the native image stays much darker: in v11 most of the light on stone and ground near the braziers is direct, real-time light with shadows. Roughness and metalness are computed but unused until direct lights exist. Decision proposed: bring real-time lights and shadows (planned in 12.5) before the grass.

Note: setting the v11 camera from script on the stone shot ends at y 3.49 instead of 2.2 (the free camera's constraints move it); comparison shots should be taken with the camera constraints off.

## 12.3b Real-time lights and shadows (moved forward from 12.5, user's decision)

After 12.3a the native image stayed far darker than v11: most of the light near the braziers is direct, real-time light. Decision (2026-11-25): bring the lights forward, grass after.

**Lights** (three.js physical model, MeshStandardMaterial):
- Two brazier point lights, inverse square (decay 2), intensity 50 × fire signal × (1 − 0.15 × rain 0.8); colour from `#ff4a12` to `#ffb54a` with the signal; position follows the flames. Living fire ported from v11 `fireSignal` (slow, medium and crackling noise, random flares).
- The baked brazier glow now follows the light (intensity / 28, as v11): it was held at 1 in 12.2, about 1.6× too dim.
- Moon: directional, `#9db3e0` × 0.08, from (−42, 52, 22), 2048 px shadow map over ±42 m.
- Direct lighting: Lambert diffuse + GGX specular (Smith correlated visibility, Schlick Fresnel), as three.js; hemisphere light diffuse only.
- Bowl shade (analytic penumbra of the flame past the bowl's lip) on the ground and the stands, ported from v11.

**Brazier shadows.** A depth cube per light (cube array, 256 px per face, near 0.2, far 14 m), rendered with the GL face table and a flipped Y, which matches Metal's cube layout (checked against a first version reading six faces from a 2D array with the same matrices: same shadows). Reading: hardware compare (bilinear 2×2 per tap), 4 taps on a rotated disc, 8 in the penumbra; no lookup on faces turned away from the light. The casters are the stones (terrain and bronze cast none, as in v11).

**Cost and optimisation** (wide shot, GPU ms): lights without shadows 10.3; first soft shadows (12 manual taps per light, six-face array) 13.3; hardware-compare cube 11.4; cubes rendered once from the flames' mean position (static casters, the light itself keeps moving) 10.0. Dynamic casters (12.4) will mark the cubes dirty.

**Measurements** (2560×1440, Chrome idle): rain 6.5 ms / 112 FPS, brazier 9.3 / 99, wide 10.0 / 95, stone 9.1 / 99, low 8.8 / 100, field 8.7 / 99, plaza 6.3 / 122, wave 7.1 / 114.

**Debug views.** `TEMPLE_DEBUG=shadow|bowl|moon` shows one term in grey; `TEMPLE_NOSHADOW=1` skips the brazier shadow lookups (measurement).

**Comparison with v11.** Same light direction, colour and shadows on the stone; the native image is sharper and the brazier light reads as in v11. Still missing: flames and bloom, rain, volumetric fog, sky and hills, grass, SSR on puddles.

## 12.3c Grass

Ported from v11 Phase 9: two layers of tufts of 3 blades (5 triangles each) on world-anchored grids around the camera (near: 0.085 m spacing, 0-16 m; mid: 0.22 m, 13-35 m, wider blades), cross-faded by height; grass only where the ground mask says so, never on stone (rain shelter map), standing on the fine relief (641 × 641 half-float heights built from the terrain vertices at load); 20-50 cm with 4 % tall tufts; storm wind (rest lean, wave trains at 3.2 and 5.5 m/s, flutter, sideways whip); the ground's own grass colour with dry patches; wet look; lit by the braziers, moon and sky without shadows (as v11).

**What Metal changes.** v11 computed every tuft each frame and drew all instances (248,305), hidden ones collapsed to zero height. Here the compute pass also tests each tuft against the view frustum and appends only the kept ones to a compact buffer, with an atomic counter that is the instance count of an indirect draw. Visible tufts per shot (near + mid): rain 6,856 + 10,221; field 17,512 + 4,527; plaza 15,395 + 10,541; wide 0 + 7,718.

**Cost.** With and without grass (GPU ms): rain 6.4 / 6.6, brazier 10.0 / 10.1, wide 10.1 / 10.0, stone 9.5 / 9.1, low 7.6 / 8.8, field 7.4 / 8.6, plaza 6.4 / 6.2, wave 7.1 / 7.2. The grass is about free: where it is dense it hides ground pixels that no longer run the ground shader (Apple GPUs remove hidden opaque fragments before shading). In v11 the grass cost about 2.5 ms.

**Not yet.** Trampling by boulders and fragments (texture written by the physics, 12.4). Comparison shots: the v11 free camera lifts a scripted camera on the low and field shots (y 2.95 and 2.47 instead of 0.7 and 1.2), so those two shots are not the same framing; a v11 page flag to disable the constraint would make the comparison exact.

**Key.** `G` toggles the grass; `TEMPLE_NOGRASS=1` starts without it.

## 12.4a Physics: world, frozen pieces, boulder waves

**Rapier 0.36.1** (native Rust; published 2026-10-10), through its `PhysicsWorld`. Its maths types come from `glamx`, built on glam 0.33.7: the viewer's glam was pinned to the same version so poses and vectors pass between the two without conversion.

**World** (`native/src/physics.rs`, v11 `buildWorld`): terrain heightfield 161 × 161 (81 cm) taken from every 4th vertex of the rendered terrain; one fixed body per temple piece with a box or a cylinder from its own bounds; the 12 loose pieces dynamic, settled for 150 steps, then frozen and lowered onto the rendered relief (641 × 641). Simplification of the v11 rule: v11 casts rays down from the underside vertices against the meshes of nearby stones; here one ray from the piece's centre against the physics colliders decides "on stone" (keep the exact contact) or "on soil" (drop until a third of the underside touches, at most 25 cm). 6 of 12 pieces lowered (v11: 8 of 12). Build time 11 ms.

**Boulders** (v11 `releaseBoulders` / `spawnRock`): limestone templates from the Blender library (now loaded with the scene), scaled 1.1-2.1 m and turned, convex hull of at most ~600 points, density 2.7, CCD; released from the north slope at 9-12.5 m/s towards the temple; at most 14; automatic waves (first after 9 s, then every 11-18 s, 1-3 boulders), `B` for a wave of 3, `R` to rebuild the world. Material: the v11 weathered limestone (`rockMat`) with the ground's light from below.

**Shadows with moving casters.** The static casters are rendered once into static maps (and again after a reset, when the frozen pieces move). While boulders exist, each frame copies the static maps into the live ones (a GPU blit: 3 MB of cubes, 16 MB for the moon) and draws only the boulders on top, for the lights within reach.

**Trampled grass.** The v11 trample texture (256², stamped under boulders near the ground, recovers in ~12 s), uploaded when it changes and read by the grass compute pass.

**Measurements** (wave shot, 16 s with the first automatic wave): 101 FPS, GPU 7.7 ms; physics 0.21 ms on average, 2.3 ms at worst (v11 Phase 8 wave: 2.61 ms average, 4.82 ms peak in WebAssembly).

**Next (12.4b).** Fracture (pre-broken variants from `boulders_frac_raw.glb`, contact-force events), chips, scars on the stone.

## 12.4b Fracture, chips, scars

**Pre-fractured boulders.** `boulders_frac_raw.glb` is appended to the scene (191 meshes: 5 variants, whole, fragments, sub-fragments); `load_variants` rebuilds the v11 `FRAC` table from the node names, with each piece's offset in the boulder's frame. Boulders are now spawned whole from a random variant (v11 `spawnFracBoulder`).

**Rupture** (v11 rules): contact-force events from Rapier, collected by an `EventHandler` during the step (with the deepest contact point, read from the contact pair at that moment) and processed after it; a whole boulder breaks at 30× its weight, a large fragment once more at 45×; the pieces take the boulder's place, rotation and velocity at their position, thrown away from the contact (kick from the force); beyond 260 moving pieces the oldest resting ones become fixed; all debris stays until `R`.

**Chips and scars** (v11 Phase 9): a contact with the temple above 6× the weight leaves a scar at the exact contact point (rate-limited, fragments only above 10×), merged with a close one; up to 96, oldest replaced. The granite shader reads them from a small constant buffer: lighter fresh stone in the core, a darker halo, relief. Gravel and dust come with the particles (12.5).

**Material.** Broken faces (vertex colour G) in fresh, lighter limestone with a crystalline sparkle, as v11 `fragMat`.

**Shadows of debris.** Pieces at rest (sleeping or fixed) join the static shadow maps, redrawn at most every 30 frames when the resting set changes; only moving pieces are drawn on top of the copies each frame.

**Investigation: a scar loop that cost 5 ms.** The first version computed the scar noise (two gradient-noise evaluations) on every granite pixel; brazier shot 9.3 → 16 ms. The noise now runs only within a scar's reach (the loop over the scar list stays, it is cheap when empty): 11 ms. v11 noted the same loop as one of its main costs (~3 ms).

**Measurement noise.** `TEMPLE_NOVSYNC=1` turns off vsync for benchmarks (with vsync the GPU lowers its clock when it has slack). During this step another application (an Electron app with its GPU process at ~33 % CPU) was running and the numbers moved by up to 30 % between runs; the figures below are indicative only and will be retaken on an idle machine at the end of the phase.

**Measurements** (wave shot, 30 s of automatic waves): 14 ruptures, 121 pieces, 35 scars; physics 0.84 ms average, 3.1 ms worst frame (v11: 2.61 / 4.82 ms).

## 12.5a Sky, endless land, flames, bloom, grade

- **Sky dome** (v11): night gradient and two layers of drifting storm clouds (fractal noise), drawn first at infinite depth without writing depth; rays from the inverse view-projection.
- **Endless land** (v11 Phase 10): the same construction (value-noise hills, ridged mountains from ~400 m, inner edge on the terrain's heights), built at load (74,529 vertices), grass-coloured slopes and rock, fading into the fog colour beyond 80 m.
- **Flames** (v11 Phase 5.3): the Blender fire simulation flipbook (8 × 8 frames, 24 fps), two camera-facing billboards per brazier half a loop apart, stretched by flares and bent by the wind, blackbody ramp with a golden core, additive.
- **Bloom** (v11: three.js BloomNode 0.55 / 0.6 / 0.9): high-pass at half resolution, four 13-tap downsamples, tent upsamples accumulated with the v11 level factors, in compute.
- **Tone mapping and grade**: ACES then the v11 grade on the sRGB image (chromatic aberration, desaturation, cool tint, lifted blue shadows, contrast, vignette, grain). The output is no longer an sRGB format: the grade writes sRGB values itself, as v11.

**Investigation: black squares above the flames.** A square of NaN/Inf appeared over each brazier, even with flames and bloom off in the composite. A debug view (`TEMPLE_DEBUG=nan`, NaN/Inf tested on the bits so fast math cannot remove the test) showed the HDR image clean and the bloom texture infinite: a GGX highlight reaching the half-float ceiling (65,504) overflowed the blur's sums. Compiling without fast math hid it but cost 7× the GPU time (80 ms). Fix: the high-pass now reads four full-resolution pixels each weighted 1/(1 + luma) (Karis average) with a clamp; this also removed two glowing dots that single sparkling pixels made through the bloom. Also added three.js's geometry roughness (curvature across the pixel widens the highlight).

**Measurements** (2560×1440, vsync; an Electron app and Logitech's agent were using CPU and GPU): rain 9.5 ms, brazier 10.8, wide 11.8, stone 10.8, low 9.0, field 8.9, plaza 7.0, wave 8.0 ms GPU; 83-120 FPS.

## 12.5b Rain and splashes

Ported from v11 Phase 7: 9,000 near drops (34 × 22 m box following the camera) and 14,000 far drops (140 × 30 m, 14-70 m), same seeds construction, speeds (6-12 m/s), wind, camera-facing ribbons stretched along the velocity, forward scattering of the brazier light, lightning term, hidden under the architraves (rain shelter map), cross-fade between layers. Splashes: every near drop splashes where and when it meets the surface below it (crown of 8 spikes and 6 droplets in arcs, plus a ring spreading on the surface, 0.13 s). All additive, drawn as instanced triangle strips with the per-drop work (position, light, shelter) done once per vertex.

**Difference with v11.** The surface under a drop is the fine relief (641², 20 cm) instead of the physics grid (161², 81 cm): splashes sit on the rendered ground rather than slightly above or below it.

**Cost** (GPU ms with / without rain): rain shot 9.2 / 7.5, brazier 12.5 / 10.6, wide 12.9 / 11.5, field 9.0 / 8.6. Key `N` toggles the rain, `TEMPLE_NORAIN=1` starts without it.

## 12.5b2 Particles: sparks, smoke, steam, drips, mist, dust, gravel

Port of v11 `GPUParticles`: per system a ring on the GPU (position + age, velocity + life, colour + alpha, sizes + cooling rate); the CPU stages new particles, one compute pass copies them into the ring, one moves all of them (gravity, drag, wind, bounce on the fine relief). Drawn as camera-facing sprites capped on screen near the lens, or as velocity streaks (sparks, drips); lit systems alpha-blended with the fog, additive ones faded by it; sparks cool along a blackbody ramp, each at its own rate.

Systems and emitters as v11 (particle density 10): sparks from the coal bed (a few climb high; a sheaf at each flare), dark smoke above the flames, steam where the rain meets the coals, ~40 drips/s from the 143 points of `drips.json`, mist banks (45 at start, one every 0.9 s), and at each impact a dust burst, gravel, and fresh chips (ruptures: 60 / 20; chips on the temple: by force). The physics now reports ruptures and chips as effects.

**Not ported:** soft particles (depth fade against the scene; v11 used it on smoke and mist). The v04 particle flames and the v06 splashes are not used by v11 and were left out.

**Cost.** Brazier shot 12.5 → 15.7 ms, wide 12.9 → 16.5 ms (2560×1440): mostly the mist banks, 16-32 m sprites that cover the screen several times over (alpha blending at full resolution). To revisit: half-resolution transparency, or mist folded into the volumetric fog (12.5c). Wave shot with 5 ruptures: 9.2 ms, physics 0.37 ms average.

## 12.5c Volumetric fog and lightning

**Froxel fog** (v11 Phase 7.2, Wronski 2014, Hillaire 2015): the same 128 × 72 × 64 grid from 0.5 to 80 m (exponential slices), height fog plus a veil, the local rain mist around the stones, the dense ring at the world's edge; in-scattering from the two braziers (Henyey-Greenstein, g 0.35) with visibility marched through the baked occupancy grid of the temple (`occ3d.png`, 100 × 30 × 100 voxels of 0.4 m: shafts between the columns), from the lightning, and an ambient term; temporal reprojection with a golden-ratio depth jitter (12 % new, 50 % during a flash); front-to-back energy-conserving integration per column. Two compute passes, then every material reads the grid: colour × T + S, the additive ones × T, the sky at the far end.

**What Metal changes.** v11 read the fog per vertex on the ground (16-sampler limit); here every surface reads it per pixel, ground included.

**Lightning** (v11 Phase 6): stepped leader with branches growing down in 0.25 s (fast high, slow near the ground), return stroke and 2-4 restrikes; ribbons with a white-hot core and a bluish halo. The flash turns the hidden moon into the flash light (intensity 0.08 + 9 × flash, colour to `#e6ecff`) coming from the channel's direction, with its shadows (the moon's static shadow map is redrawn when its direction changes), raises the sky light, lights the clouds on the channel's side, the rain, the fog and the grade. Every ~20 s the temple is struck on one of its highest capitals: at the return stroke, a light at the impact (250, `#cfd8ff`, decaying), 138 chips, 40 sparks, steam and dark smoke, a dust burst, and a scorch on the stone (Lichtenberg-like burn, white-hot then black, kept until reset, up to 20). Keys `L` and `T`; `TEMPLE_NOLIGHTNING=1` for measurements.

**Not ported:** the thunder (audio) and the camera shake.

**Measurements** (2560×1440, vsync, lightning off for stable numbers): rain 113.1 FPS / 8.6 ms, brazier 84.0 FPS / 11.8 ms, wide 76.5 FPS / 13.0 ms, stone 84.0 FPS / 11.8 ms, low 96.5 FPS / 10.2 ms, field 97.2 FPS / 10.1 ms, plaza 116.4 FPS / 7.9 ms, wave 107.8 FPS / 9.0 ms.

## 12.5d Screen-space reflections (user's choice: SSR for now, planar reflections later)

Port of the v11 setup (three.js SSRNode on an MRT channel): the scene pass now writes a second target, the view-space normal and the water mask (puddle or water film × Fresnel, as v11 `waterFresnel`); the depth buffer is kept (stored instead of memoryless). A compute pass at half resolution traces only the masked pixels: view-space ray along the reflected direction, 40 steps denser near the surface, up to 12 m, thickness 0.25 m, 5 bisection steps, faded at the screen's edges and at the end of the ray. A second pass mixes the reflection into the water by its mask, before the bloom (v11: `mix(scene, ssr, ssr.a × mask)`).

**Check** (`TEMPLE_DEBUG=ssr`: mask in red, found reflection in green): the water covers 5.3 % of the wide shot and 6.2 % of the brazier shot; a reflection is found for 48 % and 76 % of it, the rest being reflections of what is off screen (the known limit of the method).

**Not ported:** roughness-dependent blur (the puddles' roughness is 0.03, so it barely mattered in v11).

**Cost** (GPU ms with / without): wide 16.6 / 15.3, brazier 14.7 / 13.5, rain 10.0 / 9.2, plaza 9.9 / 8.3: about 1-1.5 ms, against ~7.5 ms in v11. The baseline itself rose by ~1-2 ms (second render target and stored depth, at 2560×1440); other applications were running during these measurements. Key: `TEMPLE_NOSSR=1`.

## 12.5e Daybreak (v11 Phase 11)

One state t from 0 (storm night) to 1 (morning after the storm), 20 s either way, key `Y` (`TEMPLE_DAY=t` to start at a given t, `TEMPLE_DAYBREAK=1` to start the transition). Every element follows its v11 curve of t: the sun rises from -10° to 28° and the moon light becomes the sun (intensity up to 6, its colour from red-orange to early-morning gold, with its shadows: the static sun map follows the new direction), sky light up to 0.9; the baked moon is faded out (it comes from the wrong side by day); exposure 1.3 → 0.75; the sky turns blue with a pink dawn, the sun's disk and glow, clouds parting; the fog colour goes through dawn pink to day grey-blue; a thick, low morning mist that lifts; lighter rain mist and world-edge ring; the grass wind calms (×0.35); the rain stops, the braziers die out (light, flames, sparks) with rising grey smoke, the coals barely glow; the ground stays wet (0.85); no lightning and no boulder waves by day; sun shafts in the mist.

**Measurements** (2560×1440, vsync, lightning and waves off): night wide 67.2 FPS 14.7 ms, night brazier 78.2 FPS 12.6 ms, night field 89.7 FPS 10.8 ms, day wide 74.1 FPS 13.3 ms, day brazier 85.4 FPS 11.3 ms, day field 95.0 FPS 10.2 ms.

## Release

- `tools/package_mac.sh` builds the app bundle (`Temple of the Storm.app`: binary, `scene.metallib`, the 30 scene files), signs it ad hoc and zips it: 71 MB app, 41 MB zip. Checked: runs from the bundle alone (no access to the project folders); Gatekeeper rejects it until “Open Anyway” (expected for an ad-hoc signature).
- The viewer finds its files in `TEMPLE_ASSETS`, else the bundle's `Resources/assets`, else the version folder.
- Free camera for the download (v11 roaming keys, physical key codes so ZQSD works on AZERTY), `F` full screen.
- Site: `site/v12-native-metal/` is a download page (screenshots from the app, controls, first-launch steps, SHA-256, orders of magnitude), not a viewer; home timeline entry `v12-native-metal`.
- Hosting: GitHub release on this repository (user's choice); the repository is private for now, so the download link works once the user makes it public.

## Hotfix after the release: the v11 menu (2026-11-27)

The first release had keyboard shortcuts only; the v11 menu was missing (user's report). Now in the window, as in v11: the ☰ button (`M`), the panel (title, pieces and FPS; actions Release boulders `B`, Lightning `L`, Reset ruins `R`, Strike the temple `T`, Daybreak / Nightfall `Y`, Endless land v10 / v09 `C`, Dense / v00 particles `N`, Stats `P`; storm: rain slider, automatic boulder waves, frequent lightning, high quality), the hint at the bottom, and the stats overlay (`P`: FPS, worst frame, CPU and GPU per frame, physics, pieces, grass tufts, density). Drawn on the CPU (tiny-skia 0.12.0 for shapes, fontdue 0.9.5 for text, system fonts SF, Georgia, Menlo), redrawn only when something changes, laid over the final image by the GPU. A click on the menu does not move the camera.

Settings as v11: 'High quality' off turns off the bloom and the brazier shadows and renders at half resolution (v11: pixel ratio 1 instead of up to 1.75); frequent lightning every 1.5-4 s; density changes the impact dust and gravel counts. Key change to match v11: `N` is the particle density (it toggled the rain); the rain is set with the slider. 'Replay flythrough' and 'Sound' are not there (no intro, no sound in the native app).

## Hotfix: the cinematic intro (2026-11-27)

The v10 flight is back (user's report): `native/src/intro.rs` ports the 13 keys and their timing (44 s), three.js's centripetal Catmull-Rom curve (`CatmullRomCurve3.getPoint`, per-segment parameter, extrapolated end points) and v10 `shotParam` (ease in on the first segment, out on the last), in real time. Scripted events as v10: strikes at 0.5, 3, 8, 20, 25, 41.5 s, title 1-5 s, a boulder wave at 5 s, the boulder grazing the west corner at 15 s, the one shattering in front at 17.5 s, the temple struck at 36 s. Cinematic bars (11 % of the height, eased over 1.6 s, drawn in the grade pass), the title (light serif capitals, letter-spacing opening from .32 to .5 em over 7 s, fade 2.2 s, soft dark halo), the 'Skip intro ›' pill; the menu, its button and the hint are hidden during the flight, the camera and keys do not respond except `Esc`, and no automatic wave starts. At the end: free roaming from the last shot, a wave in 6-10 s. 'Replay flythrough' in the menu rebuilds the world and replays it. `TEMPLE_NOINTRO=1` and `TEMPLE_SHOT` skip it. The path is the v10 one, checked then against the ground and the stones (`introCheck`: 0 bad points).
