"""Limestone cliffs and outcrops (Phase 3): stacked strata slabs.

make_all(scene, mat) places Cliff_NN objects where the rock mask and slope are strongest (away from the
temple, the gateway, the boulder path and the terrace wall): the 3 strongest sites become tall cliffs
(8-18 m), the others low outcrops (2-5 m). Each is a block facing downslope, buried at its foot,
carved into bedding layers set back by different amounts (ledges), cut by vertical joints, weathered
at the edges, uneven on top. The carved depth is stored in "Cav" and darkens joints and ledges in the AO.
"""
import bpy, bmesh, math, random, numpy as np
from mathutils import Vector, noise
import ground_masks as gm
import erode


def _sites(rnd, max_sites=14, n_tall=3):
    xs = np.arange(-60.0, 60.01, 1.5); X, Y = np.meshgrid(xs, xs)
    Hc = gm.coarse_heights(); m = gm.compute(X, Y, Hc)
    gy, gx = np.gradient(m["H"], 1.5); slope = np.degrees(np.arctan(np.hypot(gx, gy)))
    score = m["rock"] * np.clip((slope - 15.0) / 25.0, 0, 1)
    meander = 3.0 * np.sin(Y * 0.09)
    excl = (((np.abs(X) < 17) & (np.abs(Y) < 14)) | ((np.abs(X) < 7) & (Y < -8) & (Y > -27))
            | ((np.abs(X - meander) < 14) & (Y > 8)) | ((np.abs(X) < 15) & (np.abs(Y - 35) < 7)))
    score[excl] = 0.0
    sites = []
    for idx in np.argsort(score.ravel())[::-1]:
        s = float(score.flat[idx])
        if s < 0.3 or len(sites) >= max_sites: break
        x, y = float(X.flat[idx]), float(Y.flat[idx])
        tall = len(sites) < n_tall
        r = 9.0 if tall else 4.0
        if any(math.hypot(x - a["x"], y - a["y"]) < a["r"] + r + 3 for a in sites): continue
        if y > 2 and abs(x) < 10 + r: continue              # keep the boulder corridor (released at |x| < 6, rolling to the temple) clear
        j, i = np.unravel_index(idx, X.shape)
        down = Vector((-gx[j, i], -gy[j, i], 0.0))
        if down.length < 1e-3: continue
        sites.append({"x": x, "y": y, "down": down.normalized(), "tall": tall, "r": r, "score": round(s, 2), "slope": round(float(slope[j, i]), 1)})
    return sites, Hc


def _sstep(a, b, x):
    x = min(1.0, max(0.0, (x - a) / (b - a))); return x * x * (3 - 2 * x)


def _slab(V, F, C, L, Dl, t, M, sd, cell):
    """Append one eroded slab (box L x Dl x t, centred) transformed by M to the vertex/face/cavity lists."""
    from layout import box_mesh
    vs, fs = box_mesh(L, Dl, t, cell=cell)
    bm = bmesh.new(); bv = [bm.verts.new(v) for v in vs]
    for f in fs: bm.faces.new([bv[i] for i in f])
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4); bm.normal_update(); bm.verts.index_update()
    half = Vector((L / 2, Dl / 2, t / 2)); R = min(0.3, t * 0.35); chip_max = min(0.35, t * 0.4)
    off = len(V)
    for v in bm.verts:
        p, n = v.co, v.normal
        q = sorted((half.x - abs(p.x), half.y - abs(p.y), half.z - abs(p.z))); edge = q[1]
        d = R * (1 - edge / R) ** 2 if edge < R else 0.0                                    # rounded edges
        chip = _sstep(0.2, 0.4, noise.noise(p * 1.6 + sd)) * (1 - _sstep(0.0, 0.45, edge)) * chip_max
        d += chip                                                                              # chipped edges and corners
        d += (noise.fractal(p * 1.2 + sd, 1.0, 2.0, 3) * 0.5 + 0.5) * 0.06 + (noise.noise(p * 7.0 + sd) * 0.5 + 0.5) * 0.02
        if n.y < -0.5: d += (noise.fractal(p * 0.5 + sd, 1.0, 2.0, 3) * 0.5 + 0.5) * 0.15  # rougher exposed front
        V.append(tuple(M @ (p - n * d))); C.append(min(1.0, chip / 0.2))
    for f in bm.faces: F.append([off + v.index for v in f.verts])
    bm.free()


def _cliff(name, site, Hc, rnd, seed):
    from mathutils import Matrix, Euler
    tall = site["tall"]
    W = rnd.uniform(14, 24) if tall else rnd.uniform(4, 9)
    Hh = rnd.uniform(8, 18) if tall else rnd.uniform(2, 5)
    D = rnd.uniform(4, 7) if tall else rnd.uniform(2, 3.5)
    bury = 1.5 if tall else 0.7
    cell = 0.3 if tall else 0.16
    sd = Vector((seed * 1.7, seed * 0.3, seed * 2.9))
    lean = rnd.uniform(0.03, 0.08)
    def prof(x):                                                       # height above the cliff's foot along its width
        u = min(1.0, max(0.0, x / W + 0.5 + 0.12 * noise.noise(Vector((x * 0.1, 3.0, 0.0)) + sd)))   # asymmetric
        plateau = _sstep(0.0, 0.3, u) * _sstep(1.0, 0.7, u)                                         # broad, ragged top
        return bury + Hh * plateau * (0.55 + 0.45 * (noise.fractal(Vector((x * 0.22, 0.0, 0.0)) + sd, 1.0, 2.0, 3) * 0.5 + 0.5))
    V, F, C = [], [], []
    xs = [-W / 2 + W * i / 80 for i in range(81)]
    z, layer = 0.0, 0
    while True:
        tk = rnd.uniform(0.6, 1.8) if tall else rnd.uniform(0.3, 0.8)
        inside = [prof(x) >= z + tk * 0.6 for x in xs]
        runs, start = [], None
        for x, ok in zip(xs + [None], inside + [False]):
            if ok and start is None: start = x
            if not ok and start is not None: runs.append((start, prev)); start = None
            prev = x
        runs = [r for r in runs if r[1] - r[0] > 0.6]
        if not runs: break
        for a0, a1 in runs:                                            # split each layer into blocks (joints)
            x = a0
            while x < a1 - 0.3:
                seg = rnd.uniform(4.0, 12.0) * (1.0 if tall else 0.4)
                b1 = min(a1, x + seg); gap = rnd.uniform(0.03, 0.15) if rnd.random() < 0.6 else 0.0   # some beds run on
                Lb = b1 - x - gap
                if Lb > 0.4:
                    setback = rnd.uniform(-0.6, 1.0) * (1.0 if tall else 0.5) + lean * z    # ledges and overhangs
                    Dl = D + rnd.uniform(-0.5, 0.5)
                    M = Matrix.Translation(((x + b1 - gap) / 2, -D / 2 + setback + Dl / 2, z + tk / 2 + rnd.uniform(-0.08, 0.08))) @ \
                        Euler((rnd.uniform(-0.03, 0.03), rnd.uniform(-0.03, 0.03), rnd.uniform(-0.04, 0.04))).to_matrix().to_4x4()
                    _slab(V, F, C, Lb, Dl, tk * rnd.uniform(0.75, 1.0), M, sd + Vector((layer * 3.3, x, 0.0)), cell)
                x = b1
        z += tk + rnd.uniform(-0.02, 0.03); layer += 1
    for k in range(rnd.randint(2, 5) if tall else rnd.randint(0, 2)):  # fallen blocks in the scree at the foot
        Lb, tk = rnd.uniform(1.0, 3.0) * (1.0 if tall else 0.5), rnd.uniform(0.4, 1.2) * (1.0 if tall else 0.5)
        M = Matrix.Translation((rnd.uniform(-W / 2.5, W / 2.5), -D / 2 - rnd.uniform(0.8, 3.5), bury - tk * 0.3)) @ \
            Euler((rnd.uniform(-0.5, 0.5), rnd.uniform(-0.5, 0.5), rnd.uniform(0, 6.28))).to_matrix().to_4x4()
        _slab(V, F, C, Lb, Lb * rnd.uniform(0.5, 1.0), tk, M, sd + Vector((99.0 + k, 0.0, 0.0)), cell)
    me = bpy.data.meshes.new(name); me.from_pydata(V, [], F); me.update()
    a = me.color_attributes.new("Cav", 'FLOAT_COLOR', 'POINT')
    for i, c in enumerate(C): a.data[i].color = (c, c, c, 1.0)
    rz = math.atan2(site["down"].x, -site["down"].y)                 # local -Y (front) turned downslope
    back = -site["down"] * (D * 0.25)                                  # pushed back into the hill
    cx, cy = site["x"] + back.x, site["y"] + back.y
    pts = [(cx + u * math.cos(rz) * W / 2 - w * math.sin(rz) * D / 2, cy + u * math.sin(rz) * W / 2 + w * math.cos(rz) * D / 2) for u in (-1, 0, 1) for w in (-1, 0, 1)]
    hmin = min(float(gm.sample(Hc, np.array([[x]]), np.array([[y]]))[0, 0]) for x, y in pts)
    return me, (cx, cy, hmin - bury), rz, {"tall": tall, "W": round(W, 1), "H": round(Hh, 1), "layers": layer}


def make_all(scene, mat, seed=77):
    rnd = random.Random(seed)
    sites, Hc = _sites(rnd)
    made, info = [], []
    for k, site in enumerate(sites):
        name = f"Cliff_{k:02d}"
        old = bpy.data.objects.get(name)
        if old: bpy.data.objects.remove(old, do_unlink=True)
        me, loc, rz, meta = _cliff(name, site, Hc, rnd, 500 + k * 13)
        me.materials.append(mat)
        ob = bpy.data.objects.new(name, me); ob.location = loc; ob.rotation_euler = (0, 0, rz)
        scene.collection.objects.link(ob); made.append(ob)
        info.append({**meta, "at": (round(site["x"], 1), round(site["y"], 1)), "slope": site["slope"]})
    return made, info
