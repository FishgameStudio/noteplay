//! Main type definitions.

use std::time::Duration;

use crate::Error;

/// A structure that stores a legal [`f32`] number of a frequency.
#[derive(Debug, PartialEq, Clone, Copy)]
#[non_exhaustive]
pub struct Frequency {
    freq: f32,
}
impl Frequency {
    /// Create a new [`Frequency`] object.
    ///
    /// # Errors
    /// This function returns an [`Err`] value if the `freq`
    /// isn't finite or is less than 0.
    ///
    /// # Examples
    /// ```
    /// # use noteplay::core::Frequency;
    /// let frequency = Frequency::new(440.0).unwrap();
    /// assert_eq!(frequency.get_freq(), 440.0);
    /// ```
    pub const fn new(freq: f32) -> Result<Self, Error> {
        if freq.is_finite() && freq >= 0.0 {
            Ok(Self { freq })
        } else {
            Err(Error::InvalidFloat(freq))
        }
    }

    /// Create a new [`Frequency`] object **without validation**.
    ///
    /// # Safety
    /// The safety depends on the caller. `freq` must be finite and non-negative.
    /// Passing an invalid value may produce unspecified behavior in downstream audio logic.
    ///
    /// # Examples
    /// ```
    /// # use noteplay::core::Frequency;
    /// let frequency = unsafe { Frequency::new_unchecked(440.0) };
    /// assert_eq!(frequency.get_freq(), 440.0);
    /// ```
    #[must_use]
    pub const unsafe fn new_unchecked(freq: f32) -> Self {
        Self { freq }
    }

    /// Get the frequency.
    ///
    /// # Examples
    /// ```
    /// # use noteplay::core::Frequency;
    /// let frequency = unsafe { Frequency::new_unchecked(440.0) };
    /// assert_eq!(frequency.get_freq(), 440.0);
    /// ```
    #[must_use]
    pub const fn get_freq(&self) -> f32 {
        self.freq
    }

    /// Set the frequency.
    ///
    /// # Errors
    /// If the frequency is not finite or is negative.
    ///
    /// # Examples
    /// ```
    /// # use noteplay::core::Frequency;
    /// let mut frequency = unsafe { Frequency::new_unchecked(440.0) };
    /// frequency.set_freq(880.0).unwrap();
    /// assert_eq!(frequency.get_freq(), 880.0);
    /// ```
    pub const fn set_freq(&mut self, freq: f32) -> Result<(), Error> {
        if freq.is_finite() && freq >= 0.0 {
            self.freq = freq;
            Ok(())
        } else {
            Err(Error::InvalidFloat(freq))
        }
    }

    /// Set the frequency **without validation**.
    ///
    /// # Safety
    /// The safety depends on the caller. `freq` must be finite and non-negative.
    /// Passing an invalid value may produce unspecified behavior in downstream audio logic.
    ///
    /// # Examples
    /// ```
    /// # use noteplay::core::Frequency;
    /// let mut frequency = unsafe { Frequency::new_unchecked(440.0) };
    /// unsafe { frequency.set_freq_unchecked(880.0) };
    /// assert_eq!(frequency.get_freq(), 880.0);
    /// ```
    pub const unsafe fn set_freq_unchecked(&mut self, freq: f32) {
        self.freq = freq;
    }
}

/// BPM, beats per minute.
#[derive(Debug, PartialEq, Clone, Copy)]
#[non_exhaustive]
pub struct Tempo {
    tempo: f32,
}
impl Tempo {
    /// Create a new [`Tempo`] object.
    ///
    /// # Errors
    /// This function returns an [`Err`] value if the `tempo`
    /// isn't finite or is less than 0.
    ///
    /// # Examples
    /// ```
    /// # use noteplay::core::Tempo;
    /// let tempo = Tempo::new(120.0).unwrap();
    /// assert_eq!(tempo.get_tempo(), 120.0);
    /// ```
    pub const fn new(tempo: f32) -> Result<Self, Error> {
        if tempo.is_finite() && tempo >= 0.0 {
            Ok(Self { tempo })
        } else {
            Err(Error::InvalidFloat(tempo))
        }
    }

    /// Create a new [`Tempo`] object **without validation**.
    ///
    /// # Safety
    /// The safety depends on the caller. `tempo` must be finite and non-negative.
    /// Passing an invalid value may produce unspecified behavior in timing calculations.
    ///
    /// # Examples
    /// ```
    /// # use noteplay::core::Tempo;
    /// let tempo = unsafe { Tempo::new_unchecked(120.0) };
    /// assert_eq!(tempo.get_tempo(), 120.0);
    /// ```
    #[must_use]
    pub const unsafe fn new_unchecked(tempo: f32) -> Self {
        Self { tempo }
    }

    /// Get the tempo.
    ///
    /// # Examples
    /// ```
    /// # use noteplay::core::Tempo;
    /// let tempo = unsafe { Tempo::new_unchecked(120.0) };
    /// assert_eq!(tempo.get_tempo(), 120.0);
    /// ```
    #[must_use]
    pub const fn get_tempo(&self) -> f32 {
        self.tempo
    }

    /// Set the tempo.
    ///
    /// # Errors
    /// If the tempo is invalid.
    ///
    /// # Examples
    /// ```
    /// # use noteplay::core::Tempo;
    /// let mut tempo = unsafe { Tempo::new_unchecked(120.0) };
    /// tempo.set_tempo(90.0).unwrap();
    /// assert_eq!(tempo.get_tempo(), 90.0);
    /// ```
    pub const fn set_tempo(&mut self, tempo: f32) -> Result<(), Error> {
        if tempo.is_finite() && tempo >= 0.0 {
            self.tempo = tempo;
            Ok(())
        } else {
            Err(Error::InvalidFloat(tempo))
        }
    }

    /// Set the tempo **without validation**.
    ///
    /// # Safety
    /// The safety depends on the caller. `tempo` must be finite and non-negative.
    /// Passing an invalid value may produce unspecified behavior in timing calculations.
    ///
    /// # Examples
    /// ```
    /// # use noteplay::core::Tempo;
    /// let mut tempo = unsafe { Tempo::new_unchecked(120.0) };
    /// unsafe { tempo.set_tempo_unchecked(90.0) };
    /// assert_eq!(tempo.get_tempo(), 90.0);
    /// ```
    pub const unsafe fn set_tempo_unchecked(&mut self, tempo: f32) {
        self.tempo = tempo;
    }

    /// Get the SPB (seconds per beat).
    ///
    /// # Examples
    /// ```
    /// # use noteplay::core::Tempo;
    /// # use std::time::Duration;
    /// let tempo = unsafe { Tempo::new_unchecked(60.0) };
    /// let spb = tempo.get_spb();
    /// assert_eq!(spb, Duration::from_secs_f32(1.0));
    /// ```
    #[must_use]
    pub fn get_spb(&self) -> Duration {
        Duration::from_secs_f32(60.0 / self.get_tempo())
    }
}

/// Semitones
pub type Semitones = i32;
