"""Build a version folder (v04 on): OUT/index.html + OUT/assets/ (scene and textures as separate files).

Usage: python tools/build_version.py SRC_DIR OUT_DIR
SRC_DIR holds storm_ruins.glb and the textures (jpg/png). Placeholders stay unfilled, so the viewer fetches
each file from 'assets/'. Every file must stay under 25 MiB (Cloudflare Pages limit per file).
"""
import os, shutil, sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
LIMIT = 25 * 1024 * 1024

src, out = sys.argv[1], sys.argv[2]
assets = os.path.join(out, "assets"); os.makedirs(assets, exist_ok=True)
html = open(os.path.join(ROOT, "web", "viewer_template.html"), encoding="utf-8").read().replace("__ASSET_BASE__", "assets/")
open(os.path.join(out, "index.html"), "w", encoding="utf-8").write(html)
total, files = len(html.encode()), []
for f in sorted(os.listdir(src)):
    if f.endswith((".glb", ".jpg", ".png", ".json")):
        shutil.copy2(os.path.join(src, f), os.path.join(assets, f))
        n = os.path.getsize(os.path.join(assets, f)); total += n; files.append((f, n))
        if n > LIMIT: raise SystemExit(f"{f} is {n / 1e6:.1f} MB, over the 25 MiB per-file limit")
print(f"Wrote {out}: index.html + {len(files)} assets, {total / 1e6:.2f} MB in total, largest {max(n for _, n in files) / 1e6:.2f} MB")
