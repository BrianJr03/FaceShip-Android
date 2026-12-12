// Framebuffer copies to textures.
//
// On the Wii a copy writes a framebuffer region to RAM in a texture format, and the game draws
// with it later as a texture. Here the copy stays on the GPU: one pass per copy turns the
// region into the RGBA texture the game will read back, through the copy format's precision and
// layout (as the texture format it is stored in decodes it).

struct Copy {
    // Source region in normalized framebuffer coordinates: left, top, right, bottom.
    source: vec4<f32>,
    // Copy format, 0–12.
    format: u32,
    // Bit 0: intensity formats take luma (the Y of YUV) rather than red.
    // Bit 1: the framebuffer has no alpha channel, so alpha reads as opaque.
    flags: u32,
    _pad0: u32,
    _pad1: u32,
}

var<immediate> copy: Copy;

@group(0) @binding(0) var efb_color: texture_2d<f32>;
@group(0) @binding(1) var efb_depth: texture_depth_2d;
@group(0) @binding(2) var smp: sampler;

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// One triangle covering the target.
@vertex
fn vs_copy(@builtin(vertex_index) i: u32) -> Varyings {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Varyings;
    out.position = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    out.uv = mix(copy.source.xy, copy.source.zw, p);
    return out;
}

fn expand3(v: u32) -> u32 {
    return (v << 5u) | (v << 2u) | (v >> 1u);
}

fn expand4(v: u32) -> u32 {
    return v * 17u;
}

fn expand5(v: u32) -> u32 {
    return (v << 3u) | (v >> 2u);
}

fn expand6(v: u32) -> u32 {
    return (v << 2u) | (v >> 4u);
}

// What reading the copy back gives for a source pixel `c` (0–255 per channel). For depth, c
// holds the 24-bit depth's high, middle and low bytes.
fn encode(c: vec4<u32>, depth: bool) -> vec4<f32> {
    var i = c.r;
    if (!depth && (copy.flags & 1u) != 0u) {
        i = u32(clamp(round(dot(vec3<f32>(c.rgb), vec3<f32>(0.257, 0.504, 0.098)) + 16.0), 0.0, 255.0));
    }
    var o: vec4<u32>;
    switch copy.format {
        // 4- and 8-bit intensity (depth: the top 4 or 8 bits).
        case 0u: { o = vec4<u32>(expand4(i >> 4u)); }
        case 1u: { o = vec4<u32>(i); }
        case 2u: {
            let l = expand4(i >> 4u);
            o = vec4<u32>(l, l, l, expand4(c.a >> 4u));
        }
        // Intensity and alpha, read as IA8. Depth: the high byte, with alpha 255 (16-bit depth
        // is format 11; this one is not, despite its old "Z16" name).
        case 3u: { o = vec4<u32>(i, i, i, c.a); }
        case 4u: { o = vec4<u32>(expand5(c.r >> 3u), expand6(c.g >> 2u), expand5(c.b >> 3u), 255u); }
        case 5u: {
            // RGB5A3: opaque pixels keep 5 bits a channel, others 4 and 3 bits of alpha.
            if (c.a >= 224u) {
                o = vec4<u32>(expand5(c.r >> 3u), expand5(c.g >> 3u), expand5(c.b >> 3u), 255u);
            } else {
                o = vec4<u32>(expand4(c.r >> 4u), expand4(c.g >> 4u), expand4(c.b >> 4u), expand3(c.a >> 5u));
            }
        }
        case 7u: { o = vec4<u32>(c.a); }
        case 8u: { o = vec4<u32>(c.r); }
        case 9u: { o = vec4<u32>(c.g); }
        case 10u: { o = vec4<u32>(c.b); }
        // Two channels, read as IA8: the first as intensity, the second as alpha. (In RAM the
        // second comes first, where IA8 keeps its alpha.) Depth: RG8 gives the high byte as
        // intensity and the middle byte as alpha, which effects combine into a 16-bit depth
        // with an indirect matrix; GB8 the middle and low bytes.
        case 11u: { o = vec4<u32>(c.r, c.r, c.r, c.g); }
        case 12u: { o = vec4<u32>(c.g, c.g, c.g, c.b); }
        default: { o = c; }
    }
    return vec4<f32>(o) / 255.0;
}

// Colour. Half-size copies sample between four pixels, which averages them.
@fragment
fn fs_copy_color(in: Varyings) -> @location(0) vec4<f32> {
    var c = vec4<u32>(round(clamp(textureSampleLevel(efb_color, smp, in.uv, 0.0), vec4<f32>(0.0), vec4<f32>(1.0)) * 255.0));
    if ((copy.flags & 2u) != 0u) {
        c.a = 255u;
    }
    return encode(c, false);
}

// Depth, from one pixel: for half-size copies the top-left of each 2×2 block. (The sample
// point sits on the block's centre, so it is nudged back a quarter pixel to pick one pixel
// every time.)
@fragment
fn fs_copy_depth(in: Varyings) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(efb_depth));
    let at = vec2<i32>(clamp(in.uv * size - 0.25, vec2<f32>(0.0), size - 1.0));
    let z = u32(clamp(textureLoad(efb_depth, at, 0) * 16777216.0, 0.0, 16777215.0));
    return encode(vec4<u32>(z >> 16u, (z >> 8u) & 255u, z & 255u, 255u), true);
}
