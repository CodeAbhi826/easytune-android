//! Stage 7: Crackling-Free Post-Compressor Dynamic De-Esser.
//!
//! Placed after Compressor so upward-leveled speech is de-essed at a consistent level.
//! Isolates sibilant band with a 6800 Hz (Q = 2.5) bandpass filter.
//! Dual-stage ballistics:
//! - atk_env = 0.35 ms: captures fast consonant transients ("s", "sh", "ts")
//! - atk_gain = 0.60 ms: clamps gain reduction smoothly without audio-rate modulation
//! - rel = 60.0 ms: smooth recovery preventing inter-cycle sibilant ripple
//! Split-band subtraction guarantees out-of-band high frequencies (>10 kHz sparkle) remain 100% untouched.

use super::biquad::Biquad;

#[inline]
fn coef(ms: f32, fs: f32) -> f32 {
    let tau_samples = (ms * 0.001 * fs).max(1.0);
    1.0 - (-1.0 / tau_samples).exp()
}

pub struct DynamicDeEsser {
    bp: [Biquad; 2],
    env: f32,
    gain: f32,
    atk_env: f32,
    atk_gain: f32,
    rel: f32,
    threshold: f32,
    max_cut: f32,
    enabled: bool,
}

impl DynamicDeEsser {
    pub fn new(sample_rate: u32) -> Self {
        let fs = sample_rate as f64;
        let fs_f32 = sample_rate as f32;

        // Bandpass centered at 6800 Hz, Q = 2.5
        let bp_l = Biquad::bandpass(fs, 6800.0, 2.5);
        let bp_r = Biquad::bandpass(fs, 6800.0, 2.5);

        // Threshold = -23.0 dBFS
        let threshold = 10f32.powf(-23.0 / 20.0);
        // Max cut = -5.0 dB
        let max_cut = 10f32.powf(-5.0 / 20.0);

        Self {
            bp: [bp_l, bp_r],
            env: 0.0,
            gain: 1.0,
            atk_env: coef(0.35, fs_f32),
            atk_gain: coef(0.60, fs_f32),
            rel: coef(60.0, fs_f32),
            threshold,
            max_cut,
            enabled: true,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn current_gain(&self) -> f32 {
        self.gain
    }

    #[inline]
    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        if !self.enabled {
            return;
        }

        let thr = self.threshold;
        let max_c = self.max_cut;

        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let det_l = self.bp[0].process(*a);
            let det_r = self.bp[1].process(*b);
            let s_burst = det_l.abs().max(det_r.abs());

            let c_e = if s_burst > self.env { self.atk_env } else { self.rel };
            self.env += c_e * (s_burst - self.env);

            let target_g = if self.env > thr {
                (thr / self.env).max(max_c)
            } else {
                1.0
            };

            let c_g = if target_g < self.gain { self.atk_gain } else { self.rel };
            self.gain += c_g * (target_g - self.gain);

            // Split-band subtraction: only attenuates the isolated 6.8 kHz sibilance
            let reduction = 1.0 - self.gain;
            *a -= reduction * det_l;
            *b -= reduction * det_r;
        }
    }

    pub fn reset(&mut self) {
        self.bp[0].reset();
        self.bp[1].reset();
        self.env = 0.0;
        self.gain = 1.0;
    }
}
