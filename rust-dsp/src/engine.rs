//! Full Zero-Latency Pre-Tuned EasyTune DSP Engine for Samsung Galaxy A20.
//!
//! Complete 8-stage zero-latency processing pipeline:
//!   Stage 1: HarmonicBass    - 135 Hz LR4 split + zero-latency Chebyshev harmonics (2f+3f+4f)
//!   Stage 2: GalaxyA20Eq     - 10-band corrective PEQ (sub-130Hz rattle block, nasal/boxiness notches)
//!   Stage 3: DynamicLoudness - Signal-level programme RMS equal-loudness warmth & air
//!   Stage 4: DialogueEnhancer- 1950 Hz formant intelligibility boost & side ducking
//!   Stage 5: PhoneStereoXtc  - 6-sample inter-speaker delay, 100% bit-exact Mid channel
//!   Stage 6: Compressor      - Dual-band Broadcast AGC (+5.5 dB quiet speech leveling)
//!   Stage 7: DynamicDeEsser  - 6800 Hz split-band post-compressor de-esser
//!   Stage 8: Limiter         - 24-sample peak-hold lookahead limiter + +/-0.95 physical protection
//!
//! Features:
//! - 20 ms equal-power crossfade between active DSP and bit-exact bypass.
//! - ZERO runtime heap allocations in steady-state process loop.
//! - NaN/Inf input sanitization to safeguard IIR filter states.

use crate::deesser::DynamicDeEsser;
use crate::dialogue::DialogueEnhancer;
use crate::dynamics::{Compressor, Limiter};
use crate::eq::GalaxyA20Eq;
use crate::harmonic_bass::HarmonicBass;
use crate::loudness::DynamicLoudness;
use crate::stereo_xtc::PhoneStereoXtc;
use std::f32::consts::FRAC_PI_2;

pub const MAX_DSP_BLOCK_FRAMES: usize = 4096;

#[inline(always)]
fn sanitize(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

pub struct EasyTuneEngine {
    sample_rate: u32,
    bass: HarmonicBass,
    eq: GalaxyA20Eq,
    loudness: DynamicLoudness,
    dialogue: DialogueEnhancer,
    xtc: PhoneStereoXtc,
    comp: Compressor,
    deesser: DynamicDeEsser,
    limiter: Limiter,

    bypass: bool,
    bypass_fade: f32, // 0.0 = Active DSP, 1.0 = 100% Dry Bypassed
    slew_per_sample: f32,

    dry_l: Vec<f32>,
    dry_r: Vec<f32>,
}

impl EasyTuneEngine {
    pub fn new(sample_rate: u32) -> Self {
        let slew_per_sample = 1.0 / (0.020 * sample_rate as f32).max(1.0);
        let mut dry_l = Vec::with_capacity(MAX_DSP_BLOCK_FRAMES);
        let mut dry_r = Vec::with_capacity(MAX_DSP_BLOCK_FRAMES);
        dry_l.resize(MAX_DSP_BLOCK_FRAMES, 0.0);
        dry_r.resize(MAX_DSP_BLOCK_FRAMES, 0.0);

        Self {
            sample_rate,
            bass: HarmonicBass::new(sample_rate),
            eq: GalaxyA20Eq::new(sample_rate),
            loudness: DynamicLoudness::new(sample_rate),
            dialogue: DialogueEnhancer::new(sample_rate),
            xtc: PhoneStereoXtc::new(sample_rate),
            comp: Compressor::new(sample_rate),
            deesser: DynamicDeEsser::new(sample_rate),
            limiter: Limiter::new(sample_rate),

            bypass: false,
            bypass_fade: 0.0,
            slew_per_sample,
            dry_l,
            dry_r,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn set_bypass(&mut self, bypass: bool) {
        self.bypass = bypass;
        self.bass.set_bypass(bypass);
    }

    pub fn is_bypassed(&self) -> bool {
        self.bypass
    }

    pub fn bypass_fade(&self) -> f32 {
        self.bypass_fade
    }

    pub fn compressor_gain(&self) -> f32 {
        self.comp.current_gain()
    }

    /// Process planar stereo audio in-place.
    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        if n == 0 {
            return;
        }

        // Chunk large blocks if needed to stay within preallocated scratch buffers
        if n > MAX_DSP_BLOCK_FRAMES {
            let mut offset = 0;
            while offset < n {
                let chunk_len = MAX_DSP_BLOCK_FRAMES.min(n - offset);
                self.process_block(
                    &mut l[offset..offset + chunk_len],
                    &mut r[offset..offset + chunk_len],
                );
                offset += chunk_len;
            }
            return;
        }

        // 1. Sanitize inputs & capture dry signal for crossfade
        for i in 0..n {
            let sl = sanitize(l[i]);
            let sr = sanitize(r[i]);
            l[i] = sl;
            r[i] = sr;
            self.dry_l[i] = sl;
            self.dry_r[i] = sr;
        }

        // 2. Execute 8-stage DSP chain
        self.bass.process_block(&mut l[..n], &mut r[..n]);
        self.eq.process_block(&mut l[..n], &mut r[..n]);
        self.loudness.process_block(&mut l[..n], &mut r[..n]);
        self.dialogue.process_block(&mut l[..n], &mut r[..n]);
        self.xtc.process_block(&mut l[..n], &mut r[..n]);
        self.comp.process_block(&mut l[..n], &mut r[..n]);
        self.deesser.process_block(&mut l[..n], &mut r[..n]);

        // Clean +3.0 dB One UI-style loudness makeup gain right before the 24-sample lookahead limiter
        const MAKEUP_GAIN: f32 = 1.4125375; // 10^(3.0 / 20.0)
        for i in 0..n {
            l[i] *= MAKEUP_GAIN;
            r[i] *= MAKEUP_GAIN;
        }

        self.limiter.process_block(&mut l[..n], &mut r[..n]);

        // 3. Smooth equal-power bypass crossfade
        let target = if self.bypass { 1.0 } else { 0.0 };
        if (self.bypass_fade - target).abs() > 1e-6 || self.bypass_fade > 0.0 {
            let slew = self.slew_per_sample;
            for i in 0..n {
                if self.bypass_fade < target {
                    self.bypass_fade = (self.bypass_fade + slew).min(target);
                } else if self.bypass_fade > target {
                    self.bypass_fade = (self.bypass_fade - slew).max(target);
                }

                let (g_dsp, g_dry) = if self.bypass_fade >= 1.0 {
                    (0.0, 1.0)
                } else if self.bypass_fade <= 0.0 {
                    (1.0, 0.0)
                } else {
                    let theta = self.bypass_fade * FRAC_PI_2;
                    (theta.cos(), theta.sin())
                };

                l[i] = g_dsp * l[i] + g_dry * self.dry_l[i];
                r[i] = g_dsp * r[i] + g_dry * self.dry_r[i];
            }
        }
    }

    pub fn reset(&mut self) {
        self.bass.reset();
        self.eq.reset();
        self.loudness.reset();
        self.dialogue.reset();
        self.xtc.reset();
        self.comp.reset();
        self.deesser.reset();
        self.limiter.reset();
    }
}
