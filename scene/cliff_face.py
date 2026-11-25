"""Rock face along the escarpment (Phase 3).

make_all(scene, mat) builds Cliff_Face<k>: one continuous sheet per stretch of the escarpment whose exposed
step is at least 1.5 m (the ravine and the valley edges excluded). The sheet follows the escarpment line
10 cm in front of the terrain's step, from below the talus to the plateau edge, and only protrudes outward
(the stretched terrain step behind is never exposed): limestone beds standing out by different amounts,
rounded bed fronts, bedding grooves, buttresses and recessed sections, chimneys, slanted joints, roughness.
Carved depth goes to "Cav" (darkens grooves and joints in the baked AO). Coordinates: Blender, Z up.
"""
import bpy, math, random, bisect
from mathutils import Vector, noise
import layout

RES = 0.22


def _sstep(a, b, x):
    x = min(1.0, max(0.0, (x - a) / (b - a))); return x * x * (3 - 2 * x)


def _segments(min_step=1.5):
    def exposed(x):
        ye, S = layout.escarpment(x); return S * (1.0 - math.exp(-(x / 8.0) ** 2)) * 0.7
    segs, cur = [], None
    for i in range(-128, 129):
        x = i * 0.5
        if exposed(x) >= min_step: cur = [x, x] if cur is None else [cur[0], x]
        elif cur: segs.append(cur); cur = None
    if cur: segs.append(cur)
    return [s for s in segs if s[1] - s[0] > 3.0]


def _face(name, x0, x1, rnd, seed):
    """Fractured face: the surface is the highest of many tilted rock planes (sharp facets), plus bed steps."""
    cols = []
    nx = int((x1 - x0) / RES) + 1
    for i in range(nx):
        x = x0 + (x1 - x0) * i / (nx - 1)
        ye, _ = layout.escarpment(x)
        dye = (layout.escarpment(x + 0.1)[0] - layout.escarpment(x - 0.1)[0]) / 0.2
        n = Vector((dye, -1.0, 0.0)).normalized()
        zb = layout.height(x, ye - 3.0) - 1.0
        zt = layout.height(x, ye + 0.8) + 0.15
        zfoot = layout.height(x, ye - 1.0)                         # talus surface just in front of the face
        cols.append((x, ye, n, zb, zt, zfoot))
    zmin, zmax = min(c[3] for c in cols), max(c[4] for c in cols)
    # facet seeds on a jittered grid, hashed by cell for neighbour lookup
    SX, SZ = 2.8, 1.8
    seeds = {}
    for ci in range(int((x1 - x0) / SX) + 2):
        for cj in range(int((zmax - zmin) / SZ) + 2):
            xi = x0 + (ci + rnd.uniform(0.1, 0.9)) * SX; zi = zmin + (cj + rnd.uniform(0.1, 0.9)) * SZ
            seeds[(ci, cj)] = (xi, zi, rnd.uniform(0.3, 1.6), rnd.uniform(-0.3, 0.3), rnd.uniform(-0.4, 0.2), rnd.uniform(0.35, 1.1), rnd.uniform(0.3, 0.9))
    beds, z = [], zmin
    while z < zmax + 2:
        beds.append((z, rnd.uniform(0.0, 0.45))); z += rnd.uniform(1.5, 4.0)
    bz = [b[0] for b in beds]
    joints = [(rnd.uniform(x0, x1), rnd.uniform(-0.2, 0.2)) for _ in range(max(1, int((x1 - x0) / 4.0)))]
    nz = int((zmax - zmin) / RES) + 2
    V, C = [], []
    for x, ye, n, zb, zt, zfoot in cols:
        ci = int((x - x0) / SX)
        for k in range(nz):
            z = zb + (zt - zb) * k / (nz - 1)
            cj = int((z - zmin) / SZ)
            P = -1e9
            for di in (-2, -1, 0, 1, 2):
                for dj in (-2, -1, 0, 1, 2):
                    s = seeds.get((ci + di, cj + dj))
                    if not s: continue
                    xi, zi, h, tx, tz, sx, sz = s
                    P = max(P, h + tx * (x - xi) + tz * (z - zi) - sx * abs(x - xi) - sz * abs(z - zi))   # highest plane wins
            P = max(0.0, P)
            zz = z + 0.15 * x * 0.02
            L = max(0, bisect.bisect_right(bz, zz) - 1); P += beds[L][1]                                   # bed steps,
            if L + 1 < len(beds): P += (beds[L + 1][1] - beds[L][1]) * (1.0 - _sstep(0.0, 0.2, bz[L + 1] - zz))   # eased over 20 cm
            P *= 0.45 + 1.1 * (noise.fractal(Vector((x * 0.05, 0.0, seed)), 1.0, 2.0, 3) * 0.5 + 0.5)    # buttresses / recesses
            ch = abs(noise.noise(Vector((x * 0.12, 5.0, seed)))); chim = 1.0 - _sstep(0.04, 0.07, ch)
            P *= 1.0 - 0.8 * chim                                                                          # chimneys (hard-edged)
            jcut = 0.0
            for jx, sl in joints:
                jcut = max(jcut, 1.0 - _sstep(0.08, 0.16, abs(x - jx - sl * (z - zb))))
            P = max(0.0, P - 0.35 * jcut)
            P += (noise.noise(Vector((x * 4.0, z * 4.0, seed))) * 0.5 + 0.5) * 0.05                        # fine grain only
            P *= (1.0 - _sstep(zt - 0.8, zt, z)) * _sstep(zfoot - 0.3, zfoot + 1.5, z)                    # flush at the top, sinks into the talus
            P *= _sstep(x0, x0 + 2.5, x) * (1.0 - _sstep(x1 - 2.5, x1, x))
            V.append(tuple(Vector((x, ye - 0.1, z)) + n * P))
            C.append(min(1.0, jcut + 0.8 * chim))
    F = []
    for i in range(nx - 1):
        for k in range(nz - 1):
            a = i * nz + k; F.append((a, a + 1, a + nz + 1, a + nz))
    me = bpy.data.meshes.new(name); me.from_pydata(V, [], F); me.update()
    f0 = me.polygons[len(F) // 2]
    if f0.normal.y > 0:                                               # make the face look outward (downslope)
        me.flip_normals()
    a = me.color_attributes.new("Cav", 'FLOAT_COLOR', 'POINT')
    for i, c in enumerate(C): a.data[i].color = (c, c, c, 1.0)
    return me, nx * nz


def make_all(scene, mat, seed=31):
    rnd = random.Random(seed); made, info = [], []
    for k, (x0, x1) in enumerate(_segments()):
        name = f"Cliff_Face{k}"
        old = bpy.data.objects.get(name)
        if old: bpy.data.objects.remove(old, do_unlink=True)
        me, nv = _face(name, x0, x1, rnd, seed + k * 7)
        me.materials.append(mat)
        ob = bpy.data.objects.new(name, me); scene.collection.objects.link(ob)
        made.append(ob); info.append({"x": (x0, x1), "verts": nv})
    return made, info
