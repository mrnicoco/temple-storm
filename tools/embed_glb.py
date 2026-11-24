"""Embed a GLB into the viewer template to produce a standalone HTML file.

Usage: python tools/embed_glb.py build/storm_ruins.glb build/storm_ruins.html
"""
import base64, os, sys
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
glb, out = sys.argv[1], sys.argv[2]
tpl = open(os.path.join(ROOT, "web", "viewer_template.html"), encoding="utf-8").read()
assert tpl.count("__GLB__") == 1, "template must contain exactly one __GLB__ placeholder"
html = tpl.replace("__GLB__", base64.b64encode(open(glb, "rb").read()).decode())
open(out, "w", encoding="utf-8").write(html)
print(f"Wrote {out} ({os.path.getsize(out) / 1e6:.2f} MB)")
