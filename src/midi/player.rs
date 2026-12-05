//! Player for deserialized structure.
use crate::core::note_player::NotePlayer;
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
                for (_, duration, _, _) in notes {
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
#[derive(Debug)]
pub struct MidiPlayer;

impl MidiPlayer {
    /// Play a Midi struct synchronously.
    /// Block current thread until finish.
    /// Notes are played for 95% of their specified duration to add a short articulation gap
    /// without shifting event start times.
    ///
    /// # Panics
    /// If the [`Midi`] is invalid or the [`NotePlayer`] didn't be initialized soundfont.
    ///
    /// # Example
    /// ```no_run
    /// # use noteplay::core::{NotePlayer, Tempo};
    /// # use noteplay::midi::{Midi, MidiPlayer};
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let mut player = NotePlayer::new()?;
    /// let song = Midi::with_tempo(Tempo::new_unchecked(120.0));
    /// MidiPlayer::play(&song, &mut player);
    /// # Ok(())
    /// # }
    /// ```
    pub fn play(midi: &Midi, np: &mut NotePlayer) {
        ////// VALIDATION //////

        assert!(
            midi.tempo.get_tempo() > 0.0 && midi.tempo.get_tempo().is_finite(),
            "Tempo is invalid: '{}' is not a valid BPM number",
            midi.tempo.get_tempo(),
        );
        assert!(
            np.synth.is_ready(),
            "Synthesizer not ready for the note player"
        );

        for (idx, event) in midi.events.iter().enumerate() {
            match event {
                Event::Normal { notes, delta_beat } => {
                    assert!(
                        delta_beat.is_finite() && *delta_beat >= 0.0,
                        "Delta beat is invalid: event at index {idx} is invalid"
                    );
                    for (_, duration, _, velocity) in notes {
                        assert!(
                            duration.is_finite() && *duration >= 0.0,
                            "Note duration is invalid"
                        );
                        assert!(
                            (0..=127).contains(velocity),
                            "'{}' is not a valid velocity: event at index {idx} is invalid",
                            velocity
                        );
                    }
                }
                Event::TempoChange { tempo } => {
                    assert!(
                        tempo.get_tempo().is_finite() && tempo.get_tempo() > 0.0,
                        "Tempo change is invalid: event at index {idx} is invalid"
                    );
                }
            }
        }

        ////// PLAYBACK //////

        let mut sec_per_beat = midi.get_spb().as_secs_f32();

        for event in &midi.events {
            match event {
                Event::Normal { notes, delta_beat } => {
                    // wait delta beats
                    let wait_sec = Duration::from_secs_f32(delta_beat * sec_per_beat);
                    NotePlayer::rest(wait_sec);

                    for (freq, dur_beat, timbre, velocity) in notes {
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
    }

    /// Loop play a Midi struct synchronously.
    /// Block current thread until finish.
    /// Notes are played for 95% of their specified duration to add a short articulation gap
    /// without shifting event start times.
    ///
    /// # Panics
    /// If the Midi is invalid.
    ///
    /// # Example
    /// ```no_run
    /// # use noteplay::core::{NotePlayer, Tempo};
    /// # use noteplay::midi::{Midi, MidiPlayer};
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let mut player = NotePlayer::new()?;
    /// let song = Midi::with_tempo(Tempo::new_unchecked(120.0));
    /// MidiPlayer::loop_play(&song, &mut player);
    /// # }
    /// ```
    pub fn loop_play(midi: &Midi, np: &mut NotePlayer) -> ! {
        loop {
            Self::play(midi, np);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{articulated_duration_beats, remaining_playback_beats};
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
                notes: vec![(Frequency::new_unchecked(440.0), 4.0, Timbre::Default, 90)],
                delta_beat: 0.0,
            },
            Event::Normal {
                notes: vec![(Frequency::new_unchecked(880.0), 0.5, Timbre::Default, 90)],
                delta_beat: 1.0,
            },
        ];

        assert!((remaining_playback_beats(&events) - 2.8).abs() < 1e-5);
    }
}
