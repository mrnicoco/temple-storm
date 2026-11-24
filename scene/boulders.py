"""Limestone boulder library (Phase 2, prepares Phase 8 fracturing).

make_all(scene) creates Boulder_A .. Boulder_H: unit-radius, weathered limestone boulders
(lumpy base shape, worn flats, sedimentary bedding grooves, karst pits, cracks, fine roughness),
parked far outside the playing area. The viewer uses them as templates and scales them at spawn.
Blender coordinates: Z up (bedding is roughly horizontal).
"""
import bpy, bmesh, math, random
from mathutils import Vector, noise

NAMES = "ABCDEFGH"


def _boulder_mesh(name, seed):
    rnd = random.Random(seed)
    sd = Vector((seed * 1.37, seed * 2.11, seed * 0.53))
    bm = bmesh.new()
    bmesh.ops.create_icosphere(bm, subdivisions=5, radius=1.0)     # 5120 faces, ~5 cm spacing
    ax = Vector((rnd.uniform(0.9, 1.15), rnd.uniform(0.95, 1.12), rnd.uniform(0.66, 0.86)))
    planes = []
    for _ in range(rnd.randint(2, 4)):
        d = Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-1, 1))).normalized()
        planes.append((d, rnd.uniform(0.6, 0.82)))
    planes.append((Vector((0, 0, -1)), rnd.uniform(0.5, 0.62)))            # flattened underside
    # 1. base shape: big lumps, ellipsoid, softly worn flats
    for v in bm.verts:
        n = v.co.normalized()
        r = 1 + 0.26 * noise.fractal(n * 1.2 + sd, 1.0, 2.0, 3) + 0.07 * noise.noise(n * 3.5 + sd)
        p = Vector((n.x * ax.x, n.y * ax.y, n.z * ax.z)) * r
        for d, o in planes:
            h = p.dot(d) - o
            if h > 0: p -= d * h * 0.85
        v.co = p
    bm.normal_update()
    # 2. surface detail, pushed inward along the normals
    layer_dir = Vector((rnd.uniform(-0.25, 0.25), rnd.uniform(-0.25, 0.25), 1.0)).normalized()
    layer_f = rnd.uniform(8.0, 13.0)
    cracks = []
    for _ in range(rnd.randint(1, 2)):
        d = Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-0.4, 0.4))).normalized()
        cracks.append((d, rnd.uniform(-0.35, 0.35)))
    moves = []
    for v in bm.verts:
        p, nrm = v.co.copy(), v.normal.copy()
        dd = 0.0
        t = p.dot(layer_dir) * layer_f + noise.noise(p * 2.0 + sd) * 1.6     # bedding: thin, wavy grooves
        dd += max(0.0, math.cos(t * math.pi)) ** 8 * 0.028
        for scale, depth, rad in ((5.5, 0.035, 0.28), (13.0, 0.014, 0.3)):  # karst pits, two sizes
            dist = noise.voronoi(p * scale + sd, distance_metric='DISTANCE')[0][0]
            dd += max(0.0, 1.0 - dist / rad) ** 2 * depth
        for d, o in cracks:                                                 # one or two cracks
            dist = abs(p.dot(d) - o + noise.noise(p * 3.0 + sd) * 0.15)
            if dist < 0.025: dd += (1.0 - dist / 0.025) * 0.04
        dd += (noise.noise(p * 26.0 + sd) * 0.5 + 0.5) * 0.007              # fine roughness
        moves.append((v, nrm, dd))
    for v, nrm, dd in moves:
        v.co -= nrm * dd
    cavity = [min(1.0, dd / 0.035) for v, nrm, dd in moves]          # how deep each vertex was carved
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me); bm.free()
    cav = me.color_attributes.new("Cav", 'FLOAT_COLOR', 'POINT')
    for i, c in enumerate(cavity): cav.data[i].color = (c, c, c, 1.0)
    for poly in me.polygons: poly.use_smooth = True
    return me


def make_all(scene, start=Vector((220.0, 220.0, 0.0)), spacing=6.0):
    coll = scene.collection
    made = []
    for i, letter in enumerate(NAMES):
        name = f"Boulder_{letter}"
        old = bpy.data.objects.get(name)
        if old: bpy.data.objects.remove(old, do_unlink=True)
        me = _boulder_mesh(name, 1000 + i * 37)
        ob = bpy.data.objects.new(name, me)
        ob.location = start + Vector((i * spacing, 0.0, 0.0))
        coll.objects.link(ob)
        made.append(ob)
    return made
