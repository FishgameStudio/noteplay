//! Traits for this module, and some public implementations.

use crate::midi::Note;

/// Provides a conversion of frequency to midi key.
pub trait NoteToMidiKey {
    /// Provides a conversion of frequency to midi key.
    /// This implementation must provide
    /// # Examples
    /// ```
    /// # use noteplay::prelude::{Note, Frequency, Timbre, NoteToMidiKey};
    /// let note = Note(Frequency::new(440.0).unwrap(), 1.0, Timbre::Default, 100);
    /// assert_eq!(note.key(), 69);
    /// ```
    fn key(&self) -> i32;
}
impl NoteToMidiKey for Note {
    fn key(&self) -> i32 {
        crate::soundfont::types::freq_to_midi(self.0.get_freq())
    }
}
