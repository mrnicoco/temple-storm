// Temple of the Storm — native scene shaders (Phase 12.2: geometry and baked lighting).
#include <metal_stdlib>
using namespace metal;

struct Vtx { packed_float3 p; packed_float3 n; packed_float4 c; float2 uv; };

struct Frame {
    float4x4 viewProj;
    float4 camPos;
    float4 lmK[6];          // per lightmap: x = k, y = log2(1 + k * lmax)  (0 moon, 1 sky, 2 brazL, 3 brazR, 4 terrain cool, 5 terrain braziers)
    float4 lmu;             // live scale: moon, sky, brazierL, brazierR
    float4 lmGain;          // x LM_COOL, y LM_WARM, z cool terrain factor
    float4 brazTint;
    float4 hemiSky;         // rgb linear * intensity
    float4 hemiGround;
    float4 fog;             // rgb linear, w density
};

struct Draw { float4x4 model; int kind; int3 pad; };

struct VOut {
    float4 pos [[position]];
    float3 pw;      // world position
    float3 pl;      // local position (each stone's own space, for its textures)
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

static float3 lmDecode(float3 e, float4 k) { return (exp2(e * k.y) - 1.0) / k.x; }
static float  lmDecode1(float e, float4 k) { return (exp2(e * k.y) - 1.0) / k.x; }

static float3 triplanar(texture2d<float> t, sampler s, float3 p, float3 n, float scale) {
    float3 w = pow(abs(n), 4.0); w /= (w.x + w.y + w.z);
    return t.sample(s, p.zy * scale).rgb * w.x + t.sample(s, p.xz * scale).rgb * w.y + t.sample(s, p.xy * scale).rgb * w.z;
}

// Light coming up from the terrain lightmap at a world position (terrain textures are stored flipped).
static float3 terrainLight(float3 pw, constant Frame& F, texture2d<float> cool, texture2d<float> braz, sampler s) {
    float2 tuv = float2((pw.x + 65.0) / 130.0, 1.0 - (-pw.z + 65.0) / 130.0);
    float3 coolT = lmDecode(cool.sample(s, tuv).rgb, F.lmK[4]) * F.lmGain.z;
    float3 pk = braz.sample(s, tuv).rgb;
    float warm = lmDecode1(pk.x, F.lmK[5]) * F.lmu.z + lmDecode1(pk.y, F.lmK[5]) * F.lmu.w;
    return coolT * F.lmGain.x + F.brazTint.rgb * warm * F.lmGain.y;
}

fragment float4 fs_scene(VOut in [[stage_in]], constant Frame& F [[buffer(1)]], constant Draw& D [[buffer(2)]],
                         texture2d<float> granite [[texture(0)]], texture2d<float> limestone [[texture(1)]],
                         texture2d<float> lmMoon [[texture(2)]], texture2d<float> lmSky [[texture(3)]],
                         texture2d<float> lmBL [[texture(4)]], texture2d<float> lmBR [[texture(5)]],
                         texture2d<float> lmCool [[texture(6)]], texture2d<float> lmBraz [[texture(7)]],
                         sampler sRep [[sampler(0)]], sampler sClamp [[sampler(1)]]) {
    float3 N = normalize(in.nw);
    float3 hemi = mix(F.hemiGround.rgb, F.hemiSky.rgb, N.y * 0.5 + 0.5) * M_1_PI_F;   // three.js hemisphere light, Lambert
    float3 albedo, light;
    if (D.kind == 0) {            // temple: granite x baked lightmaps (moon, sky, two braziers)
        float3 g = triplanar(granite, sRep, in.pl, normalize(in.nl), 1.0 / 0.45);
        albedo = mix(float3(0.33, 0.325, 0.32), g, 0.7) * float3(0.9, 0.9, 0.88);
        float2 u = in.uv;
        float3 cool = lmDecode(lmMoon.sample(sClamp, u).rgb, F.lmK[0]) * F.lmu.x + lmDecode(lmSky.sample(sClamp, u).rgb, F.lmK[1]) * F.lmu.y;
        float3 warm = lmDecode(lmBL.sample(sClamp, u).rgb, F.lmK[2]) * F.lmu.z + lmDecode(lmBR.sample(sClamp, u).rgb, F.lmK[3]) * F.lmu.w;
        light = cool * F.lmGain.x + warm * F.lmGain.y + hemi;
    } else if (D.kind == 2) {     // terrain: baked base colour x AO in the vertex colour, terrain lightmaps
        albedo = in.col.rgb;
        light = terrainLight(in.pw, F, lmCool, lmBraz, sClamp) + hemi;
    } else if (D.kind == 1) {     // loose granite stones and fallen drums: light from the ground below
        float3 g = triplanar(granite, sRep, in.pl, normalize(in.nl), 1.0 / 0.45);
        albedo = mix(float3(0.33, 0.325, 0.32), g, 0.7) * in.col.r;
        light = terrainLight(in.pw, F, lmCool, lmBraz, sClamp) * 0.5 + hemi;
    } else if (D.kind == 3) {     // limestone cliffs
        albedo = triplanar(limestone, sRep, in.pw, N, 1.0 / 1.6) * in.col.rgb;
        light = hemi;
    } else {                      // bronze braziers
        albedo = float3(0.30, 0.19, 0.08) * in.col.r;
        light = terrainLight(in.pw, F, lmCool, lmBraz, sClamp) * 0.5 + hemi;
    }
    float3 c = albedo * light;
    float d = distance(in.pw, F.camPos.xyz) * F.fog.w;
    float fogT = exp(-d * d);
    return float4(mix(F.fog.rgb, c, fogT), 1.0);
}

// ---- tone mapping: three.js ACESFilmicToneMapping, then sRGB by the target format ----
struct FsOut { float4 pos [[position]]; float2 uv; };
vertex FsOut vs_full(uint vid [[vertex_id]]) {
    float2 p = float2((vid << 1) & 2, vid & 2);
    FsOut o; o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0); o.uv = float2(p.x, 1.0 - p.y); return o;
}
static float3 rrtOdt(float3 v) { float3 a = v * (v + 0.0245786) - 0.000090537; float3 b = v * (0.983729 * v + 0.4329510) + 0.238081; return a / b; }
fragment float4 fs_tonemap(FsOut in [[stage_in]], texture2d<float> hdr [[texture(0)]], constant float& exposure [[buffer(0)]]) {
    constexpr sampler s(filter::nearest);
    float3 c = hdr.sample(s, in.uv).rgb * (exposure / 0.6);
    const float3x3 inM = float3x3(float3(0.59719, 0.07600, 0.02840), float3(0.35458, 0.90834, 0.13383), float3(0.04823, 0.01566, 0.83777));
    const float3x3 outM = float3x3(float3(1.60475, -0.10208, -0.00327), float3(-0.53108, 1.10813, -0.07276), float3(-0.07367, -0.00605, 1.07602));
    c = saturate(outM * rrtOdt(inM * c));
    return float4(c, 1.0);
}
