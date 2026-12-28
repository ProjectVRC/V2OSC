//! 16-bit PCM, as our sounds, text-to-speech and the test microphone have it.

use crate::Result;

#[derive(Clone, Debug, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    /// Interleaved.
    pub samples: Vec<i16>,
}

pub fn samples(bytes: &[u8]) -> Vec<i16> {
    let (pairs, _) = bytes.as_chunks::<2>();
    pairs.iter().map(|pair| i16::from_le_bytes(*pair)).collect()
}

pub fn parse(file: &[u8]) -> Result<Pcm> {
    let bad = || "Expected a 16-bit PCM WAV file".to_string();
    let number = |bytes: &[u8]| bytes.iter().rev().fold(0, |n, &b| n << 8 | u32::from(b));
    if file.get(..4) != Some(b"RIFF") || file.get(8..12) != Some(b"WAVE") {
        return Err(bad());
    }
    let mut rest = &file[12..];
    let mut format = None;
    while let Some((head, body)) = rest.split_at_checked(8) {
        let size = number(&head[4..]) as usize;
        // A writer that was cut off leaves a size past the end of the file.
        let chunk = &body[..size.min(body.len())];
        match (&head[..4], format) {
            (b"fmt ", _) if chunk.len() >= 16 => {
                let (channels, rate) = (number(&chunk[2..4]) as u16, number(&chunk[4..8]));
                if number(&chunk[14..16]) != 16 || channels == 0 || rate == 0 {
                    return Err(bad());
                }
                format = Some((channels, rate));
            }
            (b"data", Some((channels, rate))) => {
                let mut samples = samples(chunk);
                samples.truncate(samples.len() / usize::from(channels) * usize::from(channels));
                return Ok(Pcm {
                    rate,
                    channels,
                    samples,
                });
            }
            _ => {}
        }
        // Chunks start at even offsets.
        rest = body.get(size.saturating_add(size % 2)..).unwrap_or(&[]);
    }
    Err(bad())
}

impl Pcm {
    /// Mono at the rate the recognizers expect. Only the test microphone needs this, so linear
    /// interpolation is good enough. Windows converts for real devices.
    pub fn for_speech(&self) -> Vec<i16> {
        let mono: Vec<f64> = self
            .samples
            .chunks_exact(usize::from(self.channels))
            .map(|frame| frame.iter().map(|&s| f64::from(s)).sum::<f64>() / frame.len() as f64)
            .collect();
        let step = f64::from(self.rate) / 16000.;
        (0..(mono.len() as f64 / step) as usize)
            .map(|i| {
                let at = i as f64 * step;
                let here = mono[at as usize];
                let next = mono.get(at as usize + 1).copied().unwrap_or(here);
                (here + (next - here) * at.fract()) as i16
            })
            .collect()
    }
    /// The same sound at a volume from 0 to 100.
    pub fn at_volume(self, volume: f64) -> Self {
        self.amplified((volume / 100.).clamp(0., 1.))
    }
    /// One of our own sounds at a volume from 0 to 100, as the Python edition played it: the files
    /// are quiet, and some outputs swallow the first few milliseconds while they wake up.
    pub fn chime_at_volume(self, volume: f64) -> Self {
        // The files peak near 0.15 of full scale, so this can't clip.
        let mut sound = self.amplified(4. * (volume / 100.).clamp(0., 1.));
        let quiet = vec![0; sound.rate as usize / 25 * usize::from(sound.channels)];
        sound.samples = [&quiet[..], &sound.samples, &quiet].concat();
        sound
    }
    fn amplified(mut self, gain: f64) -> Self {
        for sample in &mut self.samples {
            // Past full scale it stays there.
            *sample = (f64::from(*sample) * gain).round() as i16;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(channels: u16, rate: u32, extra: bool, samples: &[i16]) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0".to_vec();
        out.extend(channels.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend([0; 6]);
        out.extend(16u16.to_le_bytes());
        if extra {
            // An odd size, so one byte of padding follows.
            out.extend(b"LIST\x03\0\0\0abc\0");
        }
        out.extend(b"data");
        out.extend((samples.len() as u32 * 2).to_le_bytes());
        out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        out
    }
    #[test]
    fn wav_files_are_read_whatever_else_is_in_them() {
        for extra in [false, true] {
            let pcm = parse(&file(2, 48000, extra, &[1, -2, 3, 4, 5])).unwrap();
            assert_eq!((pcm.channels, pcm.rate), (2, 48000));
            assert_eq!(pcm.samples, [1, -2, 3, 4], "half a frame is dropped");
        }
        let whole = file(1, 16000, true, &[7; 4]);
        for cut in 0..whole.len() {
            let _ = parse(&whole[..cut]);
        }
        assert!(parse(b"RIFF\0\0\0\0WAVE").is_err());
        assert!(parse(&file(0, 16000, false, &[1])).is_err());
    }
    #[test]
    fn speech_is_mono_at_16_khz() {
        let pcm = parse(&file(2, 32000, false, &[100, 300, 0, 0, 400, 600, 0, 0])).unwrap();
        assert_eq!(pcm.for_speech(), [200, 500]);
        let pcm = parse(&file(1, 8000, false, &[0, 100, 200])).unwrap();
        assert_eq!(pcm.for_speech(), [0, 50, 100, 150, 200, 200]);
        let empty = parse(&file(1, 22050, false, &[])).unwrap();
        assert!(empty.for_speech().is_empty());
    }
    #[test]
    fn volume_scales_and_never_boosts() {
        let pcm = parse(&file(1, 16000, false, &[1000, i16::MIN])).unwrap();
        assert_eq!(pcm.clone().at_volume(50.).samples, [500, -16384]);
        assert_eq!(pcm.clone().at_volume(0.).samples, [0, 0]);
        assert_eq!(pcm.clone().at_volume(900.).samples, pcm.samples);
    }
    #[test]
    fn chimes_are_louder_than_their_files_and_start_with_silence() {
        let pcm = Pcm {
            rate: 1000,
            channels: 2,
            samples: vec![100, -100, 30000, -30000],
        };
        let chime = pcm.clone().chime_at_volume(50.);
        assert_eq!(chime.samples.len(), 4 + 2 * 80, "40 ms before and after");
        assert!(chime.samples[..80].iter().all(|&s| s == 0));
        assert_eq!(chime.samples[80..84], [200, -200, i16::MAX, i16::MIN]);
        assert!(chime.samples[84..].iter().all(|&s| s == 0));
        assert!(pcm.chime_at_volume(0.).samples.iter().all(|&s| s == 0));
    }
}
