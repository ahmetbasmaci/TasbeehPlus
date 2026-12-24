//! Streaming downmix + band-limited resampling to 16 kHz.
//!
//! Plain linear interpolation from 48 kHz folds everything above 8 kHz back into the speech band
//! (heard as distorted س/ش/ص) and resets its phase at every callback. This windowed-sinc polyphase
//! filter removes those frequencies first and carries its state across callbacks.

use std::f64::consts::PI;

const TARGET_RATE: u32 = 16_000;
const ZERO_CROSSINGS: f64 = 16.0;
/// Pass-band edge as a fraction of the lower Nyquist frequency.
const ROLLOFF: f64 = 0.92;

pub struct StreamResampler {
    channels: usize,
    /// Output/input rates divided by their GCD.
    up: usize,
    down: usize,
    /// One FIR per output phase; empty when the input is already 16 kHz.
    phases: Vec<Vec<f32>>,
    history: Vec<f32>,
    partial_frame: Vec<f32>,
    phase: usize,
}

impl StreamResampler {
    pub fn new(input_rate: u32, channels: usize) -> Self {
        let rate = if input_rate == 0 { TARGET_RATE } else { input_rate };
        let divisor = gcd(rate, TARGET_RATE);
        let (up, down) = ((TARGET_RATE / divisor) as usize, (rate / divisor) as usize);
        let mut phases = Vec::new();
        let mut history = Vec::new();
        if up != down {
            // Cutoff in cycles per input sample.
            let cutoff = 0.5 * ROLLOFF * (TARGET_RATE as f64 / rate as f64).min(1.0);
            let half = (ZERO_CROSSINGS / (2.0 * cutoff)).ceil();
            let taps = 2 * half as usize;
            for p in 0..up {
                let center = half - 1.0 + p as f64 / up as f64;
                let raw: Vec<f64> = (0..taps)
                    .map(|n| {
                        let x = n as f64 - center;
                        let sinc = if x.abs() < 1e-9 {
                            2.0 * cutoff
                        } else {
                            (2.0 * PI * cutoff * x).sin() / (PI * x)
                        };
                        let w = (x / half).clamp(-1.0, 1.0);
                        sinc * (0.42 + 0.5 * (PI * w).cos() + 0.08 * (2.0 * PI * w).cos())
                    })
                    .collect();
                let gain: f64 = raw.iter().sum();
                phases.push(raw.iter().map(|v| (v / gain) as f32).collect());
            }
            history = vec![0.0; taps - 1];
        }
        Self {
            channels: channels.max(1),
            up,
            down,
            phases,
            history,
            partial_frame: Vec::new(),
            phase: 0,
        }
    }

    pub fn process(&mut self, interleaved: &[f32]) -> Vec<f32> {
        self.partial_frame.extend_from_slice(interleaved);
        let usable = self.partial_frame.len() / self.channels * self.channels;
        let scale = 1.0 / self.channels as f32;
        let mono = self.partial_frame[..usable]
            .chunks_exact(self.channels)
            .map(|f| f.iter().sum::<f32>() * scale);

        if self.phases.is_empty() {
            let out = mono.collect();
            self.partial_frame.drain(..usable);
            return out;
        }

        self.history.extend(mono);
        self.partial_frame.drain(..usable);
        let taps = self.phases[0].len();
        let mut out = Vec::with_capacity(self.history.len() * self.up / self.down + 1);
        let mut start = 0;
        while start + taps <= self.history.len() {
            let window = &self.history[start..start + taps];
            out.push(window.iter().zip(&self.phases[self.phase]).map(|(x, h)| x * h).sum());
            let next = self.phase + self.down;
            start += next / self.up;
            self.phase = next % self.up;
        }
        self.history.drain(..start);
        out
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freq: f64, rate: u32, seconds: f64) -> Vec<f32> {
        (0..(rate as f64 * seconds) as usize)
            .map(|n| (2.0 * PI * freq * n as f64 / rate as f64).sin() as f32)
            .collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn keeps_speech_and_rejects_aliases() {
        for rate in [48_000, 44_100, 96_000] {
            let speech = StreamResampler::new(rate, 1).process(&tone(3_000.0, rate, 1.0));
            let alias = StreamResampler::new(rate, 1).process(&tone(11_000.0, rate, 1.0));
            assert!((speech.len() as i64 - 16_000).abs() < 40, "{rate}: {}", speech.len());
            assert!((rms(&speech[400..]) - 0.707).abs() < 0.01);
            assert!(rms(&alias[400..]) < 0.002, "{rate}: alias {}", rms(&alias[400..]));
        }
    }

    #[test]
    fn callback_size_does_not_change_the_output() {
        for rate in [48_000, 44_100, 8_000, 16_000] {
            let mono = tone(1_000.0, rate, 0.5);
            let stereo: Vec<f32> = mono.iter().flat_map(|&s| [s, s]).collect();
            let whole = StreamResampler::new(rate, 2).process(&stereo);
            let mut stream = StreamResampler::new(rate, 2);
            let pieces: Vec<f32> = stereo.chunks(333).flat_map(|c| stream.process(c)).collect();
            assert_eq!(whole, pieces, "{rate}");
        }
    }
}
