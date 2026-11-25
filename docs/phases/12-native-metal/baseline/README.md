# Phase 12 baseline (v11-daybreak, web, Chrome WebGPU, Apple M1 Pro)

Reference figures from the v11 close; they will be re-measured back to back with the first native frames.

| Shot | Camera → target | v11 FPS |
|---|---|---|
| Low | [-15,0.7,13] → [-5,1.6,2] | ~37 |
| Wide | [26,12,30] → [0,2.5,0] | ~38.6 |
| Plaza | [4.5,2,12] → [6,2.4,60] | ~60 |
| Night vs day | — | equal, ~38-39 |

Main costs in the browser: SSR ~7.5 ms, stone scar loop ~3 ms, grass ~2.5 ms.
Machine at start: macOS 26.6.2, Apple M1 Pro 16-core GPU, Metal 4, Swift 6.4, Command Line Tools only (no Xcode), no Rust, 12 GB free disk.
