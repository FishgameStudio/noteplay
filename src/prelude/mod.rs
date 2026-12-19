#![doc = include_str!("./README.md")]
pub use crate::Error;
pub use crate::core::*;
pub use crate::midi::*;
pub use crate::soundfont::*;
pub use crate::utils::*;

#[cfg(feature = "songs")]
pub use crate::songs::*;

#[cfg(feature = "sf2")]
pub use crate::builtin_sf2::*;

#[cfg(feature = "midi-convert")]
pub use crate::midi_convert::*;
