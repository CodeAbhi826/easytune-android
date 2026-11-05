//! Stage 3: Dynamic Signal-Level Equal-Loudness Contour.
//!
//! Tracks slow programme RMS envelope (tau_atk = 50 ms, tau_rel = 400 ms) of the stream.
//! At <= -18 dBFS, applies up to +2.8 dB warmth at 220 Hz (Q=1.0) and +1.0 dB air shelf at 10 kHz (Q=0.7).
//! Between -18 dBFS and -6 dBFS, linearly tapers both boosts down to 0.0 dB.
//! Above -6 dBFS, strictly 0 dB to protect tiny mobile speakers from excursion overload.
//! Interpolates the 5 biquad coefficients per sample with zero trig calls in the inner loop.

use super::biquad::{Biquad, Coefs};

#[inline]
fn coef(ms: f32, fs: f32) -> f32 {
    let tau_samples = (ms * 0.001 * fs).max(1.0);
    1.0 - (-1.0 / tau_samples).exp()
}

pub struct DynamicLoudness {
    fs: f64,
    bass: [Biquad; 2],
    treble: [Biquad; 2],
    bass_target_c: Coefs,
    treble_target_c: Coefs,

    env: f32,
    atk: f32,
    rel: f32,
    slew: f64,

    _cur_bass_db: f64,
    _cur_treble_db: f64,
    target_bass_db: f64,
    target_treble_db: f64,

    enabled: bool,
}

impl DynamicLoudness {
    pub fn new(sample_rate: u32) -> Self {
        let fs = sample_rate as f64;
        let fs_f32 = sample_rate as f32;

        let bass_init = Coefs::peaking(fs, 200.0, 0.9, 0.0);
        let treble_init = Coefs::highshelf(fs, 10000.0, 0.7, 0.0);

        Self {
            fs,
            bass: [Biquad::new(bass_init), Biquad::new(bass_init)],
            treble: [Biquad::new(treble_init), Biquad::new(treble_init)],
            bass_target_c: bass_init,
            treble_target_c: treble_init,

            env: 0.0,
            atk: coef(1.0, fs_f32),
            rel: coef(400.0, fs_f32),
            slew: (1.0 - (-1.0 / (0.0015 * fs)).exp()) as f64,

            _cur_bass_db: 0.0,
            _cur_treble_db: 0.0,
            target_bass_db: 0.0,
            target_treble_db: 0.0,

            enabled: true,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    #[inline]
    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        if !self.enabled {
            return;
        }

        let n = l.len().min(r.len());
        if n == 0 {
            return;
        }

        // Track programme RMS envelope
        for i in 0..n {
            let p = l[i].abs().max(r[i].abs());
            let c = if p > self.env { self.atk } else { self.rel };
            self.env += c * (p - self.env);
        }

        // Taper to 0.0 below SILENCE_FLOOR = 0.0025 (-52 dBFS) and above LEVEL_HIGH = 0.2511886 (-12 dBFS)
        // With max boost +1.2 dB at 200 Hz (Q = 0.9) and +0.6 dB at 10 kHz
        const SILENCE_FLOOR: f32 = 0.0025;
        const LEVEL_LOW: f32 = 0.0100; // -40 dBFS full warmth
        const LEVEL_HIGH: f32 = 0.2511886; // -12 dBFS

        let taper = if self.env <= SILENCE_FLOOR {
            0.0f64
        } else if self.env < LEVEL_LOW {
            // Smoothly ramp up from silence floor to level low
            ((self.env - SILENCE_FLOOR) / (LEVEL_LOW - SILENCE_FLOOR)) as f64
        } else if self.env >= LEVEL_HIGH {
            0.0f64
        } else {
            // Smoothly taper down from level low to level high
            ((LEVEL_HIGH - self.env) / (LEVEL_HIGH - LEVEL_LOW)) as f64
        };

        let new_target_bass = 1.2 * taper;
        let new_target_treble = 0.6 * taper;

        // Update target coefficients if changed by more than 0.02 dB
        if (new_target_bass - self.target_bass_db).abs() > 0.02 || (new_target_treble - self.target_treble_db).abs() > 0.02 {
            self.target_bass_db = new_target_bass;
            self.target_treble_db = new_target_treble;
            self.bass_target_c = Coefs::peaking(self.fs, 200.0, 0.9, self.target_bass_db);
            self.treble_target_c = Coefs::highshelf(self.fs, 10000.0, 0.7, self.target_treble_db);
        }

        let slew = self.slew;
        let tb = self.bass_target_c;
        let tt = self.treble_target_c;

        for i in 0..n {
            let sl = self.bass[0].process_slew(l[i], &tb, slew);
            l[i] = self.treble[0].process_slew(sl, &tt, slew);

            let sr = self.bass[1].process_slew(r[i], &tb, slew);
            r[i] = self.treble[1].process_slew(sr, &tt, slew);
        }
    }

    pub fn reset(&mut self) {
        self.bass[0].reset();
        self.bass[1].reset();
        self.treble[0].reset();
        self.treble[1].reset();
        self.env = 0.0;
        self.target_bass_db = 0.0;
        self.target_treble_db = 0.0;
        self._cur_bass_db = 0.0;
        self._cur_treble_db = 0.0;
    }
}
