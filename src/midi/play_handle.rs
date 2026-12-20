//! Definition of the struct [`PlayHandle`].
//!
//! [`PlayHandle`] is a complete MIDI player. It owns the timeline scheduler,
//! the `SoundFont` synthesizer and the audio output device, so calling
//! [`PlayHandle::play`] starts audible playback directly.
//!
//! The audio callback of the OS is the authoritative clock: the timeline is
//! advanced inside [`Iterator::next`] of the internal [`Source`], one render
//! block at a time. There is no polling thread and therefore no clock drift.

use crate::Error;
use crate::midi::traits::NoteToMidiKey;
use crate::midi::{Event, Midi, Note};
use crate::soundfont::loader::load_soundfont_from_bytes;
use crate::soundfont::types::Timbre;
use crate::soundfont::types::freq_to_midi;
use rodio::source::Source;
use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, SampleRate};
use rustysynth::{Synthesizer, SynthesizerSettings};
use std::cmp::Ordering;
use std::num::NonZero;
use std::sync::{Arc, Mutex};

/// The MIDI command byte for a program change.
const CMD_PROGRAM_CHANGE: i32 = 0xC0;
/// Number of channels a [`Synthesizer`] supports.
const CHANNEL_SLOTS: usize = 16;

#[inline]
fn articulated_duration_beats(duration_beats: f32) -> f32 {
    duration_beats * 0.95
}

const fn timbre_to_channel(_timbre: Timbre) -> i32 {
    0
}

/// Playback state of a [`PlayHandle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayState {
    /// Playback is stopped. The position is reset, and no time advances.
    Stopped,
    /// Playback is active. The audio callback advances the timeline and renders sound.
    Playing,
    /// Playback is suspended. The output is silent, and no time advances.
    Paused,
}

/// An action produced while advancing the timeline.
#[derive(Debug, Clone, Copy)]
pub enum NoteAction {
    /// Start a note.
    NoteOn(Note),
    /// Release a note.
    NoteOff(Note),
}

/// An event with its absolute beat position in the timeline.
#[derive(Debug, Clone)]
struct TimedEvent {
    /// Absolute beat position at which this event occurs.
    at_beat: f32,
    /// The wrapped original event.
    event: Event,
}

/// A note that has started and is waiting for its release time.
#[derive(Debug, Clone)]
struct PendingNote {
    /// Absolute beat position when this note should be released.
    end_beat: f32,
    /// The note to release.
    note: Note,
    /// MIDI channel this note belongs to.
    channel: i32,
}
impl NoteToMidiKey for PendingNote {
    fn key(&self) -> i32 {
        freq_to_midi(self.note.0.get_freq())
    }
}

#[derive(Debug)]
struct Inner {
    state: PlayState,
    play_loop: bool,
    pos: f32,
    current_bpm: f32,
    timeline: Vec<TimedEvent>,
    event_ptr: usize,
    pending_notes: Vec<PendingNote>,
    /// Last program selected per channel, to avoid redundant program changes.
    program: [i32; CHANNEL_SLOTS],
    /// Reusable buffer for actions produced during a render block.
    scratch: Vec<NoteAction>,
    synth: Synthesizer,
    sample_rate: u32,
    block_size: usize,
}

impl Inner {
    /// Advance the timeline by `dt_sec` seconds and emit the resulting actions.
    fn advance_timeline(&mut self, dt_sec: f32, actions: &mut Vec<NoteAction>) {
        let delta_beat = dt_sec * self.current_bpm / 60.0;
        let end_beat = self.pos + delta_beat;

        while self.event_ptr < self.timeline.len() {
            let at_beat = self.timeline[self.event_ptr].at_beat;
            if at_beat > end_beat {
                break;
            }
            let event = self.timeline[self.event_ptr].event.clone();
            match event {
                Event::Normal { notes, .. } => {
                    for note in notes {
                        self.start_note(note, at_beat);
                        actions.push(NoteAction::NoteOn(note));
                    }
                }
                Event::TempoChange { tempo } => {
                    // A tempo change takes effect at the current beat, so its
                    // `at_beat` is the position of the event itself.
                    self.current_bpm = tempo.get_tempo();
                }
            }
            self.event_ptr += 1;
        }

        let mut i = 0;
        while i < self.pending_notes.len() {
            if self.pending_notes[i].end_beat <= end_beat {
                let pending = self.pending_notes.swap_remove(i);
                let key = freq_to_midi(pending.note.0.get_freq());
                self.synth.note_off(pending.channel, key);
                actions.push(NoteAction::NoteOff(pending.note));
            } else {
                i += 1;
            }
        }

        self.pos = end_beat;

        if self.event_ptr >= self.timeline.len() {
            if self.play_loop {
                self.rewind();
            } else {
                self.state = PlayState::Stopped;
            }
        }
    }

    /// Start one note, switching the program first when needed.
    fn start_note(&mut self, note: Note, at_beat: f32) {
        let timbre = note.2;
        let ch = timbre_to_channel(timbre);
        let slot = ch as usize;

        let program = timbre.to_program().unwrap().cast_signed();
        let program = program.clamp(0, 127);

        if self.program[slot] != program {
            self.program[slot] = program;
            self.synth
                .process_midi_message(ch, CMD_PROGRAM_CHANGE, program, 0);
        }

        let key = freq_to_midi(note.0.get_freq());
        let vel = note.3;
        self.synth.note_on(ch, key, vel);

        self.pending_notes.push(PendingNote {
            end_beat: at_beat + articulated_duration_beats(note.1),
            note,
            channel: ch,
        });
    }

    /// Reset the timeline to the start without touching the playback state.
    fn rewind(&mut self) {
        self.pos = 0.0;
        self.event_ptr = 0;
        self.pending_notes.clear();
        self.program = [-1; CHANNEL_SLOTS];
        self.synth.note_off_all(false);
    }

    /// Render one block of interleaved stereo samples.
    fn render_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = self.block_size;

        if self.state != PlayState::Playing {
            left[..len].fill(0.0);
            right[..len].fill(0.0);
            return;
        }

        let dt_sec = len as f32 / self.sample_rate as f32;
        let mut actions = std::mem::take(&mut self.scratch);
        actions.clear();
        self.advance_timeline(dt_sec, &mut actions);
        self.scratch = actions;

        self.synth.render(&mut left[..len], &mut right[..len]);
    }
}

/// The infinite [`Source`] handed to rodio.
///
/// It never returns `None`: silence is produced while the player is idle, so
/// the audio device keeps running and the source can be paused and resumed.
struct MidiSource {
    inner: Arc<Mutex<Inner>>,
    left: Vec<f32>,
    right: Vec<f32>,
    frames: usize,
    frame: usize,
    channel: usize,
    sample_rate: u32,
}

impl Iterator for MidiSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.frame >= self.frames {
            let mut guard = self.inner.lock().unwrap();
            guard.render_block(&mut self.left, &mut self.right);
            self.frames = guard.block_size;
            drop(guard);
            self.frame = 0;
            self.channel = 0;
        }

        let sample = if self.channel == 0 {
            self.left[self.frame]
        } else {
            self.right[self.frame]
        };

        self.channel += 1;
        if self.channel == 2 {
            self.channel = 0;
            self.frame += 1;
        }

        Some(sample)
    }
}

impl Source for MidiSource {
    fn current_span_len(&self) -> Option<usize> {
        // Channel count and sample rate never change.
        None
    }

    fn channels(&self) -> ChannelCount {
        NonZero::new(2).unwrap()
    }

    fn sample_rate(&self) -> SampleRate {
        NonZero::new(self.sample_rate).unwrap()
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

/// A complete MIDI player that renders audible sound.
///
/// Unlike a bare scheduler, this type owns the `SoundFont` synthesizer and the
/// audio output device. Dropping the handle stops playback.
#[derive(Debug)]
pub struct PlayHandle {
    inner: Arc<Mutex<Inner>>,
    /// Keeps the OS audio stream alive; dropping it ends playback.
    _device: MixerDeviceSink,
}

impl PlayHandle {
    /// Create a new [`PlayHandle`], bind it to a MIDI source and open the
    /// default audio output device.
    ///
    /// # Errors
    /// - If the `SoundFont` bytes cannot be parsed
    /// - If the synthesizer cannot be created
    /// - If there's no available audio devices.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let some_valid_sf2_bytes = &[0u8; 0];
    /// let handle = PlayHandle::new(&my_midi, some_valid_sf2_bytes).unwrap();
    /// ```
    pub fn new(source: &Midi, soundfont_bytes: &[u8]) -> Result<Self, Error> {
        let mut timeline = Vec::new();
        let mut now = 0.0;
        let init_bpm = source.tempo.get_tempo();

        for event in &source.events {
            if let Event::Normal { delta_beat, .. } = event {
                now += delta_beat;
            }
            timeline.push(TimedEvent {
                at_beat: now,
                event: event.clone(),
            });
        }

        let sf_arc = Arc::new(load_soundfont_from_bytes(soundfont_bytes)?);

        let settings = SynthesizerSettings::new(44_100);
        let synth = Synthesizer::new(&sf_arc, &settings)?;

        let sample_rate = synth.get_sample_rate() as u32;
        let block_size = synth.get_block_size();

        let inner = Inner {
            state: PlayState::Stopped,
            play_loop: false,
            pos: 0.0,
            current_bpm: init_bpm,
            timeline,
            event_ptr: 0,
            pending_notes: Vec::new(),
            program: [-1; CHANNEL_SLOTS],
            scratch: Vec::new(),
            synth,
            sample_rate,
            block_size,
        };

        let inner = Arc::new(Mutex::new(inner));

        let mut device = DeviceSinkBuilder::open_default_sink()?;
        device.log_on_drop(false);

        device.mixer().add(MidiSource {
            inner: Arc::clone(&inner),
            left: vec![0.0; block_size],
            right: vec![0.0; block_size],
            frames: 0,
            frame: 0,
            channel: 0,
            sample_rate,
        });

        Ok(Self {
            inner,
            _device: device,
        })
    }

    /// Enable loop playback. The timeline restarts when it reaches the end.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let mut player = PlayHandle::new(&my_midi, sf).unwrap();
    /// player.enable_loop_playback();
    /// player.play();
    /// ```
    pub fn enable_loop_playback(&mut self) {
        self.inner.lock().unwrap().play_loop = true;
    }

    /// Disable loop playback. Playback stops when the timeline ends.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let mut player = PlayHandle::new(&my_midi, sf).unwrap();
    /// player.enable_loop_playback();
    /// player.disable_loop_playback();
    /// ```
    pub fn disable_loop_playback(&mut self) {
        self.inner.lock().unwrap().play_loop = false;
    }

    /// Get whether playback is active.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let mut player = PlayHandle::new(&my_midi, sf).unwrap();
    /// player.play();
    /// assert!(player.is_playing());
    /// ```
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.inner.lock().unwrap().state == PlayState::Playing
    }

    /// Get whether playback is paused.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let mut player = PlayHandle::new(&my_midi, sf).unwrap();
    /// player.play();
    /// player.pause().unwrap();
    /// assert!(player.is_paused());
    /// ```
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.inner.lock().unwrap().state == PlayState::Paused
    }

    /// Pause playback. The output becomes silent and no time advances.
    ///
    /// # Errors
    /// Returns [`Error::InopportuneStop`] if playback is not running.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let mut player = PlayHandle::new(&my_midi, sf).unwrap();
    /// player.play();
    /// player.pause().unwrap();
    /// ```
    pub fn pause(&mut self) -> Result<(), Error> {
        let mut guard = self.inner.lock().unwrap();
        if guard.state != PlayState::Playing {
            return Err(Error::InopportuneStop);
        }
        guard.state = PlayState::Paused;
        guard.pending_notes.clear();
        guard.synth.note_off_all(false);
        drop(guard);
        Ok(())
    }

    /// Resume playback from the paused position.
    ///
    /// # Errors
    /// Returns [`Error::InopportuneStop`] if playback is not paused.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let mut player = PlayHandle::new(&my_midi, sf).unwrap();
    /// player.play();
    /// player.pause().unwrap();
    /// player.resume().unwrap();
    /// ```
    pub fn resume(&mut self) -> Result<(), Error> {
        let mut guard = self.inner.lock().unwrap();
        if guard.state != PlayState::Paused {
            return Err(Error::InopportuneStop);
        }
        guard.state = PlayState::Playing;
        drop(guard);
        Ok(())
    }

    /// Reset the position and the event pointer, keeping the current state.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let mut player = PlayHandle::new(&my_midi, sf).unwrap();
    /// player.play();
    /// player.reset();
    /// ```
    pub fn reset(&mut self) {
        self.inner.lock().unwrap().rewind();
    }

    /// Seek to a specific beat position.
    ///
    /// The playback state is preserved: seeking while playing continues from
    /// the new position, seeking while paused or stopped stays there.
    ///
    /// # Errors
    /// Returns [`Error::OutOfRange`] if `beat_index` is negative.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let mut player = PlayHandle::new(&my_midi, sf).unwrap();
    /// player.play();
    /// player.seek(4.0).unwrap();
    /// ```
    pub fn seek(&mut self, beat_index: f32) -> Result<(), Error> {
        if beat_index < 0.0 {
            return Err(Error::OutOfRange);
        }

        let mut guard = self.inner.lock().unwrap();
        guard.synth.note_off_all(false);
        guard.pending_notes.clear();
        guard.pos = beat_index;
        guard.event_ptr = guard
            .timeline
            .binary_search_by(|item| {
                if item.at_beat < beat_index {
                    Ordering::Less
                } else {
                    Ordering::Greater
                }
            })
            .unwrap_or_else(|index| index);
        drop(guard);
        Ok(())
    }

    /// Stop playback and reset the position.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let mut player = PlayHandle::new(&my_midi, sf).unwrap();
    /// player.play();
    /// player.stop_reset();
    /// ```
    pub fn stop_reset(&mut self) {
        let mut guard = self.inner.lock().unwrap();
        guard.state = PlayState::Stopped;
        guard.rewind();
    }

    /// Get the current position in beats.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let mut player = PlayHandle::new(&my_midi, sf).unwrap();
    /// player.play();
    /// let pos = player.get_current_pos();
    /// ```
    #[must_use]
    pub fn get_current_pos(&self) -> f32 {
        self.inner.lock().unwrap().pos
    }

    /// Start playback from the current position.
    ///
    /// If playback is stopped, it restarts from the beginning. If it is paused,
    /// it continues from the paused position.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let mut player = PlayHandle::new(&my_midi, sf).unwrap();
    /// player.play();
    /// ```
    pub fn play(&mut self) {
        let mut guard = self.inner.lock().unwrap();
        if guard.state == PlayState::Stopped {
            guard.rewind();
        }
        guard.state = PlayState::Playing;
    }

    /// Advance the timeline by `dt_sec` seconds and return the emitted actions.
    ///
    /// This is a manual pump for tests and offline inspection. It also drives
    /// the internal synthesizer, so do not call it while the audio device
    /// source is running; use [`PlayHandle::play`] and [`PlayHandle::seek`]
    /// instead.
    ///
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    ///
    /// # Examples
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::Midi;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let mut player = PlayHandle::new(&my_midi, sf).unwrap();
    /// player.play();
    /// let actions = player.advance(0.25);
    /// ```
    pub fn advance(&mut self, dt_sec: f32) -> Vec<NoteAction> {
        let mut guard = self.inner.lock().unwrap();
        if guard.state != PlayState::Playing {
            return Vec::new();
        }
        let mut actions = Vec::new();
        guard.advance_timeline(dt_sec, &mut actions);
        actions
    }
    /// Get the state enumeration.
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    /// # Example
    /// ```no_run
    /// # use noteplay::prelude::*;
    /// # let my_midi = Midi::default();
    /// # let sf = &[0u8; 0];
    /// let player = PlayHandle::new(&my_midi, sf).unwrap();
    /// let state = player.state(); // Stopped
    /// ```
    #[must_use]
    pub fn state(&self) -> PlayState {
        let guard = self.inner.lock().unwrap();
        guard.state
    }
}

#[cfg(test)]
// SAFETY: these are unit tests and UBs may cause test failure.
#[allow(clippy::undocumented_unsafe_blocks)]
mod tests {
    // todo: unit tests
}
