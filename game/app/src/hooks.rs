//! Guest functions replaced by native code for SB4E01. The recompiler routes each address listed
//! as a `hook` in `sb4.cfg` to the `hle_<name>` function here; the translated original stays
//! available as `orig_fn_<address>`.

use sb4_hw::report::{self, GuestArgs};
use sb4_hw::sched;
use sb4_runtime::Cpu;

unsafe extern "Rust" {
    safe fn orig_fn_805b5af0(c: &mut Cpu);
    safe fn orig_fn_805b5cf0(c: &mut Cpu);
}

/// Save context: run the original, then note which host thread can resume this context.
#[unsafe(no_mangle)]
pub fn hle_os_save_context(c: &mut Cpu) {
    let context = c.r[3];
    orig_fn_805b5af0(c);
    sched::context_saved(context);
}

/// Load context: a thread switch (or the return from an interrupt handler).
#[unsafe(no_mangle)]
pub fn hle_os_load_context(c: &mut Cpu) {
    sched::load_context(c);
}

/// Init context: a new thread is being set up in this block.
#[unsafe(no_mangle)]
pub fn hle_os_init_context(c: &mut Cpu) {
    let context = c.r[3];
    orig_fn_805b5cf0(c);
    sched::context_initialized(context);
}

/// The game's debug print: `(format, ...)`.
#[unsafe(no_mangle)]
pub fn hle_os_report(c: &mut Cpu) {
    let text = report::format(c.mem, c.r[3], &mut GuestArgs::new(c, 4));
    if sb4_hw::diag::verbosity() >= 2 {
        eprint!("[game @{:08x}] {text}", c.lr);
    } else {
        eprint!("[game] {text}");
    }
    if !text.ends_with('\n') {
        eprintln!();
    }
}

/// The game's fatal error: `(file, line, format, ...)`.
#[unsafe(no_mangle)]
pub fn hle_os_panic(c: &mut Cpu) {
    let file = c.mem.read_cstr(c.r[3], 256);
    let line = c.r[4];
    let text = report::format(c.mem, c.r[5], &mut GuestArgs::new(c, 6));
    panic!("the game reported a fatal error at {file}:{line}: {text}");
}
