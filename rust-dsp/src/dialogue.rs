//! Stage 4: Dynamic Lecture & Dialogue Intelligibility Enhancer.
//!
//! Extracts Mid M = 0.5*(L + R) and Side S = 0.5*(L - R).
//! Filters Mid with a constant-0-dB-peak RBJ bandpass at 1950.0 Hz (Q = 1.25).
//! Smoothly tracks env_formant and env_wide (tau_atk = 15 ms, tau_rel = 180 ms).
//! Speech detection: formant_score = ((ratio - 0.28) / 0.35).clamp(0.0, 1.0)
//! Smooth +1.5 dB formant boost (m_clarity = m + presence * 0.1885 * f_m) and
//! gentle -0.5 dB side clutter ducking (side room reverberation/noise reduction).

use super::biquad::Biquad;

#[inline]
fn coef(ms: f32, fs: f32) -> f32 {
    let tau_samples = (ms * 0.001 * fs).max(1.0);
    1.0 - (-1.0 / tau_samples).exp()
}

pub struct DialogueEnhancer {
    bp: Biquad,
    env_formant: f32,
    env_wide: f32,
    presence: f32,
    atk: f32,
    rel: f32,
    rel_fast: f32,
    enabled: bool,
}

impl DialogueEnhancer {
    pub fn new(sample_rate: u32) -> Self {
        let fs = sample_rate as f64;
        let fs_f32 = sample_rate as f32;

        Self {
            bp: Biquad::bandpass(fs, 1950.0, 1.25),
            env_formant: 0.0,
            env_wide: 0.0,
            presence: 0.0,
            atk: coef(15.0, fs_f32),
            rel: coef(180.0, fs_f32),
            rel_fast: coef(2.0, fs_f32),
            enabled: true,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn current_presence(&self) -> f32 {
        self.presence
    }

    #[inline]
    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        if !self.enabled {
            return;
        }

        // Max boost: +1.5 dB linear factor ≈ 0.18850
        const MAX_BOOST: f32 = 0.18850;
        // Max side ducking: -0.5 dB factor ≈ 0.05594 (1.0 - 10^(-0.5/20))
        const MAX_DUCK: f32 = 0.05594;

        let atk = self.atk;
        let rel_slow = self.rel;
        let rel_fast = self.rel_fast;

        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let m = (*a + *b) * 0.5;
            let s = (*a - *b) * 0.5;

            // Formant bandpass component on Mid
            let f_m = self.bp.process(m);

            // Ballistics tracking
            let abs_f = f_m.abs();
            let abs_m = m.abs();

            let c_f = if abs_f > self.env_formant { atk } else { rel_slow };
            self.env_formant += c_f * (abs_f - self.env_formant);

            let c_w = if abs_m > self.env_wide { atk } else { rel_slow };
            self.env_wide += c_w * (abs_m - self.env_wide);

            // Speech formant presence detection
            let level = if self.env_formant > 0.0056 {
                ((self.env_formant / 0.0056).ln() / 2.5).clamp(0.0, 1.0)
            } else {
                0.0
            };

            let ratio = if self.env_wide > 1e-4 {
                (self.env_formant / self.env_wide).min(1.0)
            } else {
                0.0
            };

            let formant_score = ((ratio - 0.28) / 0.35).clamp(0.0, 1.0);

            // High-volume anti-glare taper:
            // Tapers 1950 Hz formant boost from 1.0 at env_wide <= 0.18 (-15 dBFS)
            // down to 0.0 at env_wide >= 0.45 (-7 dBFS)
            let high_taper = if self.env_wide <= 0.18 {
                1.0
            } else if self.env_wide >= 0.45 {
                0.0
            } else {
                (0.45 - self.env_wide) / (0.45 - 0.18)
            };

            let target_p = level * formant_score * high_taper;

            // Fast 2.0 ms release when abs_m > 0.40, preventing midrange shout
            let effective_rel = if abs_m > 0.40 { rel_fast } else { rel_slow };
            let c_p = if target_p > self.presence { atk } else { effective_rel };
            self.presence += c_p * (target_p - self.presence);

            // Dynamic enhancement
            let m_clarity = m + (self.presence * MAX_BOOST) * f_m;
            let s_ducked = s * (1.0 - self.presence * MAX_DUCK);

            *a = m_clarity + s_ducked;
            *b = m_clarity - s_ducked;
        }
    }

    pub fn reset(&mut self) {
        self.bp.reset();
        self.env_formant = 0.0;
        self.env_wide = 0.0;
        self.presence = 0.0;
    }
}
