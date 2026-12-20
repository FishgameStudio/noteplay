//! Player for deserialized structure.
use crate::Error;
use crate::core::Frequency;
use crate::core::note_player::NotePlayer;
use crate::midi::Note;
use crate::midi::types::{Event, Midi};
use std::time::Duration;

const NOTE_DURATION_FACTOR: f32 = 0.95;

fn articulated_duration_beats(duration_beats: f32) -> f32 {
    duration_beats * NOTE_DURATION_FACTOR
}

fn remaining_playback_beats(events: &[Event]) -> f32 {
    let mut elapsed_beats = 0.0_f32;
    let mut latest_note_end = 0.0_f32;

    for event in events {
        match event {
            Event::Normal { notes, delta_beat } => {
                elapsed_beats += delta_beat;
                for Note(_, duration, _, _) in notes {
                    let end = elapsed_beats + articulated_duration_beats(*duration);
                    latest_note_end = latest_note_end.max(end);
                }
            }
            Event::TempoChange { .. } => {
                // Tempo changes don't yield notes.
            }
        }
    }
    (latest_note_end - elapsed_beats).max(0.0)
}

/// `QMid` player
#[derive(Debug, Clone, Copy)]
pub struct MidiPlayer;

impl MidiPlayer {
    /// Play a Midi struct synchronously.
    /// Block current thread until finish.
    /// Notes are played for 95% of their specified duration to add a short articulation gap
    /// without shifting event start times.
    ///
    /// # Errors
    /// If the [`Midi`] is invalid or the [`NotePlayer`] didn't be initialized soundfont.
    ///
    /// # Panics
    /// If some erroneous values occurred during the playback.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::core::{NotePlayer, Tempo};
    /// # use noteplay::midi::{Midi, MidiPlayer};
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let mut player = NotePlayer::new()?;
    /// let song = Midi::with_tempo(Tempo::new(120.0)?);
    /// MidiPlayer::play(&song, &mut player)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn play(midi: &Midi, np: &mut NotePlayer) -> Result<(), Error> {
        ////// VALIDATION //////

        midi.validate(Some(np))?;

        ////// PLAYBACK //////

        // The first note always fails to trigger,
        // so play a "warm-up dummy note" to make it ready.
        np.play_freq_async(
            // SAFETY: 440.0 is a valid frequency.
            unsafe { Frequency::new_unchecked(440.0) },
            Duration::from_secs_f32(0.0),
            0,
        );

        let mut sec_per_beat = midi.get_spb().as_secs_f32();

        for event in &midi.events {
            match event {
                Event::Normal { notes, delta_beat } => {
                    // wait delta beats
                    let wait_sec = Duration::from_secs_f32(delta_beat * sec_per_beat);
                    NotePlayer::rest(wait_sec);

                    for Note(freq, dur_beat, timbre, velocity) in notes {
                        // duration
                        let dur_sec = Duration::from_secs_f32(
                            articulated_duration_beats(*dur_beat) * sec_per_beat,
                        );
                        // timbre
                        np.set_timbre(*timbre);
                        assert!(
                            0 <= *velocity && *velocity <= 127,
                            "'{}' is not a valid velocity",
                            *velocity
                        );
                        // play it
                        np.play_freq_async(*freq, dur_sec, *velocity);
                    }
                }
                Event::TempoChange { tempo } => {
                    // Update global SPB
                    sec_per_beat = tempo.get_spb().as_secs_f32();
                }
            }
        }

        NotePlayer::rest(Duration::from_secs_f32(
            remaining_playback_beats(&midi.events) * sec_per_beat,
        ));

        Ok(())
    }

    /// Loop play a Midi struct synchronously.
    /// Block current thread until finish.
    /// Notes are played for 95% of their specified duration to add a short articulation gap
    /// without shifting event start times.
    ///
    /// # Errors
    /// If the [`Midi`] is invalid or the [`NotePlayer`] didn't be initialized soundfont.
    ///
    /// # Panics
    /// If the Midi is invalid.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::core::{NotePlayer, Tempo};
    /// # use noteplay::midi::{Midi, MidiPlayer};
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let mut player = NotePlayer::new()?;
    /// let song = Midi::with_tempo(Tempo::new(120.0)?);
    /// MidiPlayer::loop_play(&song, &mut player)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn loop_play(midi: &Midi, np: &mut NotePlayer) -> Result<!, Error> {
        loop {
            Self::play(midi, np)?;
        }
    }
}

#[cfg(test)]
// SAFETY: these are unit tests and UBs may cause test failure.
#[allow(clippy::undocumented_unsafe_blocks)]
mod tests {
    use super::{articulated_duration_beats, remaining_playback_beats};
    use crate::prelude::*;
    use crate::{core::Frequency, midi::types::Event, soundfont::Timbre};

    #[test]
    fn note_articulation_shortens_duration_without_changing_beats() {
        assert!((articulated_duration_beats(1.0) - 0.95).abs() < 1e-5);
        assert!((articulated_duration_beats(0.5) - 0.475).abs() < 1e-5);
    }

    #[test]
    fn playback_wait_includes_notes_that_outlast_later_events() {
        let events = [
            Event::Normal {
                notes: vec![Note(
                    unsafe { Frequency::new_unchecked(440.0) },
                    4.0,
                    Timbre::Default,
                    90,
                )],
                delta_beat: 0.0,
            },
            Event::Normal {
                notes: vec![Note(
                    unsafe { Frequency::new_unchecked(880.0) },
                    0.5,
                    Timbre::Default,
                    90,
                )],
                delta_beat: 1.0,
            },
        ];

        assert!((remaining_playback_beats(&events) - 2.8).abs() < 1e-5);
    }
}
