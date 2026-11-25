# Phase 12 — Native Metal port (`v12-native-metal`)

In progress. See `docs/PLAN.md`, Phase 12, and `baseline/`.

## 12.1 Toolchain and skeleton

**Toolchain.** Xcode 27.2 (27B52) with the Metal toolchain 27.2 (downloadable component); Rust 1.100.0 stable (rustup, `~/.cargo`). Crates: `winit` 0.30.13, `objc2` 0.6.5, `objc2-metal` / `objc2-quartz-core` / `objc2-app-kit` / `objc2-foundation` / `objc2-core-foundation` 0.3.2, `raw-window-handle` 0.6.2.

**Investigation log.**
- `xcodebuild` and Xcode.app failed to load (`Symbol not found: _XPCTypeBool` in `CoreDevice`): the system packages were still those of Xcode 16.1 (Nov 2024). Fixed by installing the four packages from `Xcode.app/Contents/Resources/Packages` with `installer` (XcodeSystemResources now 27.2).
- The first native run never drew: winit did not deliver a first `RedrawRequested`. Fixed by requesting a redraw in `resumed` and in `about_to_wait`.

**Skeleton.** `native/` opens a 1280×720 window backed by a `CAMetalLayer` (BGRA8, framebuffer-only), clears it every frame, and shows FPS, CPU frame time and GPU time (command buffer `GPUStartTime`/`GPUEndTime`) in the title. `Esc` quits. `TEMPLE_EXIT_AFTER=N` quits after N s and prints a JSON summary.

**Device report (M1 Pro).** Apple7 yes, Apple8/Apple9 no, Metal3 yes, ray tracing supported (no dedicated unit), argument buffers tier 2, 1024 threads per threadgroup.

**Measurement.** Empty frame: 121.9 FPS (display at 120 Hz, vsync), GPU 0.044 ms.
