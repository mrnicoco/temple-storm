# Current state

Short, living status of the project. Update it every time a phase starts or closes (see `docs/PLAN.md`, section 4).

## Where we are

| | |
|---|---|
| Latest validated version | `v00-base` (tag), folder `~/blender_bake_demo/temple_storm/v00_base/` |
| Phase in progress | None |
| Next phase | Phase 1 — WebGPU foundation (`v01-webgpu`) |
| Open decisions for the next phase | three.js version to pin; particle budgets |
| Public site | Cloudflare Pages project `temple-storm`, deployed from `site/` by `.github/workflows/deploy.yml` |

## v00-base contents

- `temple_v00_base.blend` (scenes: StormRuins, BakeDemo, Scene); Blender currently works on this file.
- `storm_ruins.glb` (191 nodes: Terrain + 190 pieces), `storm_ruins.html` (viewer with the GLB embedded), `storm_ruins_v1_backup.html` (same viewer before sound and temple strikes).
- Published copy: `site/v00-base/index.html`.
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
- Large or binary files to GitHub: upload from the Mac with `/opt/homebrew/bin/gh` (signed in as mrnicoco on github.com). The Claude GitHub MCP Connector app has access to this repository only, and cannot write workflow files (`.github/workflows/`); push those from the Mac too.
- The GitHub CLI also holds an expired login for `github.advanced-schema.com`; unrelated to this project.

## Known issues carried forward

See the table in `docs/PLAN.md`, section 1.
