"""Ground masks (Phase 3), computed from the analytic terrain height in scene/layout.py.

compute(X, Y) returns masks at any regular grid of world positions (Blender coordinates, Z up):
dirt, scree, rock, grass (= remainder), hollow, plus the preview macro field.
build_masks(scene, out_dir) writes the viewer textures (512 x 512, pixel centres):
  ground_splat.png   RGB: R dirt, G scree, B rock. Grass = 1 - (R + G + B).
  ground_hollow.png  greyscale: hollows and low points.
  ground_preview.png colour-coded top view for checking.
No alpha channels: browsers premultiply alpha when decoding images. Pixel (0, 0) is (-65, -65).
In the viewer: u = (x + 65) / 130, v = (-z + 65) / 130.
"""
import bpy, os, numpy as np

SIZE, HALF, N = 130.0, 65.0, 161


def _sstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0.0, 1.0); return t * t * (3 - 2 * t)


def coarse_heights():
    import layout
    xs = -HALF + np.arange(N) * (SIZE / (N - 1))
    return np.array([[layout.height(x, y) for x in xs] for y in xs])      # [iy, ix]


def sample(H, X, Y):
    """Bilinear sample of the coarse height grid at world positions."""
    step = SIZE / (N - 1)
    gx = np.clip((X + HALF) / step, 0, N - 1.0001); gy = np.clip((Y + HALF) / step, 0, N - 1.0001)
    i = gx.astype(int); j = gy.astype(int); fx = gx - i; fy = gy - j
    return (H[j, i] * (1 - fx) + H[j, i + 1] * fx) * (1 - fy) + (H[j + 1, i] * (1 - fx) + H[j + 1, i + 1] * fx) * fy


def noise(X, Y, cells, seed, octaves=3):
    """Smooth value noise in [0, 1], defined in world space (same pattern at any resolution)."""
    rng = np.random.default_rng(seed); acc = np.zeros_like(X); amp, tot = 1.0, 0.0
    for o in range(octaves):
        c = cells * 2 ** o; g = rng.random((c + 2, c + 2))
        u = (X + HALF) / SIZE * c; v = (Y + HALF) / SIZE * c
        i = np.clip(u.astype(int), 0, c); j = np.clip(v.astype(int), 0, c); fx = u - i; fy = v - j
        fx = fx * fx * (3 - 2 * fx); fy = fy * fy * (3 - 2 * fy)
        acc += amp * ((g[j, i] * (1 - fx) + g[j, i + 1] * fx) * (1 - fy) + (g[j + 1, i] * (1 - fx) + g[j + 1, i + 1] * fx) * fy)
        tot += amp; amp *= 0.5
    return acc / tot


def _blur(img, radius_m, px, passes=3):
    r = max(1, int(round(radius_m / px / 1.7))); out = img.astype(np.float64)
    for _ in range(passes):
        for axis in (0, 1):
            pad = np.pad(out, [(r + 1, r) if a == axis else (0, 0) for a in (0, 1)], mode="edge")
            c = np.cumsum(pad, axis=axis)
            out = (np.take(c, range(2 * r + 1, c.shape[axis]), axis=axis) - np.take(c, range(0, c.shape[axis] - 2 * r - 1), axis=axis)) / (2 * r + 1)
    return out


def compute(X, Y, Hc=None):
    Hc = coarse_heights() if Hc is None else Hc
    px = float(X[0, 1] - X[0, 0])
    Hr = sample(Hc, X, Y)
    gy, gx = np.gradient(Hr, px)
    slope = np.degrees(np.arctan(np.hypot(gx, gy)))
    n1, n2, n3, n4, n5, n6 = (noise(X, Y, c, s) for c, s in ((10, 1), (14, 2), (22, 3), (8, 4), (5, 5), (6, 6)))
    rock = _sstep(33, 46, slope + 18 * (n1 - 0.5)) * (0.25 + 0.75 * _sstep(0.32, 0.55, n6))
    rock = np.maximum(rock, _sstep(0.66, 0.76, n5) * _sstep(12, 24, slope) * _sstep(6, 12, Hr))
    scree = _sstep(16, 30, slope + 16 * (n2 - 0.5)) * (1 - rock) * (0.3 + 0.7 * _sstep(0.35, 0.6, n6 + 0.25 * (n3 - 0.5)))
    scree = np.maximum(scree, np.clip(_blur(rock, 3.0, px) * 1.3, 0, 1) * (1 - rock))
    scree *= 0.35 + 0.65 * _sstep(0.3, 0.6, n3)
    cav = Hr - _blur(Hr, 4.0, px)
    hollow = _sstep(0.04, 0.3, -cav)
    dx = np.maximum(np.abs(X) - 10.5, 0); dy = np.maximum(np.abs(Y) - 7.0, 0); d_plat = np.hypot(dx, dy)
    ring = (1 - _sstep(1.5, 7.0, d_plat + 4 * (n3 - 0.5))) * (d_plat > 0)
    meander = 3.0 * np.sin(Y * 0.09) + 2.0 * (n4 - 0.5) * 6
    path = (1 - _sstep(4.0, 9.0, np.abs(X - meander))) * _sstep(9, 15, Y) * (1 - _sstep(48, 58, Y))
    gate = np.maximum(1 - _sstep(3.0, 7.0, np.hypot(X, Y + 17)), (1 - _sstep(1.5, 3.5, np.abs(X))) * _sstep(-19, -16, Y) * (1 - _sstep(-9, -6, Y)))
    patches = _sstep(0.62, 0.74, n4) * 0.7
    dirt = np.maximum.reduce([hollow * 0.9, ring * 0.85, path * 0.8, gate * 0.9, patches])
    dirt *= (0.55 + 0.45 * _sstep(0.25, 0.55, n2)) * (1 - rock)
    alt = _sstep(22, 38, Hr + 6 * (n1 - 0.5)) * 0.6
    scree = np.clip(scree + alt * (1 - rock - dirt).clip(0, 1), 0, 1)
    tot = dirt + scree + rock; k = np.where(tot > 1, 1 / np.maximum(tot, 1e-6), 1.0)
    dirt, scree, rock = dirt * k, scree * k, rock * k
    try:                                                       # simulated talus (terrain_fine) becomes scree
        import terrain_fine
        if terrain_fine.LAST_TALUS is not None:
            Tf = terrain_fine.LAST_TALUS; n = Tf.shape[0]
            gi = np.clip((X + HALF) / SIZE * (n - 1), 0, n - 1.001); gj = np.clip((Y + HALF) / SIZE * (n - 1), 0, n - 1.001)
            i0, j0 = gi.astype(int), gj.astype(int); fi, fj = gi - i0, gj - j0
            tal = (Tf[j0, i0] * (1 - fi) + Tf[j0, i0 + 1] * fi) * (1 - fj) + (Tf[j0 + 1, i0] * (1 - fi) + Tf[j0 + 1, i0 + 1] * fi) * fj
            ts = _sstep(0.08, 0.5, tal)
            scree = np.maximum(scree, ts); dirt *= 1 - ts; rock *= 1 - 0.8 * ts
            tot = dirt + scree + rock; k = np.where(tot > 1, 1 / np.maximum(tot, 1e-6), 1.0); dirt, scree, rock = dirt * k, scree * k, rock * k
    except ImportError:
        pass
    grass = np.clip(1 - dirt - scree - rock, 0, 1)
    return {"dirt": dirt, "scree": scree, "rock": rock, "grass": grass, "hollow": hollow, "macro": noise(X, Y, 3, 9, 2), "H": Hr}


def build_masks(scene, out_dir, R=512):
    xs = -HALF + (np.arange(R) + 0.5) * (SIZE / R); X, Y = np.meshgrid(xs, xs)
    m = compute(X, Y)
    one = np.ones((R, R))
    bake = bpy.data.scenes["GraniteBake"]; bake.view_settings.view_transform = 'Standard'
    st = bake.render.image_settings; st.file_format = 'PNG'; st.color_depth = '8'
    def save(arr, name, mode="RGB"):
        img = bpy.data.images.get(name) or bpy.data.images.new(name, R, R, alpha=False, float_buffer=False)
        if tuple(img.size) != (R, R): img.scale(R, R)
        img.colorspace_settings.name = 'Non-Color'; img.pixels.foreach_set(np.asarray(arr, np.float32).ravel())
        st.color_mode = mode; img.save_render(os.path.join(out_dir, name + ".png"), scene=bake)
    save(np.stack([m["dirt"], m["scree"], m["rock"], one], -1), "ground_splat")
    save(np.stack([m["hollow"]] * 3 + [one], -1), "ground_hollow", "BW")
    cols = {"grass": (0.30, 0.40, 0.16), "dirt": (0.45, 0.33, 0.22), "scree": (0.55, 0.55, 0.55), "rock": (0.88, 0.86, 0.80)}
    prev = sum(m[k][..., None] * np.array(c) for k, c in cols.items()) * (0.75 + 0.25 * m["macro"])[..., None]
    prev[(np.abs(X) < 10.5) & (np.abs(Y) < 7.0)] = (0.15, 0.15, 0.2)
    save(np.concatenate([np.clip(prev, 0, 1), one[..., None]], -1), "ground_preview")
    return {k: round(float(m[k].mean()), 3) for k in ("grass", "dirt", "scree", "rock")}
