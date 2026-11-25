"""Occupancy grid of the static temple (Phase 7.2): light visibility for the froxel volumetric fog.

bake(scene, out_dirs) samples a 3D grid (NX x NY x NZ voxels of VOX m) over the temple area and marks a voxel full when a
static temple piece or brazier surface passes within RAD of its centre. Written as a 2D atlas PNG (NY slices stacked
vertically, each NX x NZ; viewer x -> columns, viewer z -> rows) + occ3d.json (origin, voxel size, dims).
Viewer coordinates: x = x_b, y = z_b, z = -y_b.
"""
import bpy, os, json, numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

NX, NY, NZ, VOX, RAD = 100, 30, 100, 0.4, 0.3
ORIGIN = (-20.0, -1.0, -20.0)          # viewer x, y, z of the grid's corner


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
    occ = np.zeros((NY, NZ, NX), np.float32)
    for j in range(NY):
        y = ORIGIN[1] + VOX * (j + 0.5)
        for k in range(NZ):
            z = ORIGIN[2] + VOX * (k + 0.5)
            for i in range(NX):
                x = ORIGIN[0] + VOX * (i + 0.5)
                hit = bvh.find_nearest(Vector((x, -z, y)), RAD)
                if hit[0] is not None: occ[j, k, i] = 1.0
    atlas = occ.reshape(NY * NZ, NX)                 # slice j occupies rows j*NZ .. j*NZ+NZ-1 (top-down in the file)
    img = bpy.data.images.get("occ3d") or bpy.data.images.new("occ3d", NX, NY * NZ, alpha=False)
    img.colorspace_settings.name = 'Non-Color'
    flipped = atlas[::-1]                            # Blender stores rows bottom-up: flip so the file reads top-down
    img.pixels.foreach_set(np.stack([flipped] * 3 + [np.ones_like(flipped)], -1).astype(np.float32).ravel())
    bk = bpy.data.scenes["GraniteBake"]; bk.view_settings.view_transform = 'Standard'
    st = bk.render.image_settings; st.file_format = 'PNG'; st.color_mode = 'BW'; st.color_depth = '8'
    for d in out_dirs:
        img.save_render(os.path.join(d, "occ3d.png"), scene=bk)
        json.dump({"dims": [NX, NY, NZ], "voxel": VOX, "origin": list(ORIGIN), "layout": "rows: slice y (top first), each slice NZ rows of NX columns; file row 0 = slice 0, z index 0"},
                  open(os.path.join(d, "occ3d.json"), "w"), indent=1)
    return {"full_fraction": float(occ.mean()), "full": int(occ.sum())}
