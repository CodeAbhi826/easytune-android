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
    env: f32,
    env_full: f32,
    gain: f32,
    gate_gain: f32,
    atk: f32,
    rel: f32,
    gate_atk: f32,
    gate_rel: f32,
    threshold: f32,
    slope: f32,
    gate_floor: f32,
    ln_gate: f32,
    ln_span: f32,
    ln_boost_max: f32,
    enabled: bool,
}

impl Compressor {
    pub fn new(sample_rate: u32) -> Self {
        let fs = sample_rate as f32;
        let fs64 = sample_rate as f64;

        // -15.0 dBFS downward threshold
        let threshold = 10f32.powf(-15.0 / 20.0);
        // -54.0 dBFS gate floor
        let gate_floor = 10f32.powf(-54.0 / 20.0);
        // +5.5 dB upward leveling boost max
        let boost_max = 10f32.powf(5.5 / 20.0);
        let ln_gate = gate_floor.ln();
        let ln_span = (threshold.ln() - ln_gate).max(0.1);
        let ln_boost_max = boost_max.ln();

        Self {
            det_hp: [
                Biquad::highpass(fs64, 300.0, FRAC_1_SQRT_2),
                Biquad::highpass(fs64, 300.0, FRAC_1_SQRT_2),
            ],
            env: 0.0,
            env_full: 0.0,
            gain: 1.0,
            gate_gain: 1.0,
            atk: coef(25.0, fs),
            rel: coef(250.0, fs),
            gate_atk: coef(5.0, fs),
            gate_rel: coef(250.0, fs),
            threshold,
            slope: 1.0 - 1.0 / 2.2, // ratio = 2.2:1
            gate_floor,
            ln_gate,
            ln_span,
            ln_boost_max,
            enabled: true,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn current_gain(&self) -> f32 {
        self.gain * self.gate_gain
    }

    #[inline]
    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        if !self.enabled {
            return;
        }

        let thr = self.threshold;
        let slope = self.slope;
        let gate_floor = self.gate_floor;
        let ln_gate = self.ln_gate;
        let ln_span = self.ln_span;
        let ln_boost_max = self.ln_boost_max;

        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            // Sidechain high-passed detector
            let dl = self.det_hp[0].process(*a).abs();
            let dr = self.det_hp[1].process(*b).abs();
            let det = dl.max(dr);

            let a_c = if det > self.env { self.atk } else { self.rel };
            self.env += a_c * (det - self.env);

            let full_det = (*a).abs().max((*b).abs());
            let full_c = if full_det > self.env_full { self.atk } else { self.rel };
            self.env_full += full_c * (full_det - self.env_full);

            let env_up = self.env.max(self.env_full);

            let (target_agc, target_gate) = if self.env > thr {
                ((self.env / thr).powf(-slope), 1.0)
            } else if env_up > thr {
                (1.0, 1.0)
            } else if env_up > gate_floor {
                let x = ((env_up.ln() - ln_gate) / ln_span).clamp(0.0, 1.0);
                let curve = (1.0 - x).powf(0.80);
                ((curve * ln_boost_max).exp(), 1.0)
            } else {
                let gate = if env_up > 1e-9 {
                    (env_up / gate_floor).sqrt().min(1.0)
                } else {
                    0.0
                };
                (1.0, gate)
            };

            let g_c = if target_agc < self.gain { self.atk } else { self.rel };
            self.gain += g_c * (target_agc - self.gain);

            let gt_c = if target_gate > self.gate_gain { self.gate_atk } else { self.gate_rel };
            self.gate_gain += gt_c * (target_gate - self.gate_gain);

            let g = self.gain * self.gate_gain;
            *a *= g;
            *b *= g;
        }
    }

    pub fn reset(&mut self) {
        self.det_hp[0].reset();
        self.det_hp[1].reset();
        self.env = 0.0;
        self.env_full = 0.0;
        self.gain = 1.0;
        self.gate_gain = 1.0;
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
        // -0.8 dBFS = 0.91201085
        let threshold = 10f32.powf(-0.8 / 20.0);

        Self {
            gain: 1.0,
            atk: coef(0.12, fs),
            rel: coef(45.0, fs),
            threshold,
            clip: 0.95,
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
