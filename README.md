# Noteplay

[![BuildStatus](https://github.com/FishgameStudio/noteplay/actions/workflows/ci.yml/badge.svg)](https://github.com/FishgameStudio/noteplay/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/noteplay)](https://crates.io/crates/noteplay)
![Downloads](https://img.shields.io/crates/d/noteplay)
![License](https://img.shields.io/crates/l/noteplay)
![Stars](https://img.shields.io/github/stars/FishgameStudio/noteplay)
![Forks](https://img.shields.io/github/forks/FishgameStudio/noteplay)
![Rustc](https://img.shields.io/badge/Rust-1.100.0-black?logo=rust)

**Noteplay** is a Rust library for turning scientific-pitch notes, frequencies, and beat-based arrangements into audio. It supports real-time sine-wave playback, GM instrument playback through SoundFonts, chord parsing, QMid serialization, static musical arrangements, and optional built-in songs.

Noteplay is designed for small applications and examples that need musical scheduling or playback. It is not intended to replace a digital audio workstation or a full MIDI sequencer.

### ❓ What it can do?

- Parse scientific pitch notation such as `C4`, `G#5`, and `Db5`, or play a frequency directly.
- Play notes asynchronously or synchronously and repeat notes or sequences.
- Schedule chords and monophonic/polyphonic events using beat-based timing and tempo changes.
- Select one of the General MIDI Level 1 timbres through the `Timbre` type.
- Load custom SoundFont 2 (`.sf2`) data or use the included `TimGM6mb.sf2` sample.
- Build static `MidiRaw` arrangements with macros and convert them to runtime `Midi` values.
- Serialize and deserialize beat-based arrangements in the compact binary **QMid** format.
- Merge MIDI arrangements and read their metadata.
- Optionally use built-in songs and the bundled SoundFont through crate features.

## 🚩 Cargo Features

| Cargo feature | Adds |
| --- | --- |
| `songs` | Ready-made `MidiRaw` songs through [`noteplay::songs`](https://docs.rs/noteplay/latest/noteplay/songs/) |
| `sf2` | The bundled `TIMGM6MB` SoundFont through [`noteplay::builtin_sf2`](https://docs.rs/noteplay/latest/noteplay/builtin_sf2/) |
| `midi-convert` | Enable conversion between QMid and the standard Midi format. |
| `full` | Enables all features |

The default feature set is empty, so core playback, chords, MIDI structures, and QMid support are always available.

## 🚀 Getting Started

### 📦 Installation

Install `noteplay` crate by cargo:

```sh
cargo add noteplay --features full
```

Or add this to your `Cargo.toml`:

```toml
noteplay = { features = ["full"] }
```

## 💡 Code Examples

```rust , no_run
// Play a built-in song
use noteplay::builtin_sf2::TIMGM6MB;
use noteplay::core::NotePlayer;
use noteplay::midi::*;
use noteplay::songs::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut np = NotePlayer::new()?;
    np.set_soundfont_from_bytes(TIMGM6MB)?;
    MidiPlayer::play(&SILENT_NIGHT.to_runtime(), &mut np);
    Ok(())
}
```
_The `songs` and `sf2` features are required for the complete built-in song._

Click [here](https://docs.rs/noteplay/latest/noteplay) to view the full documentation.

## 🤝 Contributing

Contributions are highly appreciated! To contribute to this project, please read the [contributing guide](CONTRIBUTING.md) before contributing.

## 📃 License

This project is licensed under the MIT License. See the [LICENSE](LICENSE) file for more information.
