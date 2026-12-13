//! The Starship launcher: settings, input remapping and game-file selection for the
//! recompiled game. Everything it shows and plays (fonts, artwork, interface pieces, sound
//! effects, music) is read from the player's own game files; it has nothing of its own, so it
//! asks for the game folder with system dialogs first and only opens once it can draw itself
//! from the game.

pub mod app;
pub mod assets;
pub mod audio;
pub mod capture;
#[cfg(test)]
mod click_tests;
pub use sb4_formats as formats;
pub mod gamefiles;
pub mod jukebox;
pub mod monitors;
pub mod pages;
pub mod state;
pub mod ui;
pub mod util;
