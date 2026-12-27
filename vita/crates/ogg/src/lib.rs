//! Ogg Vorbis, a packet at a time.
use std::fs::File;
use std::path::Path;
use symphonia::core::audio::{AudioBufferRef, Signal};
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::probe::Hint;

pub struct Ogg {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track: u32,
    pub rate: u32,
}
impl Ogg {
    pub fn file(path: &Path) -> Result<Self, String> {
        Self::open(Box::new(File::open(path).map_err(|e| format!("{}: {e}", path.display()))?))
    }
    pub fn open(source: Box<dyn MediaSource>) -> Result<Self, String> {
        let stream = MediaSourceStream::new(source, MediaSourceStreamOptions::default());
        let probed = symphonia::default::get_probe().format(Hint::new().with_extension("ogg"), stream, &FormatOptions::default(), &Default::default()).map_err(|e| e.to_string())?;
        let track = probed.format.default_track().ok_or("nothing to hear")?;
        let decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).map_err(|e| e.to_string())?;
        Ok(Self { track: track.id, rate: track.codec_params.sample_rate.ok_or("no rate")?, decoder, format: probed.format })
    }
    /// Appends what the next packet holds, left and right. False at the end.
    pub fn next(&mut self, mut each: impl FnMut([f32; 2])) -> bool {
        loop {
            let Ok(packet) = self.format.next_packet() else { return false };
            if packet.track_id() != self.track {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(AudioBufferRef::F32(b)) => {
                    let (left, right) = (b.chan(0), b.chan(b.spec().channels.count().min(2) - 1));
                    left.iter().zip(right).for_each(|(&l, &r)| each([l, r]));
                    return true;
                }
                // One bad packet is a click, no more.
                Ok(_) | Err(Error::DecodeError(_)) => {}
                Err(_) => return false,
            }
        }
    }
}
