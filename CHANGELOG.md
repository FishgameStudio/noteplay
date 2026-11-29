# Changelog

All notable changes to this project will be documented in this file.

## [0.3.1] - 2026-11-29

### Changed

- Extract the built-in TimGM6mb SF2 soundfont into the separate crate `noteplay-sf2`
- `sf2` feature now pulls `noteplay-sf2` via `dep:` instead of embedding the SF2 file inside noteplay
- `builtin_sf2` module re-exports `TIMGM6MB` from `noteplay-sf2` under the `sf2` feature
- Unit test for sample timeline now uses `crate::builtin_sf2::TIMGM6MB`

### Removed

- Delete `assets/TimGM6mb.sf2` from the main crate source tree

### Added

- Add optional dependency `noteplay-sf2 = "0.1.1"`

## [0.3.0] - 2026-11-29

### Added
- New `Event::TempoChange` / `EventRaw::TempoChange` event variant for mid-sequence tempo updates
- `tempo_change!` and `tempo_change_const!` macros for runtime and const tempo change events
- `merge_two_midi` utility to stack two MIDI tracks (requires matching tempo + metadata)
- New `examples/serialization.rs` demonstrating QMid serialization and file export
- Python CI job (`python-test`) running pytest on Windows
- `scripts/check_missing_doctest.py`: scan Rust sources for public functions / exported macros without doctest code fences
- `scripts/test_doctest_check.py`: unit tests for the doctest linter
- `scripts/.gitignore` for Python build artifacts
- Many doctest examples across core, MIDI, fixed-string, player, and utility APIs
- Additional error variant `MergeMidi` and `NotNormalEvent`
- `NormalEvent` / `NormalEventRaw` wrapper types, plus `get_normal()` / `get_normal_unchecked()` helpers
- More `const fn` conversions for `Frequency`, `Tempo`, many constructor and accessor methods
- Extra validation and bounds checks in `note2freq`, `note2semi`, `is_valid_note`, and QMid deserialization

### Changed

- Bump crate version to `0.3.0`; QMid format version to `0x0004`
- Rework `Event` and `EventRaw` from plain structs to enums supporting normal events and tempo changes
- Refactor QMid binary layout: each event is prefixed with a type byte, with separate payload formats
- Rewrite `note2freq` and `is_valid_note` parsing logic using byte iteration, safer octave handling and overflow checks
- Move `utils` from `src/midi/utils.rs` into top-level `src/utils/mod.rs`
- Update crate-level docs, README description, feature table, and getting-started example
- Update CONTRIBUTING.md: add doctest requirement, switch `gimoji` → `gitmoji2`
- Adjust lint set in `lib.rs`: reorganize deny/warn clippy and rustdoc lints
- Update `midi!` / `midi_const!` macro syntax to support named metadata fields (`Name = ...`, etc.)
- Update `FixedString::to_utf8` to correctly detect trailing nulls
- Midi playback loop respects `TempoChange` events and updates `sec_per_beat` dynamically
- Adjust all tests to destructure `Event::Normal` after the enum refactor
- Update the example in README from Birthday Song to `SILENT_NIGHT`
- Mark `play_music` example with `required-features = ["full"]` and `serialization` example with `required-features = ["songs"]`
- `.gitignore`: add `.pytest_cache`

### Fixed

- Hardened QMid deserializer against truncated input, mismatched event counts, invalid floats and velocity ranges
- Fixed remaining panics / unchecked paths in chord parser and MIDI validation
- Fixed `FixedString` trailing null detection

### Removed

- Old flat `Event` struct without enum dispatch
- Unused internal `midi::utils` re-export

# [0.2.1] - 2026-11-21

### Added

- Add `readme = "README.md"` to `Cargo.toml` for crates.io display
- Add `#[must_use]` to many pure functions, constructors, getter methods and conversion APIs
- Add more clippy lints to the crate lint set: `clippy::unreachable`, `clippy::float_cmp`, `clippy::if_not_else`, `clippy::needless_borrow`, `clippy::redundant_closure_for_method_calls`, `clippy::unused_self`, `clippy::useless_let_if_seq`, `clippy::match_wildcard_for_single_variants`, `clippy::same_name_method`, `clippy::self_named_module_files`, `clippy::doc_markdown`, `clippy::must_use_candidate`
- Add explicit `RUSTDOCFLAGS = "-D warnings"` for docs build in CI

### Changed

- Bump version to `0.2.1`
- CI workflow refactor: move `-D warnings` from encoded env into clippy command argument, separate doc warning flag
- README: update dependency snippet, document that `builtin_sf2` module comes under `sf2` feature
- Doc polish: wrap identifiers like `QMid`, `FixedString`, `SoundFont` with backticks consistently
- `Timbre::to_program`: simplify cast chain
- `FixedString::to_u32_le_bytes`: use `u32::to_le_bytes` directly
- Float comparison test: replace exact `==` with epsilon comparison to avoid float equality lint
- Panic tests: add `let _ =` to satisfy `unused_must_use` when calling `note2freq`
- Some `should_panic` tests removed the exact `expected` message check, replaced with `assert!(has_output_device())` for hardware-dependent playback tests

### CI

- Clippy runs with `-D warnings` explicitly
- Documentation build fails on doc warnings
- Simplify test job name and steps

### Internal

- Reorder local constant definition in soundfont loader
- Clean up wording in error variants and module doc comments

## [0.2.0] - 2026-11-21

### Added
- New `sf2` feature and `soundfont` module, backed by `rustysynth`; GM Level 1 `Timbre` enum for instrument selection
- Built-in `TimGM6mb.sf2` under `builtin_sf2` (behind `sf2` feature), exposed as `TIMGM6MB` constant
- `NotePlayer` APIs: `set_soundfont`, `set_soundfont_from_bytes`, `set_timbre`, `get_timbre`
- Velocity parameter added to all note playback methods (`play_freq`, `play_note`, their async/repeat variants)
- `is_valid_note` validation helper in `core`
- `prelude` module for convenient bulk imports
- `FixedString` generic fixed-length string type for QMid metadata, with const conversion
- QMid metadata support: song name, author, copyright; version bumped to `0x0003`
- `midi` utilities: `parse_chord` (supports major/minor, sus, 7/9/13, altered extensions), `play_qmid_file`, `get_metadata`
- New `event` / `event_const` / `midi` / `midi_const` macro overloads accepting timbre, velocity and metadata
- `MidiPlayer::loop_play` for endless synchronous playback
- New example `play_music` replacing the old internal `test` binary
- New built-in songs: `JINGLE_BELLS`, `SILENT_NIGHT`; existing songs now carry metadata and multi-timbre arrangements
- New test suite: chord parsing, frequency conversion, macros, metadata, MIDI roundtrip, noteplayer playback
- `CONTRIBUTING.md` rule: new folders must have a descriptive `README.md`
- CI workflow runs on both `main` and `dev` branches
- Crate metadata: description, `repository`, `license = "MIT"`

### Changed
- Version bumped from `0.1.0` -> `0.2.0`
- `full` feature now enables both `songs` and `sf2`
- QMid binary format changed: header now contains metadata fields; each note stores `(freq, duration, timbre, velocity)`
- `serialize` now takes `&Midi` by reference instead of taking ownership
- `MidiPlayer::play` now takes `&mut NotePlayer`
- All note-playing signatures gained velocity; sine wave is only used for `Timbre::Default`
- `core`, `midi`, `soundfont`, `builtin_sf2`, `prelude` modules now use `include_str!` module-level docs
- README example updated to show soundfont setup; docs.rs link fixed
- Various typo fixes
- Error enum expanded with chord, synthesizer, soundfont, timbre and fixed-string parse variants

### Removed
- Old internal `src/test.rs` binary

### Fixed
- Panic conditions documented for playback APIs when using non-default timbre without a loaded soundfont
- Articulation and remaining-playback timing logic preserved while adapting to new note structure
- `NotePlayer` now correctly routes sine-wave or SoundFont synthesis depending on timbre
