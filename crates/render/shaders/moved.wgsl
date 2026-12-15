// With an upscaler on, a picture between two upscaled ones: the last upscaled picture moved to
// where things are now, by the motion vectors this picture was drawn with.
//
// Pictures come several times as often as the screen shows them, and an upscaler takes as long
// for each as drawing the whole scene at the window's own size. So it is run as often as the
// screen needs, and the pictures in between are made here, which takes a fraction of the time
// (see `Upscale::plan` in `upscale.rs`).
//
// What was not in sight in the last picture, or has changed since (light, particles), is taken
// from this one: a colour further from those drawn here than detail explains is brought back.

struct Moved {
    // The size of the window's picture, and of the one drawn (in the corner of its images).
    shown: vec2<f32>,
    drawn: vec2<f32>,
    // How far past the colours drawn round a pixel the last picture's may lie at the least.
    detail: f32,
}

var<immediate> moved: Moved;

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var motion: texture_2d<f32>;
@group(0) @binding(3) var last: texture_2d<f32>;
@group(0) @binding(4) var smp: sampler;
@group(0) @binding(5) var mask: texture_2d<f32>;

// Over this, the mask says that a thing was not where its motion says, as it is new or has jumped
// (`JUMPED_REACTIVE` in the uber shader): what the last picture has there is something else. (The
// interface's mask is under it: that stays where it is, and the last picture has it in full.)
const JUMPED: f32 = 0.925;

@vertex
fn vs_moved(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// How far past the colours drawn round a pixel the last picture's may lie: the upscaler finds
// detail between the pixels drawn, which is no ghost. This much of how far apart they are, and
// `moved.detail` besides.
const DETAIL_SHARE: f32 = 0.5;

// The last picture at `at` (in its pixels), through a Catmull-Rom filter, which keeps it sharp
// where a plain average of four pixels would blur it: nine pixels' worth in five samples.
fn last_at(at: vec2<f32>) -> vec3<f32> {
    let middle = floor(at - 0.5) + 0.5;
    let f = at - middle;
    let texel = 1.0 / moved.shown;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let before = (middle - 1.0) * texel;
    let here = (middle + w2 / w12) * texel;
    let after = (middle + 2.0) * texel;
    let sides = vec4<f32>(w12.x * w0.y, w0.x * w12.y, w3.x * w12.y, w12.x * w3.y);
    let centre = w12.x * w12.y;
    var sum = textureSampleLevel(last, smp, here, 0.0).rgb * centre;
    sum += textureSampleLevel(last, smp, vec2<f32>(here.x, before.y), 0.0).rgb * sides.x;
    sum += textureSampleLevel(last, smp, vec2<f32>(before.x, here.y), 0.0).rgb * sides.y;
    sum += textureSampleLevel(last, smp, vec2<f32>(after.x, here.y), 0.0).rgb * sides.z;
    sum += textureSampleLevel(last, smp, vec2<f32>(here.x, after.y), 0.0).rgb * sides.w;
    return sum / (centre + sides.x + sides.y + sides.z + sides.w);
}

@fragment
fn fs_moved(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = position.xy;
    // The four drawn pixels round it: their colours, and the movement of the nearest surface, so
    // that the edge of a thing goes with the thing.
    let scale = moved.drawn / moved.shown;
    let corner = vec2<i32>(floor(at * scale - 0.5));
    let end = vec2<i32>(moved.drawn) - 1;
    var low = vec3<f32>(1e9);
    var high = vec3<f32>(-1e9);
    var nearest = 2.0;
    var mover = vec2<i32>(0);
    for (var i = 0; i < 4; i++) {
        let p = clamp(corner + vec2<i32>(i & 1, i >> 1u), vec2<i32>(0), end);
        let c = textureLoad(picture, p, 0).rgb;
        low = min(low, c);
        high = max(high, c);
        let d = textureLoad(depth, p, 0);
        if (d < nearest) {
            nearest = d;
            mover = p;
        }
    }
    let came = textureLoad(motion, mover, 0).xy / scale;
    let was = at + came;
    // From outside the picture, or a thing the last one does not have: there is only this one, as
    // it is drawn.
    if (any(was < vec2<f32>(0.0)) || any(was > moved.shown) || textureLoad(mask, mover, 0).x > JUMPED) {
        let uv = clamp(at * scale, vec2<f32>(0.5), moved.drawn - 0.5) / vec2<f32>(textureDimensions(picture));
        return vec4<f32>(textureSampleLevel(picture, smp, uv, 0.0).rgb, 1.0);
    }
    var color: vec3<f32>;
    if (all(abs(came) < vec2<f32>(0.02))) {
        color = textureLoad(last, vec2<i32>(at), 0).rgb;
    } else {
        color = last_at(was);
    }
    let room = (high - low) * DETAIL_SHARE + moved.detail;
    return vec4<f32>(clamp(color, low - room, high + room), 1.0);
}
