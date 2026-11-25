"""Rock detail height map from a real scan (Phase 3).

bake(out_dirs) imports the Poly Haven "mountainside" scan (CC0, assets/polyhaven), casts rays at its front over an
8 x 8 m window (512 x 512), keeps the detail (high-pass: broad shape removed), normalizes it robustly and writes cliff_detail_h.png (greyscale, Non-Color). The escarpment face tiles it mirrored (seamless by construction).
"""
import bpy, os, io, contextlib, numpy as np
from mathutils import Vector, Matrix
from mathutils.bvhtree import BVHTree

ASSETS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "polyhaven")
R = 512


def _blur(a, r):
    out = a.copy()
    for _ in range(3):
        for ax in (0, 1):
            pad = np.pad(out, [(r + 1, r) if k == ax else (0, 0) for k in (0, 1)], mode="wrap")
            c = np.cumsum(pad, axis=ax)
            out = (np.take(c, range(2 * r + 1, c.shape[ax]), axis=ax) - np.take(c, range(0, c.shape[ax] - 2 * r - 1), axis=ax)) / (2 * r + 1)
    return out


def bake(out_dirs, aid="mountainside", window=((-4.0, 4.0), (1.0, 9.0))):
    before = set(bpy.data.objects)
    with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        bpy.ops.import_scene.gltf(filepath=os.path.join(ASSETS, aid, f"{aid}_2k.gltf"))
    new = [o for o in bpy.data.objects if o not in before]
    o = next(o for o in new if o.type == 'MESH')
    dg = bpy.context.evaluated_depsgraph_get()
    bvh = BVHTree.FromObject(o, dg)
    Mi = o.matrix_world.inverted(); M3 = Mi.to_3x3()
    (x0, x1), (z0, z1) = window
    H = np.full((R, R), np.nan)
    for j in range(R):
        z = z0 + (z1 - z0) * (j + 0.5) / R
        for i in range(R):
            x = x0 + (x1 - x0) * (i + 0.5) / R
            hit = bvh.ray_cast(Mi @ Vector((x, -20.0, z)), (M3 @ Vector((0.0, 1.0, 0.0))).normalized())
            if hit[0] is not None: H[j, i] = -(o.matrix_world @ hit[0]).y      # how far the rock stands out
    for e in new: bpy.data.objects.remove(e, do_unlink=True)
    miss = np.isnan(H).mean()
    H = np.where(np.isnan(H), np.nanmean(H), H)
    D = H - _blur(H, int(R * 1.5 / 8.0))                                  # keep detail below ~1.5 m
    lo, hi = np.percentile(D, 0.5), np.percentile(D, 99.5)                # robust range: no clipped plateaus
    T = np.clip((D - lo) / max(hi - lo, 1e-6), 0.0, 1.0)                  # tiled mirrored in the viewer: seamless by construction
    img = bpy.data.images.get("cliff_detail_h") or bpy.data.images.new("cliff_detail_h", R, R, alpha=False)
    img.colorspace_settings.name = 'Non-Color'
    img.pixels.foreach_set(np.stack([T, T, T, np.ones_like(T)], -1).astype(np.float32).ravel())
    bakesc = bpy.data.scenes["GraniteBake"]; bakesc.view_settings.view_transform = 'Standard'
    st = bakesc.render.image_settings; st.file_format = 'PNG'; st.color_mode = 'BW'; st.color_depth = '8'
    for d in out_dirs: img.save_render(os.path.join(d, "cliff_detail_h.png"), scene=bakesc)
    return {"miss_fraction": round(float(miss), 3), "detail_range_m": round(float(np.ptp(D)), 2)}
