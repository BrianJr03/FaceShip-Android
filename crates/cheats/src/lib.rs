//! Cheat codes: Gecko codes run once a frame, as the console's code handler runs them, but
//! from the host. Only codes that read and write the game's data: one that writes into the
//! game's program is refused as it runs (the recompiled game does not run what is in memory),
//! and code types that run code of their own or need the handler's own memory are refused
//! when the code is read ([`Unsupported`]).
//!
//! Every read and write goes through [`Memory`], and only at the game's own addresses (the
//! `0x8…`, `0x9…`, `0xC…` and `0xD…` windows); anywhere else is never touched (a write is
//! skipped, a read is 0, a condition is false), so a pointer code whose pointer is not set yet
//! does nothing.
//!
//! Addresses are worked out as the console's code handler does (Dolphin's
//! `docs/codehandler.s`): a code that goes from ba keeps only ba's top 7 bits
//! (`ba & 0xFE000000`) and adds its 25-bit offset, one that goes from po adds it to the whole
//! po; 32-bit writes and conditions are aligned to 4 bytes, 16-bit conditions to 2.
#![forbid(unsafe_code)]

mod gct;
mod parse;

pub use gct::{GctError, is_gct, parse_gct};
pub use parse::{CheatFile, Code, parse, write_ini};

/// The game's memory, as the cheats see it. Addresses are the game's own (`0x80…`); the
/// cheats ask only about addresses in the game's windows (see [`in_game_window`]).
pub trait Memory {
    fn is_ram(&self, addr: u32, len: u32) -> bool;
    fn r16(&self, addr: u32) -> u16;
    fn r32(&self, addr: u32) -> u32;
    fn w8(&self, addr: u32, v: u8);
    fn w16(&self, addr: u32, v: u16);
    fn w32(&self, addr: u32, v: u32);
}

/// Why a code cannot run here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsupported {
    /// A Gecko code type this does not run: its first byte (`C2`, `46`…).
    CodeType(u8),
    /// A line with a value the player is to fill in.
    ToFill,
    /// A string write (`06`) whose data lines are missing.
    Truncated,
}

impl std::fmt::Display for Unsupported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unsupported::CodeType(t) => write!(f, "code type {t:02X} is not supported"),
            Unsupported::ToFill => f.write_str("it has values to fill in"),
            Unsupported::Truncated => f.write_str("its last lines are missing"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Base {
    Ba,
    Po,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cmp {
    Eq,
    Ne,
    Gt,
    Lt,
}

impl Cmp {
    fn of(bits: u8) -> Cmp {
        match bits & 6 {
            0 => Cmp::Eq,
            2 => Cmp::Ne,
            4 => Cmp::Gt,
            _ => Cmp::Lt,
        }
    }

    fn holds<T: Ord>(self, a: T, b: T) -> bool {
        match self {
            Cmp::Eq => a == b,
            Cmp::Ne => a != b,
            Cmp::Gt => a > b,
            Cmp::Lt => a < b,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Op {
    Write8 { base: Base, offset: u32, value: u8, count: u32 },
    Write16 { base: Base, offset: u32, value: u16, count: u32 },
    Write32 { base: Base, offset: u32, value: u32 },
    WriteBytes { base: Base, offset: u32, bytes: Vec<u8> },
    If32 { endif: bool, base: Base, offset: u32, cmp: Cmp, value: u32 },
    If16 { endif: bool, base: Base, offset: u32, cmp: Cmp, mask: u16, value: u16 },
    /// `CE`/`DE`: whether ba or po is in `[low, high)`.
    InRange { endif: bool, of: Base, low: u32, high: u32 },
    /// `40`/`42`/`44`, `48`/`4A`/`4C` (and `5x`, going from po): load into, set or store ba or
    /// po. `from` is the base added to `addr`; a store always adds it.
    Load { to: Base, add: bool, from: Option<Base>, addr: u32 },
    Set { to: Base, add: bool, from: Option<Base>, value: u32 },
    Store { of: Base, from: Option<Base>, addr: u32 },
    EndIf { count: u32, otherwise: bool, ba: u16, po: u16 },
    Reset { ba: u16, po: u16 },
    End,
}

/// A code made ready to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cheat {
    pub name: String,
    ops: Vec<Op>,
}

/// The ops of `code`'s lines, or why it cannot run here.
pub fn compile(code: &Code) -> Result<Cheat, Unsupported> {
    if code.to_fill {
        return Err(Unsupported::ToFill);
    }
    let mut ops = Vec::new();
    let mut lines = code.lines.iter().copied();
    while let Some((a, b)) = lines.next() {
        let ty = (a >> 24) as u8;
        let base = if ty & 0x10 != 0 { Base::Po } else { Base::Ba };
        let offset = a & 0x01FF_FFFF;
        let op = match ty {
            0x00..=0x3F => match ty & 0xEE {
                0x00 => Op::Write8 { base, offset, value: b as u8, count: (b >> 16) + 1 },
                0x02 => Op::Write16 { base, offset, value: b as u16, count: (b >> 16) + 1 },
                0x04 => Op::Write32 { base, offset, value: b },
                0x06 => {
                    // A malformed length must not ask for gigabytes: the data lines bound it.
                    let mut bytes = Vec::with_capacity((b as usize).min(lines.len() * 8));
                    while bytes.len() < b as usize {
                        let (x, y) = lines.next().ok_or(Unsupported::Truncated)?;
                        bytes.extend_from_slice(&x.to_be_bytes());
                        bytes.extend_from_slice(&y.to_be_bytes());
                    }
                    bytes.truncate(b as usize);
                    Op::WriteBytes { base, offset, bytes }
                }
                t @ (0x20 | 0x22 | 0x24 | 0x26) => {
                    Op::If32 { endif: offset & 1 != 0, base, offset: offset & !1, cmp: Cmp::of(t), value: b }
                }
                t @ (0x28 | 0x2A | 0x2C | 0x2E) => Op::If16 {
                    endif: offset & 1 != 0,
                    base,
                    offset: offset & !1,
                    cmp: Cmp::of(t),
                    mask: (b >> 16) as u16,
                    value: b as u16,
                },
                _ => return Err(Unsupported::CodeType(ty & 0xFE)),
            },
            0x40 | 0x42 | 0x44 | 0x48 | 0x4A | 0x4C | 0x50 | 0x52 | 0x54 | 0x58 | 0x5A | 0x5C => {
                // `40TYZ00N`: T adds to ba or po, Y adds ba (po for `5x`) to the address, Z adds
                // Gecko register N, which no code type here sets. The handler reads only the low
                // bit of T and Y: other values are refused, not guessed at.
                let to = if ty & 0x08 != 0 { Base::Po } else { Base::Ba };
                let (t, y, z) = ((a >> 20) & 0xF, (a >> 16) & 0xF, (a >> 12) & 0xF);
                if t > 1 || y > 1 || z != 0 {
                    return Err(Unsupported::CodeType(ty));
                }
                let add = t == 1;
                let from = (y == 1).then_some(base);
                match ty & 0x06 {
                    0 => Op::Load { to, add, from, addr: b },
                    2 => Op::Set { to, add, from, value: b },
                    _ => Op::Store { of: to, from: Some(base), addr: b },
                }
            }
            0xCE | 0xDE => Op::InRange {
                endif: a & 1 != 0,
                of: if ty == 0xDE { Base::Po } else { Base::Ba },
                low: b & 0xFFFF_0000,
                high: b << 16,
            },
            0xE0 => Op::Reset { ba: (b >> 16) as u16, po: b as u16 },
            0xE2 => Op::EndIf { count: a & 0x1F, otherwise: (a >> 20) & 0xF == 1, ba: (b >> 16) as u16, po: b as u16 },
            0xF0 => Op::End,
            _ => return Err(Unsupported::CodeType(ty)),
        };
        ops.push(op);
    }
    Ok(Cheat { name: code.name.clone(), ops })
}

/// Where a cheat may not write: the game's program, as `[start, end)` ranges.
#[derive(Clone, Debug, Default)]
pub struct Program(pub Vec<(u32, u32)>);

impl Program {
    fn holds(&self, addr: u32, len: u32) -> bool {
        if len == 0 {
            return false;
        }
        // Either window of memory (`0x8…` or `0xC…`) is the same bytes.
        let at = addr & 0x3FFF_FFFF;
        let end = at as u64 + len as u64;
        self.0.iter().any(|&(start, stop)| (at as u64) < (stop & 0x3FFF_FFFF) as u64 && end > (start & 0x3FFF_FFFF) as u64)
    }
}

const DEFAULT_BASE: u32 = 0x8000_0000;

/// What a code going from ba keeps of it.
const BA_MASK: u32 = 0xFE00_0000;

/// Whether `addr` is in one of the windows the game reaches its memory through. The runtime's
/// own check also takes physical addresses (`0x0…`, `0x1…`), which a pointer of 0 plus a small
/// offset would land in.
pub fn in_game_window(addr: u32) -> bool {
    matches!(addr >> 28, 0x8 | 0x9 | 0xC | 0xD)
}

fn in_game(mem: &impl Memory, addr: u32, len: u32) -> bool {
    in_game_window(addr) && mem.is_ram(addr, len)
}

/// Whether `cheat` writes into `program` at an address known from the code alone: a write that
/// goes from ba while ba is the default or one set by `E0`/`E2`. Writes from po, or from a ba
/// loaded or set by the code, depend on the game's memory and are not known here (the game
/// still skips them as it runs). A write inside a condition counts.
pub fn writes_program(cheat: &Cheat, program: &Program) -> bool {
    let mut ba = Some(DEFAULT_BASE);
    for op in &cheat.ops {
        let at = |base: Base, offset: u32| match base {
            Base::Ba => ba.map(|ba| (ba & BA_MASK).wrapping_add(offset)),
            Base::Po => None,
        };
        let write = match *op {
            Op::Write8 { base, offset, count, .. } => at(base, offset).map(|a| (a, count)),
            Op::Write16 { base, offset, count, .. } => at(base, offset).map(|a| (a, count.saturating_mul(2))),
            Op::Write32 { base, offset, .. } => at(base, offset).map(|a| (a & !3, 4)),
            Op::WriteBytes { base, offset, ref bytes } => at(base, offset).map(|a| (a, bytes.len() as u32)),
            Op::Store { from: Some(base), addr, .. } => at(base, addr).map(|a| (a, 4)),
            Op::Load { to: Base::Ba, .. } | Op::Set { to: Base::Ba, .. } => {
                ba = None;
                None
            }
            Op::EndIf { ba: high, .. } | Op::Reset { ba: high, .. } if high != 0 => {
                ba = Some(u32::from(high) << 16);
                None
            }
            Op::End => break,
            _ => None,
        };
        if write.is_some_and(|(addr, len)| program.holds(addr, len)) {
            return true;
        }
    }
    false
}

/// The codes turned on, run every frame.
pub struct Cheats {
    cheats: Vec<Cheat>,
    program: Program,
    /// The cheats that wrote into the program: told once each.
    refused: Vec<bool>,
}

/// What a run has to tell, once.
#[derive(Debug, PartialEq, Eq)]
pub enum Event<'a> {
    /// A cheat wrote into the game's program, which it may not: the write was skipped.
    WroteCode { cheat: &'a str, addr: u32 },
}

impl Cheats {
    pub fn new(cheats: Vec<Cheat>, program: Program) -> Cheats {
        let refused = vec![false; cheats.len()];
        Cheats { cheats, program, refused }
    }

    pub fn is_empty(&self) -> bool {
        self.cheats.is_empty()
    }

    /// Runs every cheat once, each from a clean state as the handler starts each code list.
    pub fn run(&mut self, mem: &impl Memory, mut tell: impl FnMut(Event)) {
        for (i, cheat) in self.cheats.iter().enumerate() {
            let mut state = State { ba: DEFAULT_BASE, po: DEFAULT_BASE, skip: 0, wrote_code: None };
            for op in &cheat.ops {
                if !state.step(op, mem, &self.program) {
                    break;
                }
            }
            if let Some(addr) = state.wrote_code
                && !self.refused[i]
            {
                self.refused[i] = true;
                tell(Event::WroteCode { cheat: &cheat.name, addr });
            }
        }
    }
}

struct State {
    ba: u32,
    po: u32,
    /// How many of the innermost conditions the code is inside do not hold (or are inside one
    /// that does not): the code runs only while there are none. One inside a condition that does
    /// not hold never holds either, so those are always the innermost ones and a count is enough.
    skip: u32,
    wrote_code: Option<u32>,
}

impl State {
    /// What a code going from `base` adds its offset to.
    fn base(&self, base: Base) -> u32 {
        match base {
            Base::Ba => self.ba & BA_MASK,
            Base::Po => self.po,
        }
    }

    fn at(&self, base: Base, offset: u32) -> u32 {
        self.base(base).wrapping_add(offset)
    }

    fn running(&self) -> bool {
        self.skip == 0
    }

    fn begin_if(&mut self, endif: bool, holds: impl FnOnce(&Self) -> bool) {
        if endif {
            self.skip = self.skip.saturating_sub(1);
        }
        if !self.running() || !holds(self) {
            self.skip = self.skip.saturating_add(1);
        }
    }

    fn writable(&mut self, mem: &impl Memory, program: &Program, addr: u32, len: u32) -> bool {
        if program.holds(addr, len) {
            self.wrote_code.get_or_insert(addr);
            return false;
        }
        in_game(mem, addr, len)
    }

    /// Runs `op`; false where the code ends.
    fn step(&mut self, op: &Op, mem: &impl Memory, program: &Program) -> bool {
        match *op {
            Op::If32 { endif, base, offset, cmp, value } => self.begin_if(endif, |s| {
                let addr = s.at(base, offset) & !3;
                in_game(mem, addr, 4) && cmp.holds(mem.r32(addr), value)
            }),
            Op::If16 { endif, base, offset, cmp, mask, value } => self.begin_if(endif, |s| {
                let addr = s.at(base, offset) & !1;
                in_game(mem, addr, 2) && cmp.holds(mem.r16(addr) & !mask, value)
            }),
            Op::InRange { endif, of, low, high } => self.begin_if(endif, |s| (low..high).contains(&s.base(of))),
            Op::EndIf { count, otherwise, ba, po } => {
                self.skip = self.skip.saturating_sub(count);
                // Else: the innermost condition turned over, where the code around it runs.
                if otherwise && self.skip <= 1 {
                    self.skip ^= 1;
                }
                self.set_high(ba, po);
            }
            // As the handler: ba and po are left as they are unless the line sets them.
            Op::Reset { ba, po } => {
                self.skip = 0;
                self.set_high(ba, po);
            }
            Op::End => return false,
            _ if !self.running() => {}
            Op::Write8 { base, offset, value, count } => {
                let addr = self.at(base, offset);
                if self.writable(mem, program, addr, count) {
                    for i in 0..count {
                        mem.w8(addr.wrapping_add(i), value);
                    }
                }
            }
            Op::Write16 { base, offset, value, count } => {
                let addr = self.at(base, offset);
                if self.writable(mem, program, addr, count.saturating_mul(2)) {
                    for i in 0..count {
                        mem.w16(addr.wrapping_add(2 * i), value);
                    }
                }
            }
            Op::Write32 { base, offset, value } => {
                let addr = self.at(base, offset) & !3;
                if self.writable(mem, program, addr, 4) {
                    mem.w32(addr, value);
                }
            }
            Op::WriteBytes { base, offset, ref bytes } => {
                let addr = self.at(base, offset);
                if self.writable(mem, program, addr, bytes.len() as u32) {
                    for (i, &b) in bytes.iter().enumerate() {
                        mem.w8(addr.wrapping_add(i as u32), b);
                    }
                }
            }
            Op::Load { to, add, from, addr } => {
                let addr = addr.wrapping_add(from.map_or(0, |b| self.base(b)));
                let value = if in_game(mem, addr, 4) { mem.r32(addr) } else { 0 };
                self.put(to, add, value);
            }
            Op::Set { to, add, from, value } => {
                let value = value.wrapping_add(from.map_or(0, |b| self.base(b)));
                self.put(to, add, value);
            }
            Op::Store { of, from, addr } => {
                let addr = addr.wrapping_add(from.map_or(0, |b| self.base(b)));
                if self.writable(mem, program, addr, 4) {
                    let value = match of {
                        Base::Ba => self.ba,
                        Base::Po => self.po,
                    };
                    mem.w32(addr, value);
                }
            }
        }
        true
    }

    fn put(&mut self, to: Base, add: bool, value: u32) {
        let slot = match to {
            Base::Ba => &mut self.ba,
            Base::Po => &mut self.po,
        };
        *slot = if add { slot.wrapping_add(value) } else { value };
    }

    fn set_high(&mut self, ba: u16, po: u16) {
        if ba != 0 {
            self.ba = u32::from(ba) << 16;
        }
        if po != 0 {
            self.po = u32::from(po) << 16;
        }
    }
}

#[cfg(test)]
mod tests;
