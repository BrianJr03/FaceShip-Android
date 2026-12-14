// Anti-aliasing of the finished picture: FXAA and SMAA, beside the render target's own MSAA.
//
// Both work on the picture a display copy shows, at the render target's resolution, after the
// game has made it and before it is scaled to the window; never on the framebuffer itself, so
// what the game copies back from it is untouched.
//
// - FXAA (after Timothy Lottes' FXAA 3.11): one pass. Where a pixel's brightness stands out
//   from its neighbours', the edge it lies on is followed both ways to its ends, and the pixel
//   is read a part of a pixel across the edge, by how far along the edge it is.
// - SMAA (after Jimenez, Echevarria, Sousa and Gutierrez, "SMAA: Enhanced Subpixel
//   Morphological Antialiasing", the 1x mode): three passes. Edges are found by brightness,
//   with a pixel's edge dropped where a much stronger one lies beside it; each stretch of edge
//   is followed to its ends, the steps it ends in say what line the stairs stand for, and how
//   much of each pixel lies on the other side of that line is its blending weight; then each
//   pixel is blended with its neighbour across the edge by that weight. The areas are worked
//   out here as the paper's are (its script fills a lookup texture with the same arithmetic);
//   the paper's refinements for diagonal lines and sharp corners are left out.

struct Post {
    // The picture's region of the source, in pixels: left, top, right, bottom.
    region: vec4<f32>,
    // What the source's colour is multiplied by to give the signal (an HDR render target holds
    // it divided down).
    in_scale: f32,
}

var<immediate> post: Post;

// The picture; for the SMAA passes after the first also the edges or the weights.
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var other: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

struct Varyings {
    @builtin(position) position: vec4<f32>,
}

@vertex
fn vs_post(@builtin(vertex_index) i: u32) -> Varyings {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Varyings;
    out.position = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// A pixel of the picture, kept inside its region.
fn pixel(at: vec2<i32>) -> vec4<f32> {
    let lo = vec2<i32>(post.region.xy);
    let hi = vec2<i32>(post.region.zw) - 1;
    return textureLoad(picture, clamp(at, lo, hi), 0);
}

// The picture between pixels (`at` in pixels), kept inside its region.
fn between(at: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    let p = clamp(at, post.region.xy + 0.5, post.region.zw - 0.5);
    return textureSampleLevel(picture, smp, p / size, 0.0);
}

// How bright a colour of the picture looks, 0 to 1 (what is over white counts as white).
fn luma(c: vec4<f32>) -> f32 {
    return dot(min(c.rgb * post.in_scale, vec3<f32>(1.0)), vec3<f32>(0.299, 0.587, 0.114));
}

// ---------------------------------------------------------------------------------------------
// FXAA
// ---------------------------------------------------------------------------------------------

// The least contrast that counts as an edge: this much, or this share of the brightest of the
// pixel and its neighbours.
const FXAA_LEAST: f32 = 0.0312;
const FXAA_SHARE: f32 = 0.125;
// How much of the blur for single bright or dark pixels is applied.
const FXAA_SUBPIXEL: f32 = 0.75;
const FXAA_STEPS: i32 = 12;

fn fxaa_step(i: i32) -> f32 {
    if (i < 5) {
        return 1.0;
    }
    if (i == 5) {
        return 1.5;
    }
    if (i < 10) {
        return 2.0;
    }
    if (i == 10) {
        return 4.0;
    }
    return 8.0;
}

@fragment
fn fs_fxaa(in: Varyings) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.position.xy);
    let here = pixel(at);
    let m = luma(here);
    let n = luma(pixel(at + vec2<i32>(0, -1)));
    let s = luma(pixel(at + vec2<i32>(0, 1)));
    let w = luma(pixel(at + vec2<i32>(-1, 0)));
    let e = luma(pixel(at + vec2<i32>(1, 0)));
    let lowest = min(m, min(min(n, s), min(w, e)));
    let highest = max(m, max(max(n, s), max(w, e)));
    let range = highest - lowest;
    if (range < max(FXAA_LEAST, highest * FXAA_SHARE)) {
        return here;
    }
    let nw = luma(pixel(at + vec2<i32>(-1, -1)));
    let ne = luma(pixel(at + vec2<i32>(1, -1)));
    let sw = luma(pixel(at + vec2<i32>(-1, 1)));
    let se = luma(pixel(at + vec2<i32>(1, 1)));
    // Which way the edge runs: across (a change down the column) or down.
    let across = abs(n + s - 2.0 * m) * 2.0 + abs(ne + se - 2.0 * e) + abs(nw + sw - 2.0 * w);
    let down = abs(e + w - 2.0 * m) * 2.0 + abs(ne + nw - 2.0 * n) + abs(se + sw - 2.0 * s);
    let horizontal = across >= down;
    // The neighbours on either side of the edge, and which of them the edge lies towards.
    let before = select(w, n, horizontal);
    let after = select(e, s, horizontal);
    let towards_before = abs(before - m) >= abs(after - m);
    let gradient = 0.25 * max(abs(before - m), abs(after - m));
    let side = select(1.0, -1.0, towards_before);
    let average = 0.5 * (select(after, before, towards_before) + m);
    // Along the edge, half a pixel towards it, both ways until the brightness leaves the edge's.
    let along = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), horizontal);
    let over = select(vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0), horizontal);
    let start = in.position.xy + over * side * 0.5;
    var back = start - along;
    var forth = start + along;
    var end_back = luma(between(back)) - average;
    var end_forth = luma(between(forth)) - average;
    var done_back = abs(end_back) >= gradient;
    var done_forth = abs(end_forth) >= gradient;
    for (var i = 1; i < FXAA_STEPS && !(done_back && done_forth); i++) {
        if (!done_back) {
            back -= along * fxaa_step(i);
            end_back = luma(between(back)) - average;
            done_back = abs(end_back) >= gradient;
        }
        if (!done_forth) {
            forth += along * fxaa_step(i);
            end_forth = luma(between(forth)) - average;
            done_forth = abs(end_forth) >= gradient;
        }
    }
    let far_back = dot(in.position.xy - back, along);
    let far_forth = dot(forth - in.position.xy, along);
    let nearer_back = far_back < far_forth;
    let nearest = min(far_back, far_forth);
    var shift = 0.5 - nearest / (far_back + far_forth);
    // Only if the nearer end is where the edge turns away from this pixel's side.
    let ends_darker = select(end_forth, end_back, nearer_back) < 0.0;
    if (ends_darker == (m < average)) {
        shift = 0.0;
    }
    // A pixel that stands out from all its neighbours is blurred a little too.
    let around = (2.0 * (n + s + w + e) + nw + ne + sw + se) / 12.0;
    let apart = clamp(abs(around - m) / range, 0.0, 1.0);
    let smooth_apart = (3.0 - 2.0 * apart) * apart * apart;
    shift = max(shift, smooth_apart * smooth_apart * FXAA_SUBPIXEL);
    return vec4<f32>(between(in.position.xy + over * side * shift).rgb, here.a);
}

// ---------------------------------------------------------------------------------------------
// SMAA
// ---------------------------------------------------------------------------------------------

// The least difference in brightness that is an edge, and how many times stronger an edge
// beside a pixel's own must be to hide it.
const SMAA_THRESHOLD: f32 = 0.1;
const SMAA_ADAPT: f32 = 2.0;
// How far an edge is followed each way, in pixels.
const SMAA_SEARCH: i32 = 32;

// First pass: the edges at a pixel's left (red) and top (green).
@fragment
fn fs_smaa_edges(in: Varyings) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.position.xy);
    let l = luma(pixel(at));
    let left = luma(pixel(at + vec2<i32>(-1, 0)));
    let top = luma(pixel(at + vec2<i32>(0, -1)));
    let delta = abs(vec2<f32>(l) - vec2<f32>(left, top));
    var edges = step(vec2<f32>(SMAA_THRESHOLD), delta);
    if (edges.x + edges.y == 0.0) {
        return vec4<f32>(0.0);
    }
    // An edge is kept only if no edge next to it is much stronger.
    let right = luma(pixel(at + vec2<i32>(1, 0)));
    let bottom = luma(pixel(at + vec2<i32>(0, 1)));
    let left2 = luma(pixel(at + vec2<i32>(-2, 0)));
    let top2 = luma(pixel(at + vec2<i32>(0, -2)));
    let strongest = max(max(max(delta.x, delta.y), max(abs(l - right), abs(l - bottom))), max(abs(left - left2), abs(top - top2)));
    edges *= step(vec2<f32>(strongest), SMAA_ADAPT * delta);
    return vec4<f32>(edges, 0.0, 1.0);
}

// The edges found at a pixel (`other` is the first pass's picture): left in x, top in y.
fn edge(at: vec2<i32>) -> vec2<f32> {
    let lo = vec2<i32>(post.region.xy);
    let hi = vec2<i32>(post.region.zw) - 1;
    if (any(at < lo) || any(at > hi)) {
        return vec2<f32>(0.0);
    }
    return textureLoad(other, at, 0).xy;
}

// The areas on either side of the stretch of edge that the line from `p1` to `p2` cuts off the
// pixel from `x` to `x + 1` (lengths along the edge in pixels, heights across it from -0.5 to
// 0.5): first what lies under the edge, then what lies over it.
fn area_under_line(p1: vec2<f32>, p2: vec2<f32>, x: f32) -> vec2<f32> {
    let d = p2 - p1;
    let x1 = x;
    let x2 = x + 1.0;
    let inside = (x1 >= p1.x && x1 < p2.x) || (x2 > p1.x && x2 <= p2.x);
    if (!inside) {
        return vec2<f32>(0.0);
    }
    let y1 = p1.y + d.y * (x1 - p1.x) / d.x;
    let y2 = p1.y + d.y * (x2 - p1.x) / d.x;
    let same_side = (y1 >= 0.0) == (y2 >= 0.0) || abs(y1) < 1e-4 || abs(y2) < 1e-4;
    if (same_side) {
        let a = 0.5 * (y1 + y2);
        if (a < 0.0) {
            return vec2<f32>(-a, 0.0);
        }
        return vec2<f32>(0.0, a);
    }
    // The line crosses the edge inside the pixel: a triangle on each side.
    let cross_at = p1.x - p1.y * d.x / d.y;
    let part = fract(cross_at);
    var a1 = 0.0;
    var a2 = 0.0;
    if (cross_at > p1.x) {
        a1 = 0.5 * y1 * part;
    }
    if (cross_at < p2.x) {
        a2 = 0.5 * y2 * (1.0 - part);
    }
    let a = select(-a2, a1, abs(a1) > abs(a2));
    if (a < 0.0) {
        return vec2<f32>(abs(a1), abs(a2));
    }
    return vec2<f32>(abs(a2), abs(a1));
}

// Short stretches with a step at both ends the same way are blended more than their areas
// say, so that one-pixel bumps do not stay sharp.
fn smooth_areas(d: f32, a: vec2<f32>) -> vec2<f32> {
    let b = sqrt(a * 2.0) * 0.5;
    return mix(b, a, clamp(d / 32.0, 0.0, 1.0));
}

// The areas for a pixel `left` pixels from one end of a stretch of edge and `right` from the
// other, where the steps the stretch ends in are `e1` and `e2`: bit 0, the crossing edge goes
// to the side before the edge (up, for an edge along the top of a row); bit 1, to the side
// after it. A step both ways says nothing, and neither does none.
fn smaa_area(left: f32, right: f32, e1: u32, e2: u32) -> vec2<f32> {
    let d = left + right + 1.0;
    let up = 0.5;
    let down = -0.5;
    let middle = vec2<f32>(0.5 * d, 0.0);
    let start = vec2<f32>(0.0, 0.0);
    let end = vec2<f32>(d, 0.0);
    let from_up = vec2<f32>(0.0, up);
    let from_down = vec2<f32>(0.0, down);
    let to_up = vec2<f32>(d, up);
    let to_down = vec2<f32>(d, down);
    switch e1 | (e2 << 2u) {
        // One end only: the line runs from the step to the middle of the stretch.
        case 1u: {
            if (left <= right) {
                return area_under_line(from_up, middle, left);
            }
            return vec2<f32>(0.0);
        }
        case 2u: {
            if (left <= right) {
                return area_under_line(from_down, middle, left);
            }
            return vec2<f32>(0.0);
        }
        case 4u: {
            if (left >= right) {
                return area_under_line(middle, to_up, left);
            }
            return vec2<f32>(0.0);
        }
        case 8u: {
            if (left >= right) {
                return area_under_line(middle, to_down, left);
            }
            return vec2<f32>(0.0);
        }
        // Both ends the same way: down to the middle and up again.
        case 5u: {
            return smooth_areas(d, area_under_line(from_up, middle, left)) + smooth_areas(d, area_under_line(middle, to_up, left));
        }
        case 10u: {
            return smooth_areas(d, area_under_line(from_down, middle, left)) + smooth_areas(d, area_under_line(middle, to_down, left));
        }
        // The ends opposite ways: one line from step to step.
        case 9u, 11u, 13u: { return area_under_line(from_up, to_down, left); }
        case 6u, 7u, 14u: { return area_under_line(from_down, to_up, left); }
        default: { return vec2<f32>(start.x * end.x); }
    }
}

// Second pass: the blending weights. Red and green are for the edge along a pixel's top (how
// much the pixel takes from the one above, and that one from it), blue and alpha the same for
// the edge at its left.
@fragment
fn fs_smaa_weights(in: Varyings) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.position.xy);
    let e = edge(at);
    var weights = vec4<f32>(0.0);
    if (e.y > 0.0) {
        // Along the row, each way, while the top edge goes on and no edge crosses it.
        var l = at.x;
        for (var i = 0; i < SMAA_SEARCH; i++) {
            if (edge(vec2<i32>(l, at.y)).x > 0.0 || edge(vec2<i32>(l, at.y - 1)).x > 0.0 || edge(vec2<i32>(l - 1, at.y)).y == 0.0) {
                break;
            }
            l -= 1;
        }
        var r = at.x;
        for (var i = 0; i < SMAA_SEARCH; i++) {
            if (edge(vec2<i32>(r + 1, at.y)).x > 0.0 || edge(vec2<i32>(r + 1, at.y - 1)).x > 0.0 || edge(vec2<i32>(r + 1, at.y)).y == 0.0) {
                break;
            }
            r += 1;
        }
        let e1 = u32(edge(vec2<i32>(l, at.y - 1)).x > 0.0) | (u32(edge(vec2<i32>(l, at.y)).x > 0.0) << 1u);
        let e2 = u32(edge(vec2<i32>(r + 1, at.y - 1)).x > 0.0) | (u32(edge(vec2<i32>(r + 1, at.y)).x > 0.0) << 1u);
        let a = smaa_area(f32(at.x - l), f32(r - at.x), e1, e2);
        weights = vec4<f32>(a, weights.zw);
    }
    if (e.x > 0.0) {
        // The same down the column, for the left edge.
        var t = at.y;
        for (var i = 0; i < SMAA_SEARCH; i++) {
            if (edge(vec2<i32>(at.x, t)).y > 0.0 || edge(vec2<i32>(at.x - 1, t)).y > 0.0 || edge(vec2<i32>(at.x, t - 1)).x == 0.0) {
                break;
            }
            t -= 1;
        }
        var b = at.y;
        for (var i = 0; i < SMAA_SEARCH; i++) {
            if (edge(vec2<i32>(at.x, b + 1)).y > 0.0 || edge(vec2<i32>(at.x - 1, b + 1)).y > 0.0 || edge(vec2<i32>(at.x, b + 1)).x == 0.0) {
                break;
            }
            b += 1;
        }
        let e1 = u32(edge(vec2<i32>(at.x - 1, t)).y > 0.0) | (u32(edge(vec2<i32>(at.x, t)).y > 0.0) << 1u);
        let e2 = u32(edge(vec2<i32>(at.x - 1, b + 1)).y > 0.0) | (u32(edge(vec2<i32>(at.x, b + 1)).y > 0.0) << 1u);
        let a = smaa_area(f32(at.y - t), f32(b - at.y), e1, e2);
        weights = vec4<f32>(weights.xy, a);
    }
    return weights;
}

// The weights at a pixel (`other` is the second pass's picture).
fn weight(at: vec2<i32>) -> vec4<f32> {
    let lo = vec2<i32>(post.region.xy);
    let hi = vec2<i32>(post.region.zw) - 1;
    if (any(at < lo) || any(at > hi)) {
        return vec4<f32>(0.0);
    }
    return textureLoad(other, at, 0);
}

// Third pass: each pixel blended with its neighbours across its edges.
@fragment
fn fs_smaa_blend(in: Varyings) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.position.xy);
    let own = weight(at);
    // How much to take from the right, the bottom, the left and the top.
    let a = vec4<f32>(weight(at + vec2<i32>(1, 0)).w, weight(at + vec2<i32>(0, 1)).y, own.z, own.x);
    let here = pixel(at);
    if (a.x + a.y + a.z + a.w < 1e-5) {
        return here;
    }
    // Across the edges that ask for more: sideways, or up and down.
    var first = vec2<f32>(0.0, a.y);
    var second = vec2<f32>(0.0, -a.w);
    var shares = a.yw;
    if (max(a.x, a.z) > max(a.y, a.w)) {
        first = vec2<f32>(a.x, 0.0);
        second = vec2<f32>(-a.z, 0.0);
        shares = a.xz;
    }
    shares /= shares.x + shares.y;
    let color = shares.x * between(in.position.xy + first) + shares.y * between(in.position.xy + second);
    return vec4<f32>(color.rgb, here.a);
}
