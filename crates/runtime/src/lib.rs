//! Runtime support for recompiled code: guest CPU state, guest memory, and the helpers the
//! generated Rust calls for anything more involved than a register move.

pub mod clock;
pub mod cpu;
pub mod mem;
pub mod ps;
pub mod table;

pub use cpu::{Cpu, Registers};
pub use mem::Mem;
pub use ps::Ps;
pub use table::{GuestFn, install_functions, lookup_function};
