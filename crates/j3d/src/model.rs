//! The sections of a J3D model file (`J3D2bdl4`, `J3D2bmd3`). Offsets inside a section count
//! from the section's start; everything is big-endian.

use crate::math::{self, Mtx};
use sb4_assets::be;
use std::ops::Range;

/// A joint's rest pose.
#[derive(Clone, Debug, PartialEq)]
pub struct Joint {
    pub name: String,
    pub scale: [f32; 3],
    /// Radians, applied about X, then Y, then Z.
    pub rotation: [f32; 3],
    pub translation: [f32; 3],
}

/// What a shape's matrix slot holds: one joint's matrix, or a weighted blend of several.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawMatrix {
    Joint(u16),
    Envelope(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    Normal,
    /// Turned to face the viewer.
    Billboard,
    /// Turned about its own Y axis to face the viewer.
    BillboardY,
    /// Skinned: each vertex names one of up to ten matrix slots.
    Multi,
}

/// One batch of a shape: the matrices it loads, then its display list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    /// The draw matrix (a [`DrawMatrix`] index) for each slot, or `None` for a slot that keeps
    /// what the previous packet of the shape loaded.
    pub slots: Vec<Option<u16>>,
    /// The display list, as a range of the file's bytes.
    pub list: Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub kind: ShapeKind,
    /// The vertex attributes in order: (GX attribute, 0 none / 1 direct / 2 8-bit index /
    /// 3 16-bit index). Attribute 0 is the matrix index, 9 position, 10 normal, 11 and 12 the
    /// colours, 13 to 20 the texture coordinates.
    pub attributes: Vec<(u32, u32)>,
    pub packets: Vec<Packet>,
    /// The middle of its bounding box, in the space of its first matrix.
    pub center: [f32; 3],
    /// The bounding box's least and greatest corners, in the same space.
    pub bounds: [[f32; 3]; 2],
}

/// How a texture coordinate set is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TexGen {
    /// 0 a 3x4 matrix, 1 a 2x4 matrix (others are bump-mapping kinds).
    pub kind: u8,
    /// 0 position, 1 normal, 4 to 11 texture coordinates 0 to 7.
    pub source: u8,
    /// GX matrix id: 30 + 3k for texture matrix k, 60 for none.
    pub matrix: u8,
}

/// A material's texture matrix: a scale, rotation and translation of the coordinates, and
/// for the mapping modes an effect matrix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TexMatrix {
    /// 0 a 3x4 matrix, 1 a 2x4 matrix.
    pub projection: u8,
    /// How the coordinates are mapped: 0 plain, 6 and 7 environment maps, 8 and 9 projections.
    pub mode: u8,
    /// The Maya convention for the scale, rotation and translation.
    pub maya: bool,
    pub center: [f32; 3],
    pub scale: [f32; 2],
    /// Radians.
    pub rotation: f32,
    pub translation: [f32; 2],
    /// Row-major 4x4.
    pub effect: [[f32; 4]; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub name: String,
    /// See-through: drawn after the opaque shapes, in material order within its model (see
    /// [`crate::feed::Picture`]).
    pub translucent: bool,
    /// The precompiled GX state (`MDL3`), as a range of the file's bytes, when the file has it.
    pub display_list: Option<Range<usize>>,
    /// The texture (an index into [`Model::textures`]) of each texture map.
    pub textures: [Option<u16>; 8],
    pub texgens: Vec<TexGen>,
    pub tex_matrices: [Option<TexMatrix>; 10],
}

/// A texture's header (a BTI header inside `TEX1`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texture {
    pub name: String,
    pub format: u8,
    pub width: u16,
    pub height: u16,
    pub wrap_s: u8,
    pub wrap_t: u8,
    /// Palette format, entry count and the palette's place in the file.
    pub palette: Option<(u8, u16, usize)>,
    pub min_filter: u8,
    pub mag_filter: u8,
    /// Eighths.
    pub min_lod: i8,
    pub max_lod: i8,
    pub levels: u8,
    /// Hundredths.
    pub lod_bias: i16,
    /// Where the texels start in the file.
    pub data: usize,
}

/// A vertex array's place in the file and its format (as the GX vertex attribute table
/// describes it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexArray {
    pub offset: usize,
    /// GX component count: XY / XYZ for positions, XYZ / NBT for normals, RGB / RGBA for
    /// colours, S / ST for texture coordinates.
    pub components: u32,
    /// GX component type: u8, s8, u16, s16, f32 (or the colour formats for colours).
    pub kind: u32,
    /// Fraction bits of fixed-point values.
    pub frac: u8,
}

impl VertexArray {
    /// Bytes per entry, for GX array `slot` (0 position, 1 normal, 2 NBT, 3 and 4 colours,
    /// 5 to 12 texture coordinates).
    pub fn stride(&self, slot: usize) -> u32 {
        let size = match self.kind {
            0 | 1 => 1,
            2 | 3 => 2,
            _ => 4,
        };
        match slot {
            0 => size * if self.components == 0 { 2 } else { 3 },
            1 | 2 => size * if self.components == 0 { 3 } else { 9 },
            3 | 4 => match self.kind {
                0 | 3 => 2,
                1 | 4 => 3,
                _ => 4,
            },
            _ => size * if self.components == 0 { 1 } else { 2 },
        }
    }
}

/// A parsed J3D model. The file's bytes are kept: display lists, vertex arrays and textures are
/// used where they are.
#[derive(Clone, Debug)]
pub struct Model {
    pub bytes: Vec<u8>,
    pub joints: Vec<Joint>,
    /// Each joint's parent, from the scene graph.
    pub parents: Vec<Option<u16>>,
    pub draw_matrices: Vec<DrawMatrix>,
    /// (joint, weight) for each envelope.
    pub envelopes: Vec<Vec<(u16, f32)>>,
    /// Per joint, for envelopes: the inverse of its rest pose in model space.
    pub inverse_binds: Vec<Mtx>,
    pub shapes: Vec<Shape>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    /// Position, normal, NBT, two colours, eight texture coordinate sets: the GX attribute
    /// arrays 0 to 12.
    pub arrays: [Option<VertexArray>; 13],
    /// (shape, material) in the scene graph's order.
    pub draws: Vec<(u16, u16)>,
}

struct Sections<'a> {
    d: &'a [u8],
    at: Vec<([u8; 4], usize, usize)>,
}

impl<'a> Sections<'a> {
    fn find(&self, tag: &[u8; 4]) -> Option<(usize, &'a [u8])> {
        let (_, start, len) = *self.at.iter().find(|(t, _, _)| t == tag)?;
        Some((start, self.d.get(start..start + len)?))
    }
}

fn sections(d: &[u8]) -> Option<Sections<'_>> {
    let magic = d.get(0..8)?;
    if magic != b"J3D2bdl4" && magic != b"J3D2bmd3" {
        return None;
    }
    let count = be::u32(d, 0x0C)? as usize;
    let mut at = Vec::new();
    let mut o = 0x20;
    for _ in 0..count.min(32) {
        let tag: [u8; 4] = d.get(o..o + 4)?.try_into().ok()?;
        let size = be::u32(d, o + 4)? as usize;
        if size < 8 || o + size > d.len() {
            return None;
        }
        at.push((tag, o, size));
        o += size;
    }
    Some(Sections { d, at })
}

/// The names in a J3D name table: u16 count, u16 pad, then {hash, offset} pairs.
fn names(s: &[u8], table: usize) -> Option<Vec<String>> {
    let count = be::u16(s, table)? as usize;
    (0..count)
        .map(|i| {
            let o = be::u16(s, table + 4 + i * 4 + 2)? as usize;
            be::cstr(s, table + o, 256)
        })
        .collect()
}

fn f32x3(s: &[u8], o: usize) -> Option<[f32; 3]> {
    Some([be::f32(s, o)?, be::f32(s, o + 4)?, be::f32(s, o + 8)?])
}

fn mtx34(s: &[u8], o: usize) -> Option<Mtx> {
    let mut m = [[0.0; 4]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = be::f32(s, o + (i * 4 + j) * 4)?;
        }
    }
    Some(m)
}

const ANGLE: f32 = std::f32::consts::PI / 32768.0;

impl Model {
    /// Reads a model file. `None` when it is not one or is damaged.
    pub fn parse(bytes: Vec<u8>) -> Option<Model> {
        let secs = sections(&bytes)?;
        let (_, inf) = secs.find(b"INF1")?;
        let (vtx_at, vtx) = secs.find(b"VTX1")?;
        let (_, evp) = secs.find(b"EVP1")?;
        let (_, drw) = secs.find(b"DRW1")?;
        let (_, jnt) = secs.find(b"JNT1")?;
        let (shp_at, shp) = secs.find(b"SHP1")?;
        let (_, mat) = secs.find(b"MAT3")?;
        let mdl = secs.find(b"MDL3");
        let (tex_at, tex) = secs.find(b"TEX1")?;

        // Joints.
        let joint_count = be::u16(jnt, 8)? as usize;
        let (data, remap) = (be::u32(jnt, 0x0C)? as usize, be::u32(jnt, 0x10)? as usize);
        let joint_names = names(jnt, be::u32(jnt, 0x14)? as usize).unwrap_or_default();
        let mut joints = Vec::with_capacity(joint_count);
        for i in 0..joint_count {
            let o = data + be::u16(jnt, remap + i * 2).unwrap_or(i as u16) as usize * 0x40;
            let rot = |k: usize| be::u16(jnt, o + 0x10 + k * 2).map(|r| r as i16 as f32 * ANGLE);
            joints.push(Joint {
                name: joint_names.get(i).cloned().unwrap_or_default(),
                scale: f32x3(jnt, o + 4)?,
                rotation: [rot(0)?, rot(1)?, rot(2)?],
                translation: f32x3(jnt, o + 0x18)?,
            });
        }

        // Envelopes and draw matrices.
        let envelope_count = be::u16(evp, 8)? as usize;
        let mut envelopes = Vec::with_capacity(envelope_count);
        let mut inverse_binds = vec![math::IDENTITY; joint_count];
        if envelope_count > 0 {
            let (counts, indices, weights, binds) = (
                be::u32(evp, 0x0C)? as usize,
                be::u32(evp, 0x10)? as usize,
                be::u32(evp, 0x14)? as usize,
                be::u32(evp, 0x18)? as usize,
            );
            let mut k = 0;
            for e in 0..envelope_count {
                let n = be::u8(evp, counts + e)? as usize;
                let mut bones = Vec::with_capacity(n);
                for _ in 0..n {
                    bones.push((be::u16(evp, indices + k * 2)?, be::f32(evp, weights + k * 4)?));
                    k += 1;
                }
                envelopes.push(bones);
            }
            for (j, bind) in inverse_binds.iter_mut().enumerate() {
                if let Some(m) = mtx34(evp, binds + j * 0x30) {
                    *bind = m;
                }
            }
        }
        let draw_count = be::u16(drw, 8)? as usize;
        let (kinds, values) = (be::u32(drw, 0x0C)? as usize, be::u32(drw, 0x10)? as usize);
        let draw_matrices = (0..draw_count)
            .map(|i| {
                let v = be::u16(drw, values + i * 2)?;
                Some(if be::u8(drw, kinds + i)? == 0 { DrawMatrix::Joint(v) } else { DrawMatrix::Envelope(v) })
            })
            .collect::<Option<Vec<_>>>()?;

        // Vertex arrays and their formats.
        let formats = be::u32(vtx, 8)? as usize;
        let mut arrays = [None; 13];
        let offsets: Vec<usize> = (0..13).map(|i| be::u32(vtx, 0x0C + i * 4).unwrap_or(0) as usize).collect();
        let mut f = formats;
        while let Some(attr) = be::u32(vtx, f) {
            if attr == 0xFF {
                break;
            }
            let slot = match attr {
                9 => 0,
                10 => 1,
                25 => 2,
                11 => 3,
                12 => 4,
                13..=20 => attr as usize - 13 + 5,
                _ => {
                    f += 16;
                    continue;
                }
            };
            if offsets[slot] != 0 {
                arrays[slot] = Some(VertexArray {
                    offset: vtx_at + offsets[slot],
                    components: be::u32(vtx, f + 4)?,
                    kind: be::u32(vtx, f + 8)?,
                    frac: be::u8(vtx, f + 12)?,
                });
            }
            f += 16;
        }

        // Shapes.
        let shape_count = be::u16(shp, 8)? as usize;
        let field = |o: usize| be::u32(shp, o).map(|v| v as usize);
        let (init, remap, descs, table, lists, groups, packets) =
            (field(0x0C)?, field(0x10)?, field(0x18)?, field(0x1C)?, field(0x20)?, field(0x24)?, field(0x28)?);
        let mut shapes = Vec::with_capacity(shape_count);
        for i in 0..shape_count {
            // Shape `i`'s data, through the section's index table as joints' and materials' are.
            let o = init + be::u16(shp, remap + i * 2).map_or(i, usize::from) * 0x28;
            let kind = match be::u8(shp, o)? {
                1 => ShapeKind::Billboard,
                2 => ShapeKind::BillboardY,
                3 => ShapeKind::Multi,
                _ => ShapeKind::Normal,
            };
            let packet_count = be::u16(shp, o + 2)? as usize;
            let mut attributes = Vec::new();
            let mut a = descs + be::u16(shp, o + 4)? as usize;
            loop {
                let attr = be::u32(shp, a)?;
                if attr == 0xFF {
                    break;
                }
                attributes.push((attr, be::u32(shp, a + 4)?));
                a += 8;
                if attributes.len() > 26 {
                    return None;
                }
            }
            let (first_group, first_packet) = (be::u16(shp, o + 6)? as usize, be::u16(shp, o + 8)? as usize);
            let mut shape_packets = Vec::with_capacity(packet_count);
            for p in 0..packet_count {
                let g = groups + (first_group + p) * 8;
                let (count, first) = (be::u16(shp, g + 2)? as usize, be::u32(shp, g + 4)? as usize);
                let slots = (0..count.min(10))
                    .map(|k| be::u16(shp, table + (first + k) * 2).map(|v| (v != 0xFFFF).then_some(v)))
                    .collect::<Option<Vec<_>>>()?;
                let d = packets + (first_packet + p) * 8;
                let (size, offset) = (be::u32(shp, d)? as usize, be::u32(shp, d + 4)? as usize);
                let start = shp_at + lists + offset;
                if start + size > shp_at + shp.len() {
                    return None;
                }
                shape_packets.push(Packet { slots, list: start..start + size });
            }
            let (min, max) = (f32x3(shp, o + 0x10)?, f32x3(shp, o + 0x1C)?);
            shapes.push(Shape {
                kind,
                attributes,
                packets: shape_packets,
                center: [0, 1, 2].map(|k| (min[k] + max[k]) / 2.0),
                bounds: [min, max],
            });
        }

        // Textures.
        let texture_count = be::u16(tex, 8)? as usize;
        let headers = be::u32(tex, 0x0C)? as usize;
        let texture_names = names(tex, be::u32(tex, 0x10)? as usize).unwrap_or_default();
        let mut textures = Vec::with_capacity(texture_count);
        for i in 0..texture_count {
            let h = headers + i * 0x20;
            let palette = (be::u8(tex, h + 8)? != 0)
                .then(|| Some((be::u8(tex, h + 9)?, be::u16(tex, h + 0x0A)?, tex_at + h + be::u32(tex, h + 0x0C)? as usize)))
                .flatten();
            textures.push(Texture {
                name: texture_names.get(i).cloned().unwrap_or_default(),
                format: be::u8(tex, h)?,
                width: be::u16(tex, h + 2)?,
                height: be::u16(tex, h + 4)?,
                wrap_s: be::u8(tex, h + 6)?,
                wrap_t: be::u8(tex, h + 7)?,
                palette,
                min_filter: be::u8(tex, h + 0x14)?,
                mag_filter: be::u8(tex, h + 0x15)?,
                min_lod: be::u8(tex, h + 0x16)? as i8,
                max_lod: be::u8(tex, h + 0x17)? as i8,
                levels: be::u8(tex, h + 0x18)?.max(1),
                lod_bias: be::u16(tex, h + 0x1A)? as i16,
                data: tex_at + h + be::u32(tex, h + 0x1C)? as usize,
            });
        }

        // Materials.
        let material_count = be::u16(mat, 8)? as usize;
        let table = |k: usize| be::u32(mat, 0x0C + k * 4).map(|v| v as usize);
        let (inits, remap, name_table) = (table(0)?, table(1)?, table(2)?);
        let (texgen_infos, tex_mtx, tex_no) = (table(11)?, table(13)?, table(15)?);
        let material_names = names(mat, name_table).unwrap_or_default();
        let mdl_lists = mdl.and_then(|(mdl_at, m)| {
            let base = be::u32(m, 0x0C)? as usize;
            let modes = be::u32(m, 0x18)? as usize;
            Some((mdl_at, m, base, modes))
        });
        let mut materials = Vec::with_capacity(material_count);
        for i in 0..material_count {
            let e = inits + be::u16(mat, remap + i * 2)? as usize * 0x14C;
            let idx = |o: usize| be::u16(mat, e + o).filter(|&v| v != 0xFFFF).map(|v| v as usize);
            let mut textures_used = [None; 8];
            for (k, slot) in textures_used.iter_mut().enumerate() {
                if let Some(t) = idx(0x84 + k * 2) {
                    *slot = be::u16(mat, tex_no + t * 2).filter(|&n| (n as usize) < texture_count);
                }
            }
            let texgen_count = be::u8(mat, table(10)? + be::u8(mat, e + 3)? as usize).unwrap_or(0) as usize;
            let mut texgens = Vec::new();
            for k in 0..texgen_count.min(8) {
                let Some(t) = idx(0x28 + k * 2) else { break };
                let o = texgen_infos + t * 4;
                texgens.push(TexGen { kind: be::u8(mat, o)?, source: be::u8(mat, o + 1)?, matrix: be::u8(mat, o + 2)? });
            }
            let mut tex_matrices = [None; 10];
            for (k, slot) in tex_matrices.iter_mut().enumerate() {
                let Some(t) = idx(0x48 + k * 2) else { continue };
                let o = tex_mtx + t * 0x64;
                let info = be::u8(mat, o + 1)?;
                let mut effect = [[0.0; 4]; 4];
                for (r, row) in effect.iter_mut().enumerate() {
                    for (c, v) in row.iter_mut().enumerate() {
                        *v = be::f32(mat, o + 0x24 + (r * 4 + c) * 4)?;
                    }
                }
                *slot = Some(TexMatrix {
                    projection: be::u8(mat, o)?,
                    mode: info & 0x3F,
                    maya: info & 0x80 != 0,
                    center: f32x3(mat, o + 4)?,
                    scale: [be::f32(mat, o + 0x10)?, be::f32(mat, o + 0x14)?],
                    rotation: be::u16(mat, o + 0x18)? as i16 as f32 * ANGLE,
                    translation: [be::f32(mat, o + 0x1C)?, be::f32(mat, o + 0x20)?],
                    effect,
                });
            }
            let display_list = mdl_lists.and_then(|(mdl_at, m, base, _)| {
                let entry = base + i * 8;
                let offset = be::u32(m, entry)? as i32 as isize;
                let size = be::u32(m, entry + 4)? as usize;
                let start = usize::try_from((entry as isize).checked_add(offset)?).ok()?;
                let end = start.checked_add(size)?;
                (end <= m.len()).then(|| mdl_at + start..mdl_at + end)
            });
            materials.push(Material {
                name: material_names.get(i).cloned().unwrap_or_default(),
                translucent: be::u8(mat, e)? == 4,
                display_list,
                textures: textures_used,
                texgens,
                tex_matrices,
            });
        }

        // The scene graph: joint parents, and which material each shape is drawn with.
        let hierarchy = be::u32(inf, 0x14)? as usize;
        let mut parents = vec![None; joint_count];
        let mut draws = Vec::new();
        let mut stack: Vec<(u16, u16)> = Vec::new();
        let mut last: Option<(u16, u16)> = None;
        let mut last_material: Option<u16> = None;
        let mut o = hierarchy;
        loop {
            let kind = be::u16(inf, o)?;
            let value = be::u16(inf, o + 2)?;
            o += 4;
            match kind {
                0x00 => break,
                0x01 => stack.extend(last),
                0x02 => {
                    stack.pop();
                }
                0x10 => {
                    if let Some(p) = parents.get_mut(value as usize) {
                        *p = stack.iter().rev().find(|n| n.0 == 0x10).map(|n| n.1);
                    }
                    last = Some((kind, value));
                }
                0x11 => {
                    last = Some((kind, value));
                    last_material = Some(value);
                }
                0x12 => {
                    let material = stack.iter().rev().find(|n| n.0 == 0x11).map(|n| n.1).or(last_material);
                    if let Some(material) = material.filter(|&m| (m as usize) < materials.len()) {
                        if (value as usize) < shapes.len() {
                            draws.push((value, material));
                        }
                    }
                    last = Some((kind, value));
                }
                _ => last = Some((kind, value)),
            }
            if o >= inf.len() {
                break;
            }
        }

        Some(Model {
            bytes,
            joints,
            parents,
            draw_matrices,
            envelopes,
            inverse_binds,
            shapes,
            materials,
            textures,
            arrays,
            draws,
        })
    }

    /// Each joint's matrix in model space, from its local matrices (the rest pose, or an
    /// animated one).
    pub fn world_matrices(&self, local: &[Mtx]) -> Vec<Mtx> {
        let mut world: Vec<Option<Mtx>> = vec![None; self.joints.len()];
        fn resolve(i: usize, model: &Model, local: &[Mtx], world: &mut Vec<Option<Mtx>>, depth: usize) -> Mtx {
            if let Some(m) = world[i] {
                return m;
            }
            let own = local.get(i).copied().unwrap_or(math::IDENTITY);
            let m = match model.parents[i] {
                Some(p) if (p as usize) < world.len() && p as usize != i && depth < 256 => {
                    math::mul(&resolve(p as usize, model, local, world, depth + 1), &own)
                }
                _ => own,
            };
            world[i] = Some(m);
            m
        }
        (0..self.joints.len()).map(|i| resolve(i, self, local, &mut world, 0)).collect()
    }

    /// The joints' local matrices at rest.
    pub fn rest_pose(&self) -> Vec<Mtx> {
        self.joints.iter().map(|j| math::from_srt(j.scale, j.rotation, j.translation)).collect()
    }

    /// Each draw matrix in model space, from the joints' model-space matrices.
    pub fn draw_matrix_values(&self, world: &[Mtx]) -> Vec<Mtx> {
        self.draw_matrices
            .iter()
            .map(|d| match *d {
                DrawMatrix::Joint(j) => world.get(j as usize).copied().unwrap_or(math::IDENTITY),
                DrawMatrix::Envelope(e) => {
                    let mut sum = [[0.0; 4]; 3];
                    for &(j, w) in self.envelopes.get(e as usize).map(Vec::as_slice).unwrap_or(&[]) {
                        let (Some(m), Some(inv)) = (world.get(j as usize), self.inverse_binds.get(j as usize)) else {
                            continue;
                        };
                        sum = math::add(&sum, &math::scaled(&math::mul(m, inv), w));
                    }
                    sum
                }
            })
            .collect()
    }

    /// A material by name.
    pub fn material(&self, name: &str) -> Option<usize> {
        self.materials.iter().position(|m| m.name == name)
    }

    /// Bytes of a texture's texels, all of its levels.
    pub fn texture_size(&self, t: &Texture) -> usize {
        let (bw, bh, bytes) = match t.format {
            0 | 8 => (8, 8, 32),
            1 | 2 | 9 => (8, 4, 32),
            3 | 4 | 5 | 10 => (4, 4, 32),
            6 => (4, 4, 64),
            14 => (8, 8, 32),
            _ => (4, 4, 32),
        };
        (0..t.levels as u32)
            .map(|l| {
                let (w, h) = ((t.width as u32 >> l).max(1), (t.height as u32 >> l).max(1));
                (w.div_ceil(bw) * h.div_ceil(bh)) as usize * bytes
            })
            .sum()
    }
}
