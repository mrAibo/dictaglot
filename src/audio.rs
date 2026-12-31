//! Streaming conversion of microphone audio to 16 kHz mono.
use std::f64::consts::PI;

pub struct Resampler {
    /// Output sample n lies at n * down / up input samples.
    up: usize,
    down: usize,
    taps: usize,
    /// One normalized filter per phase (the fraction of an input sample, in 1/up), made once.
    kernels: Vec<f32>,
    phase: usize,
    buf: Vec<f32>,
}

impl Resampler {
    pub fn new(rate: u32) -> Self {
        let (mut g, mut r) = (rate as usize, 16000);
        while r > 0 {
            (g, r) = (r, g % r);
        }
        let (up, down) = (16000 / g, rate as usize / g);
        let step = down as f64 / up as f64;
        let cutoff = (1.0 / step).min(1.0) * 0.92;
        // the faster the microphone, the longer the filter: 96 and 192 kHz would alias otherwise
        let taps = ((16.0 * step).ceil() as usize).next_multiple_of(2).max(48);
        let half = (taps / 2) as f64;
        let mut kernels = Vec::with_capacity(if up == down { 0 } else { up * taps });
        for phase in 0..if up == down { 0 } else { up } {
            let kernel: Vec<f64> = (0..taps)
                .map(|i| {
                    let t = i as f64 - half - phase as f64 / up as f64;
                    let sinc = if t.abs() < 1e-9 { cutoff } else { (PI * t * cutoff).sin() / (PI * t) };
                    sinc * (0.5 + 0.5 * (PI * t / (half + 1.0)).cos())
                })
                .collect();
            let norm: f64 = kernel.iter().sum();
            kernels.extend(kernel.iter().map(|w| (w / norm) as f32));
        }
        Self { up, down, taps, kernels, phase: 0, buf: vec![0.0; taps / 2] }
    }

    pub fn push(&mut self, x: &[f32]) -> Vec<f32> {
        if self.up == self.down {
            return x.to_vec();
        }
        self.buf.extend_from_slice(x);
        let mut out = Vec::with_capacity(x.len() * self.up / self.down + 1);
        let mut start = 0;
        while start + self.taps <= self.buf.len() {
            let kernel = &self.kernels[self.phase * self.taps..][..self.taps];
            out.push(self.buf[start..].iter().zip(kernel).map(|(v, w)| v * w).sum());
            self.phase += self.down;
            start += self.phase / self.up;
            self.phase %= self.up;
        }
        self.buf.drain(..start);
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

    #[test]
    fn keeps_speech_and_removes_what_16_khz_cannot_hold() {
        for rate in [44100, 48000, 96000, 192000] {
            let loudness = |hz: f64| {
                let x: Vec<f32> = (0..rate).map(|n| (2.0 * PI * hz * n as f64 / rate as f64).sin() as f32).collect();
                let y = Resampler::new(rate).push(&x);
                (y[100..].iter().map(|v| v * v).sum::<f32>() / (y.len() - 100) as f32).sqrt()
            };
            assert!((loudness(1000.0) - 0.707).abs() < 0.01, "{rate}: {}", loudness(1000.0));
            assert!(loudness(11000.0) < 0.02, "{rate}: {}", loudness(11000.0));
        }
    }
}
