//! Reads audio files: MP3, M4A, WAV, FLAC, Ogg, Opus, and the sound of MP4, MKV and WebM videos.
use crate::{audio::Resampler, text::t};
use opus_decoder::OpusDecoder;
use std::path::Path;
use symphonia::core::{
    codecs::audio::{AudioDecoder, well_known::CODEC_ID_OPUS},
    errors::Error,
    formats::{TrackType, probe::Hint},
    io::MediaSourceStream,
};

const RATE: u32 = 16000;

enum Decoder {
    Opus(Box<OpusDecoder>),
    Other(Box<dyn AudioDecoder>, Option<Resampler>),
}

/// Gives the sound to `part` piece by piece, 16 kHz mono, with the length of the whole in seconds
/// if it is known. `part` returns false to stop.
pub fn read(path: &Path, mut part: impl FnMut(&[f32], Option<f32>) -> bool) -> Result<(), String> {
    let unknown = || t(["This is not an audio file the program can read", "Diese Audiodatei kann das Programm nicht lesen", "Программа не умеет читать такой аудиофайл"]).to_string();
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hint = Hint::new();
    if let Some(ending) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ending);
    }
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(&hint, stream, Default::default(), Default::default())
        .map_err(|_| unknown())?;
    let track = format.default_track(TrackType::Audio).ok_or_else(unknown)?;
    let codec = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(unknown)?;
    let mut decoder = if codec.codec == CODEC_ID_OPUS {
        Decoder::Opus(Box::new(OpusDecoder::new(RATE, 1).map_err(|_| unknown())?))
    } else {
        let decoder = symphonia::default::get_codecs().make_audio_decoder(codec, &Default::default());
        Decoder::Other(decoder.map_err(|_| unknown())?, None)
    };
    let length = track.time_base.zip(track.duration).map(|(base, d)| d.get() as f32 * base.numer.get() as f32 / base.denom.get() as f32);
    let id = track.id;
    let mut samples: Vec<f32> = Vec::new();
    let mut read = false;
    // a file that breaks off gives what was readable
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != id {
            continue;
        }
        let sound = match &mut decoder {
            Decoder::Opus(d) => {
                samples.resize(d.max_frame_size_per_channel(), 0.0);
                let Ok(n) = d.decode_float(&packet.data, &mut samples, false) else { continue };
                samples.truncate(n);
                std::mem::take(&mut samples)
            }
            Decoder::Other(d, resampler) => {
                let decoded = match d.decode(&packet) {
                    Ok(decoded) => decoded,
                    Err(Error::DecodeError(_) | Error::IoError(_)) => continue,
                    Err(_) => break,
                };
                let (rate, channels) = (decoded.spec().rate(), decoded.spec().channels().count().max(1));
                decoded.copy_to_vec_interleaved(&mut samples);
                let mono: Vec<f32> = samples.chunks_exact(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect();
                resampler.get_or_insert_with(|| Resampler::new(rate)).push(&mono)
            }
        };
        read = true;
        if !part(&sound, length) {
            break;
        }
    }
    if read { Ok(()) } else { Err(unknown()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_stereo_wav() {
        let path = std::env::temp_dir().join(format!("dictaglot-{}.wav", std::process::id()));
        let spec = hound::WavSpec { channels: 2, sample_rate: 32000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut wav = hound::WavWriter::create(&path, spec).unwrap();
        for _ in 0..32000 {
            wav.write_sample(16384i16).unwrap();
            wav.write_sample(0i16).unwrap();
        }
        wav.finalize().unwrap();
        let (mut all, mut seconds) = (Vec::new(), None);
        read(&path, |x, length| {
            all.extend_from_slice(x);
            seconds = length;
            true
        })
        .unwrap();
        std::fs::write(&path, "no sound").unwrap();
        assert!(read(&path, |_, _| true).is_err());
        std::fs::remove_file(path).unwrap();
        assert!((15900..=16000).contains(&all.len()), "{}", all.len());
        assert!((all[8000] - 0.25).abs() < 0.01);
        assert_eq!(seconds, Some(1.0));
    }
}
