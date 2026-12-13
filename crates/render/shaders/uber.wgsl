// Uber shaders for the Wii's fixed-function pipeline.
//
// Every draw carries its register state as raw words (see sb4-gx `frame::Blocks`), and these
// shaders decode the same bit fields the hardware does: transform and lighting from the XF
// registers, the TEV combiner stages (with indirect texturing), alpha test, Z textures and fog
// from the BP registers. One pipeline layout and two shader pairs cover every material (the
// second writes depth, for Z textures), so nothing is compiled while the game runs.

enable dual_source_blending;

struct Blocks {
    matrices: u32,
    normals: u32,
    post: u32,
    lights: u32,
    xf: u32,
    bp: u32,
    extra: u32,
    // Render-target pixels per framebuffer pixel across (an f32's bits).
    x_scale: u32,
}

var<immediate> pc: Blocks;

@group(0) @binding(0) var<storage, read> consts: array<u32>;
@group(0) @binding(1) var tex0: texture_2d<f32>;
@group(0) @binding(2) var tex1: texture_2d<f32>;
@group(0) @binding(3) var tex2: texture_2d<f32>;
@group(0) @binding(4) var tex3: texture_2d<f32>;
@group(0) @binding(5) var tex4: texture_2d<f32>;
@group(0) @binding(6) var tex5: texture_2d<f32>;
@group(0) @binding(7) var tex6: texture_2d<f32>;
@group(0) @binding(8) var tex7: texture_2d<f32>;
@group(0) @binding(9) var smp0: sampler;
@group(0) @binding(10) var smp1: sampler;
@group(0) @binding(11) var smp2: sampler;
@group(0) @binding(12) var smp3: sampler;
@group(0) @binding(13) var smp4: sampler;
@group(0) @binding(14) var smp5: sampler;
@group(0) @binding(15) var smp6: sampler;
@group(0) @binding(16) var smp7: sampler;

fn word(i: u32) -> u32 {
    return consts[i];
}

fn float(i: u32) -> f32 {
    return bitcast<f32>(consts[i]);
}

// Transform register 0x1000 + r.
fn xr(r: u32) -> u32 {
    return consts[pc.xf + r];
}

fn xrf(r: u32) -> f32 {
    return bitcast<f32>(consts[pc.xf + r]);
}

// Pixel-side register r.
fn bpr(r: u32) -> u32 {
    return consts[pc.bp + r];
}

fn rgba(w: u32) -> vec4<f32> {
    return vec4<f32>(f32(w >> 24u), f32((w >> 16u) & 255u), f32((w >> 8u) & 255u), f32(w & 255u)) / 255.0;
}

fn safe_normalize(v: vec3<f32>) -> vec3<f32> {
    let l = length(v);
    return select(v, v / l, l > 0.0);
}

// Row r of the matrix starting at row m of position/texture matrix memory.
fn mrow(m: u32, r: u32) -> vec4<f32> {
    let b = pc.matrices + min(m + r, 63u) * 4u;
    return vec4<f32>(float(b), float(b + 1u), float(b + 2u), float(b + 3u));
}

// Row r of the post-transform matrix starting at row m.
fn prow(m: u32, r: u32) -> vec4<f32> {
    let b = pc.post + min(m + r, 63u) * 4u;
    return vec4<f32>(float(b), float(b + 1u), float(b + 2u), float(b + 3u));
}

// Row r of the normal matrix that goes with position matrix row m.
fn nrow(m: u32, r: u32) -> vec3<f32> {
    let b = pc.normals + min((m & 31u) * 3u + r * 3u, 93u);
    return vec3<f32>(float(b), float(b + 1u), float(b + 2u));
}

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) binormal: vec3<f32>,
    @location(3) tangent: vec3<f32>,
    @location(4) color0: vec4<f32>,
    @location(5) color1: vec4<f32>,
    @location(6) tc01: vec4<f32>,
    @location(7) tc23: vec4<f32>,
    @location(8) tc45: vec4<f32>,
    @location(9) tc67: vec4<f32>,
    @location(10) mtx0: vec4<u32>,
    @location(11) mtx1: vec4<u32>,
    @location(12) mtx2: vec4<u32>,
}

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) color0: vec4<f32>,
    @location(1) color1: vec4<f32>,
    @location(2) tc0: vec3<f32>,
    @location(3) tc1: vec3<f32>,
    @location(4) tc2: vec3<f32>,
    @location(5) tc3: vec3<f32>,
    @location(6) tc4: vec3<f32>,
    @location(7) tc5: vec3<f32>,
    @location(8) tc6: vec3<f32>,
    @location(9) tc7: vec3<f32>,
}

// One lighting channel (colour or alpha control word).
fn light_channel(ctrl: u32, material: vec4<f32>, ambient: vec4<f32>, vcolor: vec4<f32>, pos: vec3<f32>, n: vec3<f32>) -> vec4<f32> {
    var mat = material;
    if ((ctrl & 1u) != 0u) {
        mat = vcolor;
    }
    if ((ctrl & 2u) == 0u) {
        return mat;
    }
    var acc = ambient;
    if ((ctrl & 64u) != 0u) {
        acc = vcolor;
    }
    let mask = ((ctrl >> 2u) & 15u) | (((ctrl >> 11u) & 15u) << 4u);
    let diffuse = (ctrl >> 7u) & 3u;
    let attn_fn = (ctrl >> 9u) & 3u;
    for (var i = 0u; i < 8u; i++) {
        if ((mask & (1u << i)) == 0u) {
            continue;
        }
        let b = pc.lights + i * 16u;
        let color = rgba(word(b + 3u));
        let cosatt = vec3<f32>(float(b + 4u), float(b + 5u), float(b + 6u));
        let distatt = vec3<f32>(float(b + 7u), float(b + 8u), float(b + 9u));
        let lpos = vec3<f32>(float(b + 10u), float(b + 11u), float(b + 12u));
        let ldir = vec3<f32>(float(b + 13u), float(b + 14u), float(b + 15u));
        var dir = lpos - pos;
        var attn = 1.0;
        if (attn_fn == 3u) {
            // Spotlight with distance attenuation.
            let dist2 = dot(dir, dir);
            let dist = sqrt(dist2);
            dir = select(dir, dir / dist, dist > 0.0);
            let c = max(0.0, dot(dir, ldir));
            let num = max(0.0, cosatt.x + cosatt.y * c + cosatt.z * c * c);
            let den = dot(distatt, vec3<f32>(1.0, dist, dist2));
            attn = select(0.0, num / den, den != 0.0);
        } else if (attn_fn == 1u) {
            // Specular.
            dir = safe_normalize(dir);
            var c = 0.0;
            if (dot(n, dir) >= 0.0) {
                c = max(0.0, dot(n, ldir));
            }
            var d = distatt;
            if (diffuse != 0u) {
                d = safe_normalize(distatt);
            }
            let num = max(0.0, dot(cosatt, vec3<f32>(1.0, c, c * c)));
            let den = dot(d, vec3<f32>(1.0, c, c * c));
            attn = select(0.0, num / den, den != 0.0);
        } else {
            dir = safe_normalize(dir);
        }
        var lit = 1.0;
        if (diffuse == 1u) {
            lit = dot(dir, n);
        } else if (diffuse == 2u) {
            lit = max(0.0, dot(dir, n));
        }
        acc += attn * lit * color;
    }
    return mat * clamp(acc, vec4<f32>(0.0), vec4<f32>(1.0));
}

@vertex
fn vs_main(v: VertexIn) -> Varyings {
    let pm = v.mtx0.x;
    let p4 = vec4<f32>(v.position, 1.0);
    let pos = vec3<f32>(dot(mrow(pm, 0u), p4), dot(mrow(pm, 1u), p4), dot(mrow(pm, 2u), p4));
    let n = safe_normalize(vec3<f32>(dot(nrow(pm, 0u), v.normal), dot(nrow(pm, 1u), v.normal), dot(nrow(pm, 2u), v.normal)));

    // Projection: perspective or orthographic, six parameters.
    let p0 = xrf(0x20u);
    let p1 = xrf(0x21u);
    let p2 = xrf(0x22u);
    let p3 = xrf(0x23u);
    let p4p = xrf(0x24u);
    let p5 = xrf(0x25u);
    var clip: vec4<f32>;
    if (xr(0x26u) == 0u) {
        clip = vec4<f32>(p0 * pos.x + p1 * pos.z, p2 * pos.y + p3 * pos.z, p4p * pos.z + p5, -pos.z);
    } else {
        clip = vec4<f32>(p0 * pos.x + p1, p2 * pos.y + p3, p4p * pos.z + p5, 1.0);
    }
    // Window depth is farZ + zRange * (z / w) in 24-bit units; Vulkan wants 0..1 times w.
    let zrange = xrf(0x1Cu);
    let zfar = xrf(0x1Fu);
    let depth = (zfar * clip.w + zrange * clip.z) / 16777216.0;

    var out: Varyings;
    // The game's y axis points up; Vulkan's framebuffer y points down.
    out.position = vec4<f32>(clip.x, -clip.y, depth, clip.w);

    // Lighting: two channels, colour and alpha controlled separately.
    var colors: array<vec4<f32>, 2>;
    for (var c = 0u; c < 2u; c++) {
        var vcolor = v.color0;
        if (c == 1u) {
            vcolor = v.color1;
        }
        let mat = rgba(xr(0x0Cu + c));
        let amb = rgba(xr(0x0Au + c));
        let rgb = light_channel(xr(0x0Eu + c), mat, amb, vcolor, pos, n).rgb;
        let a = light_channel(xr(0x10u + c), mat, amb, vcolor, pos, n).a;
        colors[c] = vec4<f32>(rgb, a);
    }
    out.color0 = colors[0];
    out.color1 = colors[1];

    // Texture coordinate generation.
    var tc = array<vec2<f32>, 8>(v.tc01.xy, v.tc01.zw, v.tc23.xy, v.tc23.zw, v.tc45.xy, v.tc45.zw, v.tc67.xy, v.tc67.zw);
    var tm = array<u32, 8>(v.mtx0.y, v.mtx0.z, v.mtx0.w, v.mtx1.x, v.mtx1.y, v.mtx1.z, v.mtx1.w, v.mtx2.x);
    var gen: array<vec3<f32>, 8>;
    let count = min(xr(0x3Fu), 8u);
    let dual = (xr(0x12u) & 1u) != 0u;
    for (var i = 0u; i < 8u; i++) {
        var o = vec3<f32>(0.0, 0.0, 1.0);
        if (i < count) {
            let info = xr(0x40u + i);
            let stq = ((info >> 1u) & 1u) != 0u;
            let abc1 = ((info >> 2u) & 1u) != 0u;
            let kind = (info >> 4u) & 7u;
            let row = (info >> 7u) & 31u;
            var src = vec4<f32>(0.0, 0.0, 1.0, 1.0);
            switch row {
                case 0u: { src = vec4<f32>(v.position, 1.0); }
                case 1u: { src = vec4<f32>(v.normal, 1.0); }
                case 2u: { src = v.color0; }
                case 3u: { src = vec4<f32>(v.binormal, 1.0); }
                case 4u: { src = vec4<f32>(v.tangent, 1.0); }
                default: {
                    if (row >= 5u && row <= 12u) {
                        src = vec4<f32>(tc[row - 5u], 1.0, 1.0);
                    }
                }
            }
            if (!abc1) {
                src.z = 1.0;
            }
            if (kind == 0u) {
                let m = tm[i];
                var q = 1.0;
                if (stq) {
                    q = dot(mrow(m, 2u), src);
                }
                o = vec3<f32>(dot(mrow(m, 0u), src), dot(mrow(m, 1u), src), q);
                if (dual) {
                    let post = xr(0x50u + i);
                    if (((post >> 8u) & 1u) != 0u) {
                        o = safe_normalize(o);
                    }
                    let pmx = post & 63u;
                    let o4 = vec4<f32>(o, 1.0);
                    o = vec3<f32>(dot(prow(pmx, 0u), o4), dot(prow(pmx, 1u), o4), dot(prow(pmx, 2u), o4));
                }
            } else if (kind == 1u) {
                // Emboss: the source coordinate (light offset not applied yet).
                o = gen[min((info >> 12u) & 7u, 7u)];
            } else if (kind == 2u) {
                o = vec3<f32>(colors[0].x, colors[0].y, 1.0);
            } else {
                o = vec3<f32>(colors[1].x, colors[1].y, 1.0);
            }
        }
        gen[i] = o;
    }
    out.tc0 = gen[0];
    out.tc1 = gen[1];
    out.tc2 = gen[2];
    out.tc3 = gen[3];
    out.tc4 = gen[4];
    out.tc5 = gen[5];
    out.tc6 = gen[6];
    out.tc7 = gen[7];
    return out;
}

// ---------------------------------------------------------------------------------------------
// Pixel side: TEV.
// ---------------------------------------------------------------------------------------------

var<private> regs: array<vec4<i32>, 4>;
var<private> konst: array<vec4<i32>, 4>;

fn project(t: vec3<f32>) -> vec2<f32> {
    let q = select(t.z, 1.0, t.z == 0.0);
    return t.xy / q;
}

fn sample_map(map: u32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
    var c: vec4<f32>;
    switch map {
        case 0u: { c = textureSampleGrad(tex0, smp0, uv, dx, dy); }
        case 1u: { c = textureSampleGrad(tex1, smp1, uv, dx, dy); }
        case 2u: { c = textureSampleGrad(tex2, smp2, uv, dx, dy); }
        case 3u: { c = textureSampleGrad(tex3, smp3, uv, dx, dy); }
        case 4u: { c = textureSampleGrad(tex4, smp4, uv, dx, dy); }
        case 5u: { c = textureSampleGrad(tex5, smp5, uv, dx, dy); }
        case 6u: { c = textureSampleGrad(tex6, smp6, uv, dx, dy); }
        default: { c = textureSampleGrad(tex7, smp7, uv, dx, dy); }
    }
    return c;
}

fn swap(c: vec4<i32>, table: u32) -> vec4<i32> {
    let rg = bpr(0xF6u + 2u * table);
    let ba = bpr(0xF7u + 2u * table);
    var v = c;
    return vec4<i32>(v[rg & 3u], v[(rg >> 2u) & 3u], v[ba & 3u], v[(ba >> 2u) & 3u]);
}

// Texture map `map`'s size in texels, from its image register.
fn map_size(map: u32) -> vec2<f32> {
    let image0 = bpr(select(0xA8u + map - 4u, 0x88u + map, map < 4u));
    return vec2<f32>(f32((image0 & 1023u) + 1u), f32(((image0 >> 10u) & 1023u) + 1u));
}

// The texel scale the rasterizer gives texture coordinate `tc` (registers 0x30–0x3F).
fn coord_scale(tc: u32) -> vec2<f32> {
    return vec2<f32>(f32((bpr(0x30u + 2u * tc) & 0xFFFFu) + 1u), f32((bpr(0x31u + 2u * tc) & 0xFFFFu) + 1u));
}

// Coordinate `tc` in fixed point: texels times 128.
fn fixed_coord(st: vec2<f32>, tc: u32) -> vec2<i32> {
    return vec2<i32>(st * coord_scale(tc) * 128.0);
}

fn s11(v: u32) -> i32 {
    return i32(v << 21u) >> 21u;
}

// Indirect matrix m (0–2): two rows of signed 1.10 fixed point, and the right shift its
// scale exponent comes to.
struct IndMatrix {
    r0: vec3<i32>,
    r1: vec3<i32>,
    shift: i32,
}

fn ind_matrix(m: u32) -> IndMatrix {
    let a = bpr(0x06u + 3u * m);
    let b = bpr(0x07u + 3u * m);
    let c = bpr(0x08u + 3u * m);
    var out: IndMatrix;
    out.r0 = vec3<i32>(s11(a), s11(b), s11(c));
    out.r1 = vec3<i32>(s11(a >> 11u), s11(b >> 11u), s11(c >> 11u));
    let scale = ((a >> 22u) & 3u) | (((b >> 22u) & 3u) << 2u) | (((c >> 22u) & 3u) << 4u);
    out.shift = 17 - i32(scale);
    return out;
}

fn idot3(a: vec3<i32>, b: vec3<i32>) -> i32 {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

fn ind_shift(v: vec2<i32>, shift: i32) -> vec2<i32> {
    if (shift >= 0) {
        return v >> vec2<u32>(u32(min(shift, 31)));
    }
    return v << vec2<u32>(u32(min(-shift, 31)));
}

// Indirect wrap of a fixed-point coordinate: off, 256…16 texels, or zero.
fn ind_wrap(v: i32, mode: u32) -> i32 {
    if (mode == 0u) {
        return v;
    }
    if (mode >= 6u) {
        return 0;
    }
    return v & (((512 >> mode) << 7u) - 1);
}

fn fog_float(w: u32) -> f32 {
    return bitcast<f32>((((w >> 19u) & 1u) << 31u) | (((w >> 11u) & 255u) << 23u) | ((w & 2047u) << 12u));
}

// Range-adjustment factor i (0–9), from the centre of the screen out.
fn fog_k(i: u32) -> f32 {
    let w = bpr(0xE9u + i / 2u);
    return f32(select(w & 4095u, (w >> 12u) & 4095u, (i & 1u) != 0u)) / 64.0;
}

// Fog: blends towards the fog colour by how far the pixel is, from its 24-bit depth `z` and
// its x position in native framebuffer pixels.
fn apply_fog(rgb: vec3<i32>, z: u32, x: f32) -> vec3<i32> {
    let p3 = bpr(0xF1u);
    let kind = (p3 >> 21u) & 7u;
    if (kind == 0u) {
        return rgb;
    }
    let a = fog_float(bpr(0xEEu));
    let c = fog_float(p3);
    var ze: f32;
    if (((p3 >> 20u) & 1u) == 0u) {
        // Perspective: ze = a / (b - (z >> shift)).
        let denom = i32(bpr(0xEFu) & 0xFFFFFFu) - i32(z >> (bpr(0xF0u) & 31u));
        ze = select(a * 16777216.0 / f32(denom), 3.4e38, denom == 0);
    } else {
        ze = a * f32(z) / 16777216.0;
    }
    let range = bpr(0xE8u);
    if (((range >> 10u) & 1u) != 0u) {
        let wd = xrf(0x1Au);
        let center = f32(i32(range & 1023u) - 342) / wd - 1.0;
        let offset = x / wd - 1.0 - center;
        let fi = clamp(9.0 - abs(offset) * 9.0, 0.0, 9.0);
        let lo = u32(fi);
        let k = mix(fog_k(lo), fog_k(min(lo + 1u, 9u)), fract(fi));
        ze *= sqrt(offset * offset + k * k) / k;
    }
    var fog = clamp(ze - c, 0.0, 1.0);
    switch kind {
        case 4u: { fog = 1.0 - exp2(-8.0 * fog); }
        case 5u: { fog = 1.0 - exp2(-8.0 * fog * fog); }
        case 6u: { fog = exp2(-8.0 * (1.0 - fog)); }
        case 7u: { fog = exp2(-8.0 * (1.0 - fog) * (1.0 - fog)); }
        default: {}
    }
    let f = i32(round(fog * 256.0));
    let col = bpr(0xF2u);
    let fc = vec3<i32>(i32((col >> 16u) & 255u), i32((col >> 8u) & 255u), i32(col & 255u));
    return (rgb * (256 - f) + fc * f) >> vec3<u32>(8u);
}

fn konst_fraction(sel: u32) -> i32 {
    var table = array<i32, 8>(255, 223, 191, 159, 128, 96, 64, 32);
    return table[sel & 7u];
}

fn konst_color(sel: u32) -> vec3<i32> {
    if (sel < 8u) {
        return vec3<i32>(konst_fraction(sel));
    }
    if (sel < 12u) {
        return vec3<i32>(0);
    }
    if (sel < 16u) {
        return konst[sel - 12u].rgb;
    }
    var k = konst[sel & 3u];
    return vec3<i32>(k[(sel - 16u) / 4u]);
}

fn konst_alpha(sel: u32) -> i32 {
    if (sel < 8u) {
        return konst_fraction(sel);
    }
    if (sel < 16u) {
        return 0;
    }
    var k = konst[sel & 3u];
    return k[(sel - 16u) / 4u];
}

fn color_input(sel: u32, tex: vec4<i32>, ras: vec4<i32>, kc: vec3<i32>) -> vec3<i32> {
    var v = vec3<i32>(0);
    switch sel {
        case 0u: { v = regs[0].rgb; }
        case 1u: { v = vec3<i32>(regs[0].a); }
        case 2u: { v = regs[1].rgb; }
        case 3u: { v = vec3<i32>(regs[1].a); }
        case 4u: { v = regs[2].rgb; }
        case 5u: { v = vec3<i32>(regs[2].a); }
        case 6u: { v = regs[3].rgb; }
        case 7u: { v = vec3<i32>(regs[3].a); }
        case 8u: { v = tex.rgb; }
        case 9u: { v = vec3<i32>(tex.a); }
        case 10u: { v = ras.rgb; }
        case 11u: { v = vec3<i32>(ras.a); }
        case 12u: { v = vec3<i32>(255); }
        case 13u: { v = vec3<i32>(128); }
        case 14u: { v = kc; }
        default: {}
    }
    return v;
}

fn alpha_input(sel: u32, tex: vec4<i32>, ras: vec4<i32>, ka: i32) -> i32 {
    var v = 0;
    switch sel {
        case 0u: { v = regs[0].a; }
        case 1u: { v = regs[1].a; }
        case 2u: { v = regs[2].a; }
        case 3u: { v = regs[3].a; }
        case 4u: { v = tex.a; }
        case 5u: { v = ras.a; }
        case 6u: { v = ka; }
        default: {}
    }
    return v;
}

// One combiner: d + lerp(a, b, c) with bias, scale and clamp, or a comparison.
// `ca`/`cb` are the colour a/b inputs, which the packed comparisons use for alpha too.
fn tev_op(a: vec4<i32>, b: vec4<i32>, c: vec4<i32>, d: vec4<i32>, env: u32, ca: vec3<i32>, cb: vec3<i32>) -> vec4<i32> {
    let bias = (env >> 16u) & 3u;
    let sub = ((env >> 18u) & 1u) != 0u;
    let scale = (env >> 20u) & 3u;
    var r: vec4<i32>;
    if (bias != 3u) {
        let c9 = c + (c >> vec4<u32>(7u));
        var shl = 0u;
        if (scale == 1u) {
            shl = 1u;
        } else if (scale == 2u) {
            shl = 2u;
        }
        let rnd = select(128, 127, sub);
        var l = (a << vec4<u32>(8u)) + (b - a) * c9;
        l = ((l << vec4<u32>(shl)) + vec4<i32>(rnd)) >> vec4<u32>(8u);
        var bv = 0;
        if (bias == 1u) {
            bv = 128;
        } else if (bias == 2u) {
            bv = -128;
        }
        let dd = (d + vec4<i32>(bv)) << vec4<u32>(shl);
        r = select(dd + l, dd - l, sub);
        if (scale == 3u) {
            r = r >> vec4<u32>(1u);
        }
    } else {
        let mode = (scale << 1u) | select(0u, 1u, sub);
        let pa = ca & vec3<i32>(255);
        let pb = cb & vec3<i32>(255);
        let a16 = (pa.g << 8u) | pa.r;
        let b16 = (pb.g << 8u) | pb.r;
        let a24 = (pa.b << 16u) | a16;
        let b24 = (pb.b << 16u) | b16;
        var cond = vec4<bool>(false);
        switch mode {
            case 0u: { cond = vec4<bool>(pa.r > pb.r); }
            case 1u: { cond = vec4<bool>(pa.r == pb.r); }
            case 2u: { cond = vec4<bool>(a16 > b16); }
            case 3u: { cond = vec4<bool>(a16 == b16); }
            case 4u: { cond = vec4<bool>(a24 > b24); }
            case 5u: { cond = vec4<bool>(a24 == b24); }
            case 6u: { cond = a > b; }
            default: { cond = a == b; }
        }
        r = d + select(vec4<i32>(0), c, cond);
    }
    if (((env >> 19u) & 1u) != 0u) {
        r = clamp(r, vec4<i32>(0), vec4<i32>(255));
    } else {
        r = clamp(r, vec4<i32>(-1024), vec4<i32>(1023));
    }
    return r;
}

fn alpha_compare(func: u32, a: i32, reference: i32) -> bool {
    switch func {
        case 0u: { return false; }
        case 1u: { return a < reference; }
        case 2u: { return a == reference; }
        case 3u: { return a <= reference; }
        case 4u: { return a > reference; }
        case 5u: { return a != reference; }
        case 6u: { return a >= reference; }
        default: { return true; }
    }
}

struct FragOut {
    @location(0) @blend_src(0) color: vec4<f32>,
    @location(0) @blend_src(1) blend: vec4<f32>,
}

// The same, with depth from a Z texture.
struct FragOutDepth {
    @location(0) @blend_src(0) color: vec4<f32>,
    @location(0) @blend_src(1) blend: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

struct Shaded {
    color: vec4<f32>,
    // Final depth, 0–1: the Z texture's when one is in use.
    depth: f32,
}

@fragment
fn fs_main(in: Varyings) -> FragOut {
    let s = shade(in);
    var out: FragOut;
    out.color = written(s.color);
    out.blend = vec4<f32>(s.color.a);
    return out;
}

@fragment
fn fs_ztex(in: Varyings) -> FragOutDepth {
    let s = shade(in);
    var out: FragOutDepth;
    out.color = written(s.color);
    out.blend = vec4<f32>(s.color.a);
    out.depth = s.depth;
    return out;
}

// Constant alpha replaces what is written, not what blending uses.
fn written(color: vec4<f32>) -> vec4<f32> {
    var c = color;
    let const_alpha = bpr(0x42u);
    if (((const_alpha >> 8u) & 1u) != 0u) {
        c.a = f32(const_alpha & 255u) / 255.0;
    }
    return c;
}

fn shade(in: Varyings) -> Shaded {
    // Coordinates and their screen-space derivatives, taken here in uniform control flow so
    // the stage loop can sample any unit with explicit gradients.
    var st: array<vec2<f32>, 8>;
    st[0] = project(in.tc0);
    st[1] = project(in.tc1);
    st[2] = project(in.tc2);
    st[3] = project(in.tc3);
    st[4] = project(in.tc4);
    st[5] = project(in.tc5);
    st[6] = project(in.tc6);
    st[7] = project(in.tc7);
    var ddx: array<vec2<f32>, 8>;
    var ddy: array<vec2<f32>, 8>;
    ddx[0] = dpdx(st[0]);
    ddy[0] = dpdy(st[0]);
    ddx[1] = dpdx(st[1]);
    ddy[1] = dpdy(st[1]);
    ddx[2] = dpdx(st[2]);
    ddy[2] = dpdy(st[2]);
    ddx[3] = dpdx(st[3]);
    ddy[3] = dpdy(st[3]);
    ddx[4] = dpdx(st[4]);
    ddy[4] = dpdy(st[4]);
    ddx[5] = dpdx(st[5]);
    ddy[5] = dpdy(st[5]);
    ddx[6] = dpdx(st[6]);
    ddy[6] = dpdy(st[6]);
    ddx[7] = dpdx(st[7]);
    ddy[7] = dpdy(st[7]);

    let ex = pc.extra;
    for (var r = 0u; r < 4u; r++) {
        let c = ex + 4u * r;
        let k = ex + 16u + 4u * r;
        regs[r] = vec4<i32>(i32(word(c)), i32(word(c + 1u)), i32(word(c + 2u)), i32(word(c + 3u)));
        konst[r] = vec4<i32>(i32(word(k)), i32(word(k + 1u)), i32(word(k + 2u)), i32(word(k + 3u)));
    }

    let c0 = vec4<i32>(round(clamp(in.color0, vec4<f32>(0.0), vec4<f32>(1.0)) * 255.0));
    let c1 = vec4<i32>(round(clamp(in.color1, vec4<f32>(0.0), vec4<f32>(1.0)) * 255.0));

    let genmode = bpr(0u);
    let stages = ((genmode >> 10u) & 15u) + 1u;
    let coords = genmode & 15u;

    // Indirect lookups: an (s, t, u) offset per indirect stage, from alpha, blue and green.
    let ind_stages = (genmode >> 16u) & 7u;
    var ind: array<vec3<i32>, 4>;
    for (var i = 0u; i < 4u; i++) {
        ind[i] = vec3<i32>(0);
        if (i < ind_stages) {
            let iref = bpr(0x27u) >> (6u * i);
            let map = iref & 7u;
            var tc = (iref >> 3u) & 7u;
            if (tc >= coords) {
                tc = 0u;
            }
            let sc = bpr(0x25u + i / 2u) >> (8u * (i & 1u));
            let shift = vec2<u32>(sc & 15u, (sc >> 4u) & 15u);
            let size = map_size(map);
            let fixed = fixed_coord(st[tc], tc) >> shift;
            let k = coord_scale(tc) / (size * vec2<f32>(vec2<u32>(1u) << shift));
            let t = vec4<i32>(round(sample_map(map, vec2<f32>(fixed) / (128.0 * size), ddx[tc] * k, ddy[tc] * k) * 255.0));
            ind[i] = vec3<i32>(t.a, t.b, t.g);
        }
    }

    var last_c = 0u;
    var last_a = 0u;
    // The last texel sampled, before the swap table: the Z texture.
    var last_tex = vec4<i32>(0);
    var tevcoord = vec2<i32>(0);
    var bump = 0;
    for (var s = 0u; s < stages; s++) {
        let order = (bpr(0x28u + s / 2u) >> (12u * (s & 1u))) & 0xFFFu;
        let cenv = bpr(0xC0u + 2u * s);
        let aenv = bpr(0xC1u + 2u * s);
        let ksel = bpr(0xF6u + s / 2u);
        let kc = (ksel >> (4u + 10u * (s & 1u))) & 31u;
        let ka = (ksel >> (9u + 10u * (s & 1u))) & 31u;
        let tci = (order >> 3u) & 7u;
        let map = order & 7u;

        // Indirect texturing: this stage's coordinate, offset by an indirect lookup.
        let icmd = bpr(0x10u + s);
        let bt = icmd & 3u;
        let ifmt = (icmd >> 2u) & 3u;
        let fixed = fixed_coord(st[tci], tci);
        // A stage naming a lookup past the enabled ones gets neither offset nor bump alpha; the
        // console gives noise there. Wrapping and adding the previous coordinate still apply.
        let has_lookup = bt < ind_stages;
        let bump_sel = (icmd >> 7u) & 3u;
        if (has_lookup && bump_sel != 0u) {
            // Bump alpha is the lookup's low bits (all eight for the 8-bit format), moved to the
            // top: 5 bits at most.
            var shifts = array<u32, 4>(0u, 5u, 4u, 3u);
            var off = ind[bt];
            bump = (off[bump_sel - 1u] << shifts[ifmt]) & 248;
        }
        let indirect = (icmd & 0x17FE00u) != 0u;
        if (indirect) {
            var trans = vec2<i32>(0);
            let mid = (icmd >> 9u) & 15u;
            if (has_lookup && (mid & 3u) != 0u) {
                // The offset is the lookup's high bits: 8, 5, 4 or 3 of them.
                var shifts = array<u32, 4>(0u, 3u, 4u, 5u);
                var off = ind[bt] >> vec3<u32>(shifts[ifmt]);
                let bias = (icmd >> 4u) & 7u;
                let add = select(1, -128, ifmt == 0u);
                if ((bias & 1u) != 0u) {
                    off.x += add;
                }
                if ((bias & 2u) != 0u) {
                    off.y += add;
                }
                if ((bias & 4u) != 0u) {
                    off.z += add;
                }
                let m = ind_matrix((mid & 3u) - 1u);
                switch mid >> 2u {
                    case 0u: { trans = vec2<i32>(idot3(m.r0, off), idot3(m.r1, off)) >> vec2<u32>(3u); }
                    case 1u: { trans = (fixed * off.xx) >> vec2<u32>(8u); }
                    case 2u: { trans = (fixed * off.yy) >> vec2<u32>(8u); }
                    default: {}
                }
                trans = ind_shift(trans, m.shift);
            }
            let wrapped = vec2<i32>(ind_wrap(fixed.x, (icmd >> 13u) & 7u), ind_wrap(fixed.y, (icmd >> 16u) & 7u));
            if (((icmd >> 20u) & 1u) != 0u) {
                tevcoord += wrapped + trans;
            } else {
                tevcoord = wrapped + trans;
            }
            // The coordinate is 24 bits, signed.
            tevcoord = (tevcoord << vec2<u32>(8u)) >> vec2<u32>(8u);
        } else {
            tevcoord = fixed;
        }

        var tex = vec4<i32>(255);
        if (coords == 0u) {
            // With no texture coordinates the texture input reads black (as Dolphin has it).
            tex = vec4<i32>(0);
        } else if (((order >> 6u) & 1u) != 0u) {
            var uv = st[tci];
            var dx = ddx[tci];
            var dy = ddy[tci];
            if (indirect) {
                // Level of detail from the coordinate before the offset.
                let size = map_size(map);
                let k = coord_scale(tci) / size;
                uv = vec2<f32>(tevcoord) / (128.0 * size);
                dx *= k;
                dy *= k;
            }
            let t = sample_map(map, uv, dx, dy);
            last_tex = vec4<i32>(round(t * 255.0));
            tex = swap(last_tex, (aenv >> 2u) & 3u);
        }
        var ras = vec4<i32>(0);
        let chan = (order >> 7u) & 7u;
        if (chan == 0u) {
            ras = c0;
        } else if (chan == 1u) {
            ras = c1;
        } else if (chan == 5u) {
            ras = vec4<i32>(bump);
        } else if (chan == 6u) {
            ras = vec4<i32>(bump | (bump >> 5u));
        }
        ras = swap(ras, aenv & 3u);

        let kcol = konst_color(kc);
        let kalp = konst_alpha(ka);
        let ca = color_input((cenv >> 12u) & 15u, tex, ras, kcol);
        let cb = color_input((cenv >> 8u) & 15u, tex, ras, kcol);
        let cc = color_input((cenv >> 4u) & 15u, tex, ras, kcol);
        let cd = color_input(cenv & 15u, tex, ras, kcol);
        let aa = alpha_input((aenv >> 13u) & 7u, tex, ras, kalp);
        let ab = alpha_input((aenv >> 10u) & 7u, tex, ras, kalp);
        let ac = alpha_input((aenv >> 7u) & 7u, tex, ras, kalp);
        let ad = alpha_input((aenv >> 4u) & 7u, tex, ras, kalp);

        let m = vec3<i32>(255);
        let cr = tev_op(vec4<i32>(ca & m, 0), vec4<i32>(cb & m, 0), vec4<i32>(cc & m, 0), vec4<i32>(cd, 0), cenv, ca, cb);
        let ar = tev_op(vec4<i32>(aa & 255), vec4<i32>(ab & 255), vec4<i32>(ac & 255), vec4<i32>(ad), aenv, ca, cb);
        last_c = (cenv >> 22u) & 3u;
        last_a = (aenv >> 22u) & 3u;
        regs[last_c] = vec4<i32>(cr.rgb, regs[last_c].a);
        regs[last_a].a = ar.x;
    }
    let result = vec4<i32>(regs[last_c].rgb, regs[last_a].a) & vec4<i32>(255);

    // Alpha test.
    let at = bpr(0xF3u);
    let pass0 = alpha_compare((at >> 16u) & 7u, result.a, i32(at & 255u));
    let pass1 = alpha_compare((at >> 19u) & 7u, result.a, i32((at >> 8u) & 255u));
    var passed = pass0 && pass1;
    switch (at >> 22u) & 3u {
        case 1u: { passed = pass0 || pass1; }
        case 2u: { passed = pass0 != pass1; }
        case 3u: { passed = pass0 == pass1; }
        default: {}
    }
    if (!passed) {
        discard;
    }

    // Depth in the hardware's 24-bit units; a Z texture (the last texel sampled, before the swap
    // table) replaces it or is added to it.
    var z = u32(clamp(in.position.z * 16777216.0, 0.0, 16777215.0));
    let ztex = bpr(0xF5u);
    let zop = (ztex >> 2u) & 3u;
    if (zop != 0u) {
        let t = vec4<u32>(last_tex & vec4<i32>(255));
        var zt: u32;
        switch ztex & 3u {
            case 0u: { zt = t.a; }
            case 1u: { zt = (t.a << 8u) | t.r; }
            default: { zt = (t.r << 16u) | (t.g << 8u) | t.b; }
        }
        zt += bpr(0xF4u) & 0xFFFFFFu;
        if (zop == 1u) {
            zt += z;
        }
        z = zt & 0xFFFFFFu;
    }

    let rgb = apply_fog(result.rgb, z, in.position.x / max(bitcast<f32>(pc.x_scale), 0.01));
    var out: Shaded;
    out.color = vec4<f32>(vec4<i32>(rgb, result.a)) / 255.0;
    out.depth = f32(z) / 16777216.0;
    return out;
}
