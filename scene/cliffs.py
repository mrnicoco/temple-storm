"""Limestone cliffs and outcrops (Phase 3).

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


def _cliff(name, site, Hc, rnd, seed):
    tall = site["tall"]
    W = rnd.uniform(14, 24) if tall else rnd.uniform(4, 9)
    Hh = rnd.uniform(8, 18) if tall else rnd.uniform(2, 5)
    D = rnd.uniform(4, 7) if tall else rnd.uniform(2, 3.5)
    bury = 1.5 if tall else 0.7
    Ht = Hh + bury
    from layout import box_mesh                            # a real grid on every face, welded into one closed mesh
    vs, fs = box_mesh(W, D, Ht, cell=0.3 if tall else 0.18)
    bm = bmesh.new(); bv = [bm.verts.new(v) for v in vs]
    for f in fs: bm.faces.new([bv[i] for i in f])
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4); bm.normal_update()
    sd = Vector((seed * 1.7, seed * 0.3, seed * 2.9))
    bounds, insets, z = [0.0], [], 0.0                     # bedding layers: thickness, set-back
    while z < Ht:
        z += rnd.uniform(0.8, 2.2) * (1.0 if tall else 0.5); bounds.append(z)
        insets.append(rnd.uniform(0.0, 0.8 if tall else 0.35))
    lean, taper = rnd.uniform(0.03, 0.08), rnd.uniform(0.1, 0.25)
    drop_amp = (0.35 if tall else 0.25) * Hh
    joints = [(rnd.uniform(-W / 3, W / 3), rnd.uniform(0.4, 1.0) * (1.0 if tall else 0.45), rnd.uniform(0.12, 0.25), rnd.uniform(-0.35, 0.35)) for _ in range(rnd.randint(1, 3))]
    hx, hy = W / 2, D / 2
    big = 0.8 if tall else 0.3
    moves = []
    for v in bm.verts:
        p, n = v.co.copy(), v.normal.copy()
        zb = p.z + Ht / 2
        # silhouette: uneven top (columns compressed), narrower towards the top; the buried foot is untouched
        u = min(1.0, max(0.0, p.x / W + 0.5))                                                   # rises out of the slope and sinks back
        prof = math.sin(math.pi * u) ** 0.6 * (0.7 + 0.3 * (noise.fractal(Vector((p.x * 0.18, 0.0, 0.0)) + sd, 1.0, 2.0, 3) * 0.5 + 0.5))
        drop = Hh * (1.0 - prof)
        zf = bury + (zb - bury) * (1.0 - drop / Hh) if zb > bury else zb
        sx = 1.0 - taper * max(0.0, zf - bury) / Hh
        # outward horizontal direction: gradient of a rounded rectangle, continuous across edges (no rims)
        hn = Vector(((p.x / hx) ** 3 / hx, (p.y / hy) ** 3 / hy, 0.0))
        hn = hn.normalized() if hn.length > 1e-6 else Vector((0.0, -1.0, 0.0))
        wall = 1.0 - min(1.0, max(0.0, (n.z - 0.4) / 0.4))  # 1 on the walls, 0 on the top
        zn = zf + noise.noise(p * 0.6 + sd) * 0.25
        L = min(len(insets) - 1, max(0, int(np.searchsorted(bounds, zn)) - 1))
        d = insets[L] * (0.6 + 0.8 * (noise.noise(Vector((p.x * 0.35, L * 3.1, 0.0)) + sd) * 0.5 + 0.5)) + lean * zf
        gap = min(abs(zn - bounds[L]), abs(bounds[min(L + 1, len(bounds) - 1)] - zn))
        e = math.exp(-(gap / 0.1) ** 2); d += (0.2 if tall else 0.1) * e; cav = 0.45 * e      # bedding grooves
        side = abs(hn.y) < abs(hn.x); along = p.y if side else p.x                               # joints cut every wall
        for jx, jd, jw, slant in joints:                                                         # few, slanted joints
            dist = abs(along - jx * (hy / hx if side else 1.0) - slant * zf + 0.3 * noise.noise(p * 0.5 + sd))
            if dist < jw:
                k = (1 - dist / jw) ** 0.5; d += jd * k; cav = max(cav, k)
        d += (noise.fractal(p * 0.25 + sd, 1.0, 2.0, 3) * 0.5 + 0.5) * big + (noise.fractal(p * 0.9 + sd, 1.0, 2.0, 4) * 0.5 + 0.5) * 0.2 + (noise.noise(p * 6.0 + sd) * 0.5 + 0.5) * 0.04
        dtop = (noise.fractal(p * 0.4 + sd, 1.0, 2.0, 3) * 0.5 + 0.5) * (0.6 if tall else 0.3)
        new = Vector((p.x * sx, p.y, zf - Ht / 2)) - hn * (d * wall) - Vector((0.0, 0.0, dtop * (1.0 - wall)))
        moves.append((v, new, min(1.0, cav * wall)))
    for v, new, c in moves: v.co = new
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free()
    a = me.color_attributes.new("Cav", 'FLOAT_COLOR', 'POINT')
    for i, (v, new, c) in enumerate(moves): a.data[i].color = (c, c, c, 1.0)
    rz = math.atan2(site["down"].x, -site["down"].y)         # local -Y (front) turned downslope
    back = -site["down"] * (D * 0.25)                          # pushed back into the hill
    cx, cy = site["x"] + back.x, site["y"] + back.y
    pts = [(cx + u * math.cos(rz) * W / 2 - w * math.sin(rz) * D / 2, cy + u * math.sin(rz) * W / 2 + w * math.cos(rz) * D / 2) for u in (-1, 0, 1) for w in (-1, 0, 1)]
    hmin = min(float(gm.sample(Hc, np.array([[x]]), np.array([[y]]))[0, 0]) for x, y in pts)
    return me, (cx, cy, hmin - bury + Ht / 2), rz, {"tall": tall, "W": round(W, 1), "H": round(Hh, 1)}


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
