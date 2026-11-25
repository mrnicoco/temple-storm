"""Continuous escarpment face (Phase 3).

make_all(scene, mat) builds Escarp_Face<k> sheets along the escarpment, sewn to the ground:
- bottom rows start 60 cm below the simulated talus surface (terrain_fine.LAST_TALUS): the scree buries the foot;
- top rows curl back over the plateau edge and sink into the ground: the rim flows into the plateau;
- smooth relief only (soft bedding, buttresses, rounded joints), fading at the ends;
- attribute "Blend" per vertex: R unused, G = closeness to the talus, B = closeness to the plateau rim
  (the viewer blends the cliff's look into the ground there). Coordinates: Blender, Z up.
"""
import bpy, math, numpy as np
from mathutils import Vector, noise
import layout, terrain_fine

RES = 0.25


def _sstep(a, b, x):
    x = min(1.0, max(0.0, (x - a) / (b - a))); return x * x * (3 - 2 * x)


def _ground(x, y):
    """Terrain height including the simulated talus (bilinear on the fine grid)."""
    h = layout.height(x, y)
    T = terrain_fine.LAST_TALUS
    if T is None: return h
    n = T.shape[0]; gi = min(max((x + 65) / 130 * (n - 1), 0), n - 1.001); gj = min(max((y + 65) / 130 * (n - 1), 0), n - 1.001)
    i, j = int(gi), int(gj); fi, fj = gi - i, gj - j
    return h + (T[j, i] * (1 - fi) + T[j, i + 1] * fi) * (1 - fj) + (T[j + 1, i] * (1 - fi) + T[j + 1, i + 1] * fi) * fj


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


def _face(name, x0, x1, seed):
    nx = int((x1 - x0) / RES) + 1
    NZ, LIP = 64, 5                                            # rows up the face, rows curling over the rim
    V, BL = [], []
    for i in range(nx):
        x = x0 + (x1 - x0) * i / (nx - 1)
        ye, _ = layout.escarpment(x)
        dye = (layout.escarpment(x + 0.1)[0] - layout.escarpment(x - 0.1)[0]) / 0.2
        n = Vector((dye, -1.0, 0.0)).normalized()
        zb = _ground(x, ye - 0.3) - 0.6                         # buried in the talus
        ztop = layout.height(x, ye + 0.6)                       # plateau edge
        zta = _ground(x, ye - 0.3)                              # talus surface at the wall
        ends = _sstep(x0, x0 + 3.0, x) * (1.0 - _sstep(x1 - 3.0, x1, x))
        for k in range(NZ):
            z = zb + (ztop - zb) * k / (NZ - 1)
            zz = z + 0.02 * x
            bed = noise.fractal(Vector((x * 0.08, zz * 0.9, seed)), 1.0, 2.0, 3) * 0.5 + 0.5          # soft bedding (horizontal)
            butt = noise.fractal(Vector((x * 0.05, 0.0, seed + 3.0)), 1.0, 2.0, 3) * 0.5 + 0.5          # buttresses / recesses
            joint = 1.0 - abs(noise.noise(Vector((x * 0.18, zz * 0.03, seed + 7.0))))                 # rounded vertical joints
            P = 0.2 + 0.9 * bed ** 1.6 * (0.5 + butt) + 0.5 * butt - 0.6 * max(0.0, joint - 0.82) / 0.18   # ledges, buttresses, joints
            P += (noise.fractal(Vector((x * 0.6, z * 0.6, seed + 11.0)), 1.0, 2.0, 3) * 0.5 + 0.5) * 0.2
            P = max(0.0, P) * ends * (1.0 - _sstep(ztop - 1.0, ztop, z)) * _sstep(zta - 0.5, zta + 1.5, z)   # flush with the wall at the talus
            V.append(tuple(Vector((x, ye - 0.08, z)) + n * P))
            BL.append((0.0, 1.0 - _sstep(zta, zta + 1.2, z), _sstep(ztop - 0.8, ztop, z)))
        for k in range(1, LIP + 1):                             # curl back over the rim and sink into the plateau
            f = k / LIP
            y = ye - 0.08 + f * 0.9
            V.append((x, y, ztop + 0.05 - 0.45 * f * f))
            BL.append((0.0, 0.0, 1.0))
    nz = NZ + LIP
    F = []
    for i in range(nx - 1):
        for k in range(nz - 1):
            a = i * nz + k; F.append((a, a + 1, a + nz + 1, a + nz))
    me = bpy.data.meshes.new(name); me.from_pydata(V, [], F); me.update()
    if me.polygons[len(F) // 2].normal.y > 0: me.flip_normals()
    me.shade_smooth()
    a = me.color_attributes.new("Blend", 'FLOAT_COLOR', 'POINT')
    for i, c in enumerate(BL): a.data[i].color = (c[0], c[1], c[2], 1.0)
    return me, nx * nz


def make_all(scene, mat, seed=17):
    made, info = [], []
    for k, (x0, x1) in enumerate(_segments()):
        name = f"Escarp_Face{k}"
        old = bpy.data.objects.get(name)
        if old: bpy.data.objects.remove(old, do_unlink=True)
        me, nv = _face(name, x0, x1, seed + 13 * k)
        me.materials.append(mat)
        ob = bpy.data.objects.new(name, me); scene.collection.objects.link(ob)
        made.append(ob); info.append({"x": (x0, x1), "verts": nv})
    return made, info
