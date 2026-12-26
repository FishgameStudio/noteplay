//! Load sf2 files.

use crate::Error;
use crate::soundfont::types::Timbre;
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};
use std::{io::Cursor, sync::Arc};

/// Load soundfont from given bytes (which is read from *.sf2 files)
pub(crate) fn load_soundfont_from_bytes(data: &[u8]) -> Result<SoundFont, Error> {
    let mut cursor = Cursor::new(data);
    let sf = SoundFont::new(&mut cursor)?;
    Ok(sf)
}

/// Take out preset from the soundfont via the given timbre.
pub(crate) fn make_synth(
    sf: &Arc<SoundFont>,
    timbre: Timbre,
) -> Result<(Synthesizer, SynthesizerSettings), Error> {
    const CHANNEL: i32 = 0;

    let settings = SynthesizerSettings::new(44100);
    let mut synth = Synthesizer::new(sf, &settings)?;

    // This gadget always be `None` with insider calls, idk why.
    // And everything would looks fine later...
    let prog = timbre.to_program().unwrap_or(0);
    // Update the timbre
    synth.process_midi_message(CHANNEL, 0xC0, prog.cast_signed(), 0);

    Ok((synth, settings))
}

#[cfg(test)]
mod tests {}
