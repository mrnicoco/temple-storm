"""Erode the ruin pieces of the StormRuins scene (Phase 2, step A).

Run inside Blender after scene/build_scene.py has built the scene:
    exec(open("scene/erode.py").read())   or   import erode; erode.erode_all()

Every displacement is inward only, so a piece never grows beyond its original box or
cylinder: the viewer's physics colliders (taken from each piece's bounding box) stay valid.
"""
import bpy, bmesh, math, zlib
from mathutils import Vector, noise


def _seed(name):
    s = zlib.crc32(name.encode()) & 0xffff
    return Vector((s * 0.37, s * 0.71, s * 0.13))


def _sstep(a, b, t):
    t = max(0.0, min(1.0, (t - a) / (b - a)))
    return t * t * (3 - 2 * t)


def _subdivide(bm, target):
    """Split every edge longer than target, grouping edges by their number of cuts."""
    groups = {}
    for e in bm.edges:
        cuts = int(math.ceil(e.calc_length() / target)) - 1
        if cuts > 0: groups.setdefault(min(cuts, 12), []).append(e)
    for cuts, edges in sorted(groups.items(), reverse=True):
        edges = [e for e in edges if e.is_valid]
        if edges: bmesh.ops.subdivide_edges(bm, edges=edges, cuts=cuts, use_grid_fill=True)


def erode_piece(ob, kind, strength=1.0, target=0.07):
    me = ob.data
    bm = bmesh.new(); bm.from_mesh(me)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    _subdivide(bm, target)
    bm.normal_update()
    lo = Vector((min(v.co.x for v in bm.verts), min(v.co.y for v in bm.verts), min(v.co.z for v in bm.verts)))
    hi = Vector((max(v.co.x for v in bm.verts), max(v.co.y for v in bm.verts), max(v.co.z for v in bm.verts)))
    c, half = (lo + hi) / 2, (hi - lo) / 2
    sd = _seed(ob.name)
    tread_front = float(ob.get("tread_front", 0.0)) > 0.5
    k = strength
    corner_cut = {}                                   # one random break depth per corner
    moves = []
    for v in bm.verts:
        p = v.co - c
        if kind == "drum":
            radial = half.x - math.hypot(p.x, p.y)
            cap = half.z - abs(p.z)
            on_cap = abs(v.normal.z) > 0.5
            edge = radial if on_cap else cap
            corner = 1.0
        else:
            q = sorted((half.x - abs(p.x), half.y - abs(p.y), half.z - abs(p.z)))
            edge, corner = q[1], q[2]
        # slightly rounded, crumbling edges (tight radius: weathered granite breaks, it does not melt)
        R = 0.015 * k
        d = R * (1 - edge / R) ** 2 if edge < R else 0.0
        crumble = noise.noise(p * 9.0 + sd) * 0.5 + 0.5
        d += (1 - _sstep(0.0, 0.06, edge)) * crumble * 0.018 * k
        # chips: discrete bites taken out along the edges
        chip = _sstep(0.30, 0.42, noise.noise(p * 4.2 + sd * 1.3))        # steep-walled bites
        d += chip * (1 - _sstep(0.0, 0.12, edge)) * 0.08 * k
        # broken corners on blocks
        if kind != "drum" and corner < 0.22:
            key = (p.x > 0, p.y > 0, p.z > 0)
            if key not in corner_cut:
                r = noise.noise(sd + Vector((key[0] * 3.1, key[1] * 5.3, key[2] * 7.7)))
                corner_cut[key] = max(0.0, r) * 0.22 * k
            d += corner_cut[key] * (1 - corner / 0.22) ** 1.5
        # broad hollows on faces and fine pitting
        d += (noise.fractal(p * 0.9 + sd * 0.7, 1.0, 2.0, 3) * 0.5 + 0.5) * 0.035 * k
        if kind == "drum" and not on_cap:
            # flute arrises (ridges) crumble first
            u = (math.atan2(p.y, p.x) / (2 * math.pi) * 20.0) % 1.0
            arris = 1.0 - math.sin(math.pi * u)
            d += arris ** 3 * (noise.noise(p * 3.0 + sd * 0.4) * 0.5 + 0.5) * 0.018 * k
        d += max(0.0, noise.noise(p * 16.0 + sd * 2.1) - 0.45) * 0.035 * k
        if tread_front and v.normal.z > 0.5:
            # footsteps: a dish centred on the stair axis, deepest mid-tread
            xw = (ob.matrix_world @ v.co).x
            d += 0.06 * math.exp(-(xw / 3.0) ** 2) * max(0.0, 1.0 - (p.y / max(half.y, 1e-3)) ** 2)
        moves.append((v, v.normal.copy(), d))
    for v, n, d in moves:
        v.co -= n * d
    bm.to_mesh(me); bm.free()
    me.update()
    return len(me.polygons)


def erode_all(scene_name="StormRuins"):
    sc = bpy.data.scenes[scene_name]
    stats = {"pieces": 0, "faces": 0}
    for ob in sc.objects:
        if ob.type != "MESH": continue
        n = ob.name
        if n.startswith("Drum_"):
            stats["faces"] += erode_piece(ob, "drum", 1.0, 0.07)
        elif n.startswith("Block_"):
            stats["faces"] += erode_piece(ob, "block", 1.0, 0.07)
        elif n.startswith(("Static_Slab", "Static_Tread")):
            stats["faces"] += erode_piece(ob, "block", 1.0, 0.1)
        elif n.startswith(("Static_Found", "Static_Core")):
            continue
        elif n.startswith("Static_") and not n.startswith("Static_Step"):
            stats["faces"] += erode_piece(ob, "block", 1.6, 0.2)
        else:
            continue
        stats["pieces"] += 1
        for poly in ob.data.polygons: poly.use_smooth = True
    return stats
