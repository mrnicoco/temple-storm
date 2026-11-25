"""Drip points (Phase 7.3): where rain running over the beams and capitals drips off their lower edges.

bake(scene, out_dirs): on Block_Beam* and Block_Cap* pieces, downward faces near the piece's outer horizontal outline,
with at least 1.2 m of free space below (ray cast), thinned to 0.3 m spacing. Writes drips.json (viewer x, y, z).
"""
import bpy, os, json
from mathutils import Vector
from mathutils.bvhtree import BVHTree


def bake(scene, out_dirs, spacing=0.3, edge=0.14, clear=1.2):
    import lightmap_uv
    dg = bpy.context.evaluated_depsgraph_get()
    verts, polys, cands = [], [], []
    for o in scene.objects:
        if o.type != 'MESH' or not (lightmap_uv.is_static_piece(o) or o.name.startswith("Brazier_")): continue
        me = o.evaluated_get(dg).to_mesh(); M = o.matrix_world; base = len(verts)
        W = [M @ v.co for v in me.vertices]; verts += W; polys += [[base + i for i in p.vertices] for p in me.polygons]
        if o.name.startswith(("Block_Beam", "Block_Cap")):
            xs = [w.x for w in W]; ys = [w.y for w in W]; x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
            N3 = M.to_3x3()
            for p in me.polygons:
                n = (N3 @ p.normal).normalized()
                if n.z > -0.8: continue
                for vi in p.vertices:
                    w = W[vi]
                    if min(w.x - x0, x1 - w.x, w.y - y0, y1 - w.y) < edge: cands.append(w.copy())
        o.evaluated_get(dg).to_mesh_clear()
    bvh = BVHTree.FromPolygons(verts, polys)
    keep = []
    for c in cands:
        hit = bvh.ray_cast(c + Vector((0, 0, -0.02)), Vector((0, 0, -1)))
        if hit[0] is not None and (c.z - hit[0].z) < clear: continue
        if any((c - k).length < spacing for k in keep): continue
        keep.append(c)
    pts = [[round(k.x, 3), round(k.z - 0.01, 3), round(-k.y, 3)] for k in keep]
    for d in out_dirs: json.dump({"points": pts}, open(os.path.join(d, "drips.json"), "w"))
    return {"candidates": len(cands), "points": len(pts)}
