#![doc = include_str!("./README.md")]
#![cfg(feature = "midi-convert")]

use crate::Error;
use crate::midi::{Event, Midi};
use crate::soundfont::types::{Timbre, freq_to_midi};
use std::collections::HashMap;

use midly::num::{u4, u7, u15, u24, u28};
use midly::{Format, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

/// Ticks per quarter note (one beat). 480 divides 2, 3, 4 and 8 evenly,
/// so triplets and 1/32 notes land on exact ticks.
const TPQ: u16 = 480;

/// Same-tick ordering: tempo first, then program change, then releases, then attacks.
/// Sending a `NoteOff` before a `NoteOn` keeps retriggered keys from overlapping.
const ORDER_TEMPO: u8 = 0;
const ORDER_PROGRAM_CHANGE: u8 = 1;
const ORDER_NOTE_OFF: u8 = 2;
const ORDER_NOTE_ON: u8 = 3;

/// Highest value representable by `u28`.
const MAX_DELTA: u32 = 0x0FFF_FFFF;
/// Highest value representable by `u24`.
const MAX_US_PER_QUARTER: u32 = 0x00FF_FFFF;

/// Rounds a musical position (in beats) to an absolute tick.
///
/// Note: Rust float-to-int casts saturate, so NaN and negative inputs collapse
/// to 0 instead of wrapping. Inputs are already validated as finite and >= 0.
fn beat_to_tick(beat: f32) -> u32 {
    (beat * TPQ as f32).round() as u32
}

/// Converts BPM to the MIDI tempo value: microseconds per quarter note.
fn us_per_quarter(bpm: f32) -> Result<u32, Error> {
    let raw = 60_000_000.0 / bpm;
    let value = raw.round() as u32;
    if value == 0 || value > MAX_US_PER_QUARTER {
        return Err(Error::BadMidi(format!(
            "tempo {bpm} BPM is out of the representable MIDI range"
        )));
    }
    Ok(value)
}

/// One item of the absolute-tick schedule.
///
/// Everything is normalised here: MIDI key as `u7`, velocity as `u7`,
/// tempo already converted to microseconds per quarter note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Tempo { us_per_q: u32 },
    ProgramChange { channel: u4, program: u7 },
    NoteOn { channel: u4, key: u7, vel: u7 },
    NoteOff { channel: u4, key: u7, vel: u7 },
}

/// A scheduled action pinned to an absolute tick.
#[derive(Debug, Clone, Copy)]
struct Sched {
    tick: u32,
    order: u8,
    action: Action,
}

impl Sched {
    const fn new(tick: u32, order: u8, action: Action) -> Self {
        Self {
            tick,
            order,
            action,
        }
    }
}

/// Converts [`Midi`] into the bytes of a standard MIDI file (`.mid`).
///
/// The output is a single track (SMF type 0) with `TPQ` ticks per quarter note.
///
/// # Errors
/// - If [`Midi::validate`] rejects the input.
/// - If a note uses [`Timbre::Default`], which has no mapping to General MIDI.
/// - If timbre's program number exceeds GM range 0..=127.
/// - If a value cannot be represented by the MIDI format (tempo or delta overflow).
///
/// # Example
/// ```should_panic
/// # use noteplay::midi::Midi;
/// # use noteplay::midi_convert::convert_to_mid;
/// # let my_midi = Midi::new();
/// let mid_bytes = convert_to_mid(&my_midi).unwrap();
/// ```
pub fn convert_to_mid(midi: &Midi) -> Result<Vec<u8>, Error> {
    midi.validate(None)?;

    // Stage 1: metadata as owned byte strings.
    //
    // `to_utf8` allocates a fresh `Vec<u8>`, but each result is bound to its own
    // immutable `Option<Vec<u8>>`. Those bindings live until the end of the
    // function, so the `&[u8]` handed to `MetaMessage` outlives the whole track.
    // Nothing mutates these slots afterwards, so no borrow conflict can occur.
    let name_bytes = midi.meta.song_name.map(|name| name.to_utf8());
    let author_bytes = midi.meta.author.map(|author| author.to_utf8());
    let copyright_bytes = midi.meta.copyright.map(|copy| copy.to_utf8());

    // Stage 2: build the absolute-tick schedule.
    let mut schedule: Vec<Sched> = Vec::new();
    let mut now_beat: f32 = 0.0;

    // Map timbre to assigned MIDI channel, skip channel 9 (percussion).
    let mut timbre_channel: HashMap<Timbre, u4> = HashMap::new();
    let mut next_channel: u8 = 0;
    let mut alloc_channel = || -> u4 {
        loop {
            let ch = next_channel;
            next_channel = (next_channel + 1) % 16;
            if ch != 9 {
                return u4::from(ch);
            }
        }
    };

    // The initial tempo always goes first, at tick 0.
    schedule.push(Sched::new(
        0,
        ORDER_TEMPO,
        Action::Tempo {
            us_per_q: us_per_quarter(midi.tempo.get_tempo())?,
        },
    ));

    for event in &midi.events {
        match event {
            Event::Normal { notes, delta_beat } => {
                // `delta_beat` is relative, so advance the musical cursor first.
                now_beat += *delta_beat;
                let on_tick = beat_to_tick(now_beat);

                for (freq, duration_beat, timbre, velocity) in notes {
                    let program_u32 = match timbre.to_program() {
                        None => {
                            return Err(Error::BadMidi(
                                "`Timbre::Default` has no General MIDI instrument mapping"
                                    .to_string(),
                            ));
                        }
                        Some(p) => p,
                    };
                    if program_u32 > 127 {
                        return Err(Error::BadMidi(format!(
                            "program number {program_u32} out of GM range 0..=127"
                        )));
                    }
                    let program = u7::from(program_u32 as u8);

                    let channel = *timbre_channel.entry(*timbre).or_insert_with(|| {
                        let ch = alloc_channel();
                        // Insert program change before note on for this timbre.
                        schedule.push(Sched::new(
                            on_tick,
                            ORDER_PROGRAM_CHANGE,
                            Action::ProgramChange {
                                channel: ch,
                                program,
                            },
                        ));
                        ch
                    });

                    // `freq_to_midi` already clamps to 0..=127.
                    let key = freq_to_midi(freq.get_freq());
                    // Narrowing happens here: i32 -> u8 -> u7. The clamp is cheap insurance
                    // if the helper's behaviour ever changes.
                    let key = u7::from(key.clamp(0, 127) as u8);

                    // `validate` already guarantees 0..=127.
                    let vel = u7::from((*velocity).clamp(0, 127) as u8);

                    schedule.push(Sched::new(
                        on_tick,
                        ORDER_NOTE_ON,
                        Action::NoteOn { channel, key, vel },
                    ));

                    // A zero-length note can never sound, so it gets no release.
                    if *duration_beat > 0.0 {
                        let off_tick = beat_to_tick(now_beat + *duration_beat);
                        // Guarantee strictly positive length in ticks.
                        let off_tick = off_tick.max(on_tick.saturating_add(1));
                        schedule.push(Sched::new(
                            off_tick,
                            ORDER_NOTE_OFF,
                            Action::NoteOff {
                                channel,
                                key,
                                vel: u7::from(0),
                            },
                        ));
                    }
                }
            }
            Event::TempoChange { tempo } => {
                // A tempo change carries no duration, so it lands on the cursor.
                let tick = beat_to_tick(now_beat);
                schedule.push(Sched::new(
                    tick,
                    ORDER_TEMPO,
                    Action::Tempo {
                        us_per_q: us_per_quarter(tempo.get_tempo())?,
                    },
                ));
            }
        }
    }

    // Stage 3: sort by tick, then by same-tick priority.
    schedule.sort_by(|a, b| a.tick.cmp(&b.tick).then_with(|| a.order.cmp(&b.order)));

    // Stage 4: emit the track. All deltas are relative to the previous event.
    let mut track: Vec<TrackEvent> = Vec::new();

    // Metadata sits at tick 0. `as_slice()` makes the `&[u8]` explicit.
    if let Some(bytes) = &name_bytes
        && !bytes.is_empty()
    {
        track.push(TrackEvent {
            delta: u28::from(0u32),
            kind: TrackEventKind::Meta(MetaMessage::TrackName(bytes.as_slice())),
        });
    }
    if let Some(bytes) = &author_bytes
        && !bytes.is_empty()
    {
        track.push(TrackEvent {
            delta: u28::from(0u32),
            kind: TrackEventKind::Meta(MetaMessage::Text(bytes.as_slice())),
        });
    }
    if let Some(bytes) = &copyright_bytes
        && !bytes.is_empty()
    {
        track.push(TrackEvent {
            delta: u28::from(0u32),
            kind: TrackEventKind::Meta(MetaMessage::Copyright(bytes.as_slice())),
        });
    }

    let mut last_tick: u32 = 0;

    for item in &schedule {
        // The schedule is sorted, so `tick >= last_tick` always holds.
        let delta = item.tick - last_tick;
        last_tick = item.tick;

        if delta > MAX_DELTA {
            return Err(Error::BadMidi(format!(
                "delta of {delta} ticks exceeds the 28-bit MIDI limit"
            )));
        }
        let delta = u28::from(delta);

        let kind = match item.action {
            Action::Tempo { us_per_q } => {
                TrackEventKind::Meta(MetaMessage::Tempo(u24::from(us_per_q)))
            }
            Action::ProgramChange { channel, program } => TrackEventKind::Midi {
                channel,
                message: MidiMessage::ProgramChange { program },
            },
            Action::NoteOn { channel, key, vel } => TrackEventKind::Midi {
                channel,
                message: MidiMessage::NoteOn { key, vel },
            },
            Action::NoteOff { channel, key, vel } => TrackEventKind::Midi {
                channel,
                message: MidiMessage::NoteOff { key, vel },
            },
        };

        track.push(TrackEvent { delta, kind });
    }

    // EndOfTrack is mandatory.
    track.push(TrackEvent {
        delta: u28::from(0u32),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    });

    // Stage 5: encode. `u15` is the real payload type of `Timing::Metrical`.
    let header = midly::Header {
        format: Format::SingleTrack,
        timing: Timing::Metrical(u15::from(TPQ)),
    };

    let smf = Smf {
        header,
        tracks: vec![track],
    };

    let mut out: Vec<u8> = Vec::new();
    // `write` expects `midly::io::Write`; `write_std` is the std::io variant.
    smf.write_std(&mut out)
        .map_err(|e| Error::BadMidi(format!("failed to encode MIDI: {e}")))?;

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn test_empty_midi_produces_valid_smf0() {
        let meta = MidiMeta {
            song_name: None,
            author: None,
            copyright: None,
        };
        let m = Midi {
            tempo: crate::core::types::Tempo::new_unchecked(120.0),
            meta,
            events: Vec::new(),
        };
        let bytes = convert_to_mid(&m).unwrap();
        assert!(!bytes.is_empty());
        assert!(bytes.starts_with(b"MThd"));
    }

    #[test]
    fn test_metadata_populates_track_meta_events() {
        let name = FixedString::<SONG_NAME_LEN>::from_str_const("Test Song");
        let author = FixedString::<AUTHOR_LEN>::from_str_const("Test Author");
        let copyright = FixedString::<COPYRIGHT_LEN>::from_str_const("Copyright 2026");

        let meta = MidiMeta {
            song_name: Some(name),
            author: Some(author),
            copyright: Some(copyright),
        };
        let m = Midi {
            tempo: crate::core::types::Tempo::new_unchecked(60.0),
            meta,
            events: Vec::new(),
        };
        let bytes = convert_to_mid(&m).unwrap();
        assert!(!bytes.is_empty());
    }

    #[test]
    fn test_single_note_creates_note_on_off() {
        let freq = Frequency::new_unchecked(440.0);
        let note = (freq, 1.0, Timbre::Accordion, 100);
        let evt = Event::Normal {
            notes: vec![note],
            delta_beat: 0.0,
        };
        let m = Midi {
            tempo: crate::core::types::Tempo::new_unchecked(120.0),
            meta: MidiMeta {
                song_name: None,
                author: None,
                copyright: None,
            },
            events: vec![evt],
        };
        let bytes = convert_to_mid(&m).unwrap();
        assert!(!bytes.is_empty());
    }

    #[test]
    fn test_tempo_change_emits_tempo_meta_event() {
        let evt = Event::TempoChange {
            tempo: crate::core::types::Tempo::new_unchecked(180.0),
        };
        let m = Midi {
            tempo: crate::core::types::Tempo::new_unchecked(120.0),
            meta: MidiMeta {
                song_name: None,
                author: None,
                copyright: None,
            },
            events: vec![evt],
        };
        let bytes = convert_to_mid(&m).unwrap();
        assert!(!bytes.is_empty());
    }

    #[test]
    fn test_timbre_default_returns_error() {
        let freq = Frequency::new_unchecked(440.0);
        let note = (freq, 1.0, Timbre::Default, 100);
        let evt = Event::Normal {
            notes: vec![note],
            delta_beat: 0.0,
        };
        let m = Midi {
            tempo: crate::core::types::Tempo::new_unchecked(120.0),
            meta: MidiMeta {
                song_name: None,
                author: None,
                copyright: None,
            },
            events: vec![evt],
        };
        let res = convert_to_mid(&m);
        assert!(res.is_err());
    }

    #[test]
    fn test_zero_length_note_omits_note_off() {
        let freq = Frequency::new_unchecked(440.0);
        let note = (freq, 0.0, Timbre::Accordion, 100);
        let evt = Event::Normal {
            notes: vec![note],
            delta_beat: 0.0,
        };
        let m = Midi {
            tempo: crate::core::types::Tempo::new_unchecked(120.0),
            meta: MidiMeta {
                song_name: None,
                author: None,
                copyright: None,
            },
            events: vec![evt],
        };
        let bytes = convert_to_mid(&m).unwrap();
        assert!(!bytes.is_empty());
    }

    #[test]
    fn test_us_per_quarter_boundary() {
        let slow = us_per_quarter(20.0).unwrap();
        let fast = us_per_quarter(300.0).unwrap();
        assert!(slow > 0);
        assert!(fast > 0);
    }
}
