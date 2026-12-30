//! Subtle synthesized acoustic UI sound effects (zero background music, zero external assets).
//! All WAV buffers are computed once and kept `'static` so Win32 `SND_MEMORY | SND_ASYNC` stays safe.

use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundEffect {
    Reminder,
    WirdComplete,
    AllWirdsComplete,
    StepComplete,
    MicOn,
    MicOff,
}

const SAMPLE_RATE: u32 = 44_100;

struct Tone {
    start_ms: f32,
    duration_ms: f32,
    freq_hz: f32,
    amplitude: f32,
    attack_ms: f32,
    decay_rate: f32,
    harmonic_2: f32,
}

fn wav_bytes(effect: SoundEffect) -> &'static [u8] {
    match effect {
        SoundEffect::Reminder => {
            static BUF: OnceLock<Vec<u8>> = OnceLock::new();
            BUF.get_or_init(|| build_effect_wav(effect))
        }
        SoundEffect::WirdComplete => {
            static BUF: OnceLock<Vec<u8>> = OnceLock::new();
            BUF.get_or_init(|| build_effect_wav(effect))
        }
        SoundEffect::AllWirdsComplete => {
            static BUF: OnceLock<Vec<u8>> = OnceLock::new();
            BUF.get_or_init(|| build_effect_wav(effect))
        }
        SoundEffect::StepComplete => {
            static BUF: OnceLock<Vec<u8>> = OnceLock::new();
            BUF.get_or_init(|| build_effect_wav(effect))
        }
        SoundEffect::MicOn => {
            static BUF: OnceLock<Vec<u8>> = OnceLock::new();
            BUF.get_or_init(|| build_effect_wav(effect))
        }
        SoundEffect::MicOff => {
            static BUF: OnceLock<Vec<u8>> = OnceLock::new();
            BUF.get_or_init(|| build_effect_wav(effect))
        }
    }
}

fn build_effect_wav(effect: SoundEffect) -> Vec<u8> {
    let (total_ms, tones): (f32, &[Tone]) = match effect {
        SoundEffect::MicOn => (
            140.0,
            &[
                Tone { start_ms: 0.0, duration_ms: 52.0, freq_hz: 520.0, amplitude: 0.24, attack_ms: 5.0, decay_rate: 7.0, harmonic_2: 0.12 },
                Tone { start_ms: 48.0, duration_ms: 82.0, freq_hz: 740.0, amplitude: 0.26, attack_ms: 5.0, decay_rate: 6.5, harmonic_2: 0.12 },
            ],
        ),
        SoundEffect::MicOff => (
            140.0,
            &[
                Tone { start_ms: 0.0, duration_ms: 52.0, freq_hz: 640.0, amplitude: 0.24, attack_ms: 5.0, decay_rate: 7.0, harmonic_2: 0.12 },
                Tone { start_ms: 48.0, duration_ms: 82.0, freq_hz: 420.0, amplitude: 0.24, attack_ms: 5.0, decay_rate: 6.5, harmonic_2: 0.10 },
            ],
        ),
        SoundEffect::Reminder => (
            500.0,
            &[
                Tone { start_ms: 0.0, duration_ms: 280.0, freq_hz: 587.33, amplitude: 0.22, attack_ms: 10.0, decay_rate: 4.2, harmonic_2: 0.10 },
                Tone { start_ms: 140.0, duration_ms: 340.0, freq_hz: 880.0, amplitude: 0.20, attack_ms: 10.0, decay_rate: 3.8, harmonic_2: 0.08 },
            ],
        ),
        SoundEffect::WirdComplete => (
            740.0,
            &[
                Tone { start_ms: 0.0, duration_ms: 380.0, freq_hz: 523.25, amplitude: 0.21, attack_ms: 10.0, decay_rate: 3.6, harmonic_2: 0.10 },
                Tone { start_ms: 110.0, duration_ms: 420.0, freq_hz: 659.25, amplitude: 0.20, attack_ms: 10.0, decay_rate: 3.4, harmonic_2: 0.09 },
                Tone { start_ms: 220.0, duration_ms: 500.0, freq_hz: 783.99, amplitude: 0.22, attack_ms: 10.0, decay_rate: 3.1, harmonic_2: 0.08 },
            ],
        ),
        SoundEffect::StepComplete => (
            260.0,
            &[
                Tone { start_ms: 0.0, duration_ms: 110.0, freq_hz: 659.25, amplitude: 0.18, attack_ms: 6.0, decay_rate: 5.0, harmonic_2: 0.08 },
                Tone { start_ms: 85.0, duration_ms: 165.0, freq_hz: 880.0, amplitude: 0.20, attack_ms: 6.0, decay_rate: 4.5, harmonic_2: 0.08 },
            ],
        ),
        SoundEffect::AllWirdsComplete => (
            980.0,
            &[
                Tone { start_ms: 0.0, duration_ms: 420.0, freq_hz: 523.25, amplitude: 0.20, attack_ms: 10.0, decay_rate: 3.4, harmonic_2: 0.10 },
                Tone { start_ms: 110.0, duration_ms: 450.0, freq_hz: 659.25, amplitude: 0.19, attack_ms: 10.0, decay_rate: 3.3, harmonic_2: 0.09 },
                Tone { start_ms: 220.0, duration_ms: 490.0, freq_hz: 783.99, amplitude: 0.20, attack_ms: 10.0, decay_rate: 3.1, harmonic_2: 0.08 },
                Tone { start_ms: 330.0, duration_ms: 620.0, freq_hz: 1046.5, amplitude: 0.21, attack_ms: 10.0, decay_rate: 2.9, harmonic_2: 0.06 },
            ],
        ),
    };

    let sample_count = ((total_ms / 1000.0) * SAMPLE_RATE as f32).ceil() as usize;
    let mut pcm = vec![0.0f32; sample_count];

    for tone in tones {
        let start_idx = ((tone.start_ms / 1000.0) * SAMPLE_RATE as f32) as usize;
        let dur_samples = ((tone.duration_ms / 1000.0) * SAMPLE_RATE as f32) as usize;
        let attack_samples = ((tone.attack_ms / 1000.0) * SAMPLE_RATE as f32).max(1.0);
        let release_samples = (0.020 * SAMPLE_RATE as f32).max(1.0);

        for offset in 0..dur_samples {
            let idx = start_idx + offset;
            if idx >= sample_count {
                break;
            }
            let t = offset as f32 / SAMPLE_RATE as f32;
            let norm_t = offset as f32 / dur_samples.max(1) as f32;
            let attack = if (offset as f32) < attack_samples {
                0.5 * (1.0 - (std::f32::consts::PI * offset as f32 / attack_samples).cos())
            } else {
                1.0
            };
            let remain = dur_samples.saturating_sub(offset) as f32;
            let release = if remain < release_samples {
                0.5 * (1.0 - (std::f32::consts::PI * remain / release_samples).cos())
            } else {
                1.0
            };
            let decay = (-tone.decay_rate * norm_t).exp();
            let env = attack * release * decay;
            let fundamental = (2.0 * std::f32::consts::PI * tone.freq_hz * t).sin();
            let harmonic = (4.0 * std::f32::consts::PI * tone.freq_hz * t).sin() * tone.harmonic_2;
            pcm[idx] += tone.amplitude * env * (fundamental + harmonic);
        }
    }

    encode_wav_16bit_mono(&pcm, SAMPLE_RATE)
}

fn encode_wav_16bit_mono(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32 + data_bytes;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for &s in samples {
        let clamped = s.clamp(-0.40, 0.40);
        let q = (clamped * i16::MAX as f32).round() as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    out
}

/// Plays the selected sound asynchronously without blocking the UI or audio pipeline.
pub fn play(effect: SoundEffect) {
    #[cfg(target_os = "windows")]
    {
        win_audio::play_memory(wav_bytes(effect));
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = wav_bytes(effect);
    }
}

#[cfg(target_os = "windows")]
mod win_audio {
    use std::ffi::c_void;
    use std::ptr;

    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;

    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundA(psz_sound: *const u8, hmod: *mut c_void, fdw_sound: u32) -> i32;
    }

    pub fn play_memory(wav: &'static [u8]) {
        unsafe {
            PlaySoundA(
                wav.as_ptr(),
                ptr::null_mut(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_effects_generate_valid_non_clipping_wav() {
        for effect in [
            SoundEffect::Reminder,
            SoundEffect::WirdComplete,
            SoundEffect::AllWirdsComplete,
            SoundEffect::StepComplete,
            SoundEffect::MicOn,
            SoundEffect::MicOff,
        ] {
            let wav = wav_bytes(effect);
            assert!(wav.len() > 44, "{effect:?} too short");
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[12..16], b"fmt ");
            assert_eq!(&wav[36..40], b"data");

            let riff_len = u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize;
            let data_len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
            assert_eq!(riff_len + 8, wav.len());
            assert_eq!(data_len + 44, wav.len());
            assert_eq!(data_len % 2, 0);

            let mut max_abs = 0i32;
            for chunk in wav[44..].chunks_exact(2) {
                let s = i16::from_le_bytes([chunk[0], chunk[1]]) as i32;
                max_abs = max_abs.max(s.abs());
            }
            assert!(max_abs > 1000, "{effect:?} appears silent ({max_abs})");
            assert!(
                max_abs <= (0.40 * i16::MAX as f32).ceil() as i32 + 1,
                "{effect:?} exceeds safe amplitude ({max_abs})"
            );
        }
    }
}
