"""Embed a GLB, and the textures the viewer expects, into the viewer template.

Usage: python tools/embed_glb.py SCENE.glb OUT.html [--tex DIR]

Textures are read from DIR (default: the folder of the GLB). Each placeholder present
in the template must have its file; placeholders absent from the template are ignored,
so older templates still build.
"""
import base64, os, sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
TEXTURES = {                       # placeholder -> file name
    "__TEX_GRANITE__": "granite_color.jpg",
    "__TEX_GRANITE_RH__": "granite_rh.jpg",
    "__TEX_WEATHER__": "weather.jpg",
    "__TEX_LIME__": "limestone_color.jpg",
    "__TEX_LIME_RH__": "limestone_rh.jpg",
}

args = sys.argv[1:]
texdir = None
if "--tex" in args:
    i = args.index("--tex"); texdir = args[i + 1]; del args[i:i + 2]
glb, out = args
texdir = texdir or os.path.dirname(os.path.abspath(glb))
b64 = lambda p: base64.b64encode(open(p, "rb").read()).decode()

html = open(os.path.join(ROOT, "web", "viewer_template.html"), encoding="utf-8").read()
assert html.count("__GLB__") == 1, "template must contain exactly one __GLB__ placeholder"
html = html.replace("__GLB__", b64(glb))
for ph, name in TEXTURES.items():
    if ph in html:
        path = os.path.join(texdir, name)
        if not os.path.exists(path): raise SystemExit(f"missing texture for {ph}: {path}")
        html = html.replace(ph, b64(path))
tmp = out + ".tmp"
open(tmp, "w", encoding="utf-8").write(html); os.replace(tmp, out)
print(f"Wrote {out} ({os.path.getsize(out) / 1e6:.2f} MB)")
