//! Binary deserializer.

use crate::Error;
use crate::core::Frequency;
use crate::core::types::Tempo;
use crate::midi::types::{Bytes, Event, HEADER_LEN, MAGIC, Midi, VERSION};
use crate::midi::{AUTHOR_LEN, COPYRIGHT_LEN, FixedString, MidiMeta, Note, SONG_NAME_LEN};
use crate::soundfont::Timbre;

use std::io::{Cursor, Read};

/// Deserialize binary which serialized with function [`serialize`](crate::midi::serialize).
///
/// # Errors
/// If the format is invalid.
///
/// # Examples
/// ```
/// # use noteplay::midi::deserialize;
/// # fn main() {
/// let bytes = Vec::new();
/// assert!(deserialize(&bytes).is_err());
/// # }
/// ```
pub fn deserialize(bin: &Bytes) -> Result<Midi, Error> {
    #[inline]
    fn error(msg: &str) -> Result<!, Error> {
        Err(Error::InvalidData(msg.to_string()))
    }
    #[inline]
    const fn remaining(r: &Cursor<&Bytes>) -> usize {
        // Calculates that how many remaining bytes
        // are there after the cursor.
        r.get_ref().len().saturating_sub(r.position() as usize)
    }

    if bin.len() < HEADER_LEN {
        error("Binary too short")?;
    }

    let mut r = Cursor::new(bin);
    // Magic number
    let mut magic = [0u8; 4];
    r.read_exact(&mut magic)?;
    if magic != MAGIC {
        error("not a QMid file")?;
    }
    // Version
    let mut version_buf = [0u8; 2];
    r.read_exact(&mut version_buf)?;
    let version = u16::from_le_bytes(version_buf);
    if version != VERSION {
        error("Version mismatch")?;
    }
    // Tempo BPM
    let mut tempo_buf = [0u8; 4];
    r.read_exact(&mut tempo_buf)?;
    let tempo = f32::from_le_bytes(tempo_buf);
    if tempo < 0.0 {
        error(&format!("Invalid tempo: {tempo}"))?;
    }
    // Event count
    let mut event_cnt_buf = [0u8; 4];
    r.read_exact(&mut event_cnt_buf)?;
    let event_count = u32::from_le_bytes(event_cnt_buf);
    if event_count as usize > remaining(&r) {
        error("Event count exceeds remaining binary data")?;
    }
    // Song name
    let mut song_name_buf = [0u8; SONG_NAME_LEN * 4];
    r.read_exact(&mut song_name_buf)?;
    let song_name = FixedString::<SONG_NAME_LEN>::from_le_bytes(&song_name_buf)?;
    // Copyright
    let mut copyright_buf = [0u8; COPYRIGHT_LEN * 4];
    r.read_exact(&mut copyright_buf)?;
    let copyright = FixedString::<COPYRIGHT_LEN>::from_le_bytes(&copyright_buf)?;
    // Author
    let mut author_buf = [0u8; AUTHOR_LEN * 4];
    r.read_exact(&mut author_buf)?;
    let author = FixedString::<AUTHOR_LEN>::from_le_bytes(&author_buf)?;

    let mut events = Vec::with_capacity(event_count as usize);
    for _ in 0..event_count {
        let mut event_type_buf = [0u8; 1];
        r.read_exact(&mut event_type_buf)?;
        let event_type = u8::from_le_bytes(event_type_buf);
        match event_type {
            0 => {
                // Normal event
                // Delta
                let mut delta_buf = [0u8; 4];
                r.read_exact(&mut delta_buf)?;
                let delta_beat = f32::from_le_bytes(delta_buf);
                if !delta_beat.is_finite() || delta_beat < 0.0 {
                    error(&format!("Invalid delta beat: {delta_beat}"))?;
                }

                // Note count.
                let mut note_cnt_buf = [0u8; 4];
                r.read_exact(&mut note_cnt_buf)?;
                let note_count = u32::from_le_bytes(note_cnt_buf);
                if (note_count as usize).saturating_mul(16) > remaining(&r) {
                    error("Note count exceeds remaining binary data")?;
                }

                // Notes
                let mut notes: Vec<Note> = Vec::with_capacity(note_count as usize);
                for _ in 0..note_count {
                    // Frequency
                    let mut freq_buf = [0u8; 4];
                    r.read_exact(&mut freq_buf)?;
                    let freq = f32::from_le_bytes(freq_buf);

                    // Duration (beat)
                    let mut dur_buf = [0u8; 4];
                    r.read_exact(&mut dur_buf)?;
                    let dur = f32::from_le_bytes(dur_buf);
                    if !dur.is_finite() || dur < 0.0 {
                        error(&format!("Invalid note duration: {dur}"))?;
                    }

                    // Timbre
                    let mut timbre_buf = [0u8; 4];
                    r.read_exact(&mut timbre_buf)?;
                    let t = i32::from_le_bytes(timbre_buf);
                    let timbre = Timbre::try_from(t).map_err(|_| Error::UnknownTimbreNum(t))?;

                    // Velocity
                    let mut velocity_buf = [0u8; 4];
                    r.read_exact(&mut velocity_buf)?;
                    let velocity = i32::from_le_bytes(velocity_buf);
                    if !(0..=127).contains(&velocity) {
                        error(&format!("Invalid velocity: {velocity}"))?;
                    }

                    notes.push(Note(Frequency::new(freq)?, dur, timbre, velocity));
                }
                events.push(Event::Normal { notes, delta_beat });
            }
            1 => {
                // Tempo changes
                // Tempo
                let mut tempo_buf = [0u8; 4];
                r.read_exact(&mut tempo_buf)?;
                let tempo = f32::from_le_bytes(tempo_buf);

                events.push(Event::TempoChange {
                    tempo: Tempo::new(tempo)?,
                });
            }
            other => error(&format!(
                "Invalid enumeration number of an event type: {other}"
            ))?,
        }
    }

    Ok(Midi {
        tempo: Tempo::new(tempo)?,
        events,
        meta: MidiMeta {
            song_name: Some(song_name).filter(|s| !s.is_all_null()),
            author: Some(author).filter(|s| !s.is_all_null()),
            copyright: Some(copyright).filter(|s| !s.is_all_null()),
        },
    })
}
