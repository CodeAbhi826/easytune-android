//! Stage 5: Phone-Spaced Mid-Preserving Binaural XTC (Cross-Talk Cancellation).
//!
//! Calibrated for the ~15 cm physical separation between Galaxy A20's bottom speaker
//! and front earpiece at typical handheld viewing distance (delta_t ≈ 0.125 ms = 6 samples @ 48 kHz).
//! Mid channel is 100% bit-exact so mono speech, vocals, and lectures have zero comb filtering.

use super::biquad::Biquad;
use std::f64::consts::FRAC_1_SQRT_2;

pub const XTC_MAX_DELAY: usize = 16;

pub struct PhoneStereoXtc {
    width: f32,
    env_m: f32,
    env_s: f32,
    env_coeff: f32,
    side_hp: Biquad,
    xtc_lp: Biquad,
    delay_buf: [f32; XTC_MAX_DELAY],
    delay_idx: usize,
    delay_samples: usize,
    enabled: bool,
}

impl PhoneStereoXtc {
    pub fn new(sample_rate: u32) -> Self {
        let fs = sample_rate as f64;
        let tau_samples = (0.015 * sample_rate as f32).max(1.0);
        let env_coeff = 1.0 - (-1.0 / tau_samples).exp();

        // High-pass Side channel at 200 Hz to prevent excursion / phase cancellation in mobile drivers
        let side_hp = Biquad::highpass(fs, 200.0, FRAC_1_SQRT_2);
        // Low-pass XTC cross-cancellation at 2500 Hz (head-shadow curve)
        let xtc_lp = Biquad::lowpass(fs, 2500.0, FRAC_1_SQRT_2);

        // 0.125 ms inter-speaker acoustic delay (6 samples @ 48 kHz)
        let delay_samples = ((0.000125 * fs).round() as usize).clamp(1, XTC_MAX_DELAY - 1);

        Self {
            width: 1.25,
            env_m: 0.0,
            env_s: 0.0,
            env_coeff,
            side_hp,
            xtc_lp,
            delay_buf: [0.0; XTC_MAX_DELAY],
            delay_idx: 0,
            delay_samples,
            enabled: true,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        let m = 0.5 * (l + r);
        let s = 0.5 * (l - r);

        if !self.enabled {
            return (l, r);
        }

        let c = self.env_coeff;
        self.env_m += c * (m.abs() - self.env_m);
        self.env_s += c * (s.abs() - self.env_s);

        let stereo_ratio = if self.env_m + self.env_s > 1e-4 {
            (2.0 * self.env_s / (self.env_m + self.env_s)).min(1.0)
        } else {
            0.0
        };

        let delta_w = (self.width - 1.0) * stereo_ratio;
        let s_hp = self.side_hp.process(s);

        let read_idx = (self.delay_idx + XTC_MAX_DELAY - self.delay_samples) % XTC_MAX_DELAY;
        let s_delayed = self.delay_buf[read_idx];
        self.delay_buf[self.delay_idx] = s_hp;
        self.delay_idx = (self.delay_idx + 1) % XTC_MAX_DELAY;

        let s_xtc = self.xtc_lp.process(s_delayed);
        let s_enh = s + delta_w * (0.65 * s_hp + 0.35 * s_xtc);

        (m + s_enh, m - s_enh)
    }

    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let (ol, or_) = self.process_sample(*a, *b);
            *a = ol;
            *b = or_;
        }
    }

    pub fn reset(&mut self) {
        self.env_m = 0.0;
        self.env_s = 0.0;
        self.side_hp.reset();
        self.xtc_lp.reset();
        self.delay_buf.fill(0.0);
        self.delay_idx = 0;
    }
}
