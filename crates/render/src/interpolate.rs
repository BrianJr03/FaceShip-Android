//! Frames between game frames: the later frame's draws, placed part of the way from where the
//! frame before had them.
//!
//! The game runs at 60 frames a second and the screen may show more. Each draw of the later
//! frame is matched to the same draw in the frame before: the same command of the same display
//! list (models draw from the same lists every frame), or for draws the game writes directly,
//! the same kind of draw in the same order. A matched draw's transforms are blended between
//! the two frames: its position and normal matrices, its lights' positions and directions,
//! and the projection. Everything else (vertices, colours, textures) is the later frame's.
//! Texture matrices are not blended, since scrolling textures wrap around and would run
//! backwards for a moment.
//!
//! A draw that moved too far or turned too much to have moved continuously (an object put
//! somewhere else) is shown where the later frame has it, and when most draws did, the camera
//! cut to another view and nothing is blended.

use std::collections::HashMap;

use sb4_gx::frame::{Blocks, Command, Draw, Frame, Topology};

/// Words in each blended block (see `sb4_gx`'s transform memory layout).
const MATRIX_WORDS: usize = 0x100;
const NORMAL_WORDS: usize = 0x60;
const LIGHT_WORDS: usize = 0x80;
const XF_REG_WORDS: usize = 0x58;

/// Transform registers, as words of the register block.
const MATRIX_INDEX_A: usize = 0x18;
const MATRIX_INDEX_B: usize = 0x19;
const PROJECTION: std::ops::Range<usize> = 0x20..0x26;
const PROJECTION_TYPE: usize = 0x26;
const TEXGEN_COUNT: usize = 0x3F;

/// In each light's 16 words, the position and direction.
const LIGHT_PLACEMENT: std::ops::Range<usize> = 10..16;

/// A draw that moved further than this between frames (in view units) did not move there.
fn too_far(a: [f32; 3], b: [f32; 3]) -> bool {
    let distance = |v: [f32; 3]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let moved = distance([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
    !(moved <= 0.3 * distance(a).max(distance(b)) + 50.0)
}

/// Turning by more than this between frames (the cosine of about 37°) is not a turn.
const MIN_TURN_COS: f32 = 0.8;

/// A cut needs this many matched draws to judge by.
const CUT_MIN_DRAWS: usize = 16;

/// Instances of the same draw are paired by distance up to this many; more, in order.
const NEAREST_LIMIT: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Matrices,
    Normals,
    Lights,
    XfRegs,
}

/// One block to blend: where it is in each frame's register words, and for matrices which
/// rows (texture matrices) to take from the later frame as they are.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Job {
    kind: Kind,
    a: u32,
    b: u32,
    keep_rows: u64,
}

/// For one draw of the later frame, which job blends each of its blocks (none: as it is).
#[derive(Clone, Copy, Default)]
struct DrawJobs {
    matrices: Option<u32>,
    normals: Option<u32>,
    lights: Option<u32>,
    xf_regs: Option<u32>,
}

/// How a later frame's draws pair with the frame before's: work out once per pair of frames,
/// then [`Pairing::blend`] at any point between them.
#[derive(Default)]
pub struct Pairing {
    /// Per command of the later frame.
    draws: Vec<DrawJobs>,
    jobs: Vec<Job>,
    /// Draws matched, and of those, how many moved too far to blend.
    pub matched: usize,
    pub jumped: usize,
    /// The camera cut to another view: nothing is blended.
    pub cut: bool,
}

/// What identifies a draw across frames, before counting instances.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    source: u32,
    topology: Topology,
    /// Draws written directly are told apart by their size and texture as well.
    index_count: u32,
    texture: u64,
}

fn key(d: &Draw) -> Key {
    let direct = d.source == 0;
    Key {
        source: d.source,
        topology: d.topology,
        index_count: if direct { d.index_count } else { 0 },
        texture: if direct { d.textures[0].id } else { 0 },
    }
}

/// Pairs the instances `bs` of one draw in frame `b` with its instances `as_` in frame `a`
/// (command indices): two are a pair when each is the other's nearest. So a particle born
/// this frame is not paired with one that died next to it (it is nearer its own successor),
/// and is drawn where this frame has it. Where several are as near (one model drawn in
/// several passes, particles born at one spot), the one in the same place in the order is
/// taken.
fn pair_instances(a: &Frame, b: &Frame, as_: &[usize], bs: &[usize], pairs: &mut Vec<(usize, usize)>) {
    if as_.len().max(bs.len()) > NEAREST_LIMIT {
        pairs.extend(as_.iter().copied().zip(bs.iter().copied()));
        return;
    }
    let places = |f: &Frame, commands: &[usize]| Places::new(commands.iter().map(|&i| {
        draw(f, i).and_then(|d| position(f, d)).map(|m| translation(&m)).filter(|p| p.iter().all(|v| v.is_finite()))
    }));
    let (from, to) = (places(a, as_), places(b, bs));
    for (n, &j) in bs.iter().enumerate() {
        let Some(k) = to.place(n).and_then(|p| from.nearest(p, n)) else { continue };
        if from.place(k).and_then(|p| to.nearest(p, k)) == Some(n) {
            pairs.push((as_[k], j));
        }
    }
}

/// Where each instance of a draw is in one frame, to find the nearest to a point.
struct Places {
    /// (x, instance, place), by x.
    by_x: Vec<(f32, usize, [f32; 3])>,
    places: Vec<Option<[f32; 3]>>,
}

impl Places {
    fn new(places: impl Iterator<Item = Option<[f32; 3]>>) -> Places {
        let places: Vec<_> = places.collect();
        let mut by_x: Vec<_> = places.iter().enumerate().filter_map(|(k, p)| p.map(|p| (p[0], k, p))).collect();
        by_x.sort_by(|p, q| p.0.total_cmp(&q.0));
        Places { by_x, places }
    }

    fn place(&self, instance: usize) -> Option<[f32; 3]> {
        self.places.get(instance).copied().flatten()
    }

    /// The instance nearest `to`; of those as near, the one nearest `order` in the order.
    fn nearest(&self, to: [f32; 3], order: usize) -> Option<usize> {
        let start = self.by_x.partition_point(|e| e.0 < to[0]);
        let mut best: Option<(f32, usize, usize)> = None;
        // Right, then left, each until the x distance alone rules out anything nearer.
        let mut right = self.by_x[start..].iter();
        let mut left = self.by_x[..start].iter().rev();
        for side in [&mut right as &mut dyn Iterator<Item = &(f32, usize, [f32; 3])>, &mut left] {
            for &(x, k, p) in side {
                if best.is_some_and(|b| (x - to[0]) * (x - to[0]) > b.0) {
                    break;
                }
                let d: f32 = p.iter().zip(&to).map(|(u, v)| (u - v) * (u - v)).sum();
                let key = (d, k.abs_diff(order), k);
                if best.is_none_or(|b| (key.0, key.1) < (b.0, b.1)) {
                    best = Some(key);
                }
            }
        }
        best.map(|b| b.2)
    }
}

fn draw(f: &Frame, i: usize) -> Option<&Draw> {
    match &f.commands[i] {
        Command::Draw(d) => Some(d),
        _ => None,
    }
}

fn block(consts: &[u32], at: u32, len: usize) -> Option<&[u32]> {
    consts.get(at as usize..at as usize + len)
}

/// The draw's position matrix: its first row in the matrix block.
fn position_row(frame: &Frame, d: &Draw) -> usize {
    frame.consts.get(d.blocks.xf_regs as usize + MATRIX_INDEX_A).map_or(0, |w| (w & 63) as usize)
}

/// The position matrix's three rows (x, y, z), each [m0, m1, m2, translation].
fn position(frame: &Frame, d: &Draw) -> Option<[[f32; 4]; 3]> {
    let row = position_row(frame, d).min(61);
    let m = block(&frame.consts, d.blocks.matrices, MATRIX_WORDS)?;
    Some(std::array::from_fn(|r| std::array::from_fn(|c| f32::from_bits(m[(row + r) * 4 + c]))))
}

fn translation(m: &[[f32; 4]; 3]) -> [f32; 3] {
    [m[0][3], m[1][3], m[2][3]]
}

/// Whether a draw went from matrix `a` to `b` in one frame by moving, rather than being put
/// somewhere else.
fn continuous(a: &[[f32; 4]; 3], b: &[[f32; 4]; 3]) -> bool {
    if a.iter().chain(b).flatten().any(|v| !v.is_finite()) || too_far(translation(a), translation(b)) {
        return false;
    }
    (0..3).all(|r| {
        let (u, v) = (&a[r][..3], &b[r][..3]);
        let dot: f32 = u.iter().zip(v).map(|(x, y)| x * y).sum();
        let len = |w: &[f32]| w.iter().map(|x| x * x).sum::<f32>().sqrt();
        let (lu, lv) = (len(u), len(v));
        // A row scaled to nothing (an object shrinking away) turns any way it likes.
        lu < 1e-6 || lv < 1e-6 || dot / (lu * lv) >= MIN_TURN_COS
    })
}

/// Matrix rows the draw uses as texture matrices.
fn texture_rows(frame: &Frame, d: &Draw) -> u64 {
    let regs = d.blocks.xf_regs as usize;
    let reg = |r: usize| frame.consts.get(regs + r).copied().unwrap_or(0);
    let count = reg(TEXGEN_COUNT).min(8) as usize;
    let (a, b) = (reg(MATRIX_INDEX_A), reg(MATRIX_INDEX_B));
    let mut rows = 0u64;
    for i in 0..count {
        let index = if i < 4 { a >> (6 + 6 * i) } else { b >> (6 * (i - 4)) } & 63;
        for r in index..(index + 3).min(64) {
            rows |= 1 << r;
        }
    }
    rows
}

impl Pairing {
    /// Pairs the draws of frame `b` with those of the frame before it, `a`.
    pub fn new(a: &Frame, b: &Frame) -> Pairing {
        let draws_of = |f: &Frame| -> HashMap<Key, Vec<usize>> {
            let mut map: HashMap<Key, Vec<usize>> = HashMap::new();
            for (i, c) in f.commands.iter().enumerate() {
                if let Command::Draw(d) = c {
                    map.entry(key(d)).or_default().push(i);
                }
            }
            map
        };
        let (in_a, in_b) = (draws_of(a), draws_of(b));

        // Pairs of command indices (a, b).
        let mut pairs = Vec::new();
        for (k, bs) in &in_b {
            if let Some(as_) = in_a.get(k) {
                pair_instances(a, b, as_, bs, &mut pairs);
            }
        }

        let mut pairing = Pairing { draws: vec![DrawJobs::default(); b.commands.len()], ..Default::default() };
        let mut jobs: HashMap<Job, Option<u32>> = HashMap::new();
        let mut blended = Vec::new();
        for (i, j) in pairs {
            let (Some(da), Some(db)) = (draw(a, i), draw(b, j)) else { continue };
            pairing.matched += 1;
            // Blending mixes the same matrix rows of both frames, so a draw whose matrix moved
            // to another row is shown as it is.
            match (position(a, da), position(b, db)) {
                (Some(ma), Some(mb)) if position_row(a, da) == position_row(b, db) && continuous(&ma, &mb) => {}
                _ => {
                    pairing.jumped += 1;
                    continue;
                }
            }
            let mut job = |kind, at_a: u32, at_b: u32, keep_rows| {
                let job = Job { kind, a: at_a, b: at_b, keep_rows };
                *jobs.entry(job).or_insert_with(|| {
                    if job.unchanged(a, b) {
                        return None;
                    }
                    pairing.jobs.push(job);
                    Some(pairing.jobs.len() as u32 - 1)
                })
            };
            let (ba, bb) = (&da.blocks, &db.blocks);
            pairing.draws[j] = DrawJobs {
                matrices: job(Kind::Matrices, ba.matrices, bb.matrices, texture_rows(b, db)),
                normals: job(Kind::Normals, ba.normals, bb.normals, 0),
                lights: job(Kind::Lights, ba.lights, bb.lights, 0),
                xf_regs: job(Kind::XfRegs, ba.xf_regs, bb.xf_regs, 0),
            };
            blended.push(j);
        }
        if pairing.matched >= CUT_MIN_DRAWS && pairing.jumped * 2 > pairing.matched {
            pairing.cut = true;
            pairing.jobs.clear();
            for j in blended {
                pairing.draws[j] = DrawJobs::default();
            }
        }
        pairing
    }

    /// The blocks of frame `b` blended a share `t` (0 to 1) of the way from frame `a`: the
    /// blended blocks go in `extra`, to follow `b`'s own register words, and each command's
    /// blocks in `blocks`.
    pub fn blend(&self, a: &Frame, b: &Frame, t: f32, extra: &mut Vec<u32>, blocks: &mut Vec<Blocks>) {
        extra.clear();
        let base = b.consts.len() as u32;
        let mut at = Vec::with_capacity(self.jobs.len());
        for job in &self.jobs {
            at.push(base + extra.len() as u32);
            job.blend(a, b, t, extra);
        }
        blocks.clear();
        blocks.extend(b.commands.iter().zip(&self.draws).map(|(c, jobs)| {
            let Command::Draw(d) = c else { return Blocks::default() };
            let pick = |job: Option<u32>, own: u32| job.map_or(own, |n| at[n as usize]);
            Blocks {
                matrices: pick(jobs.matrices, d.blocks.matrices),
                normals: pick(jobs.normals, d.blocks.normals),
                lights: pick(jobs.lights, d.blocks.lights),
                xf_regs: pick(jobs.xf_regs, d.blocks.xf_regs),
                ..d.blocks
            }
        }));
    }
}

impl Job {
    fn len(&self) -> usize {
        match self.kind {
            Kind::Matrices => MATRIX_WORDS,
            Kind::Normals => NORMAL_WORDS,
            Kind::Lights => LIGHT_WORDS,
            Kind::XfRegs => XF_REG_WORDS,
        }
    }

    /// The runs of words the job blends, in order (the others are the later frame's).
    fn each_blended(&self, mut run: impl FnMut(std::ops::Range<usize>)) {
        match self.kind {
            Kind::Matrices => {
                let mut row = 0;
                while row < MATRIX_WORDS / 4 {
                    if self.keep_rows >> row & 1 != 0 {
                        row += 1;
                        continue;
                    }
                    let start = row;
                    while row < MATRIX_WORDS / 4 && self.keep_rows >> row & 1 == 0 {
                        row += 1;
                    }
                    run(start * 4..row * 4);
                }
            }
            Kind::Normals => run(0..NORMAL_WORDS),
            Kind::Lights => {
                for light in (0..LIGHT_WORDS).step_by(16) {
                    run(light + LIGHT_PLACEMENT.start..light + LIGHT_PLACEMENT.end);
                }
            }
            Kind::XfRegs => run(PROJECTION),
        }
    }

    /// Nothing to blend: the words are the same, or (projections) of different kinds.
    fn unchanged(&self, a: &Frame, b: &Frame) -> bool {
        let (Some(x), Some(y)) = (block(&a.consts, self.a, self.len()), block(&b.consts, self.b, self.len())) else {
            return true;
        };
        if self.kind == Kind::XfRegs && x[PROJECTION_TYPE] != y[PROJECTION_TYPE] {
            return true;
        }
        let mut same = true;
        self.each_blended(|r| same &= x[r.clone()] == y[r]);
        same
    }

    fn blend(&self, a: &Frame, b: &Frame, t: f32, out: &mut Vec<u32>) {
        let len = self.len();
        let (Some(x), Some(y)) = (block(&a.consts, self.a, len), block(&b.consts, self.b, len)) else {
            // Checked when the job was made; keep the layout whole regardless.
            out.extend(std::iter::repeat_n(0, len));
            return;
        };
        let start = out.len();
        out.extend_from_slice(y);
        let blended = &mut out[start..];
        self.each_blended(|r| {
            for ((o, &u), &v) in blended[r.clone()].iter_mut().zip(&x[r.clone()]).zip(&y[r]) {
                *o = mix(u, v, t);
            }
        });
    }
}

/// `a` to `b` (f32 bits) by `t`; the later value where either is not a number.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    if x.is_finite() && y.is_finite() { (x + (y - x) * t).to_bits() } else { b }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb4_gx::frame::{RenderState, TextureBinding};

    /// A frame of draws from display-list commands `sources`, each with its own position
    /// matrix in row 0 translated by `x`.
    fn frame(draws: &[(u32, f32)]) -> Frame {
        let mut f = Frame::default();
        // Normals and lights, the same for every draw.
        f.consts.resize(NORMAL_WORDS + LIGHT_WORDS, 0);
        let (normals, lights) = (0, NORMAL_WORDS as u32);
        for &(source, x) in draws {
            let matrices = f.consts.len() as u32;
            let mut m = vec![0u32; MATRIX_WORDS];
            for r in 0..3 {
                m[r * 4 + r] = 1.0f32.to_bits();
            }
            m[3] = x.to_bits();
            // A texture matrix in rows 30–32, translated by x too.
            m[30 * 4 + 3] = x.to_bits();
            f.consts.extend(m);
            let xf_regs = f.consts.len() as u32;
            let mut regs = vec![0u32; XF_REG_WORDS];
            regs[MATRIX_INDEX_A] = 30 << 6;
            regs[TEXGEN_COUNT] = 1;
            regs[PROJECTION.start] = 1.0f32.to_bits();
            f.consts.extend(regs);
            let blocks = Blocks { matrices, normals, lights, xf_regs, ..Default::default() };
            f.commands.push(Command::Draw(Draw {
                source,
                topology: Topology::Triangles,
                first_index: 0,
                index_count: 3,
                blocks,
                state: RenderState::default(),
                textures: [TextureBinding::default(); 8],
            }));
        }
        f
    }

    fn blended_x(pairing: &Pairing, a: &Frame, b: &Frame, t: f32) -> Vec<(f32, f32)> {
        let (mut extra, mut blocks) = (Vec::new(), Vec::new());
        pairing.blend(a, b, t, &mut extra, &mut blocks);
        let consts: Vec<u32> = b.consts.iter().chain(&extra).copied().collect();
        blocks
            .iter()
            .map(|bl| (f32::from_bits(consts[bl.matrices as usize + 3]), f32::from_bits(consts[bl.matrices as usize + 30 * 4 + 3])))
            .collect()
    }

    #[test]
    fn matched_draws_move_part_of_the_way() {
        let a = frame(&[(0x100, 0.0), (0x200, 10.0)]);
        let b = frame(&[(0x100, 4.0), (0x200, 10.0)]);
        let p = Pairing::new(&a, &b);
        assert_eq!((p.matched, p.jumped, p.cut), (2, 0, false));
        // The texture matrix stays the later frame's; the draw that did not move needs nothing.
        assert_eq!(blended_x(&p, &a, &b, 0.25), vec![(1.0, 4.0), (10.0, 10.0)]);
        assert_eq!(p.jobs.len(), 1);
    }

    #[test]
    fn instances_pair_with_the_nearest() {
        // Three coins from one display list; the first one was collected.
        let a = frame(&[(0x100, 0.0), (0x100, 100.0), (0x100, 200.0)]);
        let b = frame(&[(0x100, 102.0), (0x100, 202.0)]);
        let p = Pairing::new(&a, &b);
        assert_eq!(blended_x(&p, &a, &b, 0.5).iter().map(|v| v.0).collect::<Vec<_>>(), vec![101.0, 201.0]);
    }

    #[test]
    fn particle_lists_that_shift_along_pair_by_place() {
        // The oldest went, a new one came at the end: same count, every one a place along.
        let a = frame(&[(0x100, 0.0), (0x100, 1000.0), (0x100, 2000.0), (0x100, 3000.0)]);
        let b = frame(&[(0x100, 1002.0), (0x100, 2002.0), (0x100, 3002.0), (0x100, 9000.0)]);
        let p = Pairing::new(&a, &b);
        // The new one is nearest the last old one, but that one is nearer its own successor.
        assert_eq!((p.matched, p.jumped), (3, 0));
        assert_eq!(blended_x(&p, &a, &b, 0.5).iter().map(|v| v.0).collect::<Vec<_>>(), vec![1001.0, 2001.0, 3001.0, 9000.0]);
    }

    #[test]
    fn a_new_instance_does_not_take_a_gone_ones_place() {
        // A puff vanished at 0 and another appeared at 60, nearer it than anything else.
        let a = frame(&[(0x100, 0.0), (0x100, 100.0)]);
        let b = frame(&[(0x100, 101.0), (0x100, 60.0)]);
        let p = Pairing::new(&a, &b);
        assert_eq!(blended_x(&p, &a, &b, 0.5).iter().map(|v| v.0).collect::<Vec<_>>(), vec![100.5, 60.0]);
        // Passes of one model in one place pair in order.
        let a = frame(&[(0x100, 5.0), (0x100, 5.0)]);
        let b = frame(&[(0x100, 7.0), (0x100, 7.0)]);
        let p = Pairing::new(&a, &b);
        assert_eq!(p.matched, 2);
    }

    #[test]
    fn reordered_instances_pair_by_place() {
        // Sorted back to front one frame, front to back the next.
        let a = frame(&[(0x100, 0.0), (0x100, 10.0), (0x100, 20.0), (0x100, 30.0)]);
        let b = frame(&[(0x100, 31.0), (0x100, 21.0), (0x100, 11.0), (0x100, 1.0)]);
        let p = Pairing::new(&a, &b);
        assert_eq!(blended_x(&p, &a, &b, 0.5).iter().map(|v| v.0).collect::<Vec<_>>(), vec![30.5, 20.5, 10.5, 0.5]);
    }

    #[test]
    fn jumps_are_not_blended_and_many_are_a_cut() {
        let a = frame(&[(0x100, 0.0), (0x200, 0.0)]);
        let b = frame(&[(0x100, 5000.0), (0x200, 1.0)]);
        let p = Pairing::new(&a, &b);
        assert_eq!((p.matched, p.jumped, p.cut), (2, 1, false));
        assert_eq!(blended_x(&p, &a, &b, 0.5).iter().map(|v| v.0).collect::<Vec<_>>(), vec![5000.0, 0.5]);

        let many: Vec<(u32, f32)> = (0..20).map(|i| (0x100 + i, 0.0)).collect();
        let moved: Vec<(u32, f32)> = (0..20).map(|i| (0x100 + i, if i < 15 { 9000.0 } else { 1.0 })).collect();
        let (a, b) = (frame(&many), frame(&moved));
        let p = Pairing::new(&a, &b);
        assert!(p.cut);
        assert!(blended_x(&p, &a, &b, 0.5).iter().all(|v| v.0 == 9000.0 || v.0 == 1.0));
    }

    #[test]
    fn unmatched_draws_and_bad_numbers_stay_as_they_are() {
        let a = frame(&[(0x100, f32::NAN)]);
        let b = frame(&[(0x100, 3.0), (0x300, 7.0)]);
        let p = Pairing::new(&a, &b);
        assert_eq!(blended_x(&p, &a, &b, 0.5).iter().map(|v| v.0).collect::<Vec<_>>(), vec![3.0, 7.0]);
        assert_eq!(mix(f32::INFINITY.to_bits(), 2.0f32.to_bits(), 0.5), 2.0f32.to_bits());
    }

    #[test]
    fn blended_runs_are_the_words_each_block_moves() {
        // Word by word: a matrix's rows but the texture matrices', the normals, the lights'
        // positions and directions, the projection.
        let blends = |job: &Job, w: usize| match job.kind {
            Kind::Matrices => job.keep_rows >> (w / 4) & 1 == 0,
            Kind::Normals => true,
            Kind::Lights => LIGHT_PLACEMENT.contains(&(w % 16)),
            Kind::XfRegs => PROJECTION.contains(&w),
        };
        let kept = [0, 0b111 | 0b111 << 30 | 1 << 63, 0x5555_5555_5555_5555, u64::MAX];
        let jobs = kept
            .iter()
            .map(|&keep_rows| (Kind::Matrices, keep_rows))
            .chain([(Kind::Normals, 0), (Kind::Lights, 0), (Kind::XfRegs, 0)])
            .map(|(kind, keep_rows)| Job { kind, a: 0, b: 0, keep_rows });
        for job in jobs {
            let mut marked = vec![false; job.len()];
            job.each_blended(|r| {
                for w in r {
                    assert!(!marked[w]);
                    marked[w] = true;
                }
            });
            assert_eq!(marked, (0..job.len()).map(|w| blends(&job, w)).collect::<Vec<_>>());
        }
    }
}
