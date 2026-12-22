//! Cheat codes (`SB4_CHEATS=<file>`: Dolphin's game settings with a `[Gecko]` section, or a
//! code list), run between two frames of the main loop, as `warp.rs` runs its options. Without
//! the variable there is nothing here to run, and a frame only asks whether there is.

use sb4_cheats::{Cheats, Memory, Program, compile};
use sb4_dol::{Dol, SectionKind};
use sb4_runtime::Mem;
use std::sync::{Mutex, OnceLock};

static CHEATS: OnceLock<Mutex<Cheats>> = OnceLock::new();

struct Guest(Mem);

impl Memory for Guest {
    fn is_ram(&self, addr: u32, len: u32) -> bool {
        Mem::is_ram(addr, len)
    }
    fn r16(&self, addr: u32) -> u16 {
        self.0.r16(addr)
    }
    fn r32(&self, addr: u32) -> u32 {
        self.0.r32(addr)
    }
    fn w8(&self, addr: u32, v: u8) {
        self.0.w8(addr, v)
    }
    fn w16(&self, addr: u32, v: u16) {
        self.0.w16(addr, v)
    }
    fn w32(&self, addr: u32, v: u32) {
        self.0.w32(addr, v)
    }
}

/// Reads the codes `SB4_CHEATS` names, before the game starts.
pub(crate) fn load(dol: &Dol, game_id: &str) {
    let Some(path) = std::env::var_os("SB4_CHEATS").filter(|p| !p.is_empty()) else { return };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => return eprintln!("[cheats] {}: {e}", std::path::Path::new(&path).display()),
    };
    let file = sb4_cheats::parse(&text);
    if let Some(id) = &file.game_id
        && id != game_id
    {
        eprintln!("[cheats] the codes are for {id} and these game files are {game_id}: they may not work, and may make the game misbehave");
    }
    let mut cheats = Vec::new();
    for code in file.enabled() {
        match compile(code) {
            Ok(cheat) => cheats.push(cheat),
            Err(why) => eprintln!("[cheats] not applied: {}: {why}", code.name),
        }
    }
    eprintln!("[cheats] {} on{}", cheats.len(), if cheats.is_empty() { String::new() } else { format!(": {}", cheats.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ")) });
    if cheats.is_empty() {
        return;
    }
    let program = Program(dol.sections.iter().filter(|s| s.kind == SectionKind::Text).map(|s| (s.address, s.end())).collect());
    let _ = CHEATS.set(Mutex::new(Cheats::new(cheats, program)));
}

/// Runs the codes once: between two frames.
pub(crate) fn run(mem: Mem) {
    let Some(cheats) = CHEATS.get() else { return };
    let mut cheats = cheats.lock().unwrap_or_else(|e| e.into_inner());
    cheats.run(&Guest(mem), |event| match event {
        sb4_cheats::Event::WroteCode { cheat, addr } => {
            eprintln!("[cheats] {cheat} writes into the game's program at {addr:#010x}, which cheats cannot change in this build: that write is skipped")
        }
    });
}
