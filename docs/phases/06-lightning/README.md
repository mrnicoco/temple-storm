# Phase 6 — Realistic lightning (`v06-lightning`)

Validated on 2026-11-25. Live at https://temple-storm.pages.dev/v06-lightning/

## What was done

- **Stepped leader**: a random walk of 2-4.5 m steps attracted to the target, each step split into three jittered sub-segments (tortuous at every scale), branching (three generations, shorter and fainter). Starts at 75 m; appearance times remapped by x^2.6 over 0.25 s, so the last part, the one on screen, takes most of the time.
- **Return stroke and 2-4 restrikes** over 0.3-1 s along the same channel; branches stay dim; afterimage.
- **Rendering**: camera-facing ribbons (minimum on-screen width), white core 2.2 and bluish halo, additive, bloom without white-out.
- **Lighting**: during a strike the flash comes from the channel's mean direction (the hidden moon's light is moved), sharp shadows away from it; baked moon and sky lightmaps scale with the flash.
- **Temple strikes** every ~20 s on one of the highest capitals. At the return stroke: stone chips, hot cooling sparks, steam and smoke, dust, a hot glow (impact light 250), thunder crack, and a **Lichtenberg scorch** decal (white-hot, then orange veins, then black), projected onto the struck capital and the top drum only; kept until Reset, at most 20. No impulses: the columns stand.
- **Demo** (`?demo`): low angle on the struck column, a `T` strike in slow motion x4 every 12 s. `T` strikes the column, `L` a distant bolt, `C` v05 lightning, `F` the v04 fire flicker. `?demo=brazier` keeps the Phase 5 shot.

## Strike parameters

| | |
|---|---|
| Leader | top 75 m, steps 2-4.5 m (3 jittered sub-segments, jitter 12%), direction 78% toward target + 55% random, branch chance 22% (18% for sub-branches, 3 generations), 0.25 s with x^2.6 remap |
| Strokes | first at contact, then 2-4 restrikes 0.08-0.28 s apart, each `exp(-18 t)` |
| Ribbon | half-width 0.11 m x weight + 0.0011 x distance; core `exp(-28 s^2)` x 2.2, halo `exp(-2.5 s^2)` x 0.9; leader 0.2 x weight + 1.1 x newest steps |
| Impact | 46 chips, 40 sparks (cooling 0.8-2.5), 12 smoke/steam puffs, light 250, scorch hot `exp(-1.4 t)` |
| Rhythm | temple every 17-23 s (demo: 12 s), slow motion x4 for 2.2 s on `T` |

## Measurements (reference Mac, published pages, back to back)

| | v05 | v06 |
|---|---|---|
| Column shot (13, 0.8, 17 -> 3, 10, 0.5) | 62.7 FPS | 61.8 FPS |
| Brazier shot | 59.9 FPS | 58.4 FPS |
| Wide shot | 56.8 FPS | 56.6 FPS |
| Stone close-up | 67.5 FPS | 68.2 FPS |
| During a temple strike | 62.4 FPS | 60.7 FPS, no frame over 50 ms (after the fix) |
| Dense impacts | 59.1 FPS | 59.2 FPS |

Same cost as v05.

## Investigation log

| Finding | Fix |
|---|---|
| Ribbon read as a neon tube, leader as bright as the stroke, long straight steps | Thinner ribbon, faint leader with bright newest steps, three jittered sub-segments per step |
| Leader invisible: the frame shows only the last metres of a 170 m channel | Start at 75 m, time remap x^2.6, demo framed with more sky |
| White-out at the stroke | Impact light 900 -> 250, core 3.2 -> 2.2 |
| Two syntax errors from a trailing comment swallowing the rest of a one-line statement | Comments moved to their own line; check for this pattern |
| 176-183 ms freezes at strikes | Decal projected onto the struck pieces only (not the merged cells), ribbon and scorch materials compiled at warm-up |
| Decal ring at the drum's base | Side projection box shortened |

## Decisions

Temple struck about every 20 s; burns kept until Reset; automatic slow motion on `T` strikes; first review accepted as is.

## Known limitations

- A cooled burn is black on dark stone: seen at the next flash or near a brazier.
- At most 20 burns (oldest removed); each about 26,000 vertices (the eroded stone is dense).
- The flash uses one directional light (the moon's), not a true line light.
- The channel is not occluded by fog or rain volumes (Phase 7).

## Screenshots

- Baseline: `baseline/v05-column-shot.jpg`, `baseline/v05-temple-strike.jpg`
- After: `after/v06-leader-contact.jpg`, `after/v06-return-stroke.jpg`, `after/v06-restrike-branches.jpg`, `after/v06-burn-hot.jpg`, `after/v06-burn-cooling.jpg`, `after/v06-channel-tortuous.jpg`
