//! Parser for the musical note.

use crate::core::types::{Frequency, Semitones};

/// Parse note and give a frequency.
/// # Panics
/// If the format of the note is invalid.
///
/// # Examples
/// ```
/// # use noteplay::core::note2freq;
/// # fn main() {
/// assert_eq!(note2freq("A4").get_freq(), 440.0);
/// # }
/// ```
#[must_use]
pub fn note2freq(note: &str) -> Frequency {
    const MIN_TOTAL: i32 = -120;
    const MAX_TOTAL: i32 = 120;

    let note = note.trim();
    let mut bytes = note.bytes();
    // base
    let base = bytes
        .next()
        .expect("Invalid note format: unexpected end while parsing base");
    let base = base.to_ascii_uppercase();
    // semitone: C D E F G A B
    let semitone = match base {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => panic!(
            "Invalid note format: unknown semitone: {}",
            char::from(base)
        ),
    };
    // Parse accidental (#/b) and octave digits from note suffix bytes.
    let mut alter = 0;
    let mut octave = 0_i32;
    let mut saw_octave = false;
    let mut saw_accidental = false;
    for byte in bytes {
        match byte {
            b'#' if !saw_octave && !saw_accidental => {
                saw_accidental = true;
                alter = 1;
            }
            b'b' | b'B' if !saw_octave && !saw_accidental => {
                saw_accidental = true;
                alter = -1;
            }
            b'0'..=b'9' => {
                saw_octave = true;
                octave = octave
                    .checked_mul(10)
                    .and_then(|value| value.checked_add(i32::from(byte - b'0')))
                    .expect("Invalid note format: octave is out of range");
            }
            _ => panic!("Invalid note format: failed to parse octave"),
        }
    }
    assert!(saw_octave, "Invalid note format: failed to parse octave");
    assert!(
        octave >= 0,
        "Invalid note format: octave must not be negative"
    );
    let n = semitone + alter;
    let total = n + (octave - 4) * 12 - 9; // semitone offset of the target note relative to A4.

    assert!(
        (MIN_TOTAL..=MAX_TOTAL).contains(&total),
        "Note out of supported range: offset = {total}, allowed [{MIN_TOTAL}, {MAX_TOTAL}]"
    );

    // SAFETY: After the above assertion, total must be MIN_TOTAL..=MAX_TOTAL.
    unsafe { Frequency::new_unchecked(440.0 * ((total as f32) / 12.0).exp2()) }
}

/// Parse scientific pitch notation ("C4", "A#4", "Db5") into semitone offset (A4 = 0).
/// Stable const fn, no floating point approximation.
///
/// # Panics
/// Invalid byte format, unknown base note, bad octave digit.
///
/// # Examples
/// ```
/// # use noteplay::core::note2semi;
/// # fn main() {
/// assert_eq!(note2semi("C4"), -9);
/// # }
/// ```
#[must_use]
pub const fn note2semi(note: &str) -> Semitones {
    let b = note.as_bytes();
    let len = b.len();
    assert!(len >= 2, "note string too short");

    let mut idx = 0;
    let base_byte = b[idx];
    idx += 1;

    let base_semi = match base_byte {
        b'C' | b'c' => 0,
        b'D' | b'd' => 2,
        b'E' | b'e' => 4,
        b'F' | b'f' => 5,
        b'G' | b'g' => 7,
        b'A' | b'a' => 9,
        b'B' | b'b' => 11,
        _ => panic!("unknown note base char"),
    };

    let mut alter = 0;
    if idx < len {
        match b[idx] {
            b'#' => {
                alter = 1;
                idx += 1;
            }
            b'b' | b'B' => {
                alter = -1;
                idx += 1;
            }
            _ => {}
        }
    }

    let mut octave = 0;
    while idx < len {
        let digit = b[idx];
        assert!(digit >= b'0' && digit <= b'9', "invalid octave digit");
        octave = octave * 10 + (digit - b'0') as i32;
        idx += 1;
    }

    (base_semi + alter) + (octave - 4) * 12 - 9
}

/// Runtime: convert semi offset(A4=0) to exact frequency Hz
///
/// # Examples
/// ```
/// # use noteplay::core::semi2freq;
/// # fn main() {
/// assert_eq!(semi2freq(0).get_freq(), 440.0);
/// # }
#[must_use]
pub fn semi2freq(semi: Semitones) -> Frequency {
    // SAFETY: Semitone after `semi.clamp` must be -120..=120
    // The computed frequency is finite and non-negative,
    // satisfying Frequency::new_unchecked's precondition.
    unsafe { Frequency::new_unchecked(440.0 * (semi.clamp(-120, 120) as f32 / 12.0).exp2()) }
}

/// Returns whether the note is valid.
/// # Examples
/// ```
/// # use noteplay::core::is_valid_note;
/// # fn main() {
/// assert!(is_valid_note("C4"));
/// assert!(is_valid_note("G#4"));
/// assert!(is_valid_note("Db5"));
/// assert!(is_valid_note("E8"));
/// assert!(!is_valid_note("L5"));
/// assert!(!is_valid_note("K"));
/// assert!(!is_valid_note("C"));
/// assert!(!is_valid_note("abc"));
/// # }
/// ```
#[must_use]
pub fn is_valid_note(note: &str) -> bool {
    let note = note.trim();
    let mut bytes = note.bytes();
    let Some(base) = bytes.next().map(|byte| byte.to_ascii_uppercase()) else {
        return false;
    };
    if !matches!(base, b'C' | b'D' | b'E' | b'F' | b'G' | b'A' | b'B') {
        return false;
    }
    let mut saw_octave = false;
    let mut saw_accidental = false;
    let mut octave_overflow = false;
    let mut octave = 0_i32;
    for byte in bytes {
        match byte {
            b'#' | b'b' | b'B' if !saw_octave && !saw_accidental => {
                saw_accidental = true;
            }
            b'0'..=b'9' => {
                saw_octave = true;
                octave = octave
                    .checked_mul(10)
                    .and_then(|value| value.checked_add(i32::from(byte - b'0')))
                    .unwrap_or_else(|| {
                        octave_overflow = true;
                        0
                    });
            }
            _ => return false,
        }
    }
    saw_octave && !octave_overflow && octave >= 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() < eps
    }

    #[test]
    fn test_note2freq() {
        const EPS: f32 = 0.2;
        assert!(approx_eq(note2freq("A4").get_freq(), 440.00, EPS));
        assert!(approx_eq(note2freq("C5").get_freq(), 523.2511, EPS));
        assert!(approx_eq(note2freq("G4").get_freq(), 391.9954, EPS));
        assert!(approx_eq(note2freq("B6").get_freq(), 1975.5332, EPS));
        assert!(approx_eq(note2freq("E4").get_freq(), 329.6276, EPS));
        assert!(approx_eq(note2freq("Eb4").get_freq(), 311.127, EPS));
        assert!(approx_eq(note2freq("G#5").get_freq(), 830.6094, EPS));
    }

    #[test]
    #[should_panic(expected = "Invalid note format: unexpected end while parsing base")]
    fn note2freq_should_panic_if_empty() {
        let _ = note2freq("");
    }

    #[test]
    #[should_panic(expected = "Invalid note format: unknown semitone: 1")]
    fn note2freq_should_panic_if_format_is_invalid() {
        let _ = note2freq("123123");
    }

    #[test]
    #[should_panic(expected = "Invalid note format: unknown semitone: K")]
    fn note2freq_should_panic_if_base_is_unknown() {
        let _ = note2freq("K4");
    }
}
