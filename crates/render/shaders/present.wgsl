// The finished picture on its way to the window, when a plain copy will not do: with HDR on,
// or when it is to be sharpened.
//
// The picture is the game's display signal: gamma-encoded colours with white at 1. An HDR
// render target holds it divided down (`in_scale` brings it back) so that it can pass white
// where the game adds light to light. Here it is scaled to its place in the window, sharpened
// if asked, and with HDR turned into light: white at the paper-white setting, what is over
// white further up the same curve and eased into the screen's peak, then encoded as the
// swapchain wants it (HDR10: PQ in BT.2020 primaries; scRGB: linear, 1 for each 80 nits). The
// interface (the settings menu, the FPS counter) is drawn beforehand into a layer of its own,
// as the SDR picture it always was, and laid over the game here in the signal's own units, so
// it looks as it does without HDR and its white is paper white.
//
// `crates/render/src/hdr.rs` has the same arithmetic, for tests and for checking dumps.

struct Present {
    // The picture's region of the source, in texture coordinates: left, top, right, bottom.
    src: vec4<f32>,
    // Where it goes on the target, in pixels: left, top, right, bottom. Outside is black.
    dst: vec4<f32>,
    // One texel of the source, in texture coordinates.
    texel: vec2<f32>,
    // What the source's colour is multiplied by to give the signal.
    in_scale: f32,
    // Bits 0-1: what is written (0: the signal as it is, cut off at white; 1: HDR10; 2: scRGB).
    // Bit 2: the interface layer is laid over the picture.
    // Bits 4-7: dither for a signal of this many bits a channel (0: none).
    // Bits 8 and 9: test patches 0 and 1 are shown; bits 10 and 11: a patch's levels are
    // signal values (1 = white) put through the settings like the picture, not nits.
    mode: u32,
    // Paper white and the screen's peak, in nits, and the black level (a share of paper white
    // added at black, fading out by a tenth of paper white).
    paper: f32,
    peak: f32,
    black: f32,
    // Sharpening, 0 (none) to 1.
    sharpen: f32,
    // Test patches for the HDR calibration: each a rectangle of the target, in pixels, inside
    // which the interface layer's brightness (0 to 1) picks a level between the patch's two.
    patch0: vec4<f32>,
    patch1: vec4<f32>,
    // Patch 0's level for black and for white, then patch 1's.
    levels: vec4<f32>,
}

var<immediate> present: Present;

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var interface_layer: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

struct Varyings {
    @builtin(position) position: vec4<f32>,
}

// One triangle covering the target.
@vertex
fn vs_present(@builtin(vertex_index) i: u32) -> Varyings {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Varyings;
    out.position = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

const GAMMA: f32 = 2.2;

// The signal at `uv`, kept inside the picture's region (the framebuffer holds other things
// beside the picture).
fn signal_at(uv: vec2<f32>) -> vec3<f32> {
    let half = 0.5 * present.texel;
    let at = clamp(uv, present.src.xy + half, present.src.zw - half);
    return textureSampleLevel(picture, smp, at, 0.0).rgb * present.in_scale;
}

// Contrast-adaptive sharpening (after AMD's FidelityFX CAS): the pixel against its four
// neighbours, less where the neighbourhood already has contrast, so edges do not ring and flat
// areas do not grain. Worked out on the signal up to white; what is over white is put back as
// it was.
fn sharpened(uv: vec2<f32>, step: vec2<f32>) -> vec3<f32> {
    let e = signal_at(uv);
    let b = signal_at(uv + vec2<f32>(0.0, -step.y));
    let d = signal_at(uv + vec2<f32>(-step.x, 0.0));
    let f = signal_at(uv + vec2<f32>(step.x, 0.0));
    let h = signal_at(uv + vec2<f32>(0.0, step.y));
    let one = vec3<f32>(1.0);
    let e1 = min(e, one);
    let b1 = min(b, one);
    let d1 = min(d, one);
    let f1 = min(f, one);
    let h1 = min(h, one);
    let lowest = min(min(min(b1, d1), min(f1, h1)), e1);
    let highest = max(max(max(b1, d1), max(f1, h1)), e1);
    let room = clamp(min(lowest, 2.0 - highest) / max(highest, vec3<f32>(1.0 / 1024.0)), vec3<f32>(0.0), one);
    // CAS's own range, from its least sharpening to its most; the first quarter of the setting
    // fades in from none, so that a little is a little.
    let w = sqrt(room) * (-1.0 / mix(8.0, 5.0, present.sharpen)) * min(present.sharpen * 4.0, 1.0);
    let sharp = clamp((b1 * w + d1 * w + f1 * w + h1 * w + e1) / (1.0 + 4.0 * w), vec3<f32>(0.0), one);
    return sharp + (e - e1);
}

fn black_level(l: vec3<f32>) -> vec3<f32> {
    let fade = max(1.0 - l / 0.1, vec3<f32>(0.0));
    return max(l + present.black * fade * fade, vec3<f32>(0.0));
}

// The light shown for a signal, in nits a channel (BT.709 primaries).
fn nits_of(signal: vec3<f32>) -> vec3<f32> {
    let linear = black_level(pow(max(signal, vec3<f32>(0.0)), vec3<f32>(GAMMA))) * present.paper;
    let most = max(linear.r, max(linear.g, linear.b));
    let room = present.peak - present.paper;
    if (most <= present.paper) {
        return linear;
    }
    var eased = present.peak;
    if (room > 0.0) {
        eased = present.paper + room * (1.0 - exp(-(most - present.paper) / room));
    }
    return linear * (eased / most);
}

fn pq(nits: vec3<f32>) -> vec3<f32> {
    let m1 = 2610.0 / 16384.0;
    let m2 = 2523.0 / 4096.0 * 128.0;
    let c1 = 3424.0 / 4096.0;
    let c2 = 2413.0 / 4096.0 * 32.0;
    let c3 = 2392.0 / 4096.0 * 32.0;
    let y = pow(clamp(nits / 10000.0, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(m1));
    return pow((c1 + c2 * y) / (1.0 + c3 * y), vec3<f32>(m2));
}

fn bt2020(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        dot(rgb, vec3<f32>(0.627404, 0.329283, 0.043313)),
        dot(rgb, vec3<f32>(0.069097, 0.919540, 0.011362)),
        dot(rgb, vec3<f32>(0.016391, 0.088013, 0.895595)),
    );
}

// Jimenez's interleaved gradient noise, 0 to 1.
fn noise(at: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(0.06711056 * at.x + 0.00583715 * at.y));
}

fn inside(p: vec2<f32>, r: vec4<f32>) -> bool {
    return p.x >= r.x && p.y >= r.y && p.x < r.z && p.y < r.w;
}

@fragment
fn fs_present(in: Varyings) -> @location(0) vec4<f32> {
    let p = in.position.xy;
    let kind = present.mode & 3u;
    var signal = vec3<f32>(0.0);
    if (inside(p, present.dst)) {
        let size = present.dst.zw - present.dst.xy;
        let span = present.src.zw - present.src.xy;
        let uv = present.src.xy + (p - present.dst.xy) / size * span;
        if (present.sharpen > 0.0) {
            // Neighbours a pixel of the window away, or a texel of the picture where that is more.
            signal = sharpened(uv, max(present.texel, span / size));
        } else {
            signal = signal_at(uv);
        }
    }
    var out = vec3<f32>(0.0);
    if (kind == 0u) {
        out = clamp(signal, vec3<f32>(0.0), vec3<f32>(1.0));
    } else {
        var nits = nits_of(signal);
        if ((present.mode & 4u) != 0u) {
            // The interface, premultiplied, over the picture, both as signals.
            let ui = textureLoad(interface_layer, vec2<i32>(p), 0);
            if (ui.a > 0.0) {
                let under = pow(nits / present.paper, vec3<f32>(1.0 / GAMMA));
                let mixed = ui.rgb + under * (1.0 - ui.a);
                nits = pow(max(mixed, vec3<f32>(0.0)), vec3<f32>(GAMMA)) * present.paper;
            }
            // The calibration's test patches: the layer's brightness picks the level.
            if ((present.mode & 0x100u) != 0u && inside(p, present.patch0)) {
                let level = mix(present.levels.x, present.levels.y, max(ui.r, max(ui.g, ui.b)));
                if ((present.mode & 0x400u) != 0u) {
                    nits = nits_of(vec3<f32>(level));
                } else {
                    nits = vec3<f32>(level);
                }
            }
            if ((present.mode & 0x200u) != 0u && inside(p, present.patch1)) {
                let level = mix(present.levels.z, present.levels.w, max(ui.r, max(ui.g, ui.b)));
                if ((present.mode & 0x800u) != 0u) {
                    nits = nits_of(vec3<f32>(level));
                } else {
                    nits = vec3<f32>(level);
                }
            }
        }
        if (kind == 1u) {
            out = pq(bt2020(nits));
        } else {
            out = nits / 80.0;
        }
    }
    let bits = (present.mode >> 4u) & 15u;
    if (bits != 0u) {
        out += (noise(p) - 0.5) / f32((1u << bits) - 1u);
    }
    return vec4<f32>(out, 1.0);
}
