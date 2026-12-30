//! Streaming conversion of microphone audio to 16 kHz mono.
use std::f64::consts::PI;

const TAPS: usize = 48;

pub struct Resampler {
    step: f64,
    pos: f64,
    cutoff: f64,
    buf: Vec<f32>,
}

impl Resampler {
    pub fn new(rate: u32) -> Self {
        Self {
            step: rate as f64 / 16000.0,
            pos: 0.0,
            cutoff: (16000.0 / rate as f64).min(1.0) * 0.92,
            buf: vec![0.0; TAPS / 2],
        }
    }

    pub fn push(&mut self, x: &[f32]) -> Vec<f32> {
        if self.step == 1.0 {
            return x.to_vec();
        }
        self.buf.extend_from_slice(x);
        let mut out = Vec::with_capacity((x.len() as f64 / self.step) as usize + 1);
        while self.pos as usize + TAPS <= self.buf.len() {
            let start = self.pos as usize;
            let frac = self.pos - start as f64;
            let (mut sum, mut norm) = (0.0f64, 0.0f64);
            for (i, &v) in self.buf[start..start + TAPS].iter().enumerate() {
                let t = i as f64 - (TAPS / 2) as f64 - frac;
                let sinc = if t.abs() < 1e-9 {
                    self.cutoff
                } else {
                    (PI * t * self.cutoff).sin() / (PI * t)
                };
                let w = sinc * (0.5 + 0.5 * (PI * t / (TAPS / 2 + 1) as f64).cos());
                sum += w * v as f64;
                norm += w;
            }
            out.push((sum / norm) as f32);
            self.pos += self.step;
        }
        let used = (self.pos as usize).min(self.buf.len());
        self.buf.drain(..used);
        self.pos -= used as f64;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_size_does_not_change_the_result() {
        for rate in [8000, 44100, 48000] {
            let x: Vec<f32> = (0..rate).map(|n| (n as f32 * 0.02).sin()).collect();
            let whole = Resampler::new(rate).push(&x);
            let mut r = Resampler::new(rate);
            let parts: Vec<f32> = x.chunks(173).flat_map(|c| r.push(c)).collect();
            assert_eq!(whole.len(), parts.len());
            assert!(whole.iter().zip(&parts).all(|(a, b)| (a - b).abs() < 1e-4));
            assert!((whole.len() as i64 - 16000).abs() < 60, "{}", whole.len());
        }
    }
}
