"""Antique bronze braziers (Phase 5.2).

make(collection, name, location) builds one brazier as three objects: <name>_Bowl (lathed basin with flat lip, bead,
hammered dents and two ring handles), <name>_Stand (three S-curved tapered legs ending in lion paws, a binding ring,
brackets under the bowl) and <name>_Coals (a lumpy bed of coals). Dimensions match the viewer's previous braziers:
lip top at 1.47 m, coals near 1.36 m. A per-vertex colour "BrMask" carries R = 1 (AO is baked later), G = soot
(inside of the bowl and lip), B = part (0 bowl, 0.5 stand, 1 coals) for the viewer's bronze shader.
"""
import bpy, bmesh, math
from mathutils import Vector, noise

BOWL_Z = 1.12            # bowl underside
PROFILE = [  # (r, z) from the boss under the bottom, up the outside (two beaded bands), over the lip, down the inside
    (0.0, -0.035), (0.07, -0.035), (0.10, -0.005), (0.18, 0.006), (0.34, 0.042), (0.47, 0.12),
    (0.53, 0.175), (0.548, 0.185), (0.552, 0.198), (0.545, 0.21),          # lower bead
    (0.585, 0.25), (0.60, 0.262), (0.604, 0.272), (0.598, 0.282),           # upper bead
    (0.615, 0.29), (0.70, 0.302), (0.722, 0.322), (0.705, 0.345),           # lip
    (0.64, 0.352), (0.59, 0.33), (0.535, 0.245), (0.45, 0.16), (0.31, 0.083), (0.15, 0.048), (0.0, 0.042)]
INSIDE_FROM = 18         # profile index where the inside (soot) begins


def _mask(me, fn):
    ca = me.color_attributes.new("BrMask", 'FLOAT_COLOR', 'POINT')
    for v, d in zip(me.vertices, ca.data): d.color = (*fn(v), 1.0)


def _densify(prof, n=3):
    """Subdivide each profile segment n times (finer rings for the hammered dents); keep each point's source segment."""
    out = []
    for i in range(len(prof) - 1):
        (r0, z0), (r1, z1) = prof[i], prof[i + 1]
        for k in range(n): out.append(((r0 + (r1 - r0) * k / n, z0 + (z1 - z0) * k / n), i))
    out.append((prof[-1], len(prof) - 1)); return out


def _bowl(name, seg=128, seed=1.0):
    """Lathed basin. Returns (mesh, inside flags per vertex)."""
    bm = bmesh.new(); rings = []; inside = []
    dense = _densify(PROFILE)
    for (r, z), src in dense:
        if r == 0:
            rings.append([bm.verts.new((0, 0, z + BOWL_Z))]); inside.append(src >= INSIDE_FROM)
            continue
        ring = []
        for i in range(seg):
            a = 2 * math.pi * i / seg
            ring.append(bm.verts.new((r * math.cos(a), r * math.sin(a), z + BOWL_Z))); inside.append(src >= INSIDE_FROM)
        rings.append(ring)
    for k in range(len(rings) - 1):
        A, B = rings[k], rings[k + 1]
        for i in range(seg):
            j = (i + 1) % seg
            if len(A) == 1: bm.faces.new((A[0], B[i], B[j]))
            elif len(B) == 1: bm.faces.new((A[i], B[0], A[j]))
            else: bm.faces.new((A[i], B[i], B[j], A[j]))
    bm.normal_update()
    if rings[0][0].normal.z > 0: bmesh.ops.reverse_faces(bm, faces=bm.faces)   # outside must face out: the boss points down
    # hammered dents on both faces (not on the lip and beads)
    for v, ins in zip(bm.verts, inside):
        p = v.co; z = p.z - BOWL_Z
        if 0.17 < z < 0.36 and not ins: continue
        d = (noise.noise(p * 24 + Vector((seed, 0, 0))) * 0.5 + 0.5) ** 2
        v.co -= v.normal * 0.005 * d
    bm.normal_update()
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free()
    return me, inside


def _sweep(bm, pts, radii, sides=12):
    """Tube along points with per-point radius; returns nothing (adds to bm)."""
    rings = []
    for i, p in enumerate(pts):
        t = (pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)]).normalized()
        a = t.orthogonal().normalized(); b = t.cross(a)
        rings.append([bm.verts.new(p + (a * math.cos(2 * math.pi * k / sides) + b * math.sin(2 * math.pi * k / sides)) * radii[i]) for k in range(sides)])
    for i in range(len(rings) - 1):
        for k in range(sides):
            l = (k + 1) % sides
            bm.faces.new((rings[i][k], rings[i][l], rings[i + 1][l], rings[i + 1][k]))
    bm.faces.new(rings[0][::-1]); bm.faces.new(rings[-1])


def _catmull(ctrl, n):
    out = []
    P = [ctrl[0]] + ctrl + [ctrl[-1]]
    for s in range(len(ctrl) - 1):
        p0, p1, p2, p3 = P[s], P[s + 1], P[s + 2], P[s + 3]
        for k in range(n):
            t = k / n
            out.append(0.5 * ((2 * p1) + (-p0 + p2) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t + (-p0 + 3 * p1 - 3 * p2 + p3) * t ** 3))
    out.append(ctrl[-1]); return out


def _stand(name):
    bm = bmesh.new()
    for k in range(3):
        a = 2 * math.pi * k / 3 + math.pi / 6
        u = Vector((math.cos(a), math.sin(a), 0))
        ctrl = [u * r + Vector((0, 0, z)) for r, z in ((0.44, 0.10), (0.52, 0.38), (0.40, 0.72), (0.33, 0.95), (0.40, BOWL_Z + 0.06))]
        pts = _catmull(ctrl, 8)
        radii = [0.052 - 0.02 * i / (len(pts) - 1) for i in range(len(pts))]          # sturdy cast-bronze legs
        _sweep(bm, pts, radii)
        # lion paw: a pad and three toes
        foot = u * 0.47 + Vector((0, 0, 0.065))
        for c, s in [(foot, (0.1, 0.1, 0.065))] + [(foot + (u * 0.075 + u.cross(Vector((0, 0, 1))) * o) + Vector((0, 0, -0.02)), (0.045, 0.045, 0.04)) for o in (-0.06, 0.0, 0.06)]:
            geom = bmesh.ops.create_uvsphere(bm, u_segments=12, v_segments=8, radius=1.0)
            for v in geom["verts"]: v.co = Vector((v.co.x * s[0], v.co.y * s[1], v.co.z * s[2])) + c
        # bracket under the bowl
        geom = bmesh.ops.create_cube(bm, size=1.0)
        top = u * 0.40 + Vector((0, 0, BOWL_Z + 0.06))
        for v in geom["verts"]: v.co = Vector((v.co.x * 0.08, v.co.y * 0.08, v.co.z * 0.05)) + top
    geom = bmesh.ops.create_circle(bm, cap_ends=False, segments=48, radius=0.465)
    ring_pts = [v.co.copy() + Vector((0, 0, 0.40)) for v in geom["verts"]]
    bmesh.ops.delete(bm, geom=geom["verts"], context='VERTS')
    _sweep(bm, ring_pts + [ring_pts[0]], [0.02] * (len(ring_pts) + 1), sides=8)
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free(); return me


def _handles(bm):
    for a in (0.0, math.pi):
        c = Vector((math.cos(a) * 0.77, math.sin(a) * 0.77, BOWL_Z + 0.27))
        geom = bmesh.ops.create_circle(bm, cap_ends=False, segments=24, radius=0.065)
        pts = []
        for v in geom["verts"]:
            q = v.co.copy(); pts.append(Vector((q.x * math.cos(a), q.x * math.sin(a), q.y)) + c)
        bmesh.ops.delete(bm, geom=geom["verts"], context='VERTS')
        _sweep(bm, pts + [pts[0]], [0.011] * (len(pts) + 1), sides=8)


def _coals(name, seed=3.0):
    bm = bmesh.new()
    bmesh.ops.create_grid(bm, x_segments=40, y_segments=40, size=0.56)
    for v in list(bm.verts):
        r = math.hypot(v.co.x, v.co.y)
        if r > 0.56: bm.verts.remove(v); continue
        lump = noise.cell(Vector((v.co.x * 14, v.co.y * 14, seed)))
        z = 0.15 + 0.07 * (1 - (r / 0.56) ** 2) + 0.03 * lump                          # domed bed of lumps
        # stay inside the bowl: the inner wall's radius at this height, minus a margin
        rin = next((PROFILE[i][0] + (PROFILE[i + 1][0] - PROFILE[i][0]) * (z - PROFILE[i][1]) / (PROFILE[i + 1][1] - PROFILE[i][1])
                    for i in range(INSIDE_FROM, len(PROFILE) - 1) if PROFILE[i + 1][1] <= z <= PROFILE[i][1]), 0.5)
        if r > rin - 0.03 and r > 1e-6: k = (rin - 0.03) / r; v.co.x *= k; v.co.y *= k
        v.co.z = BOWL_Z + z
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free(); return me


def make(collection, name, location):
    objs = []
    bme, inside = _bowl(name + "_Bowl")
    nb = len(inside)
    bm = bmesh.new(); bm.from_mesh(bme); _handles(bm); bm.to_mesh(bme); bm.free()
    nin = len(PROFILE)
    def bowl_mask(v):
        ins = v.index < nb and inside[v.index]
        lip = v.index < nb and not ins and v.co.z - BOWL_Z > 0.33        # soot reaches over the lip
        return (1.0, 1.0 if ins else (0.5 if lip else 0.0), 0.0)
    _mask(bme, bowl_mask)
    sme = _stand(name + "_Stand"); _mask(sme, lambda v: (1.0, 0.0, 0.5))
    cme = _coals(name + "_Coals"); _mask(cme, lambda v: (1.0, 1.0, 1.0))
    for me, suffix in ((bme, "_Bowl"), (sme, "_Stand"), (cme, "_Coals")):
        for p in me.polygons: p.use_smooth = True
        ob = bpy.data.objects.new(name + suffix, me); ob.location = location; collection.objects.link(ob); objs.append(ob)
    return objs
