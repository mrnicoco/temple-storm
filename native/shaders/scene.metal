// Temple of the Storm — native scene shaders.
// 12.2: geometry and baked lighting.  12.3: the v11 materials (granite, ground, bronze, coals), all textures bound at once.
#include <metal_stdlib>
using namespace metal;

struct Vtx { packed_float3 p; packed_float3 n; packed_float4 c; float2 uv; };

struct Frame {
    float4x4 viewProj;
    float4 camPos;          // xyz, w = time (s)
    float4 lmK[6];          // per lightmap: x = k, y = log2(1 + k * lmax)  (0 moon, 1 sky, 2 brazL, 3 brazR, 4 terrain cool, 5 terrain braziers)
    float4 lmu;             // live scale: moon, sky, brazierL, brazierR
    float4 lmGain;          // x LM_COOL, y LM_WARM, z cool terrain factor, w WET
    float4 brazTint;
    float4 hemiSky;         // rgb linear * intensity
    float4 hemiGround;
    float4 fog;             // rgb linear, w density
    float4 occ;             // rain shelter map: x half size, y max height
    // ---- real-time lights (12.3b) ----
    float4 brzPos[2];       // xyz light position (flickers and moves with the flames), w intensity
    float4 brzShadow[2];    // xyz shadow cube centre (fixed: the static scene's cubes are rendered once), w far (m)
    float4 brzCol[2];       // rgb colour * intensity (candela, three.js physical units)
    float4 bowlSrc[2];      // flame body centre, w its radius
    float4 bowlLip[2];      // bowl lip centre
    float4 moonDir;         // towards the moon
    float4 moonCol;         // rgb * intensity
    float4x4 moonVP;
    float4x4 faceVP[12];    // brazier shadow cube faces (light * 6 + face)
    float4x4 invViewProj;   // sky rays
    float4 flame;           // x wind bend (v11 WIND_U)
    float4 rain;            // x level (0.8), y lightning flash
    float4x4 view;
    float4x4 proj;
    float4 screen;          // drawable size (px)
    float4 flashDir;        // lightning: direction of the channel (sky glow)
    float4 strike;          // light at a temple impact: xyz, w intensity (v11 strikeLight, #cfd8ff)
    float4 day;             // Phase 11: x day amount D, y dawn, z cloud cover, w coal glow
    float4 sunDir;
    float4 sunCol;
};

#define FOG_SLOT 24          // froxel grid: in-scatter (rgb) and transmittance (a), read by every material

struct ShadowPass { float4x4 vp; float4 lightPos; };

// ================= volumetric fog (v11 Phase 7.2): froxel grid [Wronski 2014; Hillaire, Frostbite 2015] =================
constant uint FX = 128, FY = 72, FZ = 64;
constant float FNEAR = 0.5, FFAR = 80.0;
static float sliceDepth(float s) { return FNEAR * pow(FFAR / FNEAR, s / float(FZ)); }
// The integrated grid at a pixel: rgb in-scatter from the camera to that depth, a transmittance.
static float4 fogAt(float3 pw, float2 px, constant Frame& F, texture3d<float> fg) {
    constexpr sampler s(filter::linear, address::clamp_to_edge);
    float d = max(-(F.view * float4(pw, 1.0)).z, FNEAR);
    float3 uvw = float3(px.x / F.screen.x, 1.0 - px.y / F.screen.y, saturate(log(d / FNEAR) / log(FFAR / FNEAR)));
    return fg.sample(s, uvw);
}
static float4 fogFar(float2 px, constant Frame& F, texture3d<float> fg) {
    constexpr sampler s(filter::linear, address::clamp_to_edge);
    return fg.sample(s, float3(px.x / F.screen.x, 1.0 - px.y / F.screen.y, 1.0));
}

struct VFParams {
    float4x4 invProj; float4x4 camWorld; float4x4 prevViewProj; float4x4 prevView;
    float4 hfog;        // dens, fall, base, veil
    float4 misc;        // scat, mist, edge, alpha
    float4 amb;         // rgb ambient, w jitter
    float4 flash;       // xyz direction, w strength
    float4 occ0;        // occupancy grid origin xyz, voxel
    float4 occN;        // dims x, y, z
};
static float occAt(float3 q, constant VFParams& V, texture3d<float> occ) {
    constexpr sampler s(filter::linear, address::clamp_to_zero);
    float3 u = (q - V.occ0.xyz) / (V.occN.xyz * V.occ0.w);
    return occ.sample(s, float3(u.x, u.z, u.y)).x;             // stored x, z, y (v11 layout)
}
static float hg(float c, float g) { return (1.0 - g * g) / (4.0 * M_PI_F) / pow(1.0 + g * g - 2.0 * g * c, 1.5); }   // Henyey-Greenstein

kernel void fog_light(uint3 id [[thread_position_in_grid]], constant Frame& F [[buffer(0)]], constant VFParams& V [[buffer(1)]],
                      texture3d<float> occ [[texture(0)]], texture3d<float> hist [[texture(1)]], texture3d<float, access::write> dst [[texture(2)]]) {
    if (id.x >= FX || id.y >= FY || id.z >= FZ) return;
    float u = (id.x + 0.5) / FX, v = (id.y + 0.5) / FY;
    float d = sliceDepth(id.z + V.amb.w);
    float4 vp = V.invProj * float4(u * 2.0 - 1.0, v * 2.0 - 1.0, 1.0, 1.0);
    float3 vdir = normalize(vp.xyz / vp.w);
    float3 P = (V.camWorld * float4(vdir * (d / -vdir.z), 1.0)).xyz;
    // rain mist around the stones below ~4 m, within 15-30 m of the temple; dense ring at the world's edge (42-62 m)
    float mistR = smoothstep(30.0, 15.0, length(P.xz));
    float sigT = V.hfog.x * exp(-V.hfog.y * (P.y - V.hfog.z)) + V.hfog.w
               + V.misc.y * mistR * min(exp(-P.y / 3.0), 1.0)
               + smoothstep(42.0, 62.0, max(abs(P.x), abs(P.z))) * V.misc.z * min(exp(-P.y / 35.0), 1.0);
    float3 Vd = normalize(P - F.camPos.xyz);
    float3 L = V.amb.rgb;                                            // ambient: thick fog tends to the night mist colour
    for (int i = 0; i < 2; i++) {
        float3 LP = F.brzPos[i].xyz, Ld = LP - P;
        float a = 0.0; for (int k = 1; k <= 8; k++) a += occAt(mix(P, LP, k / 9.0), V, occ);   // shafts between the columns
        L += F.brzCol[i].rgb / (dot(Ld, Ld) + 0.3) * hg(dot(normalize(Ld), Vd), 0.35) * exp(-a * 2.0);
    }
    if (V.flash.w > 0.0) {
        float a = 0.0; for (int k = 1; k <= 8; k++) a += occAt(P + V.flash.xyz * (k * 1.1), V, occ);
        L += float3(0.8, 0.85, 1.0) * V.flash.w * hg(dot(V.flash.xyz, Vd), 0.35) * exp(-a * 2.0);
    }
    float4 cur = float4(L * sigT * 0.9 * V.misc.x, sigT);
    // temporal reprojection: this point in the previous frame's grid
    float4 pc = V.prevViewProj * float4(P, 1.0); float2 pn = pc.xy / pc.w;
    float pd = -(V.prevView * float4(P, 1.0)).z;
    float ps = log(max(pd, FNEAR) / FNEAR) / log(FFAR / FNEAR);
    bool inside = all(abs(pn) < 1.0) && pd > FNEAR && ps < 1.0;
    constexpr sampler s(filter::linear, address::clamp_to_edge);
    float4 h = hist.sample(s, float3(pn * 0.5 + 0.5, ps));
    dst.write(inside ? mix(h, cur, V.misc.w) : cur, id);
}
kernel void fog_integrate(uint2 id [[thread_position_in_grid]], texture3d<float, access::read> src [[texture(0)]], texture3d<float, access::write> dst [[texture(1)]]) {
    if (id.x >= FX || id.y >= FY) return;
    float3 acc = 0.0; float T = 1.0;
    for (uint z = 0; z < FZ; z++) {
        float4 s = src.read(uint3(id, z));
        float ds = sliceDepth(z + 1) - sliceDepth(z);
        float sig = max(s.w, 1e-5), tr = exp(-sig * ds);
        acc += T * s.xyz * (1.0 - tr) / sig;                        // energy-conserving slice integral
        T *= tr;
        dst.write(float4(acc, T), uint3(id, z));
    }
}


struct Draw { float4x4 model; float4 ext; float4 tint; int kind; int pad0; int pad1; int pad2; };

enum { K_TEMPLE = 0, K_LOOSE = 1, K_TERRAIN = 2, K_CLIFF = 3, K_BRONZE = 4, K_COALS = 5, K_ROCK = 6, K_FRAG = 7, K_LAND = 8 };

struct Damage { int n; int ns; int pad1; int pad2; float4 pts[96]; float4 scorch[20]; };   // scars; lightning scorches (xyz, w heat)   // scars on the temple (v11 DMG)

// Texture slots (no 16-sampler limit here: every set is bound at once).
enum { T_GRANITE, T_GRANITE_RH, T_WEATHER, T_LIME, T_LIME_RH, T_GRASS, T_GRASS_RH, T_DIRT, T_DIRT_RH, T_SCREE, T_SCREE_RH,
       T_ROCK, T_ROCK_RH, T_SPLAT, T_HOLLOW, T_RAIN_OCC, T_LM_MOON, T_LM_SKY, T_LM_BL, T_LM_BR, T_LM_COOL, T_LM_BRAZ, T_COUNT };

struct VOut {
    float4 pos [[position]];
    float3 pw;
    float3 pl;
    float3 nw;
    float3 nl;
    float4 col;
    float2 uv;
};

vertex VOut vs_scene(uint vid [[vertex_id]], const device Vtx* v [[buffer(0)]],
                     constant Frame& F [[buffer(1)]], constant Draw& D [[buffer(2)]]) {
    Vtx x = v[vid];
    float4 w = D.model * float4(float3(x.p), 1.0);
    VOut o;
    o.pos = F.viewProj * w;
    o.pw = w.xyz;
    o.pl = float3(x.p);
    o.nl = float3(x.n);
    o.nw = normalize((D.model * float4(float3(x.n), 0.0)).xyz);
    o.col = float4(x.c);
    o.uv = x.uv;
    return o;
}

// ---------------- helpers ----------------
static float3 lmDecode(float3 e, float4 k) { return (exp2(e * k.y) - 1.0) / k.x; }
static float  lmDecode1(float e, float4 k) { return (exp2(e * k.y) - 1.0) / k.x; }

// three.js loads these images with flipY: sample (u, -v) with a repeating sampler, (u, 1 - v) with a clamped one.
static float4 texF(texture2d<float> t, sampler s, float2 uv) { return t.sample(s, float2(uv.x, -uv.y)); }
static float4 texFC(texture2d<float> t, sampler s, float2 uv) { return t.sample(s, float2(uv.x, 1.0 - uv.y)); }

// three.js TriplanarTexturesNode: weights |n| / sum, planes yz, zx, xy.
static float4 triplanar(texture2d<float> t, sampler s, float3 p, float3 n, float scale) {
    float3 bf = normalize(abs(n)); bf /= (bf.x + bf.y + bf.z);
    return texF(t, s, p.yz * scale) * bf.x + texF(t, s, p.zx * scale) * bf.y + texF(t, s, p.xy * scale) * bf.z;
}

// Gradient noise (Perlin), in about [-1, 1], standing in for MaterialX mx_noise_float.
static float3 hash33(float3 p) {
    p = float3(dot(p, float3(127.1, 311.7, 74.7)), dot(p, float3(269.5, 183.3, 246.1)), dot(p, float3(113.5, 271.9, 124.6)));
    return -1.0 + 2.0 * fract(sin(p) * 43758.5453123);
}
static float noise3(float3 p) {
    float3 i = floor(p), f = fract(p), u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float n000 = dot(hash33(i), f), n100 = dot(hash33(i + float3(1, 0, 0)), f - float3(1, 0, 0));
    float n010 = dot(hash33(i + float3(0, 1, 0)), f - float3(0, 1, 0)), n110 = dot(hash33(i + float3(1, 1, 0)), f - float3(1, 1, 0));
    float n001 = dot(hash33(i + float3(0, 0, 1)), f - float3(0, 0, 1)), n101 = dot(hash33(i + float3(1, 0, 1)), f - float3(1, 0, 1));
    float n011 = dot(hash33(i + float3(0, 1, 1)), f - float3(0, 1, 1)), n111 = dot(hash33(i + float3(1, 1, 1)), f - float3(1, 1, 1));
    return 1.6 * mix(mix(mix(n000, n100, u.x), mix(n010, n110, u.x), u.y), mix(mix(n001, n101, u.x), mix(n011, n111, u.x), u.y), u.z);
}
// Cellular noise, distance to the nearest feature point (MaterialX mx_worley_noise_float, jitter 1).
static float worley3(float3 p) {
    float3 i = floor(p), f = fract(p); float d = 8.0;
    for (int z = -1; z <= 1; z++) for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) {
        float3 o = float3(x, y, z); float3 r = o + (hash33(i + o) * 0.5 + 0.5) - f; d = min(d, dot(r, r));
    }
    return sqrt(d);
}

// Bump from any height (three.js BumpMapNode construction: normalized surface derivatives).
static float3 bumpFrom(float H, float scale, float3 pw, float3 n) {
    float dHx = dfdx(H) * scale, dHy = dfdy(H) * scale;
    float3 sx = normalize(dfdx(pw)), sy = normalize(dfdy(pw));
    float3 r1 = cross(sy, n), r2 = cross(n, sx);
    float det = dot(sx, r1);
    float3 grad = sign(det) * (dHx * r1 + dHy * r2);
    return normalize(abs(det) * n - grad);
}

// Rain ripples on puddles (v11 Phase 7.4): two layers of cells, one drop per cell every ~0.8 s.
static float ripples(float3 P, float t, float wet) {
    float h = 0.0;
    const float2 L[2] = { float2(3.0, 0.0), float2(4.3, 0.37) };
    for (int i = 0; i < 2; i++) {
        float2 q = P.xz * L[i].x, cell = floor(q), f = fract(q);
        float2 rnd = float2(fract(sin(dot(cell, float2(12.9898, 78.233))) * 43758.5453), fract(sin(dot(cell, float2(39.346, 11.135))) * 24634.6345));
        float ph = fract(t * 1.25 + rnd.x * 7.0 + L[i].y);
        float d = length(f - (rnd * 0.6 + 0.2)), e = d - ph * 0.45;
        h += sin(e * 40.0) * exp(-abs(e) * 25.0) * (1.0 - ph) * (rnd.y < wet * 0.9 ? 1.0 : 0.0);
    }
    return h;
}

// Wetness (v11 Phase 7.3): less on vertical faces, almost none under cover (rain shelter map).
static float wetAt(float3 P, float3 n, bool shelter, constant Frame& F, texture2d<float> occ, sampler sc) {
    float up = saturate(n.y);
    float w = F.lmGain.w * mix(0.6, 1.0, up);
    if (shelter) {
        float2 ouv = (P.xz + F.occ.x) / (F.occ.x * 2.0);
        bool inG = all(ouv > 0.0) && all(ouv < 1.0);
        float covered = (inG && P.y < texFC(occ, sc, ouv).x * F.occ.y - 0.2) ? 1.0 : 0.0;
        w *= 1.0 - covered * smoothstep(0.3, 0.8, up) * 0.9;
    }
    return w;
}
static float streaksAt(float3 P, float3 n, float wet) {
    return smoothstep(0.55, 0.85, noise3(float3(P.x * 7.0 + P.z * 7.0, P.y * 0.35, P.z * 3.0)) * 0.5 + 0.5) * (1.0 - abs(n.y)) * wet;
}

// Light coming from the terrain lightmaps at a world position.
static float3 terrainLight(float3 pw, constant Frame& F, texture2d<float> cool, texture2d<float> braz, sampler s) {
    float2 tuv = float2((pw.x + 65.0) / 130.0, (-pw.z + 65.0) / 130.0);
    float3 coolT = lmDecode(texFC(cool, s, tuv).rgb, F.lmK[4]) * F.lmGain.z;
    float3 pk = texFC(braz, s, tuv).rgb;
    float warm = lmDecode1(pk.x, F.lmK[5]) * F.lmu.z + lmDecode1(pk.y, F.lmK[5]) * F.lmu.w;
    return coolT * F.lmGain.x + F.brazTint.rgb * warm * F.lmGain.y;
}

struct Surface { float3 albedo; float3 n; float rough; float metal; float3 emissive; float refl; };   // refl: water mask for the SSR

// The scene pass writes two targets: the lit colour, and for the reflections the view normal + Fresnel-weighted water mask.
struct SceneOut { float4 color [[color(0)]]; float4 nrm [[color(1)]]; };

// ---------------- shadow passes ----------------
struct SOut { float4 pos [[position]]; float3 pw; };
vertex SOut vs_shadow(uint vid [[vertex_id]], const device Vtx* v [[buffer(0)]], constant ShadowPass& S [[buffer(1)]], constant Draw& D [[buffer(2)]]) {
    float4 w = D.model * float4(float3(v[vid].p), 1.0);
    SOut o; o.pos = S.vp * w; o.pw = w.xyz; return o;
}
fragment float fs_shadow_dist(SOut in [[stage_in]], constant ShadowPass& S [[buffer(1)]]) { return distance(in.pw, S.lightPos.xyz); }

// Brazier shadows: a depth cube per light (cube array), hardware compare (2x2 bilinear PCF per tap), a few taps over a
// small disc of directions (the flames are a wide source). Faces rendered with the GL table and a flipped Y.
constant float2 DISC[8] = { float2(0.6, 0.0), float2(-0.6, 0.0), float2(0.0, 0.6), float2(0.0, -0.6),
    float2(0.9, 0.9), float2(-0.9, 0.9), float2(0.9, -0.9), float2(-0.9, -0.9) };
static float pointShadow(int li, float3 P, float3 n, constant Frame& F, depthcube_array<float> sm, float2 frag) {
    float3 L0 = F.brzShadow[li].xyz; float far = F.brzShadow[li].w, near = 0.2;
    float3 d = P + n * 0.03 - L0;
    float za = max(abs(d.x), max(abs(d.y), abs(d.z)));
    if (za > far) return 1.0;
    float zr = far / (far - near) - near * far / ((far - near) * za);
    float3 dir = d / za;
    float3 t = normalize(cross(dir, abs(dir.y) < 0.9 ? float3(0, 1, 0) : float3(1, 0, 0))), b = cross(dir, t);
    float rot = fract(52.9829189 * fract(dot(frag, float2(0.06711056, 0.00583715)))) * 6.2831853;
    float cr = cos(rot), sr = sin(rot);
    constexpr sampler sC(filter::linear, address::clamp_to_edge, compare_func::less_equal);
    float lit = 0.0;
    for (int k = 0; k < 8; k++) {
        if (k == 4 && (lit < 0.001 || lit > 3.999)) return lit / 4.0;
        float2 o = float2(DISC[k].x * cr - DISC[k].y * sr, DISC[k].x * sr + DISC[k].y * cr) * 0.035;
        lit += sm.sample_compare(sC, dir + t * o.x + b * o.y, li, zr);
    }
    return lit / 8.0;
}
static float moonShadow(float3 P, float3 n, constant Frame& F, depth2d<float> sm) {
    float4 c = F.moonVP * float4(P + n * 0.05, 1.0);
    float3 u = c.xyz / c.w; float2 uv = u.xy * float2(0.5, -0.5) + 0.5;
    if (any(uv < 0.0) || any(uv > 1.0) || u.z > 1.0) return 1.0;
    constexpr sampler sC(filter::linear, address::clamp_to_edge, compare_func::less_equal);
    float lit = 0.0; const float px = 1.0 / 2048.0;
    for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) lit += sm.sample_compare(sC, uv + float2(x, y) * px, u.z - 0.0004);
    return lit / 9.0;
}

// The flame seen past the bowl's lip (v11 Phase 5.2): a soft penumbra under each brazier, computed, never with an edge.
static float bowlVis(float3 P, float4 src, float4 lip) {
    float3 dC = src.xyz - P, dD = lip.xyz - P; float lc = length(dC), ld = length(dD);
    float s = max(abs(dD.y / ld), 0.02);
    float bb = atan(0.72 / ld);
    float a = asin(min(src.w / lc, 0.99)) / sqrt(s);
    float g = acos(clamp(dot(normalize(dC), normalize(dD)), -1.0, 1.0)) / s;
    float mn = min(a, bb);
    float f = smoothstep(0.0, 1.0, (a + bb - g) / (mn * 2.0)) * min(pow(bb / a, 2.0), 1.0);
    return 1.0 - f * max(sign(dD.y), 0.0);
}

// three.js MeshStandardMaterial direct lighting: Lambert diffuse + GGX (Smith correlated visibility, Schlick Fresnel).
static float3 directLight(Surface s, float3 N, float3 V, float3 L, float3 irradiance) {
    float3 H = normalize(L + V);
    float nl = saturate(dot(N, L)), nv = saturate(abs(dot(N, V)) + 1e-5), nh = saturate(dot(N, H)), vh = saturate(dot(V, H));
    float r = max(s.rough, 0.0525), a = r * r, a2 = a * a;
    float3 F0 = mix(float3(0.04), s.albedo, s.metal);
    float3 Fr = F0 + (1.0 - F0) * exp2((-5.55473 * vh - 6.98316) * vh);
    float gv = nl * sqrt(a2 + (1.0 - a2) * nv * nv), gl = nv * sqrt(a2 + (1.0 - a2) * nl * nl);
    float Vis = 0.5 / max(gv + gl, 1e-6);
    float dd = nh * nh * (a2 - 1.0) + 1.0; float D = M_1_PI_F * a2 / (dd * dd);
    return irradiance * nl * (s.albedo * (1.0 - s.metal) * M_1_PI_F + Fr * Vis * D);
}

// ---------------- granite (v11 Phase 2, 7.3, 7.4) ----------------
static Surface granite(VOut in, constant Frame& F, constant Draw& D, constant Damage& G, array<texture2d<float>, T_COUNT> T, sampler sr, sampler sc) {
    float3 P = in.pl, Nl = normalize(in.nl), Nw = normalize(in.nw);
    const float s = 1.0 / 0.45;
    float3 col = triplanar(T[T_GRANITE], sr, P, Nl, s).rgb;
    float4 rhS = triplanar(T[T_GRANITE_RH], sr, P, Nl, s);
    float rough = rhS.x, height = rhS.y;
    float3 base = mix(float3(0.33, 0.325, 0.32), col, 0.7);
    // exact distance to the nearest edge, from the piece's box or cylinder
    float3 hx = D.ext.xyz, q = hx - abs(P);
    float boxEdge = q.x + q.y + q.z - min(q.x, min(q.y, q.z)) - max(q.x, max(q.y, q.z));
    float cylEdge = abs(Nl.y) > 0.5 ? hx.x - length(P.xz) : hx.y - abs(P.y);
    float edgeDist = mix(boxEdge, cylEdge, D.ext.w);
    float wear = 1.0 - smoothstep(0.0, mix(0.02, 0.085, height), edgeDist);
    float ao = in.col.x;
    float grime = 1.0 - smoothstep(0.25, 0.85, ao);
    float vertical = 1.0 - abs(Nl.y), up = smoothstep(-0.2, 0.8, Nl.y);
    float coarse = triplanar(T[T_GRANITE_RH], sr, P, Nl, s * 0.14).y;
    float4 wtr = triplanar(T[T_WEATHER], sr, P, Nl, 0.5);
    float pits = smoothstep(0.62, 0.9, wtr.z);
    float relief = height * 0.55 + coarse * 1.3 - pits * 0.9;
    float patina = wtr.x;
    float lichen = smoothstep(0.7, 0.8, wtr.y + up * 0.1 + grime * 0.05);
    float crust = smoothstep(0.9, 0.96, wtr.z) * up;
    float runoff = smoothstep(0.25, 0.8, noise3(float3(P.x * 3.0, P.y * 0.18, P.z * 3.0)) * 0.5 + 0.5) * vertical * smoothstep(-0.2, 0.9, P.y / (hx.y + 0.001));
    base *= D.tint.rgb;
    base *= mix(float3(0.86, 0.85, 0.82), float3(1.07, 1.0, 0.88), patina);
    base = mix(base, base * 1.18 + 0.02, wear * 0.7);
    base = mix(base, base * float3(0.6, 0.57, 0.5), grime * 0.75);
    base *= 1.0 - runoff * 0.45;
    base = mix(base, float3(0.36, 0.38, 0.3), lichen * 0.6);
    base = mix(base, float3(0.42, 0.27, 0.08), crust * 0.6);
    Surface o;
    o.albedo = base * ao;
    o.rough = clamp(0.8 + rough * 0.12 + grime * 0.06 + lichen * 0.05 - wear * 0.04, 0.7, 0.98);
    o.metal = 0.0;
    float3 n = bumpFrom(relief, 1.2, in.pw, Nw);
    // wet stone, water films on flat open slabs, rain ripples in them
    float w = wetAt(in.pw, Nw, true, F, T[T_RAIN_OCC], sc), st = streaksAt(in.pw, Nw, F.lmGain.w);
    o.albedo *= mix(1.0, 0.6, w) * (1.0 - st * 0.15);
    o.rough = mix(o.rough, 0.12, clamp(w * 0.8 + st * 0.15, 0.0, 0.95));
    float pd = smoothstep(0.62, 0.8, noise3(float3(in.pw.xz * 0.55, 2.0)) * 0.5 + 0.5) * smoothstep(0.92, 0.99, Nw.y) * w;
    o.albedo *= mix(1.0, 0.55, pd);
    o.rough = mix(o.rough, 0.03, pd);
    o.refl = pd;
    o.n = normalize(bumpFrom(ripples(in.pw, F.camPos.w, F.lmGain.w) * pd * 0.021, 1.0, in.pw, Nw) + n);
    // scars (v11 Phase 9): fresh, lighter stone in the core, a darker halo of crushed grit around it
    float a = 0.0;
    for (int i = 0; i < G.n; i++) a = max(a, saturate(1.0 - distance(in.pw, G.pts[i].xyz) / G.pts[i].w));
    float core = 0.0, halo = 0.0, scarH = 0.0;
    if (a > 0.0) {                                                 // the noise only near a scar (the loop alone is cheap)
        float dn = noise3(in.pw * 14.0) * 0.22;
        core = smoothstep(0.42, 0.62, a + dn); halo = smoothstep(0.0, 0.45, a + dn * 0.5) * (1.0 - core);
        scarH = -core * 0.03 + noise3(in.pw * 40.0) * 0.008 * core;
    }
    o.albedo = mix(o.albedo * (1.0 - halo * 0.38), o.albedo * 1.35 + float3(0.035, 0.032, 0.028), core);
    o.rough = mix(o.rough, 0.75, core);
    o.n = normalize(o.n + bumpFrom(scarH, 1.0, in.pw, Nw));
    o.emissive = 0.0;
    // lightning scorches (v11 Phase 6): Lichtenberg-like burn, white-hot first, then black
    for (int i = 0; i < G.ns; i++) {
        float3 q = (in.pw - G.scorch[i].xyz) / 0.8; float r = length(q);
        if (r > 1.0) continue;
        float rid = pow(1.0 - abs(noise3(q * 5.0 + 1.0)), 7.0) + pow(1.0 - abs(noise3(q * 11.0 + 4.0)), 9.0) * 0.6;
        float a = saturate((1.0 - smoothstep(0.0, 0.45, r)) + rid * (1.0 - smoothstep(0.2, 1.0, r))) * 0.92;
        float hot = G.scorch[i].w;
        o.albedo = mix(o.albedo, float3(0.035, 0.03, 0.026), a); o.rough = mix(o.rough, 0.95, a);
        o.emissive += mix(float3(1.0, 0.35, 0.05), float3(1.0, 0.85, 0.6), hot) * hot * hot * 6.0 * a;
    }
    return o;
}

// ---------------- ground (v11 Phase 3, 7.3, 7.4) ----------------
static Surface ground(VOut in, constant Frame& F, array<texture2d<float>, T_COUNT> T, sampler sr, sampler sc) {
    float3 wp = in.pw, Nw = normalize(in.nw);
    float2 suv = float2((wp.x + 65.0) / 130.0, (-wp.z + 65.0) / 130.0);
    float4 sp = texFC(T[T_SPLAT], sc, suv);
    float hollow = texFC(T[T_LM_BRAZ], sc, suv).z;                // packed with the brazier lightmap (v11)
    float far = smoothstep(18.0, 60.0, distance(F.camPos.xyz, wp));
    const float tile[4] = { 2.4, 3.0, 3.4, 6.0 };
    const float3 tint[4] = { float3(1.0), float3(0.62, 0.6, 0.58), float3(0.74), float3(0.82, 0.82, 0.8) };
    float w[4] = { saturate(1.0 - sp.x - sp.y - sp.z), sp.x, sp.y, sp.z };
    // Only the layers present at this pixel are sampled (explicit gradients: the branches are per pixel).
    float2 gx = dfdx(wp.xz) * float2(1, -1), gy = dfdy(wp.xz) * float2(1, -1);
    float3 c[4]; float4 rh[4]; float a[4];
    for (int i = 0; i < 4; i++) {
        c[i] = 0.0; rh[i] = 0.0; a[i] = 0.0;
        if (w[i] <= 0.0) continue;
        texture2d<float> tc = T[T_GRASS + 2 * i], tr = T[T_GRASS_RH + 2 * i];
        float2 uvN = wp.xz / tile[i] * float2(1, -1);
        gradient2d gN(gx / tile[i], gy / tile[i]);
        c[i] = tc.sample(sr, uvN, gN).rgb;
        if (far > 0.0) {
            float2 uvF = (wp.xz / (tile[i] * 4.3) + float2(0.37, 0.71)) * float2(1, -1);
            c[i] = mix(c[i], tc.sample(sr, uvF, gradient2d(gx / (tile[i] * 4.3), gy / (tile[i] * 4.3))).rgb, far);
        }
        rh[i] = tr.sample(sr, uvN, gN);
        a[i] = w[i] * (rh[i].y + 0.5);
    }
    float amax = max(max(a[0], a[1]), max(a[2], a[3])) - 0.12;
    float b[4], bsum = 0.0001;
    for (int i = 0; i < 4; i++) { b[i] = max(a[i] - amax, 0.0); bsum += b[i]; }
    float3 col = 0.0; float rough = 0.0, height = 0.0, k[4];
    for (int i = 0; i < 4; i++) { k[i] = b[i] / bsum; col += c[i] * tint[i] * k[i]; rough += rh[i].x * k[i]; height += rh[i].y * k[i]; }
    // steep faces: rock projected sideways
    float3 fnw = normalize(cross(dfdx(wp), dfdy(wp)));
    float steep = smoothstep(0.55, 0.25, abs(fnw.y));
    float bx = abs(fnw.x) / (abs(fnw.x) + abs(fnw.z) + 0.001);
    if (steep > 0.0) {
        float2 s0 = wp.yx / tile[3] * float2(1, -1), s1 = wp.yz / tile[3] * float2(1, -1);
        gradient2d g0(dfdx(wp.yx) * float2(1, -1) / tile[3], dfdy(wp.yx) * float2(1, -1) / tile[3]);
        gradient2d g1(dfdx(wp.yz) * float2(1, -1) / tile[3], dfdy(wp.yz) * float2(1, -1) / tile[3]);
        float3 sideC = mix(T[T_ROCK].sample(sr, s0, g0).rgb, T[T_ROCK].sample(sr, s1, g1).rgb, bx) * tint[3];
        float4 sideH = mix(T[T_ROCK_RH].sample(sr, s0, g0), T[T_ROCK_RH].sample(sr, s1, g1), bx);
        col = mix(col, sideC, steep); rough = mix(rough, sideH.x, steep); height = mix(height, sideH.y, steep);
    }
    // large-scale variation, drier grass in patches
    float macro = smoothstep(0.15, 0.85, texF(T[T_WEATHER], sr, wp.xz / 45.0).x);
    col *= mix(0.82, 1.12, macro);
    col = mix(col, col * float3(1.18, 1.06, 0.78), k[0] * smoothstep(0.45, 0.8, macro) * 0.7);
    // mud in hollows (fresh crater mud comes with the physics, 12.4)
    float mud = hollow * (k[1] + k[0] * 0.3) * 0.7;
    col = mix(col, col * float3(0.64, 0.6, 0.55), mud);
    rough = mix(rough, 0.48, mud * 0.85);
    Surface o;
    o.albedo = col * in.col.w;                                   // AO baked in Blender (vertex alpha)
    o.rough = clamp(rough, 0.35, 1.0);
    o.metal = 0.0;
    // puddles: where the mud is deep and the detail low, and patches of standing water on flat dirt
    float wet = F.lmGain.w;
    float pudPatch = smoothstep(0.58, 0.74, noise3(float3(wp.xz * 0.32, 5.0)) * 0.5 + 0.5) * (k[1] + k[0] * 0.4);
    float pud = max(smoothstep(0.15, 0.42, mud - height * 0.3), pudPatch) * wet * smoothstep(0.85, 0.97, Nw.y) * (1.0 - k[0] * 0.9);
    float rip = pud > 0.0 ? ripples(wp, F.camPos.w, wet) : 0.0;
    o.n = bumpFrom(mix(height * 0.7 * (1.0 - mud * 0.7), rip * 0.021, pud), 1.0, wp, Nw);
    float wk = 0.6 * (1.0 - k[0] * 0.8);
    float wv = wet * mix(0.6, 1.0, saturate(Nw.y)) * wk, st = streaksAt(wp, Nw, wet);
    o.albedo *= mix(1.0, 0.6, wv) * (1.0 - st * 0.15);
    o.rough = mix(o.rough, 0.12, clamp(wv * 0.8 + st * 0.15, 0.0, 0.95));
    o.albedo *= mix(1.0, 0.4, pud);
    o.rough = mix(o.rough, 0.03, pud);
    o.refl = pud;
    o.emissive = 0.0;
    return o;
}

// ---------------- limestone boulders (v11 Phase 2, rockMat) ----------------
// Each boulder is a library template scaled by r: its own space is the template's, scaled (D.ext.x = r).
static Surface limestone(VOut in, constant Frame& F, constant Draw& D, array<texture2d<float>, T_COUNT> T, sampler sr, sampler sc) {
    float3 P = in.pl * D.ext.x, Nl = normalize(in.nl), Nw = normalize(in.nw);
    const float s = 1.0 / 1.2;
    float3 base = triplanar(T[T_LIME], sr, P, Nl, s).rgb;
    float4 rhS = triplanar(T[T_LIME_RH], sr, P, Nl, s);
    float4 wtr = triplanar(T[T_WEATHER], sr, P, Nl, 0.6);
    base *= mix(float3(0.78, 0.76, 0.72), float3(1.0, 0.98, 0.94), wtr.x);
    base = mix(base, float3(0.5, 0.5, 0.38), smoothstep(0.72, 0.8, wtr.y) * 0.55);
    base = mix(base, float3(0.12, 0.11, 0.1), smoothstep(0.9, 0.96, wtr.z) * 0.5);
    base *= in.col.x;                                             // baked AO with carved pits, grooves, cracks
    Surface o;
    o.albedo = base; o.rough = clamp(rhS.x + 0.05, 0.88, 1.0); o.metal = 0.0;
    float coarse = triplanar(T[T_LIME_RH], sr, P, Nl, s * 0.3).y;
    o.n = bumpFrom(rhS.y * 0.7 + coarse * 1.2, 1.8, in.pw, Nw);
    float w = wetAt(in.pw, Nw, false, F, T[T_RAIN_OCC], sc), st = streaksAt(in.pw, Nw, F.lmGain.w);
    o.albedo *= mix(1.0, 0.6, w) * (1.0 - st * 0.15);
    o.rough = mix(o.rough, 0.12, clamp(w * 0.8 + st * 0.15, 0.0, 0.95));
    o.emissive = 0.0; o.refl = 0.0;
    return o;
}

// ---------------- bronze braziers and coals (v11 Phase 5.2) ----------------
static Surface bronze(VOut in, constant Frame& F) {
    float ao = in.col.x, soot = in.col.y; float3 p = in.pl;
    float n1 = noise3(p * 14.0) * 0.5 + 0.5, n2 = noise3(p * 55.0) * 0.5 + 0.5;
    float verd = saturate(smoothstep(0.52, 0.74, n1) * 0.75 + (1.0 - ao) * 1.6) * (1.0 - soot);
    float3 br = mix(float3(0.46, 0.29, 0.12), float3(0.62, 0.43, 0.19), n2);
    float3 c = mix(mix(br, float3(0.15, 0.33, 0.27), verd), float3(0.022, 0.02, 0.018), soot);
    Surface o;
    o.albedo = c * (ao * 0.7 + 0.3);
    float dull = max(verd, soot);
    o.metal = (1.0 - dull) * 0.95;
    o.rough = mix(0.3, 0.85, dull) + n2 * 0.1;
    o.n = bumpFrom(n1 * 0.5 + n2 * 0.3, 0.25, in.pw, normalize(in.nw));
    o.emissive = 0.0; o.refl = 0.0;
    return o;
}
static Surface coals(VOut in, constant Frame& F) {
    float3 p = in.pl;
    float crack = smoothstep(0.35, 0.6, worley3(p * 11.0));
    float pulse = noise3(p * 4.0 + float3(0.0, F.camPos.w * 0.7, 0.0)) * 0.5 + 0.5;
    float glow = (crack * 0.85 + pulse * 0.3) * F.day.w;          // follows the fire (barely glowing once it dies at daybreak)
    Surface o;
    o.albedo = float3(0.03, 0.025, 0.022); o.rough = 0.95; o.metal = 0.0; o.n = normalize(in.nw); o.refl = 0.0;
    o.emissive = mix(float3(0.9, 0.12, 0.02), float3(1.0, 0.45, 0.08), saturate(glow)) * glow * 4.0;
    return o;
}

fragment SceneOut fs_scene(VOut in [[stage_in]], constant Frame& F [[buffer(1)]], constant Draw& D [[buffer(2)]],
                         constant Damage& G [[buffer(3)]], array<texture2d<float>, T_COUNT> T [[texture(0)]],
                         depthcube_array<float> brzShadow [[texture(T_COUNT)]], depth2d<float> moonShadowMap [[texture(T_COUNT + 1)]],
                         texture3d<float> fogG [[texture(FOG_SLOT)]],
                         sampler sRep [[sampler(0)]], sampler sClamp [[sampler(1)]]) {
    Surface s; s.refl = 0.0;
    float3 baked = 0.0;
    float bowl = 1.0;
    if (D.kind == K_TEMPLE) {
        s = granite(in, F, D, G, T, sRep, sClamp);
        float2 u = in.uv;
        float3 cool = lmDecode(T[T_LM_MOON].sample(sClamp, u).rgb, F.lmK[0]) * F.lmu.x + lmDecode(T[T_LM_SKY].sample(sClamp, u).rgb, F.lmK[1]) * F.lmu.y;
        float3 warm = lmDecode(T[T_LM_BL].sample(sClamp, u).rgb, F.lmK[2]) * F.lmu.z + lmDecode(T[T_LM_BR].sample(sClamp, u).rgb, F.lmK[3]) * F.lmu.w;
        baked = cool * F.lmGain.x + warm * F.lmGain.y;
    } else if (D.kind == K_LOOSE) {
        s = granite(in, F, D, G, T, sRep, sClamp);
        baked = terrainLight(in.pw, F, T[T_LM_COOL], T[T_LM_BRAZ], sClamp) * 0.5;
    } else if (D.kind == K_TERRAIN) {
        s = ground(in, F, T, sRep, sClamp);
        baked = terrainLight(in.pw, F, T[T_LM_COOL], T[T_LM_BRAZ], sClamp);
        bowl = bowlVis(in.pw, F.bowlSrc[0], F.bowlLip[0]) * bowlVis(in.pw, F.bowlSrc[1], F.bowlLip[1]);
    } else if (D.kind == K_COALS) {
        s = coals(in, F);
    } else if (D.kind == K_LAND) {                                // endless land (v11 Phase 10): grass-coloured slopes, rock when steep or high
        float slope = 1.0 - normalize(in.nw).y, macro = noise3(float3(in.pw.x * 0.01, 0.0, in.pw.z * 0.01)) * 0.5 + 0.5;
        float3 grassC = float3(0.238, 0.228, 0.152) * mix(0.7, 1.05, macro), rockC = float3(0.16, 0.155, 0.15);
        s.albedo = mix(grassC, rockC, max(smoothstep(0.25, 0.55, slope), smoothstep(60.0, 160.0, in.pw.y))) * mix(1.0, 0.75, F.lmGain.w);
        s.rough = 0.95; s.metal = 0.0; s.n = normalize(in.nw); s.emissive = 0.0; s.refl = 0.0;
    } else if (D.kind == K_ROCK || D.kind == K_FRAG) {
        s = limestone(in, F, D, T, sRep, sClamp);
        if (D.kind == K_FRAG) {                                    // broken faces: fresh, lighter limestone with a crystalline sparkle
            float3 P = in.pl * D.ext.x;
            float inner = in.col.y, sparkle = pow(noise3(P * 95.0) * 0.5 + 0.5, 14.0);
            float3 fresh = triplanar(T[T_LIME], sRep, P, normalize(in.nl), 1.0 / 1.2).rgb * 1.12 + 0.02;
            s.albedo = mix(s.albedo, fresh * 1.15 + sparkle * 0.5, inner);
            s.rough = mix(s.rough, 0.62 - sparkle * 0.4, inner);
        }
        baked = terrainLight(in.pw, F, T[T_LM_COOL], T[T_LM_BRAZ], sClamp) * 0.5;
    } else {
        s = bronze(in, F);
        if (D.tint.w > 1.5) bowl = bowlVis(in.pw, F.bowlSrc[0], F.bowlLip[0]) * bowlVis(in.pw, F.bowlSrc[1], F.bowlLip[1]);   // stands
    }
    s.albedo *= bowl;                                              // v11: the bowl shade darkens the colour itself
    float3 Ng = normalize(in.nw), V = normalize(F.camPos.xyz - in.pw);
    // three.js geometry roughness: the surface's curvature across the pixel widens the highlight (no sparkling pixels)
    float3 dxy = abs(dfdx(Ng)) + abs(dfdy(Ng));
    s.rough = min(max(s.rough, 0.0525) + max(max(dxy.x, dxy.y), dxy.z), 1.0);
    float3 c = s.albedo * baked + s.emissive;
    c += s.albedo * (1.0 - s.metal) * mix(F.hemiGround.rgb, F.hemiSky.rgb, s.n.y * 0.5 + 0.5) * M_1_PI_F;
    // braziers: inverse-square point lights with soft shadows (the bronze parts cast none, as in v11)
    for (int i = 0; i < 2; i++) {
        float3 Ld = F.brzPos[i].xyz - in.pw; float d2 = dot(Ld, Ld);
        float3 irr = F.brzCol[i].rgb / max(d2, 0.01);
        if (dot(irr, float3(1.0)) < 1e-4) continue;
        float3 L = Ld * rsqrt(d2);
        if (dot(s.n, L) <= 0.0) continue;                          // facing away: no light, no shadow lookup
        float sh = (D.kind == K_COALS || F.occ.w > 0.5) ? 1.0 : pointShadow(i, in.pw, Ng, F, brzShadow, in.pos.xy);
        c += directLight(s, s.n, V, L, irr * sh);
    }
    // moon (hidden behind the clouds: faint, until lightning boosts it)
    c += directLight(s, s.n, V, F.moonDir.xyz, F.moonCol.rgb * moonShadow(in.pw, Ng, F, moonShadowMap));
    if (F.strike.w > 0.01) { float3 Ld = F.strike.xyz - in.pw; float d2 = dot(Ld, Ld);
        c += directLight(s, s.n, V, Ld * rsqrt(d2), float3(0.62, 0.69, 1.0) * F.strike.w / max(d2, 0.01)); }
    if (F.occ.z > 0.5 && F.occ.z < 3.5) {                          // debug views (TEMPLE_DEBUG)
        float v = F.occ.z < 1.5 ? pointShadow(0, in.pw, Ng, F, brzShadow, in.pos.xy) : F.occ.z < 2.5 ? bowl : moonShadow(in.pw, Ng, F, moonShadowMap);
        SceneOut o; o.color = float4(float3(v), 1.0) * 0.3; o.nrm = 0.0; return o;
    }
    float dist = distance(in.pw, F.camPos.xyz);
    float4 I = fogAt(in.pw, in.pos.xy, F, fogG);                    // colour * T + S (v11 scene.fogNode)
    SceneOut o;
    o.color = D.kind == K_LAND ? float4(mix(c * I.w + I.xyz, F.fog.rgb * I.w + I.xyz, 1.0 - exp(-max(dist - 80.0, 0.0) * 0.0022)), 1.0) : float4(c * I.w + I.xyz, 1.0);
    // SSR mask (v11 Phase 7.4): water x Fresnel; the reflection mixes with the water, it does not replace it
    float3 nv = normalize((F.view * float4(s.n, 0.0)).xyz), pv = (F.view * float4(in.pw, 1.0)).xyz;
    float fres = pow(1.0 - saturate(dot(nv, -normalize(pv))), 4.0) * 0.85 + 0.15;
    o.nrm = float4(nv, s.refl * fres);
    return o;
}


// ================= grass (v11 Phase 9) =================
// A compute pass per layer places the tufts on the fine relief, keeps only those with grass, and only those in view
// (frustum test), and appends them to a compact buffer with an indirect instance count: the vertex stage then runs only
// for visible tufts. Each tuft is 3 thin blades of 5 triangles, shaped and blown by the storm wind in the vertex stage.
struct GrassLayer { float spacing; int N; float wMul; float f0; float f1; float f2; float f3; float wind; };   // wind: calmer by day
struct Tuft { float4 a; float4 b; float4 c; };   // a: x, ground, z, height; b: angle, gust, trample, dry; c: ground grass colour

constant float3 WIND = float3(4.5, 0.0, 2.2);
static float grassHash(float2 c) { return fract(sin(dot(c, float2(12.9898, 78.233))) * 43758.5453); }

kernel void grass_fill(uint id [[thread_position_in_grid]], constant Frame& F [[buffer(0)]], constant GrassLayer& G [[buffer(1)]],
                       device Tuft* out [[buffer(2)]], device atomic_uint* args [[buffer(3)]],
                       texture2d<float> splat [[texture(0)]], texture2d<float> fineH [[texture(1)]], texture2d<float> occ [[texture(2)]],
                       texture2d<float> weather [[texture(3)]], texture2d<float> grassTex [[texture(4)]], texture2d<float> trample [[texture(5)]]) {
    if (id >= uint(G.N * G.N)) return;
    constexpr sampler sc(filter::linear, address::clamp_to_edge, mip_filter::linear);
    constexpr sampler sr(filter::linear, address::repeat, mip_filter::linear);
    float fid = float(id), iz = floor(fid / G.N), ix = fid - iz * G.N;
    float2 cam = F.camPos.xz;
    float2 cell = float2(ix, iz) + floor(cam / G.spacing) - G.N / 2;
    float h1 = grassHash(cell), h2 = grassHash(cell + 17.3), h3 = grassHash(cell + 41.7), h4 = grassHash(cell + 7.1), h5 = grassHash(cell + 91.3), h6 = grassHash(cell + 3.9);
    float2 xz = (cell + float2(h1, h2)) * G.spacing;
    float d = length(xz - cam);
    float fade = smoothstep(G.f0, G.f1, d) * (1.0 - smoothstep(G.f2, G.f3, d));
    if (fade <= 0.0) return;
    float4 sp = splat.sample(sc, float2((xz.x + 65.0) / 130.0, 1.0 - (-xz.y + 65.0) / 130.0), level(0));
    float grassAmt = 1.0 - saturate(sp.x * 0.8 + sp.y * 1.2 + sp.z * 1.6);
    if (h3 >= grassAmt * 0.95) return;
    const float FN = 641.0, FSTEP = 130.0 / 640.0;
    float ground = fineH.sample(sc, ((xz + 65.0) / FSTEP + 0.5) / FN, level(0)).x;
    float2 ouv = (xz + F.occ.x) / (F.occ.x * 2.0);
    if (all(ouv > 0.0) && all(ouv < 1.0) && occ.sample(sc, float2(ouv.x, 1.0 - ouv.y), level(0)).x * F.occ.y > ground + 0.15) return;   // never on stone
    float H = mix(0.2, 0.5, h4) * (h5 < 0.04 ? 2.2 : 1.0) * fade;
    // frustum test on the tuft's base and tip (with a margin for the bending)
    float4 c0 = F.viewProj * float4(xz.x, ground, xz.y, 1.0), c1 = F.viewProj * float4(xz.x, ground + H, xz.y, 1.0);
    float m = 1.15;
    bool in0 = c0.w > 0.0 && all(abs(c0.xy) < c0.w * m + 0.6), in1 = c1.w > 0.0 && all(abs(c1.xy) < c1.w * m + 0.6);
    if (!in0 && !in1) return;
    float t = F.camPos.w;
    float gust = noise3(float3(xz * 0.12 - WIND.xz * (t * 0.05), t * 0.3)) * 0.5 + 0.5;
    float dry = smoothstep(0.45, 0.75, noise3(float3(xz * 0.08, 3.0)) * 0.5 + 0.5) * 0.8 + h5 * 0.2;
    float macro = smoothstep(0.15, 0.85, weather.sample(sr, float2(xz.x, -xz.y) / 45.0, level(0)).x);
    float3 gc = grassTex.sample(sr, float2(xz.x, -xz.y) / 2.4, level(3)).rgb * mix(0.82, 1.12, macro);
    gc = mix(gc, gc * float3(1.18, 1.06, 0.78), smoothstep(0.45, 0.8, macro) * 0.7);
    uint k = atomic_fetch_add_explicit(&args[1], 1u, memory_order_relaxed);
    out[k].a = float4(xz.x, ground, xz.y, H);
    float tr = trample.sample(sc, (xz + 65.0) / 130.0, level(0)).x;      // flattened by boulders, recovers in ~12 s
    out[k].b = float4(h6 * 6.2832, gust * 1.1 + 0.3, tr, dry);
    out[k].c = float4(gc, 1.0);
}

struct GOut { float4 pos [[position]]; float3 pw; float3 n; float y; float dry; float k; float3 gc; };

vertex GOut vs_grass(uint vid [[vertex_id]], uint iid [[instance_id]], const device packed_float3* blade [[buffer(0)]],
                     const device Tuft* tufts [[buffer(1)]], constant Frame& F [[buffer(2)]], constant GrassLayer& G [[buffer(3)]]) {
    float3 ab = float3(blade[vid]);
    Tuft tf = tufts[iid];
    float4 a = tf.a, bb = tf.b;
    float t = F.camPos.w, k = ab.z, th = bb.x + k * 2.1;
    float3 jitter = float3(cos(k * 1.7 + th), 0.0, sin(k * 1.3 + th)) * 0.035 * G.wMul;
    float H = a.w * (k * 0.17 + 0.83);
    float3 sideD = float3(cos(th), 0.0, sin(th)), leanD = float3(-sin(th), 0.0, cos(th));
    float3 wdir = normalize(WIND + float3(0.001, 0.0, 0.0));
    // storm wind: rest lean downwind, two travelling wave trains (3.2 and 5.5 m/s), per-tuft flutter, sideways whip
    float along = a.x * wdir.x + a.z * wdir.z, across = a.z * wdir.x - a.x * wdir.z;
    float w1 = sin(along * 0.45 - t * 3.2), w2 = sin(along * 1.3 + across * 0.6 - t * 5.5);
    float gustF = clamp(w1 * 0.35 + w2 * 0.25 + 0.5 + (bb.y - 0.8) * 0.5, 0.0, 1.4);
    float flutter = sin(t * (bb.x * 0.5 + 5.0) + bb.x * 5.0 + k * 1.9) * 0.25;
    float blow = ((gustF * 1.1 + 0.6) + flutter) * G.wind;
    float3 perpD = float3(-wdir.z, 0.0, wdir.x);
    float3 bendDir = normalize(wdir * max(blow, 0.05) + perpD * (flutter * 1.6) + leanD * 0.2 + leanD * (bb.z * 2.0));
    float phi = clamp((blow * 0.9 + 0.2 + k * 0.12 + bb.z * 1.35) * ab.y, 0.0, 1.5);
    float w = 0.008 * G.wMul * (1.0 - smoothstep(0.55, 1.0, ab.y) * 0.9);
    float3 P = a.xyz + jitter + sideD * (ab.x * w) + float3(0, 1, 0) * (H * ab.y * cos(phi * 0.5)) + bendDir * (H * ab.y * sin(phi * 0.5));
    GOut o;
    o.pos = F.viewProj * float4(P, 1.0);
    o.pw = P;
    o.n = normalize(leanD + float3(0.0, 0.8, 0.0));
    o.y = ab.y; o.dry = bb.w; o.k = k; o.gc = tf.c.rgb;
    return o;
}

fragment SceneOut fs_grass(GOut in [[stage_in]], constant Frame& F [[buffer(1)]], texture3d<float> fogG [[texture(FOG_SLOT)]]) {
    float wet = F.lmGain.w;
    float3 tuft = mix(in.gc, in.gc * float3(1.25, 1.12, 0.8), in.dry * 0.5);
    Surface s;
    s.albedo = tuft * mix(0.45, 1.25, in.y) * (in.k * 0.12 + 0.88) * mix(1.0, 0.8, wet);
    s.rough = mix(0.85, 0.38, wet); s.metal = 0.0; s.n = in.n; s.emissive = 0.0;
    float3 V = normalize(F.camPos.xyz - in.pw);
    float3 c = s.albedo * mix(F.hemiGround.rgb, F.hemiSky.rgb, s.n.y * 0.5 + 0.5) * M_1_PI_F;
    for (int i = 0; i < 2; i++) {                                  // v11: grass receives no shadows
        float3 Ld = F.brzPos[i].xyz - in.pw; float d2 = dot(Ld, Ld);
        c += directLight(s, s.n, V, Ld * rsqrt(d2), F.brzCol[i].rgb / max(d2, 0.01));
    }
    c += directLight(s, s.n, V, F.moonDir.xyz, F.moonCol.rgb);
    if (F.strike.w > 0.01) { float3 Ld = F.strike.xyz - in.pw; float d2 = dot(Ld, Ld); c += directLight(s, s.n, V, Ld * rsqrt(d2), float3(0.62, 0.69, 1.0) * F.strike.w / max(d2, 0.01)); }
    float4 I = fogAt(in.pw, in.pos.xy, F, fogG);
    SceneOut o; o.color = float4(c * I.w + I.xyz, 1.0); o.nrm = 0.0; return o;
}


// ================= sky dome (v11): night gradient, drifting storm clouds =================
static float fbm4(float3 p) { float a = 0.0, w = 1.0; for (int i = 0; i < 4; i++) { a += w * noise3(p); p *= 2.0; w *= 0.5; } return a; }
struct SkyOut { float4 pos [[position]]; float2 ndc; };
vertex SkyOut vs_sky(uint vid [[vertex_id]]) {
    float2 p = float2((vid << 1) & 2, vid & 2) * 2.0 - 1.0;
    SkyOut o; o.pos = float4(p, 0.0, 1.0); o.ndc = p; return o;       // depth 0 = infinitely far (reverse Z)
}
fragment SceneOut fs_sky(SkyOut in [[stage_in]], constant Frame& F [[buffer(1)]], texture3d<float> fogG [[texture(FOG_SLOT)]]) {
    float4 w = F.invViewProj * float4(in.ndc, 1.0, 1.0);
    float3 d = normalize(w.xyz / w.w - F.camPos.xyz);
    float3 col = mix(float3(0.0232, 0.0331, 0.0570), float3(0.0021, 0.0030, 0.0052), smoothstep(0.0, 0.55, d.y));   // #2a3444 -> #070a10
    float2 p = d.xz / (max(d.y, 0.0) + 0.14);
    float t = F.camPos.w; float2 drift = float2(t * 0.018, t * 0.009);
    float c1 = fbm4(float3(p * 1.1 + drift, 0.0)) * 0.5 + 0.5;
    float c2 = fbm4(float3(p * 2.7 - drift * 1.6 + c1 * 1.5, 3.7)) * 0.5 + 0.5;
    float cloud = smoothstep(0.32, 0.8, c1 * 0.65 + c2 * 0.5);
    float3 cloudCol = mix(float3(0.012, 0.015, 0.022), float3(0.07, 0.085, 0.115), c2);
    col = mix(col, cloudCol, cloud * smoothstep(-0.05, 0.12, d.y));
    float fl = pow(max(dot(d, F.flashDir.xyz), 0.0), 5.0);           // lightning lights the clouds from the channel's side
    col += float3(0.55, 0.62, 0.85) * F.rain.y * (fl * 2.2 + 0.12) * (cloud * 1.2 + 0.35);
    float3 night = mix(F.fog.rgb, col, smoothstep(-0.03, 0.2, d.y));
    float3 outc = night;
    if (F.day.x > 0.001) {                                           // daybreak (Phase 11): blue sky, pink dawn, the sun, clouds parting
        float mu = max(dot(d, F.sunDir.xyz), 0.0);
        float3 sky = mix(float3(0.55, 0.62, 0.72), float3(0.16, 0.32, 0.62), smoothstep(0.0, 0.55, d.y));
        sky = mix(sky, sky * float3(1.25, 0.8, 0.85), F.day.y * 0.6);
        sky += float3(1.0, 0.55, 0.32) * F.day.y * pow(mu, 4.0) * (1.0 - smoothstep(0.0, 0.45, d.y)) * 1.4;
        float dc = smoothstep(mix(0.32, 0.62, 1.0 - F.day.z), 0.85, c1 * 0.65 + c2 * 0.5);
        float3 dCloud = mix(float3(0.45, 0.47, 0.52), float3(1.0, 0.97, 0.93), c2) * mix(float3(1.0), float3(1.2, 0.8, 0.75), F.day.y) * (pow(mu, 2.0) * 0.5 + 0.6);
        sky = mix(sky, dCloud, dc * smoothstep(-0.05, 0.12, d.y));
        sky += F.sunCol.rgb * (pow(mu, 900.0) * 30.0 + pow(mu, 12.0) * 0.6) * (1.0 - dc * 0.85);
        outc = mix(night, mix(float3(0.5, 0.56, 0.64), sky, smoothstep(-0.03, 0.2, d.y)), F.day.x);
    }
    float4 I = fogFar(in.pos.xy, F, fogG);                          // veiled like the farthest ground (80 m)
    SceneOut o; o.color = float4(outc * I.w + I.xyz, 1.0); o.nrm = 0.0; return o;
}

// ================= flames (v11 Phase 5.3): the Blender fire simulation as a looping flipbook, two billboards per brazier =================
struct Flame { float4 pos; float4 size; float4 anim; };   // pos xyz; size w,h; anim: phase, speed, fire signal
struct FOut { float4 pos [[position]]; float2 uv; float phase; float speed; float fl; float vz; };
vertex FOut vs_flame(uint vid [[vertex_id]], uint iid [[instance_id]], constant Flame* fl [[buffer(0)]], constant Frame& F [[buffer(1)]]) {
    Flame f = fl[iid];
    float2 q = float2(vid & 1, vid >> 1);                           // triangle strip 0..3
    float3 toCam = F.camPos.xyz - f.pos.xyz; float3 side = normalize(float3(toCam.z, 0.0, -toCam.x));   // turns about the vertical
    float3 P = f.pos.xyz + side * (q.x - 0.5) * f.size.x + float3(0, 1, 0) * (q.y - 0.5) * f.size.y;
    FOut o; o.pos = F.viewProj * float4(P, 1.0); o.vz = -(F.view * float4(P, 1.0)).z; o.uv = q; o.phase = f.anim.x; o.speed = f.anim.y; o.fl = f.anim.z; return o;
}
constant float4 FB = float4(8.0, 8.0, 64.0, 24.0);                 // cols, rows, frames, fps (fire_flipbook.json)
fragment float4 fs_flame(FOut in [[stage_in]], constant Frame& F [[buffer(1)]], texture2d<float> fb [[texture(0)]], texture3d<float> fogG [[texture(FOG_SLOT)]]) {
    constexpr sampler s(filter::linear, address::clamp_to_edge);
    float hs = in.fl * 0.35 + 0.7;                                  // a flare stretches the flames
    float y = in.uv.y / hs, x = in.uv.x - F.flame.x * y * y * 0.12;   // the wind bends the tips
    if (y >= 1.0 || x <= 0.0 || x >= 1.0) discard_fragment();
    float fr = F.camPos.w * FB.w * in.speed + in.phase, f0 = fmod(floor(fr), FB.z), f1 = fmod(f0 + 1.0, FB.z), w = fract(fr);
    float2 t0 = float2((fmod(f0, FB.x) + saturate(x)) / FB.x, (floor(f0 / FB.x) + 1.0 - saturate(y)) / FB.y);
    float2 t1 = float2((fmod(f1, FB.x) + saturate(x)) / FB.x, (floor(f1 / FB.x) + 1.0 - saturate(y)) / FB.y);
    float2 sm = mix(fb.sample(s, t0).xy, fb.sample(s, t1).xy, w);
    float inside = (y < 1.0 && x > 0.0 && x < 1.0) ? 1.0 : 0.0;
    float tt = saturate((sm.x * 0.85 + sm.y * 0.25) * (in.fl * 0.4 + 0.65));   // blackbody ramp, golden core
    float3 c = mix(float3(0.0), float3(0.35, 0.02, 0.0), smoothstep(0.0, 0.25, tt));
    c = mix(c, float3(0.95, 0.25, 0.02), smoothstep(0.25, 0.5, tt));
    c = mix(c, float3(1.0, 0.62, 0.12), smoothstep(0.5, 0.75, tt));
    c = mix(c, float3(1.0, 0.82, 0.42), smoothstep(0.75, 1.0, tt));
    float T = fogG.sample(sampler(filter::linear, address::clamp_to_edge), float3(in.pos.x / F.screen.x, 1.0 - in.pos.y / F.screen.y, saturate(log(max(in.vz, FNEAR) / FNEAR) / log(FFAR / FNEAR)))).w;
    return float4(max(c * 1.5 * inside, 0.0) * T, 0.0);
}


// ================= rain (v11 Phase 7): near drops, far drops, splashes =================
// Each drop falls through a box that follows the camera (wrapped), carried by the wind; camera-facing ribbons stretched
// along the velocity (motion blur). Nearly invisible against the night, bright when backlit by the braziers (forward
// scattering) or in lightning; hidden under the architraves (rain shelter map). Splashes: every near drop splashes where and
// when it reaches the surface below it (fine relief or stone tops): a crown of spikes, droplets in arcs, a spreading ring.
struct RainLayer { float B; float H; float yOff; float layer; };   // box size, height, offset below the camera, 0 near / 1 far
struct ROut { float4 pos [[position]]; float2 q; float3 col [[flat]]; float seed [[flat]]; float pr [[flat]]; float vz; };

static float3 dropCenter(float4 sd, constant Frame& F, constant RainLayer& R, float t, thread float& ftOut) {
    float S = sd.w * 9.0;                                           // 6-12 m/s
    float c = fmod(sd.y - t * S, R.H); c += c < 0.0 ? R.H : 0.0;
    float ft = (R.H - c) / S; ftOut = ft;
    float2 w = sd.xz + WIND.xz * ft, cam = F.camPos.xz;
    float2 xz = cam + fmod(fmod(w - cam + R.B * 0.5, R.B) + R.B, R.B) - R.B * 0.5;
    return float3(xz.x, F.camPos.y - R.H * R.yOff + c, xz.y);
}
static float sheltered(float3 P, constant Frame& F, texture2d<float> occ) {
    constexpr sampler sc(filter::linear, address::clamp_to_edge);
    float2 ouv = (P.xz + F.occ.x) / (F.occ.x * 2.0);
    bool inG = all(ouv > 0.0) && all(ouv < 1.0);
    return (inG && P.y < occ.sample(sc, float2(ouv.x, 1.0 - ouv.y)).x * F.occ.y) ? 0.0 : 1.0;
}
static float surfaceAt(float2 xz, constant Frame& F, texture2d<float> fineH, texture2d<float> occ) {
    constexpr sampler sc(filter::linear, address::clamp_to_edge);
    float h = fineH.sample(sc, ((xz + 65.0) / (130.0 / 640.0) + 0.5) / 641.0, level(0)).x;
    float2 ouv = (xz + F.occ.x) / (F.occ.x * 2.0);
    if (all(ouv > 0.0) && all(ouv < 1.0)) h = max(h, occ.sample(sc, float2(ouv.x, 1.0 - ouv.y), level(0)).x * F.occ.y);
    return h;
}
static float rainLit(float3 P, constant Frame& F) {
    float l = 0.0; for (int i = 0; i < 2; i++) { float3 L = F.brzPos[i].xyz - P; l += F.brzPos[i].w * 0.12 * 0.6 / (dot(L, L) + 0.5); } return l;
}

vertex ROut vs_rain(uint vid [[vertex_id]], uint iid [[instance_id]], const device float4* seeds [[buffer(0)]], constant Frame& F [[buffer(1)]],
                    constant RainLayer& R [[buffer(2)]], texture2d<float> occ [[texture(0)]]) {
    float4 sd = seeds[iid]; float ft;
    float3 C = dropCenter(sd, F, R, F.camPos.w, ft);
    float3 vel = float3(WIND.x, -sd.w * 9.0, WIND.z), dir = normalize(vel);
    float3 toCam = F.camPos.xyz - C; float dist = length(toCam);
    float3 side = normalize(cross(dir, toCam / dist));
    float2 q = float2((vid & 1) ? 1.0 : -1.0, (vid >> 1) ? 1.0 : 0.0);
    float width = R.layer < 0.5 ? (0.0035 + dist * 0.0006) * sd.w : 0.002 + dist * 0.0005;
    float3 P = C + dir * (length(vel) * 0.045 * (q.y - 0.5)) + side * width * q.x;
    float lit = 0.0;
    if (R.layer < 0.5) {
        float3 v = -toCam / dist;
        for (int i = 0; i < 2; i++) { float3 L = F.brzPos[i].xyz - C; float3 l = normalize(L);
            lit += F.brzPos[i].w * 0.12 * (pow(max(dot(v, l), 0.0), 4.0) * 2.5 + 0.2) / (dot(L, L) + 0.5); }   // forward scattering
    } else lit = rainLit(C, F);
    float fade = R.layer < 0.5 ? smoothstep(0.6, 2.0, dist) * (1.0 - smoothstep(R.B * 0.3, R.B * 0.5, dist))
                               : smoothstep(13.0, 18.0, dist) * (1.0 - smoothstep(55.0, 70.0, dist));
    ROut o; o.pos = F.viewProj * float4(P, 1.0); o.vz = -(F.view * float4(P, 1.0)).z; o.q = q;
    o.col = (float3(1.0, 0.55, 0.25) * lit + float3(0.55, 0.62, 0.75) * (F.rain.y * 2.2 + 0.05)) * fade * sheltered(C, F, occ) * F.rain.x * 0.7;
    o.seed = 0.0; o.pr = 0.0;
    return o;
}
fragment float4 fs_rain(ROut in [[stage_in]], constant Frame& F [[buffer(1)]], texture3d<float> fogG [[texture(FOG_SLOT)]]) {
    float fogT = fogG.sample(sampler(filter::linear, address::clamp_to_edge), float3(in.pos.x / F.screen.x, 1.0 - in.pos.y / F.screen.y, saturate(log(max(in.vz, FNEAR) / FNEAR) / log(FFAR / FNEAR)))).w;
    return float4(in.col * (1.0 - abs(in.q.x)) * sin(in.q.y * 3.14159) * fogT, 0.0);
}

constant float SPL_DUR = 0.13;
// Where and when the drop met the surface: the splash stays where it landed (the drop's own fall goes on below ground).
static float4 splashState(float4 sd, constant Frame& F, constant RainLayer& R, texture2d<float> fineH, texture2d<float> occ) {
    float ft; float3 C = dropCenter(sd, F, R, F.camPos.w, ft);
    float S = sd.w * 9.0;
    float since = (surfaceAt(C.xz, F, fineH, occ) - C.y) / S;
    float fti = ft - max(since, 0.0);
    float2 w = sd.xz + WIND.xz * fti, cam = F.camPos.xz;
    float2 xz = cam + fmod(fmod(w - cam + R.B * 0.5, R.B) + R.B, R.B) - R.B * 0.5;
    return float4(xz.x, surfaceAt(xz, F, fineH, occ), xz.y, since);
}
static float3 splLight(float3 P, constant Frame& F) { return float3(0.55, 0.62, 0.75) * (F.rain.y * 2.2 + 0.06) + float3(1.0, 0.55, 0.25) * rainLit(P, F); }

vertex ROut vs_splash(uint vid [[vertex_id]], uint iid [[instance_id]], const device float4* seeds [[buffer(0)]], constant Frame& F [[buffer(1)]],
                      constant RainLayer& R [[buffer(2)]], texture2d<float> fineH [[texture(0)]], texture2d<float> occ [[texture(1)]]) {
    float4 sd = seeds[iid];
    float4 st = splashState(sd, F, R, fineH, occ);
    float active = (st.w >= 0.0 && st.w < SPL_DUR) ? 1.0 : 0.0;
    float3 C = st.xyz + float3(0, 0.005, 0);
    float2 q = float2((vid & 1) ? 1.0 : -1.0, (vid >> 1) ? 1.0 : 0.0);
    ROut o;
    float d = distance(C, F.camPos.xyz);
    float fade = (1.0 - smoothstep(R.B * 0.3, R.B * 0.48, d)) * smoothstep(0.5, 1.5, d);
    o.col = splLight(C, F) * fade * F.rain.x * active;
    o.seed = sd.x + sd.z; o.pr = saturate(st.w / SPL_DUR); o.q = q;
    float3 P;
    if (R.layer < 0.5) {                                           // crown: camera-facing
        float size = 0.16 * sd.w * active;
        float3 right = normalize(cross(float3(0, 1, 0), F.camPos.xyz - C));
        P = C + right * q.x * size + float3(0, 1, 0) * q.y * size;
    } else {                                                       // ring: lying flat on the surface
        float r = 0.075 * sd.w * active;
        P = C + float3(q.x * r, 0.0, (q.y * 2.0 - 1.0) * r);
    }
    o.pos = F.viewProj * float4(P, 1.0); o.vz = -(F.view * float4(P, 1.0)).z;
    return o;
}
static float shash(float sd, float k) { return fract(sin(sd * (12.9898 + k * 7.31)) * 43758.5453); }
fragment float4 fs_crown(ROut in [[stage_in]], constant Frame& F [[buffer(1)]], texture3d<float> fogG [[texture(FOG_SLOT)]]) {
    float fogT = fogG.sample(sampler(filter::linear, address::clamp_to_edge), float3(in.pos.x / F.screen.x, 1.0 - in.pos.y / F.screen.y, saturate(log(max(in.vz, FNEAR) / FNEAR) / log(FFAR / FNEAR)))).w;
    float cx = in.q.x, cy = in.q.y, pr = in.pr, sd = in.seed;
    float crown = 0.0, rim = pr * 0.55 + 0.1;
    for (int k = 0; k < 8; k++) {
        float xk = (float(k) / 7.0 * 2.0 - 1.0) * rim, hk = max(1.0 - pr / 0.55, 0.0) * (shash(sd, k) * 0.25 + 0.15);
        crown = max(crown, smoothstep(0.03, 0.0, abs(cx - xk)) * (cy < hk ? 1.0 : 0.0));
    }
    float drops = 0.0;
    for (int k = 0; k < 6; k++) {
        float vx = (float(k) / 5.0 * 2.0 - 1.0) * (shash(sd, k + 10) * 0.6 + 0.9), vy = shash(sd, k + 20) * 1.6 + 1.6;
        float tt = pr * 0.6, px = vx * tt, py = vy * tt - tt * tt * 4.5;
        float qx = px - vx * 0.05, qy = py - (vy - tt * 9.0) * 0.05;          // a little back along the motion: motion blur
        float2 ab = float2(px - qx, py - qy), ap = float2(cx - qx, cy - qy);
        float h = saturate(dot(ap, ab) / max(dot(ab, ab), 1e-5));
        drops = max(drops, smoothstep(0.035, 0.0, length(ap - ab * h)) * (py > 0.0 ? 1.0 : 0.0));
    }
    return float4(in.col * max(crown * 0.8, drops) * (1.0 - pr * 0.5) * fogT, 0.0);
}
fragment float4 fs_ring(ROut in [[stage_in]], constant Frame& F [[buffer(1)]], texture3d<float> fogG [[texture(FOG_SLOT)]]) {
    float fogT = fogG.sample(sampler(filter::linear, address::clamp_to_edge), float3(in.pos.x / F.screen.x, 1.0 - in.pos.y / F.screen.y, saturate(log(max(in.vz, FNEAR) / FNEAR) / log(FFAR / FNEAR)))).w;
    float pr = in.pr, r = length(float2(in.q.x, in.q.y * 2.0 - 1.0)), rr = pr * 0.85 + 0.1;
    float ring = smoothstep(0.09, 0.0, abs(r - rr)) * (1.0 - pr) + smoothstep(0.5, 0.0, r) * 0.25 * max(1.0 - pr * 2.0, 0.0);
    return float4(in.col * ring * fogT, 0.0);
}


// ================= particles (v11 GPUParticles) =================
// A ring of particles per system on the GPU: A pos.xyz + age, B vel.xyz + life, C rgb + alpha, D size start, size end,
// cooling rate. The CPU only stages new particles; one compute pass copies them into the ring, one moves everything
// (gravity, drag, wind, ground). Drawn as camera-facing sprites (or velocity streaks), lit and blended, or additive.
struct PParams { float gravity; float drag; float wind; float ground; float additive; float cool; float stretch; float falloff;
                 float inner; float maxScreen; float groundFade; float dt; uint count; uint cursor; uint maxN; uint pad; };

kernel void part_spawn(uint id [[thread_position_in_grid]], constant PParams& P [[buffer(0)]], const device float4* stage [[buffer(1)]],
                       device float4* A [[buffer(2)]], device float4* B [[buffer(3)]], device float4* C [[buffer(4)]], device float4* D [[buffer(5)]]) {
    if (id >= P.count) return;
    uint dst = (id + P.cursor) % P.maxN;
    A[dst] = stage[id * 4]; B[dst] = stage[id * 4 + 1]; C[dst] = stage[id * 4 + 2]; D[dst] = stage[id * 4 + 3];
}
static float groundH(float3 p, texture2d<float> fineH) {
    constexpr sampler sc(filter::linear, address::clamp_to_edge);
    return fineH.sample(sc, ((p.xz + 65.0) / (130.0 / 640.0) + 0.5) / 641.0, level(0)).x;
}
kernel void part_update(uint id [[thread_position_in_grid]], constant PParams& P [[buffer(0)]],
                        device float4* A [[buffer(2)]], device float4* B [[buffer(3)]], texture2d<float> fineH [[texture(0)]]) {
    if (id >= P.maxN) return;
    float4 a = A[id], b = B[id];
    if (a.w >= b.w) return;
    float3 vel = b.xyz; vel.y -= P.gravity * P.dt;
    vel = vel * exp(-P.drag * P.dt) + float3(WIND.x, 0.0, WIND.z) * P.wind * P.dt;
    float3 pos = a.xyz + vel * P.dt;
    if (P.ground > 0.5) { float h = groundH(pos, fineH); if (pos.y < h) { pos.y = h; vel.y *= -0.25; vel.x *= 0.5; vel.z *= 0.5; } }
    A[id] = float4(pos, a.w + P.dt); B[id] = float4(vel, b.w);
}

struct POut { float4 pos [[position]]; float2 uv; float4 col; float viewZ; float temp; float gf; };
vertex POut vs_part(uint vid [[vertex_id]], uint iid [[instance_id]], constant PParams& P [[buffer(0)]], constant Frame& F [[buffer(1)]],
                    const device float4* A [[buffer(2)]], const device float4* B [[buffer(3)]], const device float4* C [[buffer(4)]], const device float4* D [[buffer(5)]],
                    texture2d<float> fineH [[texture(0)]]) {
    float4 a = A[iid], b = B[iid], c = C[iid], d = D[iid];
    float t = saturate(a.w / max(b.w, 1e-4));
    bool alive = a.w < b.w;
    float4 vp = F.view * float4(a.xyz, 1.0);
    float camDist = -vp.z;
    float base = mix(d.x, d.y, t);
    float2 q = float2((vid & 1) ? 0.5 : -0.5, (vid >> 1) ? 0.5 : -0.5);
    float2 sc; float ang = 0.0;
    if (P.stretch > 0.0) {                                              // velocity streaks: long along the on-screen velocity
        float2 vv = (F.view * float4(b.xyz, 0.0)).xy;
        ang = atan2(vv.y, vv.x) - M_PI_F / 2.0;
        sc = float2(base, base + length(vv) * P.stretch);
    } else sc = float2(min(base, camDist * P.maxScreen));               // capped on screen: no full-screen puff at the lens
    if (!alive) sc = 0.0;
    float2 o = q * sc; o = float2(o.x * cos(ang) - o.y * sin(ang), o.x * sin(ang) + o.y * cos(ang));
    POut out; out.pos = F.proj * (vp + float4(o, 0.0, 0.0)); out.uv = q + 0.5; out.viewZ = camDist;
    out.col = c; out.temp = P.cool > 0.5 ? pow(1.0 - t, max(d.z, 0.2)) : 1.0;
    float op = c.w * smoothstep(0.0, 0.08, t) * (1.0 - smoothstep(0.55, 1.0, t)) * P.inner;
    if (P.groundFade > 0.0) op *= smoothstep(0.0, base * P.groundFade, a.y - groundH(a.xyz, fineH));
    out.col.w = op; out.gf = 0.0;
    return out;
}
static float partShape(POut in, constant PParams& P) {
    float r = length(in.uv - 0.5) * 2.0;
    return in.col.w * pow(saturate(1.0 - r), P.falloff) * smoothstep(0.4, 2.0, in.viewZ);
}
fragment float4 fs_part_lit(POut in [[stage_in]], constant PParams& P [[buffer(0)]], constant Frame& F [[buffer(1)]], texture3d<float> fogG [[texture(FOG_SLOT)]]) {
    float op = partShape(in, P);
    float4 I = fogG.sample(sampler(filter::linear, address::clamp_to_edge), float3(in.pos.x / F.screen.x, 1.0 - in.pos.y / F.screen.y, saturate(log(max(in.viewZ, FNEAR) / FNEAR) / log(FFAR / FNEAR))));
    float3 col = in.col.rgb * (1.0 + F.rain.y * 1.4) * I.w + I.xyz;    // lit sprites take the fog, brighten in lightning
    return float4(col, op);
}
fragment float4 fs_part_add(POut in [[stage_in]], constant PParams& P [[buffer(0)]], constant Frame& F [[buffer(1)]], texture3d<float> fogG [[texture(FOG_SLOT)]]) {
    float op = partShape(in, P);
    op *= fogG.sample(sampler(filter::linear, address::clamp_to_edge), float3(in.pos.x / F.screen.x, 1.0 - in.pos.y / F.screen.y, saturate(log(max(in.viewZ, FNEAR) / FNEAR) / log(FFAR / FNEAR)))).w;
    float3 col = in.col.rgb;
    if (P.cool > 0.5) {                                                 // sparks cool down, each at its own rate
        float tp = in.temp;
        float3 c = mix(float3(0.0), float3(0.6, 0.08, 0.01) * 0.6, smoothstep(0.0, 0.3, tp));
        c = mix(c, float3(1.0, 0.4, 0.06) * 1.2, smoothstep(0.3, 0.65, tp));
        c = mix(c, float3(1.0, 0.8, 0.45) * 2.2, smoothstep(0.65, 1.0, tp));
        col = c * in.col.x; op *= smoothstep(0.02, 0.2, tp);
    }
    return float4(col * op, 0.0);
}


// ================= lightning channel (v11 Phase 6): camera-facing ribbons, white-hot core and bluish halo =================
struct Seg { float4 a; float4 b; };                               // a.w appearance time, b.w width (1 = main channel)
struct Bolt { float t; float stroke; float lead; float on; };
struct BOut { float4 pos [[position]]; float side; float tA [[flat]]; float w [[flat]]; };
vertex BOut vs_bolt(uint vid [[vertex_id]], uint iid [[instance_id]], const device Seg* segs [[buffer(0)]], constant Frame& F [[buffer(1)]]) {
    Seg sg = segs[iid];
    float side = (vid & 1) ? 1.0 : -1.0, along = (vid >> 1) ? 1.0 : 0.0;
    float3 a = sg.a.xyz, b = sg.b.xyz, pos = mix(a, b, along), dir = normalize(b - a), toCam = normalize(F.camPos.xyz - pos);
    float width = sg.b.w * 0.11 + distance(F.camPos.xyz, pos) * 0.0011;   // a thin channel, a minimum width on screen
    BOut o; o.pos = F.viewProj * float4(pos + normalize(cross(dir, toCam)) * side * width, 1.0);
    o.side = side; o.tA = sg.a.w; o.w = sg.b.w; return o;
}
fragment float4 fs_bolt(BOut in [[stage_in]], constant Bolt& B [[buffer(0)]]) {
    float s = in.side, core = exp(-28.0 * s * s), halo = exp(-2.5 * s * s);
    float seen = B.t >= in.tA ? 1.0 : 0.0, mainC = in.w > 0.9 ? 1.0 : 0.0;
    float tip = exp(-(B.t - in.tA) * 35.0);                          // the newest steps glow brightest
    float I = seen * (B.lead * (in.w * 0.2 + tip * 1.1) + B.stroke * mix(0.18, 1.0, mainC));
    return float4((float3(1.0, 0.98, 1.0) * core * 2.2 + float3(0.45, 0.58, 1.0) * halo * 0.9) * I, 0.0);
}


// ================= screen-space reflections (v11 Phase 7.4: three.js SSRNode, half resolution, 12 m, thickness 0.25) =================
// Only the pixels marked as water trace: view-space ray from the reflected direction, marched against the depth buffer,
// refined by bisection, faded towards the screen's edges and the end of the ray.
static float3 viewPosAt(float2 uv, float dz, constant Frame& F) {
    float4 c = float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, dz, 1.0);
    float4x4 ip = F.view * F.invViewProj;                             // clip -> view
    float4 v = ip * c; return v.xyz / v.w;
}
kernel void ssr_trace(uint2 id [[thread_position_in_grid]], constant Frame& F [[buffer(0)]], texture2d<float> hdr [[texture(0)]],
                      texture2d<float> nrm [[texture(1)]], depth2d<float> depth [[texture(2)]], texture2d<float, access::write> dst [[texture(3)]]) {
    uint W = dst.get_width(), H = dst.get_height();
    if (id.x >= W || id.y >= H) return;
    constexpr sampler sl(filter::linear, address::clamp_to_edge), sn(filter::nearest, address::clamp_to_edge);
    float2 uv = (float2(id) + 0.5) / float2(W, H);
    float4 nm = nrm.sample(sn, uv);
    if (nm.w < 0.002) { dst.write(float4(0.0), id); return; }
    float dz = depth.sample(sn, uv);
    if (dz <= 0.0) { dst.write(float4(0.0), id); return; }
    float3 P = viewPosAt(uv, dz, F), Vd = normalize(P), N = normalize(nm.xyz);
    float3 R = reflect(Vd, N);
    if (R.z > 0.0 && P.z + R.z * 12.0 > -0.1) { }                     // towards the camera: still traced, clipped below
    const int STEPS = 40; const float maxDist = 12.0, thick = 0.25;
    float3 prev = P; float hit = 0.0; float2 huv = 0.0; float tHit = 0.0;
    for (int i = 1; i <= STEPS; i++) {
        float t = maxDist * pow(float(i) / STEPS, 1.6);              // denser steps near the surface
        float3 Q = P + R * t;
        if (Q.z > -0.05) break;
        float4 c = F.proj * float4(Q, 1.0); float2 q = c.xy / c.w; float2 quv = float2(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5);
        if (any(quv < 0.0) || any(quv > 1.0)) break;
        float sz = viewPosAt(quv, depth.sample(sn, quv), F).z;        // scene depth along that pixel (view z, negative)
        float diff = sz - Q.z;                                        // > 0: the ray is behind the surface
        if (diff > 0.0 && diff < thick + t * 0.02) {
            float3 a = prev, b = Q;                                   // bisection
            for (int k = 0; k < 5; k++) {
                float3 m = (a + b) * 0.5; float4 cm = F.proj * float4(m, 1.0); float2 mq = cm.xy / cm.w; float2 muv = float2(mq.x * 0.5 + 0.5, 0.5 - mq.y * 0.5);
                float mz = viewPosAt(muv, depth.sample(sn, muv), F).z;
                if (mz - m.z > 0.0) b = m; else a = m;
            }
            float4 cb = F.proj * float4(b, 1.0); float2 bq = cb.xy / cb.w;
            huv = float2(bq.x * 0.5 + 0.5, 0.5 - bq.y * 0.5); hit = 1.0; tHit = t; break;
        }
        prev = Q;
    }
    if (hit < 0.5) { dst.write(float4(0.0), id); return; }
    float2 e = smoothstep(0.0, 0.08, huv) * smoothstep(0.0, 0.08, 1.0 - huv);
    float fade = e.x * e.y * (1.0 - smoothstep(0.7, 1.0, tHit / maxDist));
    dst.write(float4(hdr.sample(sl, huv).rgb, fade), id);
}
// The water mixes in its reflection by its mask (v11: mix(scene, ssr, ssr.a * mask)).
kernel void ssr_composite(uint2 id [[thread_position_in_grid]], texture2d<float, access::read_write> hdr [[texture(0)]],
                          texture2d<float> nrm [[texture(1)]], texture2d<float> ssrT [[texture(2)]], constant float& dbg [[buffer(0)]]) {
    if (id.x >= hdr.get_width() || id.y >= hdr.get_height()) return;
    float m = nrm.read(id).w;
    if (dbg > 0.5) {                                                  // debug: water mask (red), reflection found (green x its colour)
        constexpr sampler sd(filter::linear, address::clamp_to_edge);
        float4 r = ssrT.sample(sd, (float2(id) + 0.5) / float2(hdr.get_width(), hdr.get_height()));
        hdr.write(float4(m * 0.5, r.a * m * 2.0, dot(r.rgb, 1.0) * r.a * m * 2.0, 1.0), id); return;
    }
    if (m < 0.002) return;
    constexpr sampler sl(filter::linear, address::clamp_to_edge);
    float4 r = ssrT.sample(sl, (float2(id) + 0.5) / float2(hdr.get_width(), hdr.get_height()));
    float4 c = hdr.read(id);
    hdr.write(float4(mix(c.rgb, r.rgb, saturate(r.a * m)), c.a), id);
}

// ================= bloom (v11: three.js BloomNode, strength 0.55, radius 0.6, threshold 0.9) =================
kernel void bloom_prefilter(uint2 id [[thread_position_in_grid]], texture2d<float> src [[texture(0)]], texture2d<float, access::write> dst [[texture(1)]]) {
    if (id.x >= dst.get_width() || id.y >= dst.get_height()) return;
    // Four full-resolution pixels, each weighted 1 / (1 + luma) (Karis average): a single over-bright pixel (a specular
    // sparkle) cannot make a glowing dot, and nothing can overflow the half-float blur.
    uint2 p = id * 2; float3 acc = 0.0; float wsum = 0.0;
    for (uint k = 0; k < 4; k++) {
        float3 c = min(src.read(min(p + uint2(k & 1, k >> 1), uint2(src.get_width() - 1, src.get_height() - 1))).rgb, float3(64.0));
        float l = dot(c, float3(0.299, 0.587, 0.114)), w = 1.0 / (1.0 + l);
        acc += c * smoothstep(0.9, 0.91, l) * w; wsum += w;            // luminosity high-pass (threshold 0.9, smooth width 0.01)
    }
    dst.write(float4(acc / wsum, 1.0), id);
}
kernel void bloom_down(uint2 id [[thread_position_in_grid]], texture2d<float> src [[texture(0)]], texture2d<float, access::write> dst [[texture(1)]]) {
    if (id.x >= dst.get_width() || id.y >= dst.get_height()) return;
    constexpr sampler s(filter::linear, address::clamp_to_edge);
    float2 ts = 1.0 / float2(src.get_width(), src.get_height());
    float2 uv = (float2(id) + 0.5) / float2(dst.get_width(), dst.get_height());
    float3 c = src.sample(s, uv).rgb * 0.5;                          // 13-tap downsample (Jimenez 2014)
    c += (src.sample(s, uv + ts * float2(-1, -1)).rgb + src.sample(s, uv + ts * float2(1, -1)).rgb + src.sample(s, uv + ts * float2(-1, 1)).rgb + src.sample(s, uv + ts * float2(1, 1)).rgb) * 0.125;
    c += (src.sample(s, uv + ts * float2(-2, 0)).rgb + src.sample(s, uv + ts * float2(2, 0)).rgb + src.sample(s, uv + ts * float2(0, -2)).rgb + src.sample(s, uv + ts * float2(0, 2)).rgb) * 0.0625;
    c += (src.sample(s, uv + ts * float2(-2, -2)).rgb + src.sample(s, uv + ts * float2(2, -2)).rgb + src.sample(s, uv + ts * float2(-2, 2)).rgb + src.sample(s, uv + ts * float2(2, 2)).rgb) * 0.03125;
    dst.write(float4(c, 1.0), id);
}
// dst = dst * w0 + tent(src) * w1: accumulates the blurred levels from the smallest up
kernel void bloom_up(uint2 id [[thread_position_in_grid]], texture2d<float> src [[texture(0)]], texture2d<float, access::read_write> dst [[texture(1)]], constant float2& w [[buffer(0)]]) {
    if (id.x >= dst.get_width() || id.y >= dst.get_height()) return;
    constexpr sampler s(filter::linear, address::clamp_to_edge);
    float2 ts = 1.0 / float2(src.get_width(), src.get_height());
    float2 uv = (float2(id) + 0.5) / float2(dst.get_width(), dst.get_height());
    float3 c = src.sample(s, uv).rgb * 4.0;
    c += (src.sample(s, uv + ts * float2(-1, 0)).rgb + src.sample(s, uv + ts * float2(1, 0)).rgb + src.sample(s, uv + ts * float2(0, -1)).rgb + src.sample(s, uv + ts * float2(0, 1)).rgb) * 2.0;
    c += src.sample(s, uv + ts * float2(-1, -1)).rgb + src.sample(s, uv + ts * float2(1, -1)).rgb + src.sample(s, uv + ts * float2(-1, 1)).rgb + src.sample(s, uv + ts * float2(1, 1)).rgb;
    dst.write(float4(dst.read(id).rgb * w.x + c / 16.0 * w.y, 1.0), id);
}

// ---- tone mapping: three.js ACESFilmicToneMapping, then sRGB by the target format ----
struct FsOut { float4 pos [[position]]; float2 uv; };
vertex FsOut vs_full(uint vid [[vertex_id]]) {
    float2 p = float2((vid << 1) & 2, vid & 2);
    FsOut o; o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0); o.uv = float2(p.x, 1.0 - p.y); return o;
}
static float3 rrtOdt(float3 v) { float3 a = v * (v + 0.0245786) - 0.000090537; float3 b = v * (0.983729 * v + 0.4329510) + 0.238081; return a / b; }
static float3 toSRGB(float3 c) { return select(1.055 * pow(c, 1.0 / 2.4) - 0.055, c * 12.92, c <= 0.0031308); }
static float3 acesTone(float3 c, float exposure) {
    c *= exposure / 0.6;
    const float3x3 inM = float3x3(float3(0.59719, 0.07600, 0.02840), float3(0.35458, 0.90834, 0.13383), float3(0.04823, 0.01566, 0.83777));
    const float3x3 outM = float3x3(float3(1.60475, -0.10208, -0.00327), float3(-0.53108, 1.10813, -0.07276), float3(-0.07367, -0.00605, 1.07602));
    return toSRGB(saturate(outM * rrtOdt(inM * c)));
}
struct Post { float exposure; float bloom; float aspect; float time; float debug; float flash; float bars; float pad2; };   // bars: cinematic bars, fraction of the height
static bool badf(float3 v) { uint3 b = as_type<uint3>(v) & 0x7f800000u; return any(b == 0x7f800000u); }   // NaN or Inf, robust to fast math
// Scene + bloom, ACES, then the v11 grade on the sRGB image: slight chromatic aberration, desaturation, cool tint, lifted
// blue shadows, contrast, vignette, grain. The target is not sRGB: the grade's output is written as is.
fragment float4 fs_tonemap(FsOut in [[stage_in]], texture2d<float> hdr [[texture(0)]], texture2d<float> bloomTex [[texture(1)]], constant Post& P [[buffer(0)]]) {
    constexpr sampler s(filter::linear, address::clamp_to_edge);
    float2 u = in.uv, c = u - 0.5, ca = c * float2(P.aspect, 1.0);
    if (P.debug > 0.5) {
        if (badf(hdr.sample(s, u).rgb)) return float4(1, 0, 1, 1);
        if (badf(bloomTex.sample(s, u).rgb)) return float4(0, 1, 1, 1);
        if (P.debug > 1.5 && dot(hdr.sample(s, u).rgb, float3(0.333)) > 20.0) return float4(1, 1, 0, 1);
    }
    float r2 = dot(ca, ca); float2 off = c * 0.0035 * r2;
    float2 q0 = u - off, q2 = u + off;
    float3 col = float3(acesTone(hdr.sample(s, q0).rgb + bloomTex.sample(s, q0).rgb * P.bloom, P.exposure).x,
                        acesTone(hdr.sample(s, u).rgb + bloomTex.sample(s, u).rgb * P.bloom, P.exposure).y,
                        acesTone(hdr.sample(s, q2).rgb + bloomTex.sample(s, q2).rgb * P.bloom, P.exposure).z);
    float l = dot(col, float3(0.299, 0.587, 0.114));
    col = mix(float3(l), col, 0.8);
    col *= float3(0.97, 1.0, 1.05);
    col += float3(0.0, 0.006, 0.018) * (1.0 - smoothstep(0.0, 0.4, l));
    col = (col - 0.5) * 1.07 + 0.5;
    col += P.flash * 0.05;
    col *= 1.0 - smoothstep(0.18, 0.95, r2) * 0.62;
    float n = fract(sin(dot(u * 1371.3, float2(12.9898, 78.233)) + P.time * 3.17) * 43758.5453);
    col += (n - 0.5) * 0.045;
    if (in.uv.y < P.bars || in.uv.y > 1.0 - P.bars) col = 0.0;        // v10 cinematic bars
    return float4(saturate(col), 1.0);
}

// ---- interface (the v11 menu, stats, hint): premultiplied images over the final image ----
struct UiQuad { float4 rect; float4 screen; };                     // screen.z: opacity                     // x, y, w, h in pixels; screen size
struct UiOut { float4 pos [[position]]; float2 uv; };
vertex UiOut vs_ui(uint vid [[vertex_id]], constant UiQuad& q [[buffer(0)]]) {
    float2 uv = float2(vid & 1, vid >> 1), p = q.rect.xy + uv * q.rect.zw;
    UiOut o; o.pos = float4(p.x / q.screen.x * 2.0 - 1.0, 1.0 - p.y / q.screen.y * 2.0, 0.0, 1.0); o.uv = uv; return o;
}
fragment float4 fs_ui(UiOut in [[stage_in]], texture2d<float> t [[texture(0)]], constant UiQuad& q [[buffer(0)]]) {
    constexpr sampler s(filter::linear, address::clamp_to_edge);
    return t.sample(s, in.uv) * q.screen.z;
}
