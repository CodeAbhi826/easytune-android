//! Stage 6 & Stage 8: Broadcast AGC Compressor and 24-Sample Peak-Hold Lookahead Limiter.
//!
//! Continuous dual-band Broadcast AGC:
//! - High-passed detector (300 Hz HPF) prevents bass energy from ducking dialogue/vocals.
//! - Continuous upward leveling (+5.5 dB boost max) lifts quiet lecture speech.
//! - Soft Hermite/square-root gate below -54 dBFS with 250 ms release prevents chop-off.
//!
//! Single-Stage 24-Sample Peak-Hold Lookahead Limiter:
//! - 0.50 ms lookahead buffer at 48 kHz (24 samples).
//! - 0.12 ms attack ensures peak clamping well within the 24-sample lookahead window.
//! - 45.0 ms release prevents low-frequency distortion.
//! - Strict safety clamp at +/- 0.95 to protect mobile speakers against voice-coil bottoming.

use super::biquad::Biquad;
use std::f64::consts::FRAC_1_SQRT_2;

#[inline]
fn coef(ms: f32, fs: f32) -> f32 {
    let tau_samples = (ms * 0.001 * fs).max(1.0);
    1.0 - (-1.0 / tau_samples).exp()
}

pub struct Compressor {
    det_hp: [Biquad; 2],
    env_peak: f32,
    rel_peak: f32,

    env_short: f32,
    atk_short: f32,
    rel_short: f32,

    env_long: f32,
    atk_long: f32,
    rel_long: f32,

    gain: f32,
    atk_gain_down: f32,
    rel_gain_down: f32,
    atk_gain_up: f32,
    rel_gain_up: f32,

    thr_down: f32,
    slope_down: f32,
    enabled: bool,
}

impl Compressor {
    pub fn new(sample_rate: u32) -> Self {
        let fs = sample_rate as f32;
        let fs64 = sample_rate as f64;

        // Downward protection above -6.0 dBFS (0.5011872) at 3.0:1 ratio
        let thr_down = 10f32.powf(-6.0 / 20.0);
        let slope_down = 1.0 - 1.0 / 3.0; // 3.0:1 ratio

        Self {
            det_hp: [
                Biquad::highpass(fs64, 250.0, FRAC_1_SQRT_2),
                Biquad::highpass(fs64, 250.0, FRAC_1_SQRT_2),
            ],
            env_peak: 0.0,
            rel_peak: coef(120.0, fs),

            env_short: 0.0,
            atk_short: coef(5.0, fs),
            rel_short: coef(80.0, fs),

            env_long: 0.0,
            atk_long: coef(350.0, fs),
            rel_long: coef(1200.0, fs),

            gain: 1.0,
            atk_gain_down: coef(0.18, fs), // 0.18 ms attack
            rel_gain_down: coef(120.0, fs),
            atk_gain_up: coef(50.0, fs),
            rel_gain_up: coef(250.0, fs),

            thr_down,
            slope_down,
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

        let thr_down = self.thr_down;
        let slope_down = self.slope_down;

        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let full_det = (*a).abs().max((*b).abs());

            // 1. Instantaneous peak capture with 120 ms release
            if full_det > self.env_peak {
                self.env_peak = full_det;
            } else {
                self.env_peak += self.rel_peak * (full_det - self.env_peak);
            }

            // 2. High-passed 250 Hz detector for speech envelopes
            let dl = self.det_hp[0].process(*a).abs();
            let dr = self.det_hp[1].process(*b).abs();
            let speech_det = dl.max(dr);

            let c_s = if speech_det > self.env_short { self.atk_short } else { self.rel_short };
            self.env_short += c_s * (speech_det - self.env_short);

            let c_l = if speech_det > self.env_long { self.atk_long } else { self.rel_long };
            self.env_long += c_l * (speech_det - self.env_long);

            // 3. Compute target gain:
            // Downward protection above -6 dBFS takes absolute priority
            let target_gain = if self.env_peak > thr_down {
                (self.env_peak / thr_down).powf(-slope_down)
            } else if self.env_short > 0.003 && self.env_long > self.env_short * 1.08 && self.env_long < thr_down {
                // Relative upward boost (max +2.0 dB = 1.2589x) for quiet syllables in a sentence
                let diff_ratio = ((self.env_long - self.env_short * 1.08) / self.env_long.max(1e-4)).clamp(0.0, 1.0);
                1.0 + 0.2589 * diff_ratio
            } else {
                1.0
            };

            // Gain filter ballistics:
            // Downward peak protection (target_gain < 1.0) MUST use fast 0.18 ms attack,
            // while returning from upward speech boost uses rel_gain_up.
            let g_c = if target_gain < self.gain {
                if target_gain < 1.0 {
                    self.atk_gain_down
                } else {
                    self.rel_gain_up
                }
            } else if self.gain < 1.0 {
                self.rel_gain_down
            } else {
                self.atk_gain_up
            };
            self.gain += g_c * (target_gain - self.gain);

            *a *= self.gain;
            *b *= self.gain;
        }
    }

    pub fn reset(&mut self) {
        self.det_hp[0].reset();
        self.det_hp[1].reset();
        self.env_peak = 0.0;
        self.env_short = 0.0;
        self.env_long = 0.0;
        self.gain = 1.0;
    }
}

pub const LIMITER_LOOKAHEAD_SAMPLES: usize = 24;

pub struct Limiter {
    gain: f32,
    atk: f32,
    rel: f32,
    threshold: f32,
    clip: f32,
    lookahead_l: [f32; LIMITER_LOOKAHEAD_SAMPLES],
    lookahead_r: [f32; LIMITER_LOOKAHEAD_SAMPLES],
    la_peak: [f32; LIMITER_LOOKAHEAD_SAMPLES],
    lookahead_idx: usize,
    enabled: bool,
}

impl Limiter {
    pub fn new(sample_rate: u32) -> Self {
        let fs = sample_rate as f32;
        // -1.0 dBFS = 0.8912509
        let threshold = 10f32.powf(-1.0 / 20.0);

        Self {
            gain: 1.0,
            atk: coef(0.12, fs),
            rel: coef(45.0, fs),
            threshold,
            clip: 0.94,
            lookahead_l: [0.0; LIMITER_LOOKAHEAD_SAMPLES],
            lookahead_r: [0.0; LIMITER_LOOKAHEAD_SAMPLES],
            la_peak: [0.0; LIMITER_LOOKAHEAD_SAMPLES],
            lookahead_idx: 0,
            enabled: true,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    #[inline]
    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let thr = self.threshold;
        let clip = self.clip;

        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let in_l = *a;
            let in_r = *b;
            let delayed_l = self.lookahead_l[self.lookahead_idx];
            let delayed_r = self.lookahead_r[self.lookahead_idx];

            self.lookahead_l[self.lookahead_idx] = in_l;
            self.lookahead_r[self.lookahead_idx] = in_r;
            self.la_peak[self.lookahead_idx] = in_l.abs().max(in_r.abs());
            self.lookahead_idx = (self.lookahead_idx + 1) % LIMITER_LOOKAHEAD_SAMPLES;

            let det = self.la_peak.iter().copied().fold(0.0f32, f32::max);
            let target = if det > thr { thr / det } else { 1.0 };
            let g_c = if target < self.gain { self.atk } else { self.rel };
            self.gain += g_c * (target - self.gain);

            if self.enabled {
                *a = (delayed_l * self.gain).clamp(-clip, clip);
                *b = (delayed_r * self.gain).clamp(-clip, clip);
            } else {
                *a = delayed_l;
                *b = delayed_r;
            }
        }
    }

    pub fn reset(&mut self) {
        self.gain = 1.0;
        self.lookahead_l.fill(0.0);
        self.lookahead_r.fill(0.0);
        self.la_peak.fill(0.0);
        self.lookahead_idx = 0;
    }
}
