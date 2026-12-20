#![deny(
    missing_docs,
    missing_abi,
    non_snake_case,
    non_ascii_idents,
    non_camel_case_types,
    non_upper_case_globals,
    unsafe_op_in_unsafe_fn,
    unused_must_use,
    trivial_casts,
    trivial_numeric_casts,
    missing_copy_implementations,
    missing_debug_implementations,
    missing_unsafe_on_extern,
    unused_import_braces,
    unused_qualifications,
    clippy::undocumented_unsafe_blocks
)]
#![warn(
    clippy::float_cmp,
    clippy::if_not_else,
    clippy::needless_borrow,
    clippy::redundant_closure_for_method_calls,
    clippy::unused_self,
    clippy::useless_let_if_seq,
    clippy::match_wildcard_for_single_variants,
    clippy::same_name_method,
    clippy::self_named_module_files,
    rustdoc::broken_intra_doc_links,
    rustdoc::invalid_html_tags,
    clippy::all,
    clippy::nursery,
    clippy::pedantic,
    rustdoc::missing_crate_level_docs,
    explicit_outlives_requirements,
    clippy::dbg_macro,
    clippy::todo,
    clippy::unimplemented,
    clippy::semicolon_if_nothing_returned,
    clippy::doc_markdown,
    clippy::must_use_candidate,
    clippy::missing_const_for_fn,
    clippy::cargo,
    clippy::exit,
    clippy::mem_forget,
    clippy::missing_panics_doc,
    clippy::missing_safety_doc
)]
#![allow(
    // this lint always reports falsely
    clippy::redundant_pub_crate,
    // number casts
    // I think these are annoying!
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::multiple_crate_versions,
    // This lint generates a strange suggestion
    clippy::assert_is_empty,
)]

//! # Noteplay: musical notes, arrangements, and playback for Rust
//!
//! `noteplay` converts scientific-pitch notation and frequencies into audio,
//! provides beat-based MIDI-like event structures, and serializes arrangements
//! in its compact `QMid` binary format.
//!
//! ## Main capabilities
// NOTE: Do not add modules in optional features, e.g. builtin_sf2.
//!
//! - The [`mod@core`] module provides implementation of underlying playback behaviors.
//! - The [`mod@midi`] module provides implementation of types, `QMid` file serialization &
//!   deserialization, `QMid` playback and playback handles.
//! - The [`mod@utils`] module provides some helpful utilities to use this project more
//!   conveniently.
//! - The [`mod@soundfont`] module provides core loader of `SoundFont 2` files.
//! - The [`mod@prelude`] module provides quick re-exports for commonly used items.
//!
//! ## Quick example
//!
//! ```no_run
//! // Play a built-in song
//! use noteplay::prelude::*;
//!
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let mut np = NotePlayer::new()?;
//!     np.set_soundfont_from_bytes(TIMGM6MB)?;
//!     MidiPlayer::play(&SILENT_NIGHT.to_runtime()?, &mut np);
//!     Ok(())
//! }
//! ```
//!
//! ## Feature selection
//!
//! | Cargo feature | Adds |
//! | --- | --- |
//! | `songs` | Ready-made `MidiRaw` songs through [`mod@songs`] |
//! | `sf2` | The bundled `TIMGM6MB` `SoundFont` through [`mod@builtin_sf2`] |
//! | `midi-convert` | Enables conversion between `QMid` and the standard Midi format. |
//! | `full` | Enables all features |
//!
//! View the [crate documentation](https://docs.rs/noteplay/latest/noteplay) here.
//!

#[doc = include_str!("../README.md")]
#[cfg(doctest)]
pub struct ReadmeDoctests;

#[cfg(feature = "sf2")]
pub mod builtin_sf2;
#[cfg(feature = "midi-convert")]
pub mod midi_convert;
#[cfg(feature = "songs")]
pub mod songs;

pub mod core;
pub mod midi;
pub mod prelude;
pub mod soundfont;
pub mod utils;

/// Top-level error type for this crate.
///
/// This error type is returned by all fallible public functions in the crate.
/// Use pattern matching to inspect variants, or [`source()`](std::error::Error::source)
/// to access the underlying cause.
///
/// # Examples
/// ```
/// # use noteplay::{Error};
/// # const fn do_something() -> Result<(), Error> {
/// #     Err(Error::InvalidFloat(1.0))
/// # }
/// # fn main() {
/// match do_something() {
///     Ok(_) => {}
///     Err(Error::Io(e)) => { eprintln!("IO Error: {e}") }
///     Err(Error::ParseInt(e)) => { eprintln!("Error when parsing integers: {e}") }
///     Err(e) => { eprintln!("Other error: {e}") }
/// }
/// # }
/// ```
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Failed to do IO operations.
    #[error("IO Error: {0}")]
    Io(#[from] std::io::Error),
    /// Failed to parse an integer.
    #[error("Error while parsing an integer: {0}")]
    ParseInt(#[from] std::num::ParseIntError),
    /// Failed to parse a floating point number.
    #[error("Error while parsing a floating point number: {0}")]
    ParseFloat(#[from] std::num::ParseFloatError),
    /// The provided floating point number didn't meet the requirements.
    #[error("The provided floating point number didn't meet the requirements: {0}")]
    InvalidFloat(f32),
    /// Invalid data provided.
    #[error("Invalid data provided: {0}")]
    InvalidData(String),
    /// Failed to open device default sink.
    #[error("Failed to open device default sink: {0}")]
    OpenDefaultSink(#[from] rodio::DeviceSinkError),
    /// Bad root octave.
    #[error("Bad root octave: {0}")]
    BadRootOctave(i32),
    /// Invalid chord format.
    #[error("Invalid chord format: {0}")]
    InvalidChord(String),
    /// Unknown chord suffix.
    #[error("Unknown chord suffix: {0}")]
    UnknownChordSuffix(String),
    /// Failed to create a synthesizer.
    #[error("Failed to create a synthesizer: {0}")]
    SynthesizerCreation(#[from] rustysynth::SynthesizerError),
    /// Failed to create a new sound font.
    #[error("Failed to create a new sound font: {0}")]
    SoundFontCreation(#[from] rustysynth::SoundFontError),
    /// Try to apply default timbre while soundfont processing.
    #[error("Try to apply default timbre while soundfont processing")]
    TryToApplyDefaultTimbre,
    /// Unknown timbre identifier number while deserializing.
    #[error("Unknown timbre identifier number while deserializing: {0}")]
    UnknownTimbreNum(i32),
    /// `FixedString` parse error
    #[error("FixedString parse error: {0}")]
    FixedStringParseError(#[from] midi::FixedStringParseError),
    /// Failed to merge two midis.
    #[error("Failed to merge two midis: {0}")]
    MergeMidi(String),
    /// Assertion that not a normal event failed.
    #[error("Assertion that not a normal event failed")]
    NotNormalEvent,
    /// Encountered a Default timbre while midi conversion.
    #[cfg(feature = "midi-convert")]
    #[error("encountered default timbre during MIDI conversion (event index {0})")]
    DefaultTimbreInMidiConversion(usize),
    /// Bad midi.
    #[error("Bad midi: {0}")]
    BadMidi(String), // the `String` is the reason.
    /// Stop a playback when it is not playing.
    #[error("Stop a playback when it is not playing")]
    InopportuneStop,
    /// Out of range.
    #[error("Out of range")]
    OutOfRange,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_try_to_apply_default_timbre_display() {
        let e = Error::TryToApplyDefaultTimbre;
        assert_eq!(
            e.to_string(),
            "Try to apply default timbre while soundfont processing"
        );
    }
}
