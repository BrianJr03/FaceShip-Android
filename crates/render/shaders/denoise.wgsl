// The path tracer's denoiser (see trace.rs): the light traced for each pixel, a sample or two,
// made smooth. It is SVGF's way (Schied et al. 2017, "Spatiotemporal Variance-Guided
// Filtering"): the light is gathered over the frames before where the same surface was seen
// (`cs_temporal`); how much it still varies is found from that history, or from the pixels
// around where it is short (`cs_variance`); and an edge-aware filter, five taps a side at growing
// steps, smooths it as much as it varies, not across edges of depth or facing (`cs_filter`).
//
// Diffuse and specular light are denoised apart: in each picture the rgb is the light, and alpha
// what goes with it (a pass's notes say what).



struct Denoise {
    width: u32,
    height: u32,
    // The filter's step: its taps are 1 << step pixels apart.
    step: u32,
    // Bit 0: nothing of the frames before (the first, or a cut); bit 1: not denoised, the light
    // shown as traced.
    flags: u32,
}

var<immediate> dn: Denoise;

// What a pass reads (its notes say which pictures they are) and writes.
@group(0) @binding(0) var in0: texture_2d<f32>;
@group(0) @binding(1) var in1: texture_2d<f32>;
@group(0) @binding(2) var in2: texture_2d<f32>;
@group(0) @binding(3) var in3: texture_2d<f32>;
@group(0) @binding(4) var in4: texture_2d<f32>;
@group(0) @binding(5) var in5: texture_2d<f32>;
@group(0) @binding(6) var in6: texture_2d<f32>;
@group(0) @binding(7) var in7: texture_2d<f32>;
@group(0) @binding(8) var out0: texture_storage_2d<rgba16float, write>;
@group(0) @binding(9) var out1: texture_storage_2d<rgba16float, write>;
@group(0) @binding(10) var out2: texture_storage_2d<rgba16float, write>;
@group(0) @binding(11) var out3: texture_storage_2d<rgba16float, write>;
@group(0) @binding(12) var out4: texture_storage_2d<rgba16float, write>;

// The most frames the history holds; at least this part of each frame's light goes in it (and
// of its moments), so a change shows in a few frames.
const MOST_HISTORY: f32 = 32.0;
const LEAST_PART: f32 = 0.05;
const LEAST_MOMENTS_PART: f32 = 0.2;

// How alike two surfaces must be to share light: facing (a power of the cosine between their
// normals), distance (a part of the distance from the camera, a pixel's step), and the light's
// brightness (a number of its standard deviations).
const NORMAL_POWER: f32 = 128.0;
const DEPTH_PART: f32 = 0.01;
const LIGHT_SIGMA: f32 = 4.0;

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn inside(p: vec2<i32>) -> bool {
    return p.x >= 0 && p.y >= 0 && p.x < i32(dn.width) && p.y < i32(dn.height);
}

// How alike the surfaces of guides `a` and `b` (normal, distance) are, `d` pixels apart.
fn alike(a: vec4<f32>, b: vec4<f32>, d: f32) -> f32 {
    if (b.w <= 0.0) {
        return 0.0;
    }
    let facing = pow(max(dot(a.xyz, b.xyz), 0.0), NORMAL_POWER);
    let depth = exp(-abs(a.w - b.w) / (a.w * DEPTH_PART * max(d, 1.0) + 1e-4));
    return facing * depth;
}

// The temporal pass. In: 0, 1 the light traced (diffuse, specular); 2, 3 the guides of now and
// before; 4, 5 the light before (specular's alpha: how many frames it holds); 6 the moments
// before; 7 where each pixel's surface was (pathtrace.wgsl's `out_motion`). Out: 0, 1 the light
// now (the same); 2 its moments: the first two of the diffuse light's luminance, then of the
// specular's.
@compute @workgroup_size(8, 8)
fn cs_temporal(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= dn.width || id.y >= dn.height) {
        return;
    }
    let p = vec2<i32>(id.xy);
    let diffuse = textureLoad(in0, p, 0).rgb;
    let specular = textureLoad(in1, p, 0).rgb;
    let guide = textureLoad(in2, p, 0);
    let ld = luminance(diffuse);
    let ls = luminance(specular);
    let moments = vec4<f32>(ld, ld * ld, ls, ls * ls);
    if (guide.w <= 0.0 || (dn.flags & 2u) != 0u) {
        textureStore(out0, p, vec4<f32>(diffuse, 0.0));
        textureStore(out1, p, vec4<f32>(specular, 1.0));
        textureStore(out2, p, moments);
        return;
    }

    // The history: the four pixels around where the surface was, those that showed it.
    var history_d = vec3<f32>(0.0);
    var history_s = vec3<f32>(0.0);
    var history_m = vec4<f32>(0.0);
    var frames = 0.0;
    var weights = 0.0;
    let motion = textureLoad(in7, p, 0);
    if ((dn.flags & 1u) == 0u && motion.w > 0.0) {
        let was = vec2<f32>(p) + 0.5 + motion.xy - 0.5;
        let corner = vec2<i32>(floor(was));
        let f = was - floor(was);
        let bilinear = array<f32, 4>((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y);
        for (var i = 0; i < 4; i++) {
            let q = corner + vec2<i32>(i & 1, i >> 1u);
            if (!inside(q) || bilinear[i] <= 0.0) {
                continue;
            }
            let before = textureLoad(in3, q, 0);
            // The same surface: as far from the camera as it was then, and facing much the same
            // way (the camera turns a little between frames: not exactly).
            if (before.w <= 0.0 || abs(before.w - motion.z) > motion.z * 0.05 + 1e-3 || dot(before.xyz, guide.xyz) < 0.8) {
                continue;
            }
            let w = bilinear[i];
            let s = textureLoad(in5, q, 0);
            history_d += textureLoad(in4, q, 0).rgb * w;
            history_s += s.rgb * w;
            history_m += textureLoad(in6, q, 0) * w;
            frames += s.a * w;
            weights += w;
        }
    }
    var held = 1.0;
    var light_d = diffuse;
    var light_s = specular;
    var m = moments;
    if (weights > 1e-3) {
        history_d /= weights;
        history_s /= weights;
        history_m /= weights;
        held = min(frames / weights + 1.0, MOST_HISTORY);
        let part = max(1.0 / held, LEAST_PART);
        let moments_part = max(1.0 / held, LEAST_MOMENTS_PART);
        light_d = mix(history_d, diffuse, part);
        light_s = mix(history_s, specular, part);
        m = mix(history_m, moments, moments_part);
    }
    textureStore(out0, p, vec4<f32>(light_d, 0.0));
    textureStore(out1, p, vec4<f32>(light_s, held));
    textureStore(out2, p, m);
}

// The variance pass. In: 0, 1 the light now; 2 the guide; 4 its moments. Out: 0, 1 the light
// with its variance in alpha. Where the history is short, the variance is found from the pixels
// around instead, those of the same surface.
@compute @workgroup_size(8, 8)
fn cs_variance(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= dn.width || id.y >= dn.height) {
        return;
    }
    let p = vec2<i32>(id.xy);
    let d = textureLoad(in0, p, 0);
    let s = textureLoad(in1, p, 0);
    let guide = textureLoad(in2, p, 0);
    var m = textureLoad(in4, p, 0);
    let held = s.a;
    if (guide.w > 0.0 && held < 4.0) {
        var sum = vec4<f32>(0.0);
        var weights = 0.0;
        for (var y = -3; y <= 3; y++) {
            for (var x = -3; x <= 3; x++) {
                let q = p + vec2<i32>(x, y);
                if (!inside(q)) {
                    continue;
                }
                let w = alike(guide, textureLoad(in2, q, 0), length(vec2<f32>(f32(x), f32(y))));
                if (w <= 0.0) {
                    continue;
                }
                sum += textureLoad(in4, q, 0) * w;
                weights += w;
            }
        }
        if (weights > 1e-4) {
            m = sum / weights;
        }
    }
    // Little history: more variance than measured, to filter it more.
    let boost = select(4.0 / max(held, 1.0), 1.0, held >= 4.0);
    let variance_d = max(m.y - m.x * m.x, 0.0) * boost;
    let variance_s = max(m.w - m.z * m.z, 0.0) * boost;
    textureStore(out0, p, vec4<f32>(d.rgb, variance_d));
    textureStore(out1, p, vec4<f32>(s.rgb, variance_s));
}

// The variance at `p` (in `t`'s alpha), a little blurred: it is noisy itself.
fn blurred_variance(t: texture_2d<f32>, p: vec2<i32>) -> f32 {
    var sum = 0.0;
    var weights = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = p + vec2<i32>(x, y);
            if (inside(q)) {
                let w = select(0.5, 1.0, x == 0) * select(0.5, 1.0, y == 0);
                sum += textureLoad(t, q, 0).a * w;
                weights += w;
            }
        }
    }
    return sum / max(weights, 1e-4);
}

// One step of the filter. In: 0, 1 the light with its variance; 2 the guide; 3 the light now's
// specular (its alpha: how many frames its history holds). Out: 0, 1 the same, filtered; after
// the first step, 3 and 4 too: the light now, what the next frame's history starts from (better
// than unfiltered, SVGF finds).
const KERNEL = array<f32, 3>(0.375, 0.25, 0.0625);
@compute @workgroup_size(8, 8)
fn cs_filter(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= dn.width || id.y >= dn.height) {
        return;
    }
    let p = vec2<i32>(id.xy);
    let centre_d = textureLoad(in0, p, 0);
    let centre_s = textureLoad(in1, p, 0);
    let guide = textureLoad(in2, p, 0);
    var out_d = centre_d;
    var out_s = centre_s;
    if (guide.w > 0.0) {
        let step = 1 << dn.step;
        let sigma_d = LIGHT_SIGMA * sqrt(max(blurred_variance(in0, p), 0.0)) + 1e-4;
        let sigma_s = LIGHT_SIGMA * sqrt(max(blurred_variance(in1, p), 0.0)) + 1e-4;
        let ld = luminance(centre_d.rgb);
        let ls = luminance(centre_s.rgb);
        var sum_d = vec4<f32>(0.0);
        var sum_s = vec4<f32>(0.0);
        var weights_d = 0.0;
        var weights_s = 0.0;
        for (var y = -2; y <= 2; y++) {
            for (var x = -2; x <= 2; x++) {
                let q = p + vec2<i32>(x, y) * step;
                if (!inside(q)) {
                    continue;
                }
                let k = KERNEL[abs(x)] * KERNEL[abs(y)];
                let surface = alike(guide, textureLoad(in2, q, 0), length(vec2<f32>(f32(x), f32(y))) * f32(step));
                if (surface <= 0.0) {
                    continue;
                }
                let d = textureLoad(in0, q, 0);
                let s = textureLoad(in1, q, 0);
                let wd = k * surface * exp(-abs(luminance(d.rgb) - ld) / sigma_d);
                let ws = k * surface * exp(-abs(luminance(s.rgb) - ls) / sigma_s);
                // The light's weighted mean, and its variance's (with the weights squared).
                sum_d += vec4<f32>(d.rgb * wd, d.a * wd * wd);
                sum_s += vec4<f32>(s.rgb * ws, s.a * ws * ws);
                weights_d += wd;
                weights_s += ws;
            }
        }
        if (weights_d > 1e-6) {
            out_d = vec4<f32>(sum_d.rgb / weights_d, sum_d.a / (weights_d * weights_d));
        }
        if (weights_s > 1e-6) {
            out_s = vec4<f32>(sum_s.rgb / weights_s, sum_s.a / (weights_s * weights_s));
        }
    }
    textureStore(out0, p, out_d);
    textureStore(out1, p, out_s);
    if (dn.step == 0u) {
        textureStore(out3, p, vec4<f32>(out_d.rgb, 0.0));
        textureStore(out4, p, vec4<f32>(out_s.rgb, textureLoad(in3, p, 0).a));
    }
}
