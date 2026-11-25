"""Fine terrain (Phase 3): the 161 x 161 terrain resampled on a 641 x 641 grid (20.3 cm, exactly 4x),
then sculpted from the ground masks: turf raised, worn dirt and hollows sunk, scree and rocky ground lumpy.
Every 4th vertex in each direction coincides with the coarse grid the viewer's physics uses.
"""
import bpy, numpy as np
import layout, ground_masks as gm

FN = 641
LAST_TALUS = None


def talus(X, Y, B, repose_deg=34.0, iters=500):
    """Thermal erosion of a loose layer over immovable bedrock B: material released along the escarpment foot
    (proportional to the exposed step, irregular along its length) slides until no slope exceeds the angle of
    repose. Returns the talus thickness on the fine grid."""
    dx = float(X[0, 1] - X[0, 0])
    xs = X[0]
    ye = np.array([layout.escarpment(x)[0] for x in xs]); S = np.array([layout.escarpment(x)[1] for x in xs])
    expo = S * (1.0 - np.exp(-(xs / 8.0) ** 2))
    prod = 0.9 + 0.6 * gm.noise(X[:1], Y[:1] * 0 + 45.0, 12, 77, 2)[0]          # talus production varies along the wall
    vol = 0.74 * (0.32 * expo) ** 2 * prod                                      # m3 per metre of wall (cone at the repose angle)
    t = np.zeros_like(B)
    band = (Y >= ye[None, :] - 0.65) & (Y <= ye[None, :] - 0.05)               # just in front of the wall
    nband = np.maximum(band.sum(0), 1)
    t[band] = (vol / (nband * dx * dx))[np.nonzero(band)[1]] * dx               # thickness so that the column holds vol
    rows = np.nonzero((Y[:, 0] > max(ye.min() - 18.0, 37.5)) & (Y[:, 0] < ye.max() + 2.0))[0]   # stays above the terrace wall (y = 35)
    r0, r1 = rows.min(), rows.max() + 1
    b, tt = B[r0:r1].copy(), t[r0:r1].copy()
    tanr = np.tan(np.radians(repose_deg))
    nb = [(-1, 0, 1.0), (1, 0, 1.0), (0, -1, 1.0), (0, 1, 1.0), (-1, -1, 1.414), (-1, 1, 1.414), (1, -1, 1.414), (1, 1, 1.414)]
    for _ in range(iters):
        h = b + tt
        hp = np.pad(h, 1, mode="edge")
        ex = []
        for di, dj, dd in nb:
            hn = hp[1 + di:1 + di + h.shape[0], 1 + dj:1 + dj + h.shape[1]]
            ex.append(np.maximum(0.0, h - hn - tanr * dx * dd))
        tot = sum(ex)
        move = np.minimum(tt, 0.4 * np.maximum.reduce(ex))                       # never more than the loose material
        frac = np.where(tot > 0, move / np.maximum(tot, 1e-9), 0.0)
        out = np.zeros_like(tt)
        for (di, dj, dd), e in zip(nb, ex):
            m = e * frac
            out -= m
            mp = np.pad(m, 1)
            out += mp[1 - di:1 - di + h.shape[0], 1 - dj:1 - dj + h.shape[1]]
        tt += out
    tt += np.clip(tt, 0, 1.0) * (gm.noise(X[r0:r1], Y[r0:r1], 220, 79, 2) - 0.5) * 0.25   # rough, bouldery surface
    t[r0:r1] = np.maximum(tt, 0.0)
    return t



def refine(ter):
    xs = np.linspace(-gm.HALF, gm.HALF, FN); X, Y = np.meshgrid(xs, xs)
    Hc = gm.coarse_heights()
    m = gm.compute(X, Y, Hc)
    Z0 = np.array([[layout.height(x, y) for x in xs] for y in xs])
    nt, ns, nr = gm.noise(X, Y, 60, 31, 2), gm.noise(X, Y, 90, 32, 2), gm.noise(X, Y, 40, 33, 3)
    s = gm._sstep
    D = (0.14 * s(0.35, 0.65, m["grass"]) * (0.8 + 0.4 * nt)      # turf stands proud
         - 0.18 * s(0.3, 0.8, m["dirt"])                            # worn dirt sunk
         - 0.30 * m["hollow"]                                       # hollows dished
         + 0.10 * m["scree"] * (ns - 0.3)                           # lumpy scree
         + 0.15 * m["rock"] * (nr - 0.4))                           # rough rocky ground
    D[(np.abs(X) < 10.6) & (np.abs(Y) < 7.1)] = 0.0                # under the platform
    global LAST_TALUS
    T = talus(X, Y, Z0 + D)                                          # scree released at the cliff foot, settled by thermal erosion
    LAST_TALUS = T
    Z = Z0 + D + T
    # base colour for the v02 material (compare toggle): upsample the coarse colours
    old = ter.data; ca = old.color_attributes["BaseCol"].data
    c = np.empty(len(ca) * 4, np.float32); ca.foreach_get("color", c); c = c.reshape(gm.N, gm.N, 4)
    col = np.stack([gm.sample(c[..., k], X, Y) for k in range(4)], -1)
    # mesh
    idx = np.arange(FN * FN).reshape(FN, FN)
    faces = np.stack([idx[:-1, :-1], idx[:-1, 1:], idx[1:, 1:], idx[1:, :-1]], -1).reshape(-1, 4)
    me = bpy.data.meshes.new("Terrain_fine")
    me.from_pydata(np.stack([X.ravel(), Y.ravel(), Z.ravel()], -1).tolist(), [], faces.tolist())
    me.update(); me.shade_smooth()
    a = me.color_attributes.new("BaseCol", 'FLOAT_COLOR', 'POINT'); a.data.foreach_set("color", col.astype(np.float32).ravel())
    for mat in old.materials: me.materials.append(mat)
    ter.data = me; bpy.data.meshes.remove(old); me.name = "Terrain"
    return {"verts": len(me.vertices), "disp_min": round(float(D.min()), 3), "disp_max": round(float(D.max()), 3)}
