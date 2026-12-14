//! Sound for the recompiled game.
//!
//! - [`dac`]: the audio program the game uploads to the DSP (the "DAC" program of Nintendo's
//!   Zelda family), run at a high level: its mail protocol, voice parameter blocks, sample
//!   decoding and resampling, volume ramps, the main, auxiliary and reverb mixes, and the output
//!   buffers the game hands to the audio interface.
//! - [`output`]: plays the audio interface's samples on the host (WASAPI shared mode on its own
//!   thread), resampled to the device's rate with a little give so the game's clock and the
//!   device's clock can drift apart without gaps.
//!   One-shot sounds (the settings menu's) are mixed in after that, with [`output::Output::play`].
//!   The Wii Remote's own speaker is a second, small input of the same output.
//! - [`wav`]: writes the same samples to a file, for checking runs that play no sound.
//!
//! The program's behaviour follows Dolphin's high-level implementation of the same program
//! (`Source/Core/Core/HW/DSPHLE/UCodes/Zelda.cpp`, GPL-2.0-or-later), ported to Rust.

pub mod dac;
pub mod output;
mod resample;
mod speaker;
pub mod voices;
#[cfg(windows)]
mod wasapi;
pub mod wav;

pub use resample::Resampler;
