// Path tracing (see PLAN.md, "Path tracing"). Compiled after uber.wgsl with PATHTRACE defined, so
// that a surface a ray hits is shaded by the uber shader's own GX code: the draw's vertices go
// through `transform` and its texture stages through `tev_combine`, with its blocks in `pc`.
//
// The scene is what the game drew this frame of its 3D world: the solid surfaces in the main
// camera's view, in that camera's eye space (x right, y up, looking down -z, the camera at the
// origin). `cs_scene` puts each draw's triangles there for the acceleration structure, which is
// built anew each frame; `cs_sky` makes a picture of the sky all round the camera; `cs_trace` works
// out the light that falls on what each pixel shows, which the raster pass multiplies the
// surface's own colour by (`traced_light` in uber.wgsl).

// A draw of the scene.
struct Record {
    blocks: Blocks,
    // Where its vertices and indices are: 0-15 a buffer of kept geometry, 16 the frame's own.
    vertex_buffer: u32,
    index_buffer: u32,
    // What is added to each of its indices, and its first index.
    first_vertex: u32,
    first_index: u32,
    // Its first corner in `corners` (three a triangle), and how many it has.
    first_corner: u32,
    corners: u32,
    // Each texture unit's texture (low half) and sampler (high half) in `textures` and `samplers`.
    units: array<u32, 8>,
    // Bit 0: alpha tested; bit 1: its faces are the other way round (it culls front faces); bit 2:
    // where it was in the picture before is known (`prev_matrices` and `prev_xf` in its blocks);
    // bit 3: the game's lights light it.
    flags: u32,
}

struct Trace {
    // The main camera's viewport in render-target pixels (its height may be negative), and its
    // projection (transform registers 0x20-0x23).
    view_x: f32,
    view_y: f32,
    view_w: f32,
    view_h: f32,
    p0: f32,
    p1: f32,
    p2: f32,
    p3: f32,
    // This picture's shift of a part of a pixel, as `jitter_shift` has it.
    jitter_x: f32,
    jitter_y: f32,
    width: u32,
    height: u32,
    // Counts up a frame at a time: each frame's rays go other ways.
    frame: u32,
    bounces: u32,
    // Bits 0-3: what to show instead (a development aid: `SB4_PT_DEBUG`); bit 4: the ray tracer
    // takes the other side of a triangle for its front from the console (see `cs_scene`); bit 5:
    // the guides DLSS Ray Reconstruction denoises by are wanted (`out_albedo` and the others).
    flags: u32,
    records: u32,
    corners: u32,
    // What the game's light colours and the sky are multiplied by.
    light_gain: f32,
    sky_gain: f32,
    // How wide a pixel is, in radians at the centre of the picture.
    pixel_angle: f32,
    // The record whose lights light the surfaces the game does not light (their light is in
    // their colours: see `cs_trace`), or NO_RECORD.
    light_record: u32,
    // The shift of the picture before, as `jitter_x` and `jitter_y`.
    jitter_before_x: f32,
    jitter_before_y: f32,
}

const NO_RECORD: u32 = 0xFFFFFFFFu;

var<immediate> trace: Trace;

struct Words {
    w: array<u32>,
}

@group(0) @binding(1) var<storage, read> records: array<Record>;
@group(0) @binding(2) var scene: acceleration_structure;
@group(0) @binding(3) var<storage, read> vertex_words: binding_array<Words, 17>;
@group(0) @binding(4) var<storage, read> index_words: binding_array<Words, 17>;
@group(0) @binding(5) var textures: binding_array<texture_2d<f32>, 4096>;
@group(0) @binding(6) var samplers: binding_array<sampler, 512>;
// The scene's corners, three floats each, in eye space.
@group(0) @binding(7) var<storage, read_write> corners: array<f32>;
// The light each pixel's surface takes in: diffuse, which its colour multiplies, and specular,
// added; and the surface's normal (xyz, in eye space) and distance in front of the camera (w,
// 0 where no surface is), for the denoiser.
@group(0) @binding(8) var out_diffuse: texture_storage_2d<rgba16float, write>;
@group(0) @binding(9) var out_specular: texture_storage_2d<rgba16float, write>;
@group(0) @binding(10) var out_guide: texture_storage_2d<rgba16float, write>;
// The sky all round the camera, in linear light (octahedral: see `octahedron`).
@group(0) @binding(11) var sky_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(12) var sky_map: texture_2d<f32>;
@group(0) @binding(13) var sky_sampler: sampler;
// Where each pixel's surface was in the picture before: how far it moved, from there to here, in
// render-target pixels (xy), its distance in front of the camera then (z), and whether that is
// known (w: 1, else 0).
@group(0) @binding(14) var out_motion: texture_storage_2d<rgba16float, write>;
// What DLSS Ray Reconstruction denoises the picture by, where it does: the colours of what each
// pixel shows, diffuse and specular, and its normal (in eye space) and roughness.
@group(0) @binding(15) var out_albedo: texture_storage_2d<rgba16float, write>;
@group(0) @binding(16) var out_specular_albedo: texture_storage_2d<rgba16float, write>;
@group(0) @binding(17) var out_normal_roughness: texture_storage_2d<rgba16float, write>;
// The light of the nearest surface seen through along each pixel's ray (see `see_through_light`):
// as a part of its light in the open (rgb), and its distance in front of the camera (a, 0 where
// there is none).
@group(0) @binding(18) var out_see_through: texture_storage_2d<rgba16float, write>;

// The texture units of the draw being shaded: their textures and samplers.
var<private> unit_tex: array<u32, 8>;
var<private> unit_smp: array<u32, 8>;

// Instance masks: solid surfaces, alpha tested ones, the sky, and what is seen through.
const MASK_SOLID: u32 = 1u;
const MASK_CUT: u32 = 2u;
const MASK_SKY: u32 = 4u;
const MASK_SEE_THROUGH: u32 = 8u;
// What rays meet: all but the sky and the game's glows (see `glow_along`).
const MASK_SCENE: u32 = MASK_SOLID | MASK_CUT | MASK_SEE_THROUGH;
const MASK_SOLIDS: u32 = MASK_SOLID | MASK_CUT;
const MASK_GLOWS: u32 = 16u;
const FRAME_BUFFER: u32 = 16u;

// How far a bounced ray looks for surfaces (game units: Mario is some 150 tall): past it, it is
// in the open, and the light from around is as the game's ambient light gives it.
const OPEN_DISTANCE: f32 = 600.0;
// What stands closer than this to a surface (in the direction a bounce goes) takes up to 40%
// (`NEAR_KEEP`) of the light from around: in corners, nooks and under what stands on it. (Taking
// up to half from 200 units, narrow passages came out darker than the game draws them.)
const NEAR_DISTANCE: f32 = 120.0;
const NEAR_KEEP: f32 = 0.6;

// In a reflection, the light a lit surface gets from around, as a share of the game's ambient
// light (see `light_along`).
const END_AMBIENT: f32 = 0.5;
// The most light one bounce may bring, against the fireflies of rare bright paths.
const MOST_LIGHT: f32 = 8.0;
// How far a ray leaves its surface before it looks for others, against hitting the surface itself.
fn ray_offset(p: vec3<f32>) -> f32 {
    return 0.02 + length(p) * 2e-4;
}

// ---------------------------------------------------------------------------------------------
// Random numbers.
// ---------------------------------------------------------------------------------------------

var<private> seed: u32;

fn pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn rand() -> f32 {
    seed = pcg(seed);
    return f32(seed >> 8u) / 16777216.0;
}

// Two directions at right angles to unit vector `n` (Duff and others, "Building an Orthonormal
// Basis, Revisited").
fn tangent(n: vec3<f32>) -> vec3<f32> {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    return vec3<f32>(1.0 + s * n.x * n.x * a, s * b, -s * n.x);
}

fn bitangent(n: vec3<f32>) -> vec3<f32> {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    return vec3<f32>(b, s + n.y * n.y * a, -n.y);
}

// A direction about `n`, more of them the nearer they are to it (as diffuse light falls).
fn cosine_dir(n: vec3<f32>) -> vec3<f32> {
    let u = rand();
    let v = rand();
    let r = sqrt(u);
    let phi = 6.2831853 * v;
    return normalize(tangent(n) * (r * cos(phi)) + bitangent(n) * (r * sin(phi)) + n * sqrt(max(0.0, 1.0 - u)));
}

// A direction within `angle` radians of `d` (a light's width, which softens its shadows).
fn cone_dir(d: vec3<f32>, angle: f32) -> vec3<f32> {
    let r = angle * sqrt(rand());
    let phi = 6.2831853 * rand();
    return normalize(d + (tangent(d) * cos(phi) + bitangent(d) * sin(phi)) * r);
}

// Unit direction `d` as a place in the octahedral picture of all directions, 0-1 across and down.
fn octahedron(d: vec3<f32>) -> vec2<f32> {
    let n = d / (abs(d.x) + abs(d.y) + abs(d.z));
    var p = n.xy;
    if (n.z < 0.0) {
        p = (1.0 - abs(n.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), n.xy >= vec2<f32>(0.0));
    }
    return p * 0.5 + 0.5;
}

fn from_octahedron(uv: vec2<f32>) -> vec3<f32> {
    let p = uv * 2.0 - 1.0;
    var n = vec3<f32>(p, 1.0 - abs(p.x) - abs(p.y));
    if (n.z < 0.0) {
        n = vec3<f32>((1.0 - abs(n.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), n.xy >= vec2<f32>(0.0)), n.z);
    }
    return normalize(n);
}

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn at_most(c: vec3<f32>, most: f32) -> vec3<f32> {
    let l = luminance(c);
    return select(c, c * (most / l), l > most);
}

// ---------------------------------------------------------------------------------------------
// The scene's draws.
// ---------------------------------------------------------------------------------------------

// The draw being shaded.
var<private> rec: Record;

fn use_record(r: u32) {
    rec = records[r];
    pc = rec.blocks;
    // Albedo mode (see `transform`), and nothing of the raster pass's own.
    pc.native_lod |= 0x80000u;
    pc.motion = 0u;
    pc.out_scale = 0u;
    pc.hdr_units = 0u;
    for (var i = 0u; i < 8u; i++) {
        unit_tex[i] = rec.units[i] & 0xFFFFu;
        unit_smp[i] = rec.units[i] >> 16u;
    }
}

fn vword(buffer: u32, i: u32) -> u32 {
    return vertex_words[buffer].w[i];
}

fn vfloat(buffer: u32, i: u32) -> f32 {
    return bitcast<f32>(vertex_words[buffer].w[i]);
}

fn bytes(w: u32) -> vec4<u32> {
    return vec4<u32>(w & 255u, (w >> 8u) & 255u, (w >> 16u) & 255u, w >> 24u);
}

// Vertex `v` of buffer `buffer`, as the vertex shader takes it in (see `sb4_gx::vertex::Vertex`:
// 33 words).
fn vertex_at(buffer: u32, v: u32) -> VertexIn {
    let b = v * 33u;
    var out: VertexIn;
    out.position = vec3<f32>(vfloat(buffer, b), vfloat(buffer, b + 1u), vfloat(buffer, b + 2u));
    out.normal = vec3<f32>(vfloat(buffer, b + 3u), vfloat(buffer, b + 4u), vfloat(buffer, b + 5u));
    out.binormal = vec3<f32>(vfloat(buffer, b + 6u), vfloat(buffer, b + 7u), vfloat(buffer, b + 8u));
    out.tangent = vec3<f32>(vfloat(buffer, b + 9u), vfloat(buffer, b + 10u), vfloat(buffer, b + 11u));
    out.color0 = unpack4x8unorm(vword(buffer, b + 12u));
    out.color1 = unpack4x8unorm(vword(buffer, b + 13u));
    out.tc01 = vec4<f32>(vfloat(buffer, b + 14u), vfloat(buffer, b + 15u), vfloat(buffer, b + 16u), vfloat(buffer, b + 17u));
    out.tc23 = vec4<f32>(vfloat(buffer, b + 18u), vfloat(buffer, b + 19u), vfloat(buffer, b + 20u), vfloat(buffer, b + 21u));
    out.tc45 = vec4<f32>(vfloat(buffer, b + 22u), vfloat(buffer, b + 23u), vfloat(buffer, b + 24u), vfloat(buffer, b + 25u));
    out.tc67 = vec4<f32>(vfloat(buffer, b + 26u), vfloat(buffer, b + 27u), vfloat(buffer, b + 28u), vfloat(buffer, b + 29u));
    out.mtx0 = bytes(vword(buffer, b + 30u));
    out.mtx1 = bytes(vword(buffer, b + 31u));
    out.mtx2 = bytes(vword(buffer, b + 32u));
    return out;
}

// The vertex at corner `k` of the draw being shaded (as the game gave it, not as `cs_scene` may
// have turned it round).
fn corner_vertex(k: u32) -> VertexIn {
    let v = index_words[rec.index_buffer].w[rec.first_index + k] + rec.first_vertex;
    return vertex_at(rec.vertex_buffer, v);
}

// Whether the draw being shaded has its triangles' corners the other way round in the scene.
fn turned() -> bool {
    return ((rec.flags >> 1u) & 1u) != ((trace.flags >> 4u) & 1u);
}

// The scene: each draw's triangles in eye space, one corner a thread. A triangle the console
// takes for facing the camera looks clockwise from it; the ray tracer's front is clockwise too
// unless `trace.flags` bit 4 says not (Vulkan's is not: see `trace::Options::flip`). Corners 1
// and 2 are swapped where the two differ, and
// where the draw culls front faces, so that the ray tracer's back faces are always those the
// console culls.
@compute @workgroup_size(64)
fn cs_scene(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    let corner = id.x + id.y * groups.x * 64u;
    if (corner >= trace.corners) {
        return;
    }
    // The last draw that starts at or before this corner.
    var lo = 0u;
    var hi = trace.records;
    while (hi - lo > 1u) {
        let mid = (lo + hi) / 2u;
        if (records[mid].first_corner <= corner) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    use_record(lo);
    var k = corner - rec.first_corner;
    let j = k % 3u;
    if (turned() && j != 0u) {
        k = k - j + 3u - j;
    }
    let v = corner_vertex(k);
    let p = eye_position(v.position, v.mtx0.x);
    corners[corner * 3u] = p.x;
    corners[corner * 3u + 1u] = p.y;
    corners[corner * 3u + 2u] = p.z;
}

// ---------------------------------------------------------------------------------------------
// Surfaces.
// ---------------------------------------------------------------------------------------------

struct Surface {
    position: vec3<f32>,
    // Where the rays that leave it start (see `surface`): the place the game's normals make it
    // out to be, on a rounded model a little above its flat triangle.
    lifted: vec3<f32>,
    // How far from there the backs of its own model's triangles are passed (0 where it is not
    // lifted): see `shoot_off`. And the triangle's longest side.
    near: f32,
    size: f32,
    // The normal the game gives (unit length, on the side the ray came from), and the triangle's.
    normal: vec3<f32>,
    face: vec3<f32>,
    // The texture stages' result, 0-1 (when asked for: see `surface`), as the display signal.
    color: vec4<f32>,
    // The game's ambient light for it, in linear light.
    ambient: vec3<f32>,
    // Whether it is lit (else its colour is its own: it glows), and whether it is shiny (see
    // `cs_trace`), and how much: the colour of its specular channels' material, in linear light.
    lit: bool,
    shiny: bool,
    shine: vec3<f32>,
    // Whether its corners, as the game gave them, look clockwise from where the ray came.
    clockwise: bool,
    // Whether it is seen through (thin: light from behind it comes through it).
    thin: bool,
    // Where it was in the picture before, in clip space (x, y and w), when known (`known`).
    before: vec3<f32>,
    known: bool,
}

// The surface of triangle `prim` of draw `r` at barycentric place `bary`, hit by a ray going
// `dir` whose cone is `width` wide there (for the textures' level of detail). Its colour only
// with `with_color`, which runs the texture stages. Leaves `pc` and the units with the draw's.
fn surface(r: u32, prim: u32, bary: vec2<f32>, dir: vec3<f32>, width: f32, with_color: bool) -> Surface {
    use_record(r);
    var w = vec3<f32>(1.0 - bary.x - bary.y, bary.x, bary.y);
    if (turned()) {
        w = w.xzy;
    }
    var pos: array<vec3<f32>, 3>;
    var nrm: array<vec3<f32>, 3>;
    var col0: array<vec4<f32>, 3>;
    var col1: array<vec4<f32>, 3>;
    var raw0: array<vec4<f32>, 3>;
    var raw1: array<vec4<f32>, 3>;
    var coords: array<array<vec3<f32>, 8>, 3>;
    var before: array<vec3<f32>, 3>;
    let known = (rec.flags & 4u) != 0u;
    for (var j = 0u; j < 3u; j++) {
        let v = corner_vertex(prim * 3u + j);
        let pm = v.mtx0.x;
        // (The game's vertex work, its texture coordinates above all, only where the colour is
        // wanted: a path's surfaces past its first are met for their light alone.)
        if (with_color) {
            let o = transform(v);
            pos[j] = v_eye;
            col0[j] = o.color0;
            col1[j] = o.color1;
            coords[j] = gen;
        } else {
            pos[j] = eye_position(v.position, pm);
        }
        nrm[j] = vec3<f32>(dot(nrow(pm, 0u), v.normal), dot(nrow(pm, 1u), v.normal), dot(nrow(pm, 2u), v.normal));
        raw0[j] = v.color0;
        raw1[j] = v.color1;
        if (known) {
            before[j] = clip_position_before(v.position, pm).xyw;
        }
    }
    var s: Surface;
    s.thin = (rec.flags & 16u) != 0u;
    s.position = pos[0] * w.x + pos[1] * w.y + pos[2] * w.z;
    s.known = known;
    s.before = before[0] * w.x + before[1] * w.y + before[2] * w.z;
    let e1 = pos[1] - pos[0];
    let e2 = pos[2] - pos[0];
    let cross_e = cross(e1, e2);
    let area = length(cross_e);
    s.face = select(vec3<f32>(0.0, 0.0, 1.0), cross_e / area, area > 0.0);
    s.clockwise = dot(s.face, dir) > 0.0;
    if (s.clockwise) {
        s.face = -s.face;
    }
    let n = nrm[0] * w.x + nrm[1] * w.y + nrm[2] * w.z;
    s.normal = select(s.face, normalize(n), dot(n, n) > 1e-12);
    if (dot(s.normal, s.face) < 0.0) {
        s.normal = -s.normal;
    }
    // Rays leave from where the normals at the triangle's corners make the surface out to be (J.
    // Hanika, "Hacking the Shadow Terminator", Ray Tracing Gems II): the place is moved up onto
    // the plane each corner's normal stands on, where it is below it, by each corner's share. A
    // rounded model of few triangles is drawn smooth by those normals, but the rays from its flat
    // triangles met the triangles next to them where it turns from the light: its triangles came
    // out in dark blocks there (Mario's face on the title screen). It moves no more than a third
    // of the triangle's longest side, and not by a corner whose normal faces away from it.
    s.lifted = s.position;
    s.size = sqrt(max(dot(e1, e1), max(dot(e2, e2), dot(e2 - e1, e2 - e1))));
    s.near = 0.0;
    if (dot(n, n) > 1e-12) {
        let side = select(1.0, -1.0, dot(n, s.face) < 0.0);
        for (var j = 0u; j < 3u; j++) {
            let len = length(nrm[j]);
            if (len > 0.0) {
                let nj = nrm[j] * (side / len);
                if (dot(nj, s.face) > 0.0) {
                    s.lifted -= w[j] * min(dot(s.position - pos[j], nj), 0.0) * nj;
                }
            }
        }
        let most = s.size / 3.0;
        let lift = s.lifted - s.position;
        let far = length(lift);
        if (far > most) {
            s.lifted = s.position + lift * (most / far);
        }
        if (far > 0.0) {
            s.near = 2.0 * s.size;
        }
    }

    let ctrl0 = sp_chan(0u);
    let ctrl1 = sp_chan(1u);
    s.lit = chan_has_lights(ctrl0) || chan_has_lights(ctrl1);
    // (The ambient light of the channel the lights light: see `direct_light`.)
    let k = select(1u, 0u, chan_has_lights(ctrl0) || !s.lit);
    var amb = rgba(xr(0x0Au + k));
    if ((sp_chan(k) & 64u) != 0u) {
        amb = raw0[0] * w.x + raw0[1] * w.y + raw0[2] * w.z;
        if (k == 1u) {
            amb = raw1[0] * w.x + raw1[1] * w.y + raw1[2] * w.z;
        }
    }
    s.ambient = to_linear(amb.rgb);
    // Shiny: lit with a specular channel, as much as the game's highlights are (their colour is
    // the channel's material colour, of the register or the vertex, times its lights': the
    // brightest's here). (Not what
    // is textured by the direction it faces: that is the game's own reflection, drawn from a
    // picture, or a lighting ramp. Reflecting the scene as well, the levels' grass came out a
    // quarter brighter than the game draws it, and grey stone bluer. Nor fully what the game
    // gives a faint highlight: Sky Station's grass, seen from low down, came out a fifth
    // brighter and paler, mostly the sky.)
    for (var c = 0u; c < 2u; c++) {
        let ctrl = select(ctrl0, ctrl1, c == 1u);
        if ((ctrl & 2u) != 0u && ((ctrl >> 9u) & 3u) == 1u) {
            var m = rgba(xr(0x0Cu + c));
            if ((ctrl & 1u) != 0u) {
                m = select(raw0[0] * w.x + raw0[1] * w.y + raw0[2] * w.z, raw1[0] * w.x + raw1[1] * w.y + raw1[2] * w.z, c == 1u);
            }
            var brightest = vec3<f32>(0.0);
            let mask = ((ctrl >> 2u) & 15u) | (((ctrl >> 11u) & 15u) << 4u);
            for (var i = 0u; i < 8u; i++) {
                if ((mask & (1u << i)) != 0u) {
                    brightest = max(brightest, to_linear(rgba(word(pc.lights + i * 16u + 3u)).rgb));
                }
            }
            s.shine += to_linear(m.rgb) * brightest;
        }
    }
    s.shine = min(s.shine, vec3<f32>(1.0));
    s.shiny = any(s.shine > vec3<f32>(0.5 / 255.0));

    if (with_color) {
        // Texture coordinates there, and how much of each texture the ray's cone takes in: the
        // triangle's texels per unit of its area, over the cone's width.
        let slant = max(abs(dot(s.face, dir)), 0.25);
        for (var i = 0u; i < 8u; i++) {
            let g = coords[0][i] * w.x + coords[1][i] * w.y + coords[2][i] * w.z;
            st[i] = project(g);
            let s0 = project(coords[0][i]);
            let d1 = project(coords[1][i]) - s0;
            let d2 = project(coords[2][i]) - s0;
            let texels = abs(d1.x * d2.y - d1.y * d2.x);
            let f = width * sqrt(texels / max(area, 1e-20)) / slant;
            ddx[i] = vec2<f32>(f, 0.0);
            ddy[i] = vec2<f32>(0.0, f);
        }
        let c = tev_combine(col0[0] * w.x + col0[1] * w.y + col0[2] * w.z, col1[0] * w.x + col1[1] * w.y + col1[2] * w.z);
        s.color = vec4<f32>(c) / 255.0;
    }
    return s;
}

// Whether the draw's alpha test passes alpha `a` (0-1).
fn alpha_passes(a: f32) -> bool {
    let ai = i32(round(a * 255.0));
    let at = alpha_test_word();
    let pass0 = alpha_compare((at >> 16u) & 7u, ai, i32(at & 255u));
    let pass1 = alpha_compare((at >> 19u) & 7u, ai, i32((at >> 8u) & 255u));
    switch (at >> 22u) & 3u {
        case 1u: { return pass0 || pass1; }
        case 2u: { return pass0 != pass1; }
        case 3u: { return pass0 == pass1; }
        default: { return pass0 && pass1; }
    }
}

// ---------------------------------------------------------------------------------------------
// Rays.
// ---------------------------------------------------------------------------------------------

struct Hit {
    found: bool,
    t: f32,
    record: u32,
    prim: u32,
    bary: vec2<f32>,
    front: bool,
}

// How much a surface seen through hides what is behind it where its alpha is this or more.
var<private> see_through_alpha: f32 = 0.5;
// What shades a light: what is seen through too for what the camera sees, only what is solid
// for the surfaces paths meet (each of their shadow rays met grass cards and particles, which
// doubled the time the light took).
var<private> shadow_mask: u32 = MASK_SCENE;
// And how far a shadow ray looks (timing aid for now).
var<private> shadow_reach: f32 = 1e30;

// The nearest surface along a ray (or, with `RAY_FLAG_TERMINATE_ON_FIRST_HIT`, any): alpha tested
// ones are tested where the ray meets them, and those seen through hide what is behind them
// where their alpha is `see_through_alpha` or more.
fn shoot(origin: vec3<f32>, dir: vec3<f32>, t_max: f32, flags: u32, mask: u32, width: f32) -> Hit {
    return shoot_between(origin, dir, 0.0, t_max, flags, mask, width);
}

// A ray that leaves a surface lifted off its flat triangle (`Surface::near` above 0) passes the
// backs of the triangles within `near` of it: lifted onto the rounded surface the game's normals
// make, it stands behind the triangles next to its own, and the rays that left it at a slant met
// their backs, as if inside the model (Mario's face on the title screen, in dark specks and
// blocks). Further on, a ray meets whatever it meets. (A one-sided solid seen from outside shows
// a ray its front first; a two-sided surface is met from either side.) It is shot once, and again
// only where it met a back that near: shot in two parts each time, the light took a third longer.
fn shoot_off(origin: vec3<f32>, dir: vec3<f32>, t_max: f32, flags: u32, mask: u32, width: f32, near: f32) -> Hit {
    let h = shoot_between(origin, dir, 0.0, t_max, flags, mask, width);
    if (!(near > 0.0) || !h.found || h.front || h.t >= near) {
        return h;
    }
    let first = shoot_between(origin, dir, 0.0, min(near, t_max), flags | RAY_FLAG_CULL_BACK_FACING, mask, width);
    if (first.found || near >= t_max) {
        return first;
    }
    return shoot_between(origin, dir, near, t_max, flags, mask, width);
}

fn shoot_between(origin: vec3<f32>, dir: vec3<f32>, t_min: f32, t_max: f32, flags: u32, mask: u32, width: f32) -> Hit {
    var q: ray_query;
    rayQueryInitialize(&q, scene, RayDesc(flags, mask, t_min, t_max, origin, dir));
    while (rayQueryProceed(&q)) {
        let c = rayQueryGetCandidateIntersection(&q);
        if (c.kind == RAY_QUERY_INTERSECTION_TRIANGLE) {
            let s = surface(c.instance_custom_data + c.geometry_index, c.primitive_index, c.barycentrics, dir, width + c.t * trace.pixel_angle, true);
            if (alpha_passes(s.color.a) && (!s.thin || s.color.a >= see_through_alpha)) {
                rayQueryConfirmIntersection(&q);
            }
        }
    }
    let c = rayQueryGetCommittedIntersection(&q);
    var h: Hit;
    h.found = c.kind != RAY_QUERY_INTERSECTION_NONE;
    h.t = c.t;
    h.record = c.instance_custom_data + c.geometry_index;
    h.prim = c.primitive_index;
    h.bary = c.barycentrics;
    h.front = c.front_face;
    return h;
}

// The light of the game's glows (see `GLOWS` in trace.rs) a ray passes through before `t_max`,
// in linear light: added up, as the console adds them to the picture.
fn glow_along(origin: vec3<f32>, dir: vec3<f32>, t_max: f32, width: f32) -> vec3<f32> {
    var light = vec3<f32>(0.0);
    var met = 0u;
    var q: ray_query;
    rayQueryInitialize(&q, scene, RayDesc(RAY_FLAG_NONE, MASK_GLOWS, 0.0, t_max, origin, dir));
    while (rayQueryProceed(&q)) {
        let c = rayQueryGetCandidateIntersection(&q);
        if (c.kind == RAY_QUERY_INTERSECTION_TRIANGLE) {
            let s = surface(c.instance_custom_data + c.geometry_index, c.primitive_index, c.barycentrics, dir, width + c.t * trace.pixel_angle, true);
            if (alpha_passes(s.color.a)) {
                light += to_linear(s.color.rgb) * select(1.0, s.color.a, (rec.flags & 32u) != 0u);
            }
            // (No more than `GLOWS_MET`: a cloud of sparkles, each shaded, took longer than all
            // the rest of the light.)
            met += 1u;
            if (met >= GLOWS_MET) {
                break;
            }
        }
    }
    return at_most(light, MOST_LIGHT);
}

const GLOWS_MET: u32 = 4u;

// How much of a light gets through to `origin + dir * t_max`: none past what is solid; through
// what is seen through, as much as what is behind it shows through it, as the console blends it:
// what its alpha leaves, and its colour in the rest (a dark grass card casts a shadow, a pale
// bubble of water lets most of the light through: taken for a whole shadow where its alpha was
// half or more, the bubble put a sea level's fish in its shadow). From `t_min` on, with `flags` on top.
// (From a lifted surface, past the backs of its model's triangles near it: see `shoot_off`.)
fn light_through(origin: vec3<f32>, dir: vec3<f32>, t_max: f32, mask: u32, near: f32) -> vec3<f32> {
    let through = light_between(origin, dir, 0.0, t_max, mask, RAY_FLAG_NONE);
    if (!(near > 0.0) || !blocked || blocked_front || blocked_t >= near) {
        return through;
    }
    let first = light_between(origin, dir, 0.0, min(near, t_max), mask, RAY_FLAG_CULL_BACK_FACING);
    if (near >= t_max || all(first <= vec3<f32>(0.0))) {
        return first;
    }
    return first * light_between(origin, dir, near, t_max, mask, RAY_FLAG_NONE);
}

// What the last shadow ray met, if anything (any of what is in the way, not the nearest).
var<private> blocked: bool;
var<private> blocked_front: bool;
var<private> blocked_t: f32;
// The shadow rays' own flags, on top: past a path's first surface, what is cut out (alpha tested)
// is passed, its shading not paid for.
var<private> shadow_flags: u32 = RAY_FLAG_NONE;

fn light_between(origin: vec3<f32>, dir: vec3<f32>, t_min: f32, t_max: f32, mask: u32, flags: u32) -> vec3<f32> {
    var through = vec3<f32>(1.0);
    var q: ray_query;
    rayQueryInitialize(&q, scene, RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT | flags | shadow_flags, mask, t_min, t_max, origin, dir));
    while (rayQueryProceed(&q)) {
        let c = rayQueryGetCandidateIntersection(&q);
        if (c.kind == RAY_QUERY_INTERSECTION_TRIANGLE) {
            let s = surface(c.instance_custom_data + c.geometry_index, c.primitive_index, c.barycentrics, dir, 1.0 + c.t * trace.pixel_angle, true);
            if (alpha_passes(s.color.a)) {
                if (s.thin) {
                    let a = clamp(s.color.a, 0.0, 1.0);
                    through *= (1.0 - a) + a * min(to_linear(s.color.rgb), vec3<f32>(1.0));
                }
                if (!s.thin || all(through < vec3<f32>(0.01))) {
                    rayQueryConfirmIntersection(&q);
                }
            }
        }
    }
    let c = rayQueryGetCommittedIntersection(&q);
    blocked = c.kind != RAY_QUERY_INTERSECTION_NONE;
    if (blocked) {
        blocked_front = c.front_face;
        blocked_t = c.t;
        return vec3<f32>(0.0);
    }
    return through;
}

fn fresnel(cosine: f32) -> f32 {
    return 0.04 + 0.96 * pow(1.0 - clamp(cosine, 0.0, 1.0), 5.0);
}

// The game puts a light where what gives it is, in it: a Luma's glow, a lamp's flame. What is
// within this distance of a light (in the game's units: Mario is some 150 tall) does not shade
// it, or no ray would ever reach it. (On Sky Station a Luma's yellow light, one of the main
// lights, was cut off by the Luma itself: the light in the open counted it, the light traced
// never did, and the level came out blue.)
const LIGHT_RADIUS: f32 = 80.0;

// A shiny surface's roughness, squared, and how far its reflections spread (radians).
const ROUGHNESS2: f32 = 0.09;
const GLOSS_ANGLE: f32 = 0.25;

// The light the game's lights give surface `s` (by its first colour channel they light, see
// `chan_has_lights`), each one only where it reaches it, in `.diffuse`. (A shiny surface's
// highlights are the console's own, from its specular channel.) `pc` is the surface's draw's.
struct Direct {
    diffuse: vec3<f32>,
    // The diffuse light there would be with nothing in the way.
    open: vec3<f32>,
}

// Whether `direct_light` takes only the lights that light from afar (no fall-off with distance
// or angle): see `scene_light`.
var<private> far_lights_only: bool = false;

// Whether light `b` (its words in the constants) lights from afar: with no fall-off with distance
// or angle (attenuation function 3 with coefficients other than 1, 0, 0 has).
fn light_from_afar(b: u32, attn_fn: u32) -> bool {
    return !(attn_fn == 3u && any(vec4<f32>(float(b + 5u), float(b + 6u), float(b + 8u), float(b + 9u)) != vec4<f32>(0.0)));
}

fn direct_light(s: Surface, view: vec3<f32>) -> Direct {
    var out: Direct;
    out.diffuse = vec3<f32>(0.0);
    out.open = vec3<f32>(0.0);
    var ctrl = sp_chan(0u);
    if (!chan_has_lights(ctrl)) {
        ctrl = sp_chan(1u);
    }
    if (!chan_has_lights(ctrl)) {
        return out;
    }
    let mask = ((ctrl >> 2u) & 15u) | (((ctrl >> 11u) & 15u) << 4u);
    let diffuse = (ctrl >> 7u) & 3u;
    let attn_fn = (ctrl >> 9u) & 3u;
    let origin = s.lifted + s.face * ray_offset(s.position);
    // Of the lights from afar, only the brightest casts shadows: the others are the game's fill
    // lights (one from below, another from the side), which stand for light from around. (Shadowed
    // by the ground they stand on, walls came out darker than the game draws them.) Lights
    // nearby all do.
    var key = 8u;
    var key_light = 0.0;
    for (var i = 0u; i < 8u; i++) {
        let b = pc.lights + i * 16u;
        let y = dot(to_linear(rgba(word(b + 3u)).rgb), vec3<f32>(0.2126, 0.7152, 0.0722));
        if ((mask & (1u << i)) != 0u && light_from_afar(b, attn_fn) && y > key_light) {
            key = i;
            key_light = y;
        }
    }
    // Casting a shadow ray shades what it meets (the alpha test): the draw's blocks are put back.
    let own = pc;
    for (var i = 0u; i < 8u; i++) {
        pc = own;
        if ((mask & (1u << i)) == 0u) {
            continue;
        }
        let b = pc.lights + i * 16u;
        let afar = light_from_afar(b, attn_fn);
        if (far_lights_only && !afar) {
            continue;
        }
        let to_light = vec3<f32>(float(b + 10u), float(b + 11u), float(b + 12u)) - s.position;
        // (A thin surface is lit on the side the light is: see below.)
        let behind = s.thin && dot(to_light, s.face) < 0.0;
        let f = light_factor(i, diffuse, attn_fn, s.position, select(s.normal, -s.normal, behind));
        if (!(f > 0.0)) {
            continue;
        }
        let dist = length(to_light);
        if (!(dist > 0.0) || dist > 1e30) {
            continue;
        }
        let color = to_linear(rgba(word(b + 3u)).rgb) * trace.light_gain;
        out.open += color * f;
        let dir = cone_dir(to_light / dist, 0.02);
        // (What is near the light does not shade it: see `LIGHT_RADIUS`. A thin surface, seen
        // through, lets the light behind it through, and is not shaded by others: a column of
        // smoke shaded itself grey, where the game draws it white.)
        let reach = dist - LIGHT_RADIUS;
        // A light behind the triangle that the game's normal faces (where a rounded model turns
        // from the light) is lit as the game's normal says, but for what else is in the way past
        // the model's own triangles near it, which the ray goes into. (Taken for in shadow, or
        // shaded by the model itself, every triangle turned from the light came out in a dark
        // block where the game draws it lit: on Mario's face, on the title screen.)
        var from_here = origin;
        var start = 0.0;
        if (dot(dir, s.face) <= 0.0) {
            if (s.thin) {
                from_here = s.position - s.face * ray_offset(s.position);
            } else if (dot(dir, s.normal) > 0.0) {
                start = max(s.near, 2.0 * s.size);
            } else {
                continue;
            }
        }
        var through = vec3<f32>(1.0);
        let end = min(reach, shadow_reach);
        let mask = select(shadow_mask, MASK_SOLIDS, s.thin);
        if ((!afar || i == key) && end > start) {
            if (start > 0.0) {
                through = light_between(from_here, dir, start, end, mask, RAY_FLAG_NONE);
            } else {
                through = light_through(from_here, dir, end, mask, s.near);
            }
        }
        pc = own;
        out.diffuse += color * f * through;
    }
    pc = own;
    return out;
}

// The light of the scene's main lights (`trace.light_record`'s) on surface `s` of record `r`,
// which the game does not light, and their ambient light (in `.open`'s place, see `cs_trace`).
// Only those that light from afar: a light that falls off is an object's own (a Luma's glow,
// Mario's lamp in a dark level), which the game's levels were never lit by; it would cast its
// object's shadow on them, as Mario's of a Luma's yellow light, a blue streak on Sky Station.
struct SceneLight {
    direct: Direct,
    ambient: vec3<f32>,
}

fn scene_light(s: Surface, view: vec3<f32>, r: u32) -> SceneLight {
    var out: SceneLight;
    out.direct.diffuse = vec3<f32>(0.0);
    out.direct.open = vec3<f32>(0.0);
    out.ambient = vec3<f32>(0.0);
    if (trace.light_record == NO_RECORD) {
        return out;
    }
    use_record(trace.light_record);
    // (The ambient light of the channel its lights light: see `direct_light`.)
    out.ambient = to_linear(rgba(xr(select(0x0Bu, 0x0Au, chan_has_lights(sp_chan(0u))))).rgb);
    var lit = s;
    lit.shiny = false;
    far_lights_only = true;
    out.direct = direct_light(lit, view);
    far_lights_only = false;
    use_record(r);
    return out;
}

// The most a surface is lit, as a part of its light in the open.
const MOST_RATIO: f32 = 1.2;

// How a surface is lit, as parts of its light in the open (the game's lights with nothing in the
// way, and its ambient light): `.direct`, the part of the lights that reaches it; `.around`, the
// ambient light's part, which stands for the light from around (see `cs_trace`). `.open` is that
// light in the open, `.ambient` the ambient light. A surface the game does not light is lit by
// the scene's main lights (see `scene_light`); one that is lit by nothing, not even an ambient
// light, has all of its look from around.
struct Shares {
    direct: vec3<f32>,
    around: vec3<f32>,
    open: vec3<f32>,
    ambient: vec3<f32>,
}

fn shares(s: Surface, view: vec3<f32>, r: u32) -> Shares {
    var direct: Direct;
    var out: Shares;
    out.ambient = s.ambient;
    if (s.lit) {
        direct = direct_light(s, view);
    } else {
        let scene = scene_light(s, view, r);
        direct = scene.direct;
        out.ambient = scene.ambient;
    }
    out.open = direct.open + out.ambient;
    if (max(out.open.r, max(out.open.g, out.open.b)) < 1e-3) {
        out.direct = vec3<f32>(0.0);
        out.around = vec3<f32>(1.0);
        return out;
    }
    let o = max(out.open, vec3<f32>(1e-3));
    out.direct = direct.diffuse / o;
    out.around = out.ambient / o;
    return out;
}

// How a path's light from around, and how far from the open light its first surface is lit, set
// the chance it goes on past that surface (see `cs_trace`): one that carries half of it, from a
// surface lit a quarter less (or more) than in the open, always does; one has a quarter of that
// chance at least.
const ROULETTE: f32 = 8.0;
const ROULETTE_LEAST: f32 = 0.25;

// Of a surface the game does not light, the colour past which it glows (see `cs_trace`), if its
// light in the open is less: three quarters of white.
const GLOW_FROM: f32 = 0.75;

// What a surface a bounce meets passes on of its colour: its hue, a share of it, not how light it
// is (that the game's ambient light says).
const BLEED: f32 = 0.35;

fn tint(c: vec3<f32>) -> vec3<f32> {
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (l < 1e-4) {
        return vec3<f32>(1.0);
    }
    return min(mix(vec3<f32>(1.0), c / l, BLEED), vec3<f32>(2.0));
}

// The sky's picture in direction `dir` (what a reflection shows of it).
fn sky(dir: vec3<f32>) -> vec3<f32> {
    return textureSampleLevel(sky_map, sky_sampler, octahedron(dir), 0.0).rgb;
}

// The light coming back along a ray that hit `h` (shading it with its own draw's lights and
// colour), or the light of the sky and `ambient` where it hit nothing. A lit surface hit is
// taken to get a share of `ambient` from further on.
fn light_along(h: Hit, dir: vec3<f32>, width: f32, ambient: vec3<f32>) -> vec3<f32> {
    if (!h.found) {
        return sky(dir) + ambient * END_AMBIENT;
    }
    let s = surface(h.record, h.prim, h.bary, dir, width, true);
    let c = to_linear(s.color.rgb);
    if (!s.lit) {
        return c;
    }
    return c * (direct_light(s, -dir).diffuse + ambient * END_AMBIENT);
}

// The light of the nearest surface seen through along the pixel's ray `dir` (from the camera)
// before `t_max`, faint ones too, as a part of its light in the open, and its distance in front
// of the camera (w; 0 where there is none): the raster pass lights each surface seen through
// there by it, if it is as far (see `traced_light` in uber.wgsl). As `cs_trace` gives a solid
// surface's, but with the light from around as in the open (no rays look for what hides it, as
// a surface seen through is in the open more than not): no noise, so not denoised.
fn see_through_light(dir: vec3<f32>, t_max: f32) -> vec4<f32> {
    see_through_alpha = 0.125;
    let h = shoot(vec3<f32>(0.0), dir, t_max, RAY_FLAG_NONE, MASK_SEE_THROUGH, 0.0);
    see_through_alpha = 0.5;
    if (!h.found) {
        return vec4<f32>(0.0);
    }
    let s = surface(h.record, h.prim, h.bary, dir, h.t * trace.pixel_angle, false);
    let here = shares(s, -dir, h.record);
    return vec4<f32>(min(here.direct + here.around, vec3<f32>(MOST_RATIO)), -s.position.z);
}

// ---------------------------------------------------------------------------------------------
// The sky.
// ---------------------------------------------------------------------------------------------

@compute @workgroup_size(8, 8)
fn cs_sky(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(sky_out);
    if (id.x >= size.x || id.y >= size.y) {
        return;
    }
    let dir = from_octahedron((vec2<f32>(id.xy) + 0.5) / vec2<f32>(size));
    let h = shoot(vec3<f32>(0.0), dir, 1e30, RAY_FLAG_NONE, MASK_SKY, 0.0);
    var color = vec3<f32>(0.0);
    if (h.found) {
        let s = surface(h.record, h.prim, h.bary, dir, h.t * 0.05, true);
        color = to_linear(s.color.rgb);
    }
    textureStore(sky_out, id.xy, vec4<f32>(color, 1.0));
}

// ---------------------------------------------------------------------------------------------
// Each pixel's light.
// ---------------------------------------------------------------------------------------------

@compute @workgroup_size(8, 8)
fn cs_trace(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= trace.width || id.y >= trace.height) {
        return;
    }
    seed = pcg(id.x + pcg(id.y + pcg(trace.frame)));
    // The ray through the pixel's centre, as the raster pass sees it: through the viewport and
    // the projection back from Vulkan's framebuffer (y down) to the game's eye space, less this
    // picture's shift.
    let ndc = (vec2<f32>(id.xy) + 0.5 - vec2<f32>(trace.view_x, trace.view_y)) / vec2<f32>(trace.view_w, trace.view_h) * 2.0 - 1.0
        - vec2<f32>(trace.jitter_x, trace.jitter_y);
    let dir = normalize(vec3<f32>((ndc.x + trace.p1) / trace.p0, (-ndc.y + trace.p3) / trace.p2, -1.0));
    let debug = trace.flags & 15u;
    // (What to leave out, to time it: the layer seen through, the glows, what is seen through
    // in shadow rays. See `trace::Options::debug`.)
    let skip = trace.flags >> 8u;
    shadow_mask = select(MASK_SCENE, MASK_SOLIDS, (skip & 4u) != 0u);

    let hit = shoot(vec3<f32>(0.0), dir, 1e30, select(RAY_FLAG_CULL_BACK_FACING, RAY_FLAG_NONE, debug == 2u), MASK_SOLID | MASK_CUT, 0.0);
    let guides = (trace.flags & 32u) != 0u;
    // (In front of the sky too.)
    var layer = vec4<f32>(0.0);
    if ((skip & 1u) == 0u && (trace.flags & 64u) != 0u) {
        layer = see_through_light(dir, select(1e30, hit.t, hit.found));
    }
    textureStore(out_see_through, id.xy, layer);
    if (!hit.found) {
        textureStore(out_diffuse, id.xy, vec4<f32>(0.0));
        textureStore(out_specular, id.xy, vec4<f32>(0.0));
        textureStore(out_guide, id.xy, vec4<f32>(0.0));
        textureStore(out_motion, id.xy, vec4<f32>(0.0));
        if (guides) {
            // (The sky, drawn as it is: all of its colour is its light.)
            textureStore(out_albedo, id.xy, vec4<f32>(1.0));
            textureStore(out_specular_albedo, id.xy, vec4<f32>(0.0));
            textureStore(out_normal_roughness, id.xy, vec4<f32>(0.0, 0.0, 1.0, 1.0));
        }
        return;
    }
    let width = hit.t * trace.pixel_angle;
    let s = surface(hit.record, hit.prim, hit.bary, dir, width, debug == 6u || guides);
    textureStore(out_guide, id.xy, vec4<f32>(s.normal, -s.position.z));
    if (guides) {
        let reflects = select(vec3<f32>(0.0), fresnel(dot(s.normal, -dir)) * s.shine, s.shiny);
        textureStore(out_albedo, id.xy, vec4<f32>(to_linear(s.color.rgb), 1.0));
        textureStore(out_specular_albedo, id.xy, vec4<f32>(reflects, 1.0));
        textureStore(out_normal_roughness, id.xy, vec4<f32>(s.normal, select(1.0, sqrt(ROUGHNESS2), s.shiny)));
    }
    // (Before anything else is shaded, which changes `rec`.)
    let given = s.clockwise != turned();
    // Where the surface was: through the viewport from the picture before's clip space, plus
    // that picture's shift (its pixel there saw it shifted so), from this pixel.
    var motion = vec4<f32>(0.0);
    if (s.known && s.before.z > 0.0) {
        let view = vec2<f32>(trace.view_w, trace.view_h);
        let was = vec2<f32>(trace.view_x, trace.view_y) + (s.before.xy / s.before.z * 0.5 + 0.5) * view
            + vec2<f32>(trace.jitter_before_x, trace.jitter_before_y) * 0.5 * view;
        motion = vec4<f32>(was - (vec2<f32>(id.xy) + 0.5), s.before.z, 1.0);
    }
    textureStore(out_motion, id.xy, motion);
    let view = -dir;

    // How much light reaches the surface, as a part of its light in the open (see `Shares`):
    // the part of the game's lights that reaches it, and the light from around, which the
    // game's ambient light stands for. The picture is the surface's colour as the console lights
    // it times that part (see `traced_light` in uber.wgsl): in the open its look is the game's,
    // and shadows, what stands close and the surfaces around change it. (Lit as the light
    // traced, the game's objects came out darker or brighter than the game draws them: its
    // lights and ambient colours are made for the console's way of lighting.)
    let here = shares(s, view, hit.record);
    let ambient = here.ambient;
    shadow_mask = select(MASK_SOLIDS, MASK_SOLID, (skip & 16u) != 0u);
    shadow_reach = select(select(1e30, OPEN_DISTANCE, (skip & 64u) != 0u), 0.0, (skip & 128u) != 0u);
    // (Highlights of the game's lights are the console's own, from its specular channels: only
    // reflections are traced.)
    var specular = vec3<f32>(0.0);
    let origin = s.lifted + s.face * ray_offset(s.position);

    // The light from around: a path bouncing off diffuse surfaces. Where it leaves into the open,
    // the light is the game's ambient light (all of it: the light from around, in a closed room
    // too); a surface it meets gives that light as much as it is lit itself (as a part of its
    // own light in the open: a wall in shadow gives less) and a little of its colour, and what
    // stands close takes some of it. (Taken as light, what a surface meets came out much darker
    // than the game draws it in closed rooms and narrow places, the walls giving less than the
    // game's ambient light, which counts them already.)
    var diffuse = here.direct;
    var weight = here.around;
    var from_here = origin;
    var near = s.near;
    var n = s.normal;
    var face = s.face;
    var spread = width;
    // The light of the game's glows near it (see `glow_along`) and of the surfaces that glow (see
    // below): a light of its own, on top of the game's, which its colour multiplies.
    var glow = vec3<f32>(0.0);
    // (The ends the path could have taken where it went on by chance, and how much more what it
    // finds past them counts for, those chances: see below.)
    var settled = vec3<f32>(0.0);
    var keep = 1.0;
    // (Past the first surface's own shadow rays, what is cut out does not shade the light.)
    shadow_flags = RAY_FLAG_CULL_NO_OPAQUE;
    // (And how the last surface met is lit, as a part of the open light.)
    var lit_there = vec3<f32>(1.0);
    for (var bounce = 0u; bounce < trace.bounces; bounce++) {
        // Past its first surface, a path goes on only by chance (`ROULETTE`) where that surface is
        // lit much as in the open, or the light from around counts for little, and ends as in the
        // open otherwise. What one that goes on finds past that end is counted the more for it:
        // an end as in the open is near what the path finds there (unlike one that gives nothing,
        // the others carrying all of it), so there is little noise and little for `MOST_RATIO` to
        // cut. In a closed room, where it matters, a path always goes on. (The second bounce took
        // a sixth of the frame.)
        // (Past each surface after the first, as the light it carries grows less: a path of four
        // bounces went on through all of them.) `settled` and `keep` add up the ends taken and
        // the chances: an end here gives `settled + keep * (diffuse + weight)`.
        if (bounce >= 1u && (skip & 256u) == 0u) {
            let p = clamp(luminance(weight * abs(vec3<f32>(1.0) - lit_there)) * ROULETTE, ROULETTE_LEAST, 1.0);
            if (p < 1.0) {
                if (rand() >= p) {
                    break;
                }
                settled += keep * (diffuse + weight) * (1.0 - 1.0 / p);
                keep /= p;
            }
        }
        var d = cosine_dir(n);
        if (dot(d, face) <= 0.0) {
            d = d - 2.0 * dot(d, face) * face;
        }
        // (Through what is seen through: grass cards and smoke hide no light from around.)
        let h = shoot_off(from_here, d, OPEN_DISTANCE, select(RAY_FLAG_NONE, RAY_FLAG_CULL_NO_OPAQUE, bounce > 0u), select(MASK_SOLIDS, MASK_SOLID, (skip & 32u) != 0u), spread, near);
        if (bounce == 0u && (skip & 2u) == 0u && (trace.flags & 128u) != 0u) {
            glow = glow_along(from_here, d, select(OPEN_DISTANCE, h.t, h.found), spread);
        }
        if (!h.found) {
            break;
        }
        weight *= mix(NEAR_KEEP, 1.0, smoothstep(0.0, NEAR_DISTANCE, h.t));
        // A diffuse bounce spreads the cone wide: the textures there are seen blurred.
        spread = spread + h.t * 0.5;
        // (Its colour, which tints the light a little, only for the first surface met: past it, the
        // game's texture stages for each took a fifth of the frame.)
        let t = surface(h.record, h.prim, h.bary, d, spread, bounce == 0u);
        let c = to_linear(t.color.rgb);
        if (bounce == 0u) {
            weight *= tint(c);
        }
        let there = shares(t, -d, h.record);
        // A surface the game does not light that is brighter than all the light that reaches it
        // (lava, a lit window) glows: what it shows past that light is its own, and lights what
        // is near it as the game's glows do. (Its colour is the light it gives: no surface gives
        // back more than it is given. But a level's light is baked into its colours, and the
        // game's lights do not show all of it: only what is past `GLOW_FROM` counts.)
        if (bounce == 0u && !t.lit) {
            glow += at_most(max(c - max(there.open, vec3<f32>(GLOW_FROM)), vec3<f32>(0.0)), MOST_LIGHT);
        }
        diffuse += weight * there.direct;
        weight *= there.around;
        lit_there = there.direct + there.around;
        from_here = t.lifted + t.face * ray_offset(t.position);
        near = t.near;
        n = t.normal;
        face = t.face;
    }
    // (Past the path's last surface, the light from around is as in the open.)
    diffuse += weight;
    diffuse = settled + keep * diffuse;
    shadow_flags = RAY_FLAG_NONE;
    diffuse = min(max(diffuse, vec3<f32>(0.0)), vec3<f32>(MOST_RATIO));
    // (Light that is added, as reflections are: a surface the game draws dark is lit by it too.)
    if (any(glow > vec3<f32>(0.0))) {
        let lit = surface(hit.record, hit.prim, hit.bary, dir, width, true);
        glow *= to_linear(lit.color.rgb);
    }

    // A shiny surface also reflects what is around it.
    if (s.shiny) {
        let r = reflect(dir, s.normal);
        let d = cone_dir(r, GLOSS_ANGLE);
        if (dot(d, s.face) > 0.0) {
            let h = shoot_off(origin, d, 1e30, RAY_FLAG_NONE, MASK_SCENE, width, s.near);
            specular += fresnel(dot(s.normal, view)) * s.shine * at_most(light_along(h, d, width + h.t * trace.pixel_angle, ambient), MOST_LIGHT);
        }
    }

    switch debug {
        case 1u: {
            diffuse = s.normal * 0.5 + 0.5;
            specular = vec3<f32>(0.0);
        }
        case 2u: {
            // Whether the ray tracer takes the triangles that look clockwise, as `cs_scene` gave
            // them, for front faces: green where it does, red where not.
            diffuse = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), hit.front == given);
            specular = vec3<f32>(0.0);
        }
        case 3u: {
            let k = pcg(hit.record);
            diffuse = vec3<f32>(f32(k & 255u), f32((k >> 8u) & 255u), f32((k >> 16u) & 255u)) / 255.0;
            specular = vec3<f32>(0.0);
        }
        case 4u: {
            // The part of the game's lights that reaches it.
            diffuse = here.direct;
        }
        case 5u: {
            // The part of the light from around.
            diffuse = diffuse - here.direct;
            specular = vec3<f32>(0.0);
        }
        case 6u: {
            diffuse = to_linear(s.color.rgb);
            specular = vec3<f32>(0.0);
        }
        case 7u: {
            // No reflections.
            specular = vec3<f32>(0.0);
        }
        case 8u: {
            // The reflections alone, red where a surface counts as shiny.
            diffuse = select(vec3<f32>(0.0), vec3<f32>(0.25, 0.0, 0.0), s.shiny);
        }
        case 9u: {
            // The light of the game's glows alone.
            diffuse = vec3<f32>(0.0);
            specular = glow;
        }
        default: {
            specular += glow;
        }
    }
    textureStore(out_diffuse, id.xy, vec4<f32>(diffuse, 1.0));
    textureStore(out_specular, id.xy, vec4<f32>(specular, 1.0));
}
