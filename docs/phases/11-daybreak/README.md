# Phase 11 — Daybreak (`v11-daybreak`)

Validated on 2026-11-25. Live at https://temple-storm.pages.dev/v11-daybreak/

## What was done

A day/night toggle (menu button **Daybreak** / **Back to the storm**, key `Y`). One state t from 0 (storm night) to 1 (morning after the storm) moves at constant speed over 20 s toward its target; every element follows its own curve of t, so the sunset is the sunrise played backwards:

- rain stops in the first quarter; storm clouds thin and part (sky cloud coverage);
- the sun rises east-south-east from -10 to 28 degrees: the moon light becomes the sun (direction, warm colour, intensity 6) and keeps its 2048 shadow map, so the columns cast shadows; the baked moon component is faded out (it comes from the wrong side by day) and the baked sky fill follows the daylight sky; exposure 1.3 to 0.75;
- pink dawn: the sky, a warm glow on the sun's side and the fog colour (which drives the height fog, the froxel grid and the low sky) turn pink between a quarter and three quarters of the way;
- morning mist: thick and low first, then lifting and thinning; the sun lights the mist in the froxel grid (shafts between the columns);
- the braziers die out (flames, light and baked glow) with rising grey smoke; the ground stays wet and the puddles reflect the sky; the wind in the grass calms;
- calm by day: no automatic lightning or boulder waves (boulders can still be thrown by hand).

## Measurements (published page, same session)

| | Night | Day |
|---|---|---|
| Low-angle shot | 38.0 FPS | 38.5 FPS |
| Wide shot | 39.3 FPS | 38.4 FPS |

## Investigation log

| Finding | Fix |
|---|---|
| `DAY` read by the first volumetric fill before its declaration | Declared with the sky uniforms |
| First day: grey, flat, overcast | Sun 3.2 to 6, sky fill 1.6 to 0.9, exposure 0.6 to 0.75, daytime haze halved, warmer sun |

## Decisions

Morning after the storm; ~20 s sunrise and sunset then storm; braziers die out with smoke; calm by day; toggle in the menu and `Y`.

## Known limitations

- The stone's baked lighting was computed for the night (moonlight, cool); by day its sky fill is the same baked light, scaled.
- The day sun keeps a fixed path (east-south-east to 28 degrees).

## Screenshots

`after/v11-dawn-mist.jpg`, `after/v11-mist-lifting.jpg`, `after/v11-dawn-columns.jpg`, `after/v11-day-wide.jpg`, `after/v11-day-shadows.jpg`
