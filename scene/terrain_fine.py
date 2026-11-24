"""Fine terrain (Phase 3): the 161 x 161 terrain resampled on a 641 x 641 grid (20.3 cm, exactly 4x),
then sculpted from the ground masks: turf raised, worn dirt and hollows sunk, scree and rocky ground lumpy.
Every 4th vertex in each direction coincides with the coarse grid the viewer's physics uses.
"""
import bpy, numpy as np
import layout, ground_masks as gm

FN = 641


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
    Z = Z0 + D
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
