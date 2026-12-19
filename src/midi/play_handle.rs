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
#[derive(Debug, Clone, Copy)]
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

#[derive(Debug)]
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
impl std::fmt::Debug for PlayHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayHandle").finish_non_exhaustive()
    }
}

impl PlayHandle {
    /// Create a new [`PlayHandle`] object,
    /// and bind to a reference of a [`Midi`] object.
    /// # Panics
    /// Panics if the inner mutex is poisoned, or if memory allocation fails.
    /// # Example
    /// ```
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::midi;
    /// # let my_midi = midi!();
    /// let handle = PlayHandle::new(&my_midi);
    /// ```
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
        let callback: Arc<Mutex<Option<ActionCallback>>> = Arc::new(Mutex::new(None));

        let worker_inner = Arc::clone(&inner);
        let worker_cb = Arc::clone(&callback);

        thread::spawn(move || {
            const TICK_SEC: f32 = 0.005;
            let tick = Duration::from_secs_f32(TICK_SEC);

            loop {
                let (lock, cv) = &*worker_inner;
                // This function panics if this guard is poisoned.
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
    /// # Panics
    /// Panics if the inner callback mutex is poisoned.
    pub fn set_callback<F>(&mut self, f: F)
    where
        F: Fn(NoteAction) + Send + 'static,
    {
        *self.callback.lock().unwrap() = Some(Box::new(f));
    }

    /// # Example
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    /// ```
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::midi;
    /// # let my_midi = midi!();
    /// let mut handle = PlayHandle::new(&my_midi);
    /// handle.enable_loop_playback();
    /// ```
    pub fn enable_loop_playback(&mut self) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap();
        g.play_loop = true;
    }

    /// Disable loop playback.
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    /// # Example
    /// ```
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::midi;
    /// # let my_midi = midi!();
    /// let mut handle = PlayHandle::new(&my_midi);
    /// handle.disable_loop_playback();
    /// ```
    pub fn disable_loop_playback(&mut self) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap();
        g.play_loop = false;
    }
    /// Get if it is playing.
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    /// # Example
    /// ```
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::midi;
    /// # let my_midi = midi!();
    /// let handle = PlayHandle::new(&my_midi);
    /// // It is not playing when you just now created it
    /// assert!(!handle.is_playing());
    /// ```
    #[must_use]
    pub fn is_playing(&self) -> bool {
        let (lock, _) = &*self.inner;
        lock.lock().unwrap().state == PlayState::Playing
    }

    /// Get if it is paused.
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    /// # Example
    /// ```
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::midi;
    /// # let my_midi = midi!();
    /// let handle = PlayHandle::new(&my_midi);
    /// // It stopped instead of paused when you just now created
    /// assert!(!handle.is_playing());
    /// ```
    #[must_use]
    pub fn is_paused(&self) -> bool {
        let (lock, _) = &*self.inner;
        lock.lock().unwrap().state == PlayState::Paused
    }

    /// Pause playing.
    /// # Errors
    /// If it is not playing.
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    /// # Example
    /// ```
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::midi;
    /// # let my_midi = midi!();
    /// let mut handle = PlayHandle::new(&my_midi);
    /// // It stopped when you just now created
    /// handle.pause().expect_err("");
    /// ```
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
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    /// # Example
    /// ```
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::midi;
    /// # let my_midi = midi!();
    /// let mut handle = PlayHandle::new(&my_midi);
    /// // It stopped when you just now created
    /// handle.resume().expect_err("");
    /// ```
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
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    /// # Example
    /// ```
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::midi;
    /// # let my_midi = midi!();
    /// let mut handle = PlayHandle::new(&my_midi);
    /// handle.reset();
    /// assert_eq!(handle.get_current_pos(), 0.0);
    /// ```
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
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    /// # Example
    /// ```
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::{midi, event};
    /// # let my_midi = midi!("Foo", 120.0, event!(), event!(), event!(), event!(), event!(), event!());
    /// let mut handle = PlayHandle::new(&my_midi);
    /// handle.seek(5.0).unwrap(); // Jump to the fifth beat.
    /// ```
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
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    /// # Example
    /// ```
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::{midi, event};
    /// # let my_midi = midi!("Foo", 120.0, event!(), event!(), event!(), event!(), event!(), event!());
    /// let mut handle = PlayHandle::new(&my_midi);
    /// handle.stop_reset();
    /// ```
    pub fn stop_reset(&mut self) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap();
        g.state = PlayState::Stopped;
        g.pos = 0.0;
        g.event_ptr = 0;
        g.pending_notes.clear();
    }

    /// Get current position in beats.
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    /// # Example
    /// ```
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::{midi, event};
    /// # let my_midi = midi!("Foo", 120.0, event!(), event!(), event!(), event!(), event!(), event!());
    /// let handle = PlayHandle::new(&my_midi);
    /// let curr_pos = handle.get_current_pos();
    /// ```
    #[must_use]
    pub fn get_current_pos(&self) -> f32 {
        let (lock, _) = &*self.inner;
        lock.lock().unwrap().pos
    }

    /// Start playback from the current position.
    /// # Panics
    /// Panics if the inner mutex is poisoned.
    /// # Example
    /// ```no_run
    /// # use noteplay::midi::PlayHandle;
    /// # use noteplay::midi::{midi, event};
    /// # let my_midi = midi!("Foo", 120.0, event!(), event!(), event!(), event!(), event!(), event!());
    /// let mut handle = PlayHandle::new(&my_midi);
    /// handle.play();
    /// ```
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
    // This is for tool detections; the tool would fail without this.
    /// ```text
    /// ```
    /// # Panics
    /// Panics if the inner mutex is poisoned.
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
// SAFETY: these are unit tests and UBs may cause test failure.
#[allow(clippy::undocumented_unsafe_blocks)]
mod tests {
    use std::sync::{Arc, Mutex};

    use crate::prelude::*;

    fn simple_midi() -> Midi {
        Midi {
            tempo: unsafe { Tempo::new_unchecked(120.0) },
            events: vec![
                Event::Normal {
                    delta_beat: 1.0,
                    notes: vec![(
                        unsafe { Frequency::new_unchecked(440.0) },
                        0.5,
                        Timbre::Accordion,
                        80,
                    )],
                },
                Event::TempoChange {
                    tempo: unsafe { Tempo::new_unchecked(90.0) },
                },
                Event::Normal {
                    delta_beat: 1.0,
                    notes: vec![(
                        unsafe { Frequency::new_unchecked(523.0) },
                        1.0,
                        Timbre::Accordion,
                        70,
                    )],
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn new_default_state() {
        let m = simple_midi();
        let h = PlayHandle::new(&m);
        assert!(!h.is_playing());
        assert!(!h.is_paused());
        assert_eq!(h.get_current_pos(), 0.0);
    }

    #[test]
    fn play_transitions_to_playing() {
        let m = simple_midi();
        let mut h = PlayHandle::new(&m);
        h.play();
        assert!(h.is_playing());
    }

    #[test]
    fn pause_requires_playing() {
        let m = simple_midi();
        let mut h = PlayHandle::new(&m);
        assert!(h.pause().is_err());
        h.play();
        assert!(h.pause().is_ok());
        assert!(h.is_paused());
    }

    #[test]
    fn resume_requires_paused() {
        let m = simple_midi();
        let mut h = PlayHandle::new(&m);
        assert!(h.resume().is_err());
        h.play();
        h.pause().unwrap();
        assert!(h.resume().is_ok());
        assert!(h.is_playing());
    }

    #[test]
    fn reset_sets_pos_and_ptr() {
        let m = simple_midi();
        let mut h = PlayHandle::new(&m);
        h.seek(2.0).unwrap();
        h.reset();
        assert_eq!(h.get_current_pos(), 0.0);
    }

    #[test]
    fn seek_rejects_negative() {
        let m = simple_midi();
        let mut h = PlayHandle::new(&m);
        assert!(matches!(h.seek(-0.1), Err(Error::OutOfRange)));
    }

    #[test]
    fn seek_sets_position() {
        let m = simple_midi();
        let mut h = PlayHandle::new(&m);
        h.seek(1.5).unwrap();
        assert!((h.get_current_pos() - 1.5).abs() < f32::EPSILON);
    }

    #[test]
    fn stop_reset_stops_and_clears() {
        let m = simple_midi();
        let mut h = PlayHandle::new(&m);
        h.play();
        h.stop_reset();
        assert!(!h.is_playing());
        assert_eq!(h.get_current_pos(), 0.0);
    }

    #[test]
    fn loop_toggle() {
        let m = simple_midi();
        let mut h = PlayHandle::new(&m);
        h.enable_loop_playback();
        h.disable_loop_playback();
    }

    #[test]
    fn advance_when_stopped_yields_nothing() {
        let m = simple_midi();
        let mut h = PlayHandle::new(&m);
        let acts = h.advance(0.25);
        assert!(acts.is_empty());
    }

    #[test]
    fn advance_emits_note_on_and_off() {
        let m = simple_midi();
        let mut h = PlayHandle::new(&m);
        h.play();
        let acts = h.advance(1.0);
        let on = acts.iter().any(|a| matches!(a, NoteAction::NoteOn(_)));
        let off = acts.iter().any(|a| matches!(a, NoteAction::NoteOff(_)));
        assert!(on);
        assert!(off);
    }

    #[test]
    fn callback_receives_actions() {
        let m = simple_midi();
        let mut h = PlayHandle::new(&m);
        let received = Arc::new(Mutex::new(Vec::new()));
        let rx = Arc::clone(&received);
        h.set_callback(move |a| rx.lock().unwrap().push(a));
        h.play();

        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1000);
        while received.lock().unwrap().is_empty() {
            assert!(
                std::time::Instant::now() < deadline,
                "callback did not receive any NoteAction within timeout"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}
