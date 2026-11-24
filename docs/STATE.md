# Current state

Short, living status of the project. Update it every time a phase starts or closes (see `docs/PLAN.md`, section 4).

## Where we are

| | |
|---|---|
| Latest validated version | `v00-base` (tag), folder `~/blender_bake_demo/temple_storm/v00_base/` |
| Phase in progress | None |
| Next phase | Phase 1 — WebGPU foundation (`v01-webgpu`) |
| Public site | https://temple-storm.pages.dev (Cloudflare Pages project `temple-storm`, deployed from `site/` by `.github/workflows/deploy.yml`) |

## Decisions taken

| Date | Phase | Decision |
|---|---|---|
| 2026-11-24 | 1 | Pin three.js **r187** (`three@0.187.0`, released 2026-10-30). |
| 2026-11-24 | 1 | Particle density: **dense, about 10× v00** during impacts (v00 peaks near 8k live particles; target on the order of 80k, tuned by measurement against the frame budget). |
| 2026-11-24 | 1 | WebGPU only, no WebGL fallback. |
| 2026-11-24 | site | Home page hero framing kept as is (title over the render). |

## v00-base contents

- `temple_v00_base.blend` (scenes: StormRuins, BakeDemo, Scene); Blender currently works on this file.
- `storm_ruins.glb` (191 nodes: Terrain + 190 pieces), `storm_ruins.html` (viewer with the GLB embedded), `storm_ruins_v1_backup.html` (same viewer before sound and temple strikes).
- Published copy: `site/v00-base/index.html`, live at https://temple-storm.pages.dev/v00-base/.
- Git: `main` at the `v00-base` tag.

## Closing a phase: website steps

In addition to `docs/PLAN.md` section 4.5:

1. Copy the validated standalone HTML to `site/vNN-name/index.html` (frozen, never edited afterwards; must stay under 25 MiB).
2. In `site/index.html`, set the version's entry to `"status": "live"`, and the next phase's entry to `"next"`. The main call to action always points to the latest live version.
3. Optionally add or refresh illustrations in `site/assets/` (captured from the real scene in Chrome).
4. Push to `main`; the workflow deploys automatically. Check the run and the live page.

## Environment notes

- Serve pages over HTTP: start the Blender-hosted server (`127.0.0.1:8765`, root `~/blender_bake_demo`), then open for example `http://localhost:8765/temple_storm/v00_base/storm_ruins.html`. The Chrome extension cannot open `file://` URLs.
- The server and the Blender connector stop when Blender quits; restart the server after relaunching Blender.
- Large or binary files to GitHub: upload from the Mac with `/opt/homebrew/bin/gh` (signed in as mrnicoco on github.com, scopes `repo`, `workflow`, `read:org`, `gist`). The Claude GitHub MCP Connector app has access to this repository only, and cannot write workflow files (`.github/workflows/`); push those from the Mac.
- The GitHub CLI also holds an expired login for `github.advanced-schema.com`; unrelated to this project.

## Pending maintenance

- `actions/checkout@v4` and `actions/setup-node@v4` run on deprecated Node.js 20; move to newer major versions during Phase 1.

## Known issues carried forward

See the table in `docs/PLAN.md`, section 1.
