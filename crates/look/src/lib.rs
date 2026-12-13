//! The launcher's look, shared with the game: the game's own fonts, window frames, buttons and
//! pictures read from the player's files ([`assets`], [`gamefiles`]), drawn with egui as the
//! launcher's controls ([`ui`]), and the pieces of its settings pages the game's VR options
//! reuse ([`page`]), so both show the same thing in the same way.

pub use sb4_formats as formats;

pub mod assets;
pub mod gamefiles;
pub mod jukebox;
pub mod page;
pub mod ui;
pub mod util;
