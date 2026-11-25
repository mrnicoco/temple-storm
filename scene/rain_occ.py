"""Rain occlusion map (Phase 7): top-down height of the static temple (and braziers), so rain stops under the architraves.

bake(scene, out_dirs) casts rays down on an N x N grid over [-HALF, HALF]^2 (viewer x, z) and stores the highest hit of
any static temple piece or brazier (not the terrain): rain_occ.png (grey, 0..HMAX m) + rain_occ.json (extent, scale).
Viewer convention: u = (x + HALF) / (2 HALF), v = (z + HALF) / (2 HALF), with z = -y_blender.
"""
import bpy, os, json, numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

N, HALF, HMAX = 256, 20.0, 16.0


def bake(scene, out_dirs):
    import lightmap_uv
    dg = bpy.context.evaluated_depsgraph_get()
    verts, polys = [], []
    for o in scene.objects:
        if o.type != 'MESH' or not (lightmap_uv.is_static_piece(o) or o.name.startswith("Brazier_")): continue
        if o.name.startswith(("Static_Found", "Static_Core")): continue
        me = o.evaluated_get(dg).to_mesh(); M = o.matrix_world; base = len(verts)
        verts += [M @ v.co for v in me.vertices]; polys += [[base + i for i in p.vertices] for p in me.polygons]
        o.evaluated_get(dg).to_mesh_clear()
    bvh = BVHTree.FromPolygons(verts, polys)
    H = np.zeros((N, N), np.float32)
    for j in range(N):                                   # j: viewer z
        z = -HALF + 2 * HALF * (j + 0.5) / N
        for i in range(N):                               # i: viewer x
            x = -HALF + 2 * HALF * (i + 0.5) / N
            hit = bvh.ray_cast(Vector((x, -z, 60.0)), Vector((0, 0, -1)))
            if hit[0] is not None: H[j, i] = hit[0].z
    img = bpy.data.images.get("rain_occ") or bpy.data.images.new("rain_occ", N, N, alpha=False)
    img.colorspace_settings.name = 'Non-Color'
    g = np.clip(H / HMAX, 0, 1)
    img.pixels.foreach_set(np.stack([g, g, g, np.ones_like(g)], -1).astype(np.float32).ravel())   # row j = v (bottom-up)
    bk = bpy.data.scenes["GraniteBake"]; bk.view_settings.view_transform = 'Standard'
    st = bk.render.image_settings; st.file_format = 'PNG'; st.color_mode = 'BW'; st.color_depth = '8'
    for d in out_dirs:
        img.save_render(os.path.join(d, "rain_occ.png"), scene=bk)
        json.dump({"half": HALF, "hmax": HMAX, "n": N}, open(os.path.join(d, "rain_occ.json"), "w"))
    return {"covered": float((H > 0).mean()), "max_h": float(H.max())}
