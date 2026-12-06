//! Definition of the struct [`PlayHandle`].

use crate::Error;
use crate::midi::{Event, Midi, Note};
use std::cmp::Ordering;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

/// Playback state of a [`PlayHandle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayState {
    /// Playback is stopped. The position is usually reset, and no time advances.
    Stopped,
    /// Playback is active. [`PlayHandle::advance`] will consume events and move the position.
    Playing,
    /// Playback is suspended. Time does not advance, but active notes keep ringing.
    Paused,
}

/// An action sent from [`PlayHandle`] to the synthesizer.
#[derive(Debug, Clone)]
pub enum NoteAction {
    /// Start a note.
    NoteOn(Note),
    /// Release a note.
    NoteOff(Note),
}

/// A callback for receiving note actions.
pub type ActionCallback = Box<dyn Fn(NoteAction) + Send + 'static>;

/// An event with its absolute beat position in the timeline.
#[derive(Debug, Clone)]
struct TimedEvent {
    /// Absolute beat position at which this event occurs.
    at_beat: f32,
    /// The wrapped original event.
    event: Event,
}

/// A note that has started and waits for its release time.
#[derive(Debug, Clone)]
struct PendingNote {
    /// Absolute beat position when this note should be released.
    end_beat: f32,
    /// The note to release.
    note: Note,
}

struct Inner {
    state: PlayState,
    play_loop: bool,
    pos: f32,
    current_bpm: f32,
    timeline: Vec<TimedEvent>,
    event_ptr: usize,
    pending_notes: Vec<PendingNote>,
    exit: bool,
}

/// A handle type that precisely controls playback progress.
#[derive(Clone)]
pub struct PlayHandle {
    inner: Arc<(Mutex<Inner>, Condvar)>,
    callback: Arc<Mutex<Option<ActionCallback>>>,
}

impl PlayHandle {
    /// Create a new [`PlayHandle`] object,
    /// and bind to a reference of a [`Midi`] object.
    #[must_use]
    pub fn new(source: &Midi) -> Self {
        let mut timeline = Vec::new();
        let mut now = 0.0;
        let init_bpm = source.tempo.get_tempo();

        for ev in &source.events {
            match ev {
                Event::Normal { delta_beat, .. } => {
                    now += delta_beat;
                }
                Event::TempoChange { .. } => {}
            }
            timeline.push(TimedEvent {
                at_beat: now,
                event: ev.clone(),
            });
        }

        let inner = Inner {
            state: PlayState::Stopped,
            play_loop: false,
            pos: 0.0,
            current_bpm: init_bpm,
            timeline,
            event_ptr: 0,
            pending_notes: Vec::new(),
            exit: false,
        };

        let inner = Arc::new((Mutex::new(inner), Condvar::new()));
        // 修复：显式标注 Option 类型
        let callback: Arc<Mutex<Option<ActionCallback>>> = Arc::new(Mutex::new(None));

        let worker_inner = Arc::clone(&inner);
        let worker_cb = Arc::clone(&callback);

        thread::spawn(move || {
            const TICK_SEC: f32 = 0.005;
            let tick = Duration::from_secs_f32(TICK_SEC);

            loop {
                let (lock, cv) = &*worker_inner;
                let mut guard = lock.lock().unwrap();

                while guard.state != PlayState::Playing && !guard.exit {
                    guard = cv.wait(guard).unwrap();
                }
                if guard.exit {
                    break;
                }

                let delta_beat = TICK_SEC * guard.current_bpm / 60.0;
                let end_beat = guard.pos + delta_beat;
                let mut actions = Vec::new();

                while guard.event_ptr < guard.timeline.len() {
                    let at_beat = guard.timeline[guard.event_ptr].at_beat;
                    if at_beat > end_beat {
                        break;
                    }
                    let event = guard.timeline[guard.event_ptr].event.clone();
                    match event {
                        Event::Normal { notes, .. } => {
                            for note in notes {
                                actions.push(NoteAction::NoteOn(note));
                                guard.pending_notes.push(PendingNote {
                                    end_beat: at_beat + note.1,
                                    note,
                                });
                            }
                        }
                        Event::TempoChange { tempo } => {
                            guard.current_bpm = tempo.get_tempo();
                        }
                    }
                    guard.event_ptr += 1;
                }

                guard.pending_notes.retain(|p| {
                    if p.end_beat <= end_beat {
                        actions.push(NoteAction::NoteOff(p.note));
                        false
                    } else {
                        true
                    }
                });

                guard.pos = end_beat;

                if guard.event_ptr >= guard.timeline.len() {
                    if guard.play_loop {
                        guard.event_ptr = 0;
                        guard.pos = 0.0;
                    } else {
                        guard.state = PlayState::Stopped;
                    }
                }

                drop(guard);

                if let Some(cb) = &*worker_cb.lock().unwrap() {
                    for a in actions {
                        cb(a);
                    }
                }

                thread::sleep(tick);
            }
        });

        Self { inner, callback }
    }

    /// Assign a callback to receive note actions from background playback.
    pub fn set_callback<F>(&mut self, f: F)
    where
        F: Fn(NoteAction) + Send + 'static,
    {
        *self.callback.lock().unwrap() = Some(Box::new(f));
    }

    /// Enable loop playback.
    pub fn enable_loop_playback(&mut self) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap();
        g.play_loop = true;
    }

    /// Disable loop playback.
    pub fn disable_loop_playback(&mut self) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap();
        g.play_loop = false;
    }

    /// Get if it is playing.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        let (lock, _) = &*self.inner;
        lock.lock().unwrap().state == PlayState::Playing
    }

    /// Get if it is paused.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        let (lock, _) = &*self.inner;
        lock.lock().unwrap().state == PlayState::Paused
    }

    /// Pause playing.
    /// # Errors
    /// If it is not playing.
    pub fn pause(&mut self) -> Result<(), Error> {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap();
        if g.state != PlayState::Playing {
            return Err(Error::InopportuneStop);
        }
        g.state = PlayState::Paused;
        drop(g);
        Ok(())
    }

    /// Resume from paused state.
    /// # Errors
    /// If it is not paused.
    pub fn resume(&mut self) -> Result<(), Error> {
        let (lock, cv) = &*self.inner;
        let mut g = lock.lock().unwrap();
        if g.state != PlayState::Paused {
            return Err(Error::InopportuneStop);
        }
        g.state = PlayState::Playing;
        drop(g);
        cv.notify_one();
        Ok(())
    }

    /// Reset position and event pointer, keep state unchanged.
    pub fn reset(&mut self) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap();
        g.pos = 0.0;
        g.event_ptr = 0;
        g.pending_notes.clear();
    }

    /// Seek to a specific beat position.
    /// # Errors
    /// If beat index is negative.
    pub fn seek(&mut self, beat_index: f32) -> Result<(), Error> {
        if beat_index < 0.0 {
            return Err(Error::OutOfRange);
        }
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap();
        g.pos = beat_index;

        g.event_ptr = g
            .timeline
            .binary_search_by(|item| {
                if item.at_beat < beat_index {
                    Ordering::Less
                } else {
                    Ordering::Greater
                }
            })
            .unwrap_or_else(|idx| idx);

        g.pending_notes.clear();
        drop(g);
        Ok(())
    }

    /// Stop playback and reset position.
    pub fn stop_reset(&mut self) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap();
        g.state = PlayState::Stopped;
        g.pos = 0.0;
        g.event_ptr = 0;
        g.pending_notes.clear();
    }

    /// Get current position in beats.
    #[must_use]
    pub fn get_current_pos(&self) -> f32 {
        let (lock, _) = &*self.inner;
        lock.lock().unwrap().pos
    }

    /// Start playback from the current position.
    pub fn play(&mut self) {
        let (lock, cv) = &*self.inner;
        let mut g = lock.lock().unwrap();
        if g.state == PlayState::Stopped {
            g.pos = 0.0;
            g.event_ptr = 0;
            g.pending_notes.clear();
        }
        g.state = PlayState::Playing;
        drop(g);
        cv.notify_one();
    }

    /// Advance the timeline by `dt_sec` seconds, return note actions.
    /// This is still kept for manual pump mode compatibility.
    pub fn advance(&mut self, dt_sec: f32) -> Vec<NoteAction> {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap();
        if g.state != PlayState::Playing {
            return Vec::new();
        }
        let delta_beat = dt_sec * g.current_bpm / 60.0;
        let end_beat = g.pos + delta_beat;
        let mut actions = Vec::new();

        while g.event_ptr < g.timeline.len() {
            let at_beat = g.timeline[g.event_ptr].at_beat;
            if at_beat > end_beat {
                break;
            }
            let event = g.timeline[g.event_ptr].event.clone();
            match event {
                Event::Normal { notes, .. } => {
                    for note in notes {
                        actions.push(NoteAction::NoteOn(note));
                        g.pending_notes.push(PendingNote {
                            end_beat: at_beat + note.1,
                            note,
                        });
                    }
                }
                Event::TempoChange { tempo } => {
                    g.current_bpm = tempo.get_tempo();
                }
            }
            g.event_ptr += 1;
        }

        g.pending_notes.retain(|p| {
            if p.end_beat <= end_beat {
                actions.push(NoteAction::NoteOff(p.note));
                false
            } else {
                true
            }
        });

        g.pos = end_beat;

        if g.event_ptr >= g.timeline.len() {
            if g.play_loop {
                g.event_ptr = 0;
                g.pos = 0.0;
            } else {
                g.state = PlayState::Stopped;
            }
        }
        actions
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    fn test_note() -> Note {
        (Frequency::new_unchecked(440.0), 1.0, Timbre::Default, 90)
    }

    #[test]
    fn normal_event_new_default() {
        let e = NormalEvent::new();
        assert!(e.notes.is_empty());
        assert_eq!(e.delta_beat, 0.0);
        assert_eq!(NormalEvent::default(), e);
    }

    #[test]
    fn normal_event_with_delta_beat() {
        let e = NormalEvent::with_delta_beat(2.5);
        assert_eq!(e.delta_beat, 2.5);
    }

    #[test]
    fn normal_event_with_notes() {
        let n = test_note();
        let e = NormalEvent::with_notes(vec![n]);
        assert_eq!(e.notes.len(), 1);
    }

    #[test]
    fn normal_event_to_event() {
        let e = NormalEvent::with_delta_beat(1.0).to_event();
        assert!(matches!(e, Event::Normal { .. }));
    }

    #[test]
    fn event_new() {
        let e = Event::new();
        let normal = e.get_normal().unwrap();
        assert!(normal.notes.is_empty());
    }

    #[test]
    fn event_get_normal_ok_err() {
        let normal_ev = Event::with_delta_beat(1.0);
        assert!(normal_ev.get_normal().is_ok());

        let tempo_ev = Event::TempoChange {
            tempo: Tempo::new_unchecked(120.0),
        };
        assert!(matches!(tempo_ev.get_normal(), Err(Error::NotNormalEvent)));
    }

    #[test]
    fn midi_basic_constructors() {
        let m = Midi::new();
        assert!(m.events.is_empty());

        let m = Midi::with_tempo(Tempo::new_unchecked(120.0));
        assert_eq!(m.tempo.get_tempo(), 120.0);

        let ev = Event::with_delta_beat(1.0);
        let m = Midi::with_events(vec![ev]);
        assert_eq!(m.events.len(), 1);
    }

    #[test]
    fn midi_transposed() {
        let base_freq = 440.0;
        let m = Midi {
            tempo: Tempo::new_unchecked(120.0),
            events: vec![Event::Normal {
                notes: vec![(
                    Frequency::new_unchecked(base_freq),
                    1.0,
                    Timbre::Default,
                    90,
                )],
                delta_beat: 0.0,
            }],
            meta: MidiMeta::new(),
        };
        let raised = m.transposed(12);
        let freq = raised.events[0].get_normal_unchecked().notes[0]
            .0
            .get_freq();
        assert!((freq - 880.0).abs() < 0.001);
    }

    #[test]
    fn midi_get_spb() {
        let m = Midi::with_tempo(Tempo::new_unchecked(60.0));
        let spb = m.get_spb();
        assert_eq!(spb.as_secs_f32(), 1.0);
    }

    #[test]
    fn midi_validate_ok() {
        let m = Midi {
            tempo: Tempo::new_unchecked(120.0),
            events: vec![
                Event::Normal {
                    notes: vec![test_note()],
                    delta_beat: 1.0,
                },
                Event::TempoChange {
                    tempo: Tempo::new_unchecked(80.0),
                },
            ],
            meta: MidiMeta::new(),
        };
        assert!(m.validate(None).is_ok());
    }

    #[test]
    fn midi_validate_bad_tempo() {
        let m = Midi::with_tempo(Tempo::new_unchecked(0.0));
        assert!(m.validate(None).is_err());
    }

    #[test]
    fn midi_validate_bad_velocity() {
        let m = Midi {
            tempo: Tempo::new_unchecked(120.0),
            events: vec![Event::Normal {
                notes: vec![(Frequency::new_unchecked(440.0), 1.0, Timbre::Default, 130)],
                delta_beat: 1.0,
            }],
            meta: MidiMeta::new(),
        };
        assert!(m.validate(None).is_err());
    }

    #[test]
    fn semi2freq_a4() {
        let f = semi2freq(0);
        assert!((f.get_freq() - 440.0).abs() < 0.001);
    }

    #[test]
    fn normal_event_raw_to_runtime() {
        let raw = NormalEventRaw {
            notes: &[RawNote(0, 1.0, Timbre::Default, 90)],
            delta_beat: 0.5,
        };
        let runtime = raw.to_runtime();
        assert_eq!(runtime.notes.len(), 1);
        assert_eq!(runtime.delta_beat, 0.5);
    }

    #[test]
    fn event_raw_to_runtime_normal() {
        let raw = EventRaw::Normal {
            notes: &[RawNote(0, 1.0, Timbre::Default, 90)],
            delta_beat: 1.0,
        };
        let runtime = raw.to_runtime();
        assert!(matches!(runtime, Event::Normal { .. }));
    }

    #[test]
    fn event_raw_to_runtime_tempo() {
        let raw = EventRaw::TempoChange {
            tempo: Tempo::new_unchecked(100.0),
        };
        let runtime = raw.to_runtime();
        assert!(matches!(runtime, Event::TempoChange { .. }));
    }

    #[test]
    fn midi_raw_to_runtime() {
        let raw = MidiRaw {
            tempo: 120.0,
            events: &[EventRaw::with_delta_beat(1.0)],
            meta: MidiMeta::new(),
        };
        let runtime = raw.to_runtime();
        assert_eq!(runtime.tempo.get_tempo(), 120.0);
        assert_eq!(runtime.events.len(), 1);
    }

    #[test]
    fn midi_meta_default() {
        let meta = MidiMeta::new();
        assert!(meta.song_name.is_none());
        assert!(meta.copyright.is_none());
        assert!(meta.author.is_none());
    }
}
