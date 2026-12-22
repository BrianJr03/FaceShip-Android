use super::*;
use std::cell::RefCell;

/// 64 KiB of memory at `0x80000000`, also reached at its physical address (`0x00000000`) as the
/// runtime's memory is; anything else is outside it.
struct Fake(RefCell<Vec<u8>>);

const SIZE: u32 = 0x1_0000;

impl Fake {
    fn new() -> Fake {
        Fake(RefCell::new(vec![0; SIZE as usize]))
    }

    fn at(addr: u32) -> usize {
        (addr & 0x0FFF_FFFF) as usize
    }

    fn get32(&self, addr: u32) -> u32 {
        self.r32(addr)
    }

    fn set32(&self, addr: u32, v: u32) {
        self.w32(addr, v)
    }
}

impl Memory for Fake {
    fn is_ram(&self, addr: u32, len: u32) -> bool {
        matches!(addr >> 28, 0x0 | 0x8) && (addr & 0x0FFF_FFFF) as u64 + len as u64 <= SIZE as u64
    }
    fn r16(&self, addr: u32) -> u16 {
        let m = self.0.borrow();
        u16::from_be_bytes(m[Fake::at(addr)..][..2].try_into().unwrap())
    }
    fn r32(&self, addr: u32) -> u32 {
        let m = self.0.borrow();
        u32::from_be_bytes(m[Fake::at(addr)..][..4].try_into().unwrap())
    }
    fn w8(&self, addr: u32, v: u8) {
        self.0.borrow_mut()[Fake::at(addr)] = v;
    }
    fn w16(&self, addr: u32, v: u16) {
        self.0.borrow_mut()[Fake::at(addr)..][..2].copy_from_slice(&v.to_be_bytes());
    }
    fn w32(&self, addr: u32, v: u32) {
        self.0.borrow_mut()[Fake::at(addr)..][..4].copy_from_slice(&v.to_be_bytes());
    }
}

fn code(lines: &[(u32, u32)]) -> Code {
    Code { name: "test".into(), notes: Vec::new(), lines: lines.to_vec(), to_fill: false, enabled: None }
}

fn run_with(mem: &Fake, program: Program, lines: &[(u32, u32)]) -> Vec<u32> {
    let cheat = compile(&code(lines)).expect("supported");
    let mut cheats = Cheats::new(vec![cheat], program);
    let mut wrote = Vec::new();
    cheats.run(mem, |e| match e {
        Event::WroteCode { addr, .. } => wrote.push(addr),
    });
    wrote
}

fn run(mem: &Fake, lines: &[(u32, u32)]) {
    run_with(mem, Program::default(), lines);
}

#[test]
fn writes_of_each_size_and_fills() {
    let mem = Fake::new();
    run(&mem, &[(0x0000_0100, 0x0003_00AB), (0x0200_0200, 0x0001_1234), (0x0400_0300, 0xDEAD_BEEF)]);
    assert_eq!(mem.get32(0x8000_0100), 0xABAB_ABAB);
    assert_eq!(mem.get32(0x8000_0200), 0x1234_1234);
    assert_eq!(mem.get32(0x8000_0300), 0xDEAD_BEEF);
}

#[test]
fn string_write_takes_its_data_lines() {
    let mem = Fake::new();
    run(&mem, &[(0x0600_0400, 5), (0x0102_0304, 0x05FF_FFFF), (0x0400_0500, 7)]);
    assert_eq!(mem.get32(0x8000_0400), 0x0102_0304);
    assert_eq!(mem.0.borrow()[0x404], 5);
    assert_eq!(mem.0.borrow()[0x405], 0);
    assert_eq!(mem.get32(0x8000_0500), 7);
}

#[test]
fn string_write_missing_its_data_is_refused() {
    assert_eq!(compile(&code(&[(0x0600_0400, 9), (0, 0)])), Err(Unsupported::Truncated));
}

#[test]
fn conditions_nest_and_end() {
    let mem = Fake::new();
    mem.set32(0x8000_0010, 5);
    run(
        &mem,
        &[
            (0x2000_0010, 5),       // holds
            (0x2200_0010, 5),       // does not
            (0x0400_0020, 1),       // skipped
            (0xE200_0001, 0),       // one end
            (0x0400_0024, 2),       // runs
            (0xE200_0001, 0),
            (0x2000_0010, 6),       // does not
            (0x0400_0028, 3),       // skipped
            (0xE210_0000, 0),       // else
            (0x0400_002C, 4),       // runs
            (0xE000_0000, 0),
            (0x0400_0030, 5),
        ],
    );
    assert_eq!(mem.get32(0x8000_0020), 0);
    assert_eq!(mem.get32(0x8000_0024), 2);
    assert_eq!(mem.get32(0x8000_0028), 0);
    assert_eq!(mem.get32(0x8000_002C), 4);
    assert_eq!(mem.get32(0x8000_0030), 5);
}

#[test]
fn else_inside_a_failed_condition_stays_off() {
    let mem = Fake::new();
    run(&mem, &[(0x2000_0010, 1), (0x2000_0010, 0), (0xE210_0000, 0), (0x0400_0020, 9)]);
    assert_eq!(mem.get32(0x8000_0020), 0);
}

#[test]
fn condition_with_endif_bit_ends_the_one_before() {
    let mem = Fake::new();
    run(&mem, &[(0x2000_0010, 1), (0x2000_0011, 0), (0x0400_0020, 9)]);
    assert_eq!(mem.get32(0x8000_0020), 9);
}

#[test]
fn sixteen_bit_condition_masks() {
    let mem = Fake::new();
    mem.w16(0x8000_0010, 0x12FF);
    run(&mem, &[(0x2800_0010, 0x00FF_1200), (0x0400_0020, 1), (0xE000_0000, 0), (0x2C00_0010, 0x0000_1300), (0x0400_0024, 2)]);
    assert_eq!(mem.get32(0x8000_0020), 1);
    assert_eq!(mem.get32(0x8000_0024), 0);
}

#[test]
fn pointer_codes_follow_the_pointer() {
    let mem = Fake::new();
    mem.set32(0x8000_0040, 0x8000_1000);
    run(&mem, &[(0x4800_0000, 0x8000_0040), (0xDE00_0000, 0x8000_8100), (0x1400_0010, 0x63), (0xE000_0000, 0)]);
    assert_eq!(mem.get32(0x8000_1010), 0x63);
}

#[test]
fn null_or_wild_pointers_touch_nothing() {
    let mem = Fake::new();
    // Not set yet: po is 0, the range check fails.
    run(&mem, &[(0x4800_0000, 0x8000_0040), (0xDE00_0000, 0x8000_8100), (0x1400_0010, 0x63), (0xE000_0000, 0)]);
    // Without the check, a pointer outside memory: the write is skipped, nothing panics.
    mem.set32(0x8000_0040, 0x9000_0000);
    run(&mem, &[(0x4800_0000, 0x8000_0040), (0x1400_0010, 0x63)]);
    // A load from outside memory gives 0.
    run(&mem, &[(0x4800_0000, 0x7000_0000), (0x1400_0010, 0x63)]);
    assert!(mem.0.borrow().iter().all(|&b| b == 0 || b == 0x80 || b == 0x90 || b == 0x40), "only the pointer itself was written");
}

#[test]
fn base_address_set_add_and_store() {
    let mem = Fake::new();
    // ba = 0x80002000 + 0x10; a store goes to (ba & 0xFE000000) + 0x50 and stores the whole ba.
    run(&mem, &[(0x4200_0000, 0x8000_2000), (0x4210_0000, 0x10), (0x4400_0000, 0x50)]);
    assert_eq!(mem.get32(0x8000_0050), 0x8000_2010);
    // po is used whole: set it, add to it, write from it.
    let mem = Fake::new();
    run(&mem, &[(0x4A00_0000, 0x8000_2000), (0x4A10_0000, 0x10), (0x1400_0000, 7), (0x5C00_0000, 0x50)]);
    assert_eq!(mem.get32(0x8000_2010), 7);
    assert_eq!(mem.get32(0x8000_2060), 0x8000_2010, "5C stores po at po + 0x50");
}

#[test]
fn ba_relative_codes_keep_only_the_top_bits_of_ba() {
    let mem = Fake::new();
    run(&mem, &[(0x4200_0000, 0x8000_2000), (0x0400_0010, 1), (0x2000_0010, 1), (0x0400_0014, 2)]);
    assert_eq!(mem.get32(0x8000_0010), 1, "(ba & 0xFE000000) + offset");
    assert_eq!(mem.get32(0x8000_2010), 0);
    assert_eq!(mem.get32(0x8000_0014), 2, "conditions read from there too");
    // Adding ba to a load's address uses the same top bits.
    let mem = Fake::new();
    mem.set32(0x8000_0040, 0x8000_1000);
    run(&mem, &[(0x4200_0000, 0x8000_2000), (0x4801_0000, 0x40), (0x1400_0010, 3)]);
    assert_eq!(mem.get32(0x8000_1010), 3);
}

#[test]
fn pointer_variants_of_base_codes_go_from_po() {
    let mem = Fake::new();
    mem.set32(0x8000_1040, 0x8000_3000);
    run(&mem, &[(0x4A00_0000, 0x8000_1000), (0x5801_0000, 0x40), (0x1400_0010, 4)]);
    assert_eq!(mem.get32(0x8000_3010), 4, "po = [po + 0x40]");
    let mem = Fake::new();
    run(&mem, &[(0x4A00_0000, 0x8000_1000), (0x5201_0000, 0x20), (0x0400_0010, 5)]);
    assert_eq!(mem.get32(0x8000_0010), 5, "ba = po + 0x20, then only its top bits");
}

#[test]
fn thirty_two_bit_writes_and_conditions_are_aligned() {
    let mem = Fake::new();
    mem.set32(0x8000_0010, 7);
    run(&mem, &[(0x0400_0103, 1), (0x2000_0012, 7), (0x0400_0020, 2)]);
    assert_eq!(mem.get32(0x8000_0100), 1);
    assert_eq!(mem.get32(0x8000_0020), 2, "the condition read 0x80000010");
}

#[test]
fn a_null_pointer_plus_an_offset_touches_nothing() {
    // The runtime takes physical addresses too: po = 0 plus 0x10 must not reach 0x80000010.
    let mem = Fake::new();
    run(&mem, &[(0x4800_0000, 0x8000_0040), (0x1400_0010, 0x63), (0x3400_0010, 0), (0x1400_0014, 9)]);
    run(&mem, &[(0x4A00_0000, 0), (0x1200_0010, 0x0001_FFFF)]);
    assert!(mem.0.borrow().iter().all(|&b| b == 0));
    assert!(in_game_window(0x8000_0000) && in_game_window(0x9000_0000) && in_game_window(0xC000_0000) && in_game_window(0xD000_0000));
    assert!(!in_game_window(0x0000_0010) && !in_game_window(0x1000_0010) && !in_game_window(0x7FFF_FFFF));
}

#[test]
fn base_codes_with_other_t_or_y_values_are_refused() {
    assert_eq!(compile(&code(&[(0x4202_0000, 0)])), Err(Unsupported::CodeType(0x42)), "Y of 2");
    assert_eq!(compile(&code(&[(0x5820_0000, 0)])), Err(Unsupported::CodeType(0x58)), "T of 2");
}

#[test]
fn writes_into_the_program_are_refused_and_told_once() {
    let mem = Fake::new();
    let program = Program(vec![(0x8000_0100, 0x8000_0200)]);
    let cheat = compile(&code(&[(0x0400_0104, 0x6000_0000), (0x0400_0300, 1)])).unwrap();
    let mut cheats = Cheats::new(vec![cheat], program);
    let mut told = 0;
    for _ in 0..3 {
        cheats.run(&mem, |_| told += 1);
    }
    assert_eq!(told, 1);
    assert_eq!(mem.get32(0x8000_0104), 0);
    assert_eq!(mem.get32(0x8000_0300), 1);
    // The other window of the same bytes is the program too.
    assert_eq!(run_with(&mem, Program(vec![(0x8000_0100, 0x8000_0200)]), &[(0x4200_0000, 0xC000_0000), (0x0400_0100, 1)]), vec![0xC000_0100]);
}

#[test]
fn code_types_that_run_code_are_refused() {
    assert_eq!(compile(&code(&[(0xC200_0100, 1), (0x6000_0000, 0)])), Err(Unsupported::CodeType(0xC2)));
    assert_eq!(compile(&code(&[(0x4600_0000, 0)])), Err(Unsupported::CodeType(0x46)));
    assert_eq!(compile(&code(&[(0x8000_0000, 0)])), Err(Unsupported::CodeType(0x80)));
    assert_eq!(compile(&code(&[(0x4800_1000, 0)])), Err(Unsupported::CodeType(0x48)), "Gecko registers");
    let mut fill = code(&[]);
    fill.to_fill = true;
    assert_eq!(compile(&fill), Err(Unsupported::ToFill));
}

#[test]
fn end_of_list_stops_the_code() {
    let mem = Fake::new();
    run(&mem, &[(0xF000_0000, 0), (0x0400_0000, 1)]);
    assert_eq!(mem.get32(0x8000_0000), 0);
}

#[test]
fn each_cheat_starts_with_its_own_state() {
    let mem = Fake::new();
    let a = compile(&code(&[(0x2000_0010, 1), (0x4200_0000, 0x8000_2000)])).unwrap();
    let b = compile(&code(&[(0x0400_0020, 3)])).unwrap();
    Cheats::new(vec![a, b], Program::default()).run(&mem, |_| {});
    assert_eq!(mem.get32(0x8000_0020), 3);
}

#[test]
fn string_write_of_length_zero_takes_no_data_line() {
    let mem = Fake::new();
    run(&mem, &[(0x0600_0400, 0), (0x0400_0500, 7)]);
    assert_eq!(mem.get32(0x8000_0400), 0);
    assert_eq!(mem.get32(0x8000_0500), 7, "the next line is a code, not data");
}

#[test]
fn string_write_of_length_zero_inside_the_program_writes_nothing_and_is_not_told() {
    let mem = Fake::new();
    let wrote = run_with(&mem, Program(vec![(0x8000_0100, 0x8000_0200)]), &[(0x0600_0104, 0)]);
    assert_eq!(wrote, Vec::<u32>::new());
}

#[test]
fn string_write_of_exactly_eight_bytes_takes_one_line() {
    let mem = Fake::new();
    run(&mem, &[(0x0600_0400, 8), (0x0102_0304, 0x0506_0708), (0x0400_0500, 7)]);
    assert_eq!(mem.get32(0x8000_0404), 0x0506_0708);
    assert_eq!(mem.get32(0x8000_0500), 7);
}

#[test]
fn string_write_with_a_huge_length_is_refused() {
    assert_eq!(compile(&code(&[(0x0600_0400, 0xFFFF_FFFF), (0, 0)])), Err(Unsupported::Truncated));
}

#[test]
fn string_write_with_a_huge_length_and_no_data_is_refused() {
    assert_eq!(compile(&code(&[(0x0600_0400, 0xFFFF_FFFF)])), Err(Unsupported::Truncated));
}

#[test]
fn string_write_past_the_end_of_memory_writes_nothing() {
    let mem = Fake::new();
    run(&mem, &[(0x0600_FFFC, 8), (0x0102_0304, 0x0506_0708)]);
    assert!(mem.0.borrow().iter().all(|&b| b == 0));
}

// The fake has one 64 KiB block at 0x80000000, so a high half of 0x8001 (po) or 0x8200 (ba, of
// which codes use only the top 7 bits) is outside it.
#[test]
fn reset_sets_ba_and_po_high_halves() {
    let mem = Fake::new();
    run(&mem, &[(0xE000_0000, 0x8200_0000), (0x0400_0010, 1), (0x1400_0020, 2)]);
    assert_eq!(mem.get32(0x8000_0010), 0, "ba moved out of memory");
    assert_eq!(mem.get32(0x8000_0020), 2, "po left at the default");
    let mem = Fake::new();
    run(&mem, &[(0xE000_0000, 0x0000_8001), (0x0400_0010, 1), (0x1400_0020, 2)]);
    assert_eq!(mem.get32(0x8000_0010), 1, "ba left at the default");
    assert_eq!(mem.get32(0x8000_0020), 0, "po moved out of memory");
}

// As the handler: E0 with zero halves ends the conditions and leaves ba and po alone.
#[test]
fn reset_with_zero_halves_keeps_ba_and_po() {
    let mem = Fake::new();
    run(&mem, &[(0x4A00_0000, 0x8000_3000), (0x2000_0000, 1), (0xE000_0000, 0), (0x1400_0020, 2)]);
    assert_eq!(mem.get32(0x8000_3020), 2);
    assert_eq!(mem.get32(0x8000_0020), 0);
}

#[test]
fn endif_sets_ba_and_po_high_halves() {
    let mem = Fake::new();
    run(&mem, &[(0x2000_0010, 0), (0xE200_0001, 0x0000_8001), (0x0400_0010, 1), (0x1400_0020, 2)]);
    assert_eq!(mem.get32(0x8000_0010), 1);
    assert_eq!(mem.get32(0x8000_0020), 0, "po moved out of memory");
}

#[test]
fn endif_with_a_count_past_the_depth_closes_everything() {
    let mem = Fake::new();
    run(&mem, &[(0x2000_0010, 1), (0x2000_0010, 1), (0xE200_00FF, 0), (0x0400_0020, 9)]);
    assert_eq!(mem.get32(0x8000_0020), 9);
}

#[test]
fn sixty_four_nested_conditions_inside_a_failed_one_stay_off() {
    let mem = Fake::new();
    let mut lines = vec![(0x2000_0010, 1)]; // does not hold
    lines.extend(std::iter::repeat_n((0x2000_0010, 0), 64)); // hold, but inside the failed one
    lines.extend(std::iter::repeat_n((0xE200_0001, 0), 64));
    lines.push((0x0400_0020, 9)); // still inside the first condition
    run(&mem, &lines);
    assert_eq!(mem.get32(0x8000_0020), 0);
}

#[test]
fn deep_nesting_that_all_holds_runs() {
    let mem = Fake::new();
    let mut lines: Vec<(u32, u32)> = std::iter::repeat_n((0x2000_0010, 0), 100).collect();
    lines.push((0x0400_0020, 9));
    run(&mem, &lines);
    assert_eq!(mem.get32(0x8000_0020), 9);
}

#[test]
fn sixteen_bit_fill_writes_count_halves_from_po() {
    let mem = Fake::new();
    run(&mem, &[(0x4A00_0000, 0x8000_1000), (0x1200_0010, 0x0002_BEEF)]);
    assert_eq!(mem.get32(0x8000_1010), 0xBEEF_BEEF);
    assert_eq!(mem.r16(0x8000_1014), 0xBEEF);
    assert_eq!(mem.r16(0x8000_1016), 0);
}

#[test]
fn fill_running_past_the_end_of_memory_writes_nothing() {
    let mem = Fake::new();
    run(&mem, &[(0x0200_FFFC, 0x0002_BEEF), (0x0000_FFFE, 0x0003_00AA)]);
    assert!(mem.0.borrow().iter().all(|&b| b == 0));
}

#[test]
fn eight_bit_fill_ignores_the_middle_byte() {
    let mem = Fake::new();
    run(&mem, &[(0x0000_0100, 0x0000_FF12)]);
    assert_eq!(mem.get32(0x8000_0100), 0x1200_0000);
}

#[test]
fn address_bit_24_reaches_the_upper_half_of_the_offset() {
    let mem = Fake::new();
    // 05xxxxxx: a 32-bit write with offset bit 24 set, so ba + 0x01000000 is outside memory.
    run(&mem, &[(0x0500_0100, 1)]);
    assert!(mem.0.borrow().iter().all(|&b| b == 0));
}

#[test]
fn compare_ops_on_32_bits() {
    let mem = Fake::new();
    mem.set32(0x8000_0010, 5);
    for (ty, value, holds) in [(0x2200_0010, 4, true), (0x2400_0010, 4, true), (0x2400_0010, 5, false), (0x2600_0010, 6, true), (0x2600_0010, 5, false)] {
        mem.set32(0x8000_0020, 0);
        run(&mem, &[(ty, value), (0x0400_0020, 1)]);
        assert_eq!(mem.get32(0x8000_0020) == 1, holds, "{ty:08X} {value}");
    }
}

#[test]
fn condition_on_memory_outside_ram_does_not_hold() {
    let mem = Fake::new();
    run(&mem, &[(0x4200_0000, 0x9000_0000), (0x2200_0000, 1), (0xE000_0000, 0x8000_0000), (0x0400_0020, 9)]);
    assert_eq!(mem.get32(0x8000_0020), 9, "reset after the failed condition");
    let mem = Fake::new();
    run(&mem, &[(0x4200_0000, 0x9000_0000), (0x2200_0000, 1), (0x4200_0000, 0x8000_0000), (0x0400_0020, 9)]);
    assert_eq!(mem.get32(0x8000_0020), 0);
}

#[test]
fn ba_range_check() {
    let mem = Fake::new();
    run(&mem, &[(0xCE00_0000, 0x8000_8001), (0x0400_0010, 1), (0xE200_0001, 0), (0xCE00_0000, 0x8001_8002), (0x0400_0014, 2)]);
    assert_eq!(mem.get32(0x8000_0010), 1);
    assert_eq!(mem.get32(0x8000_0014), 0);
}

#[test]
fn unknown_base_source_is_refused() {
    assert_eq!(compile(&code(&[(0x4203_0000, 0)])), Err(Unsupported::CodeType(0x42)));
    assert_eq!(compile(&code(&[(0x4220_0000, 0)])), Err(Unsupported::CodeType(0x42)), "T of 2");
}

#[test]
fn a_code_with_no_lines_compiles_and_does_nothing() {
    let mem = Fake::new();
    run(&mem, &[]);
    assert!(mem.0.borrow().iter().all(|&b| b == 0));
}

fn writes(lines: &[(u32, u32)]) -> bool {
    writes_program(&compile(&code(lines)).unwrap(), &Program(vec![(0x8000_0100, 0x8000_0200)]))
}

#[test]
fn writes_into_the_program_known_from_the_code() {
    assert!(writes(&[(0x0400_0104, 0x6000_0000)]));
    assert!(writes(&[(0x0200_00FE, 0x0001_0000)]), "a fill running into it");
    assert!(writes(&[(0x0000_01FF, 0)]));
    assert!(writes(&[(0x0600_0180, 4), (0x6000_0000, 0)]));
    assert!(writes(&[(0x4400_0000, 0x104)]), "a store of ba");
    assert!(writes(&[(0x2000_0010, 1), (0x0400_0104, 0), (0xE200_0001, 0)]), "even inside a condition");
    assert!(writes(&[(0x4200_0000, 0x9000_0000), (0xE000_0000, 0x8000_8000), (0x0400_0104, 0)]), "E0 sets ba again");
    assert!(writes(&[(0x0400_0103, 0)]), "aligned down to 0x80000100");
    assert!(writes(&[(0x4200_0000, 0xC000_0000), (0xE000_0000, 0xC000_0000), (0x0400_0104, 0)]), "the other window");
}

#[test]
fn writes_not_known_from_the_code_or_outside_the_program() {
    assert!(!writes(&[(0x0400_0200, 0)]));
    assert!(!writes(&[(0x0000_00FF, 0)]));
    assert!(!writes(&[(0x0600_0104, 0)]), "length 0");
    assert!(!writes(&[(0x1400_0104, 0)]), "from po");
    assert!(!writes(&[(0x4200_0000, 0x8000_0000), (0x0400_0104, 0)]), "ba set by the code");
    assert!(!writes(&[(0x4000_0000, 0x8000_0040), (0x0400_0104, 0)]), "ba loaded from memory");
    assert!(!writes(&[(0xF000_0000, 0), (0x0400_0104, 0)]), "after the end");
    assert!(!writes(&[(0x2000_0104, 0)]), "a condition only reads");
}
