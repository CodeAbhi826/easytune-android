//! Stage 1: Zero-Latency Sub-Bass & Upper-Bass Chebyshev Harmonic Synthesis.
//!
//! Acoustic profile: Samsung Galaxy A20 Dual-Speaker Mod.
//! Bottom micro-speaker (F0 ≈ 650 Hz) and earpiece (F0 ≈ 900 Hz).
//! Frequencies below 130 Hz cause mechanical rattle on the earpiece.
//! We split input at 135.0 Hz via LR4, sum sub-bass to mono, and synthesize
//! 2nd, 3rd, and 4th Chebyshev harmonics (2f + 3f + 4f) into the 180-420 Hz
//! coupling zone where both transducers radiate cleanly.

use super::biquad::{Biquad, Lr4, Lr4Crossover};
use std::f64::consts::FRAC_1_SQRT_2;

#[inline]
fn coef(ms: f32, fs: f32) -> f32 {
    let tau_samples = (ms * 0.001 * fs).max(1.0);
    1.0 - (-1.0 / tau_samples).exp()
}

pub struct HarmonicBass {
    _fs: f32,
    crossover_l: Lr4Crossover,
    crossover_r: Lr4Crossover,
    harm_hp: Biquad,
    harm_lp: Lr4,

    // Envelope tracking states
    env_pk: f32,
    env: f32,
    x2_mean: f32,
    x4_mean: f32,
    env_fast: f32,
    env_slow: f32,

    // Time constant filter coefficients
    atk_pk: f32,
    rel_pk: f32,
    smooth_env: f32,
    atk_fast: f32,
    rel_fast: f32,
    atk_slow: f32,
    rel_slow: f32,

    direct_gain: f32,
    bass_gain: f32,
    bypassed: bool,
    bypass_fade: f32,
    slew: f32,
}

impl HarmonicBass {
    pub fn new(sample_rate: u32) -> Self {
        let fs = sample_rate as f32;
        let fs64 = sample_rate as f64;

        Self {
            _fs: fs,
            crossover_l: Lr4Crossover::new(fs64, 135.0),
            crossover_r: Lr4Crossover::new(fs64, 135.0),
            harm_hp: Biquad::highpass(fs64, 145.0, FRAC_1_SQRT_2),
            harm_lp: Lr4::lowpass(fs64, 420.0),

            env_pk: 0.0,
            env: 0.0,
            x2_mean: 0.0,
            x4_mean: 0.0,
            env_fast: 0.0,
            env_slow: 0.0,

            atk_pk: coef(0.5, fs),
            rel_pk: coef(80.0, fs),
            smooth_env: coef(12.0, fs),
            atk_fast: coef(2.0, fs),
            rel_fast: coef(20.0, fs),
            atk_slow: coef(25.0, fs),
            rel_slow: coef(80.0, fs),

            direct_gain: 1.0,
            bass_gain: 0.58,
            bypassed: false,
            bypass_fade: 0.0,
            slew: 1.0 / (0.020 * fs).max(1.0),
        }
    }

    pub fn set_bypass(&mut self, bypassed: bool) {
        self.bypassed = bypassed;
    }

    pub fn is_bypassed(&self) -> bool {
        self.bypassed
    }

    #[inline]
    pub fn process_sample(&mut self, sl: f32, sr: f32) -> (f32, f32) {
        // 1. LR4 Crossover split at 135.0 Hz with 0.0 ms delay
        let (low_l, high_l) = self.crossover_l.split(sl);
        let (low_r, high_r) = self.crossover_r.split(sr);

        // Sum sub-bass to mono
        let x = 0.5 * (low_l + low_r);
        let ax = x.abs();

        // 2. Two-Stage Ripple-Free Peak Envelope
        let c_pk = if ax > self.env_pk { self.atk_pk } else { self.rel_pk };
        self.env_pk += c_pk * (ax - self.env_pk);
        let c_env = if self.env_pk > self.env * 1.15 { self.atk_pk } else { self.smooth_env };
        self.env += c_env * (self.env_pk - self.env);

        // 3. Smooth Hermite S-Curve Gate (-52 dBFS to -40 dBFS)
        // 0.0025 ≈ -52 dBFS, 0.0100 ≈ -40 dBFS
        let g_t = ((self.env - 0.0025) / 0.0075).clamp(0.0, 1.0);
        let gate = g_t * g_t * (3.0 - 2.0 * g_t);

        // 4. Scale-Invariant Differential Transient "Thud" Shaper
        let c_f = if ax > self.env_fast { self.atk_fast } else { self.rel_fast };
        self.env_fast += c_f * (ax - self.env_fast);
        let c_s = if ax > self.env_slow { self.atk_slow } else { self.rel_slow };
        self.env_slow += c_s * (ax - self.env_slow);

        let trans_norm = ((self.env_fast - self.env_slow) / self.env_fast.max(0.03)).clamp(0.0, 1.0);
        let thud_boost = 1.0 + 0.32 * trans_norm * gate; // +2.4 dB punch on kick attacks

        // 5. C^infinity Algebraic Soft-Normalizer & Zero-At-Rest Chebyshev Polynomials
        let norm_denom = (self.env * self.env + x * x + 1e-8).sqrt();
        let x_hat = x / norm_denom;
        let x2 = x_hat * x_hat;
        self.x2_mean += self.smooth_env * (x2 - self.x2_mean);
        let h2 = -2.0 * (x2 - self.x2_mean); // 2f harmonic, 0.0 at rest
        let h3 = 3.0 * x_hat - 4.0 * (x2 * x_hat); // 3f harmonic
        let x4 = x2 * x2;
        let h4_inst = 8.0 * x4 - 8.0 * x2;
        self.x4_mean += self.smooth_env * (h4_inst - self.x4_mean);
        let h4 = h4_inst - self.x4_mean; // 4f harmonic

        let raw_harm = (self.env * 1.35) * gate * thud_boost * (0.45 * h2 + 0.38 * h3 + 0.17 * h4);

        // Band-limit harmonics: 145 Hz HPF + 420 Hz LR4 LPF
        let harm_hp = self.harm_hp.process(raw_harm);
        let harm_filtered = self.harm_lp.process(harm_hp);

        // Smooth bypass fade: 0.0 = Active DSP (harmonics active, sub-bass cut), 1.0 = Bypassed (dry low band passed)
        let target_fade = if self.bypassed { 1.0 } else { 0.0 };
        if (self.bypass_fade - target_fade).abs() > self.slew {
            if self.bypass_fade < target_fade {
                self.bypass_fade += self.slew;
            } else {
                self.bypass_fade -= self.slew;
            }
        } else {
            self.bypass_fade = target_fade;
        }

        let effective_bass_gain = self.bass_gain * (1.0 - self.bypass_fade);
        let out_l = self.direct_gain * high_l + self.bypass_fade * low_l + effective_bass_gain * harm_filtered;
        let out_r = self.direct_gain * high_r + self.bypass_fade * low_r + effective_bass_gain * harm_filtered;

        (out_l, out_r)
    }

    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let (ol, or_) = self.process_sample(*a, *b);
            *a = ol;
            *b = or_;
        }
    }

    pub fn reset(&mut self) {
        self.crossover_l.reset();
        self.crossover_r.reset();
        self.harm_hp.reset();
        self.harm_lp.reset();
        self.env_pk = 0.0;
        self.env = 0.0;
        self.x2_mean = 0.0;
        self.x4_mean = 0.0;
        self.env_fast = 0.0;
        self.env_slow = 0.0;
    }
}
