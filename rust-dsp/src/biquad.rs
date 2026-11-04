//! Double-precision (f64) Transposed Direct Form II Biquads & LR4 Crossover.
//!
//! Internal filter states are kept in f64 to eliminate quantization noise,
//! limit cycles, and coefficient sensitivity at low fc/fs ratios.

use std::f64::consts::{FRAC_1_SQRT_2, PI};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coefs {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Coefs {
    pub fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }

    /// RBJ Audio EQ Cookbook Low-Pass Filter
    pub fn lowpass(fs: f64, f0: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * f0 / fs;
        let (s, c) = w0.sin_cos();
        let alpha = s / (2.0 * q);
        let a0 = 1.0 + alpha;
        let b0 = (1.0 - c) / 2.0;
        let b1 = 1.0 - c;
        let b2 = (1.0 - c) / 2.0;
        let a1 = -2.0 * c;
        let a2 = 1.0 - alpha;
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    /// RBJ High-Pass Filter
    pub fn highpass(fs: f64, f0: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * f0 / fs;
        let (s, c) = w0.sin_cos();
        let alpha = s / (2.0 * q);
        let a0 = 1.0 + alpha;
        let b0 = (1.0 + c) / 2.0;
        let b1 = -(1.0 + c);
        let b2 = (1.0 + c) / 2.0;
        let a1 = -2.0 * c;
        let a2 = 1.0 - alpha;
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    /// RBJ Constant-0dB-Peak Band-Pass Filter (Q peak = 0 dB)
    pub fn bandpass(fs: f64, f0: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * f0 / fs;
        let (s, c) = w0.sin_cos();
        let alpha = s / (2.0 * q);
        let a0 = 1.0 + alpha;
        let b0 = alpha;
        let b1 = 0.0;
        let b2 = -alpha;
        let a1 = -2.0 * c;
        let a2 = 1.0 - alpha;
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    /// RBJ Peaking EQ (gain in dB)
    pub fn peaking(fs: f64, f0: f64, q: f64, gain_db: f64) -> Self {
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0 / fs;
        let (s, c) = w0.sin_cos();
        let alpha = s / (2.0 * q);
        let a0 = 1.0 + alpha / a;
        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * c;
        let b2 = 1.0 - alpha * a;
        let a1 = -2.0 * c;
        let a2 = 1.0 - alpha / a;
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    /// RBJ High Shelf Filter (gain in dB)
    pub fn highshelf(fs: f64, f0: f64, q: f64, gain_db: f64) -> Self {
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0 / fs;
        let (s, c) = w0.sin_cos();
        let alpha = s / (2.0 * q);
        let beta = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * c + beta);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * c);
        let b2 = a * ((a + 1.0) + (a - 1.0) * c - beta);
        let a0 = (a + 1.0) - (a - 1.0) * c + beta;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * c);
        let a2 = (a + 1.0) - (a - 1.0) * c - beta;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }
}

/// Transposed Direct Form II Biquad Filter with f64 state.
#[derive(Debug, Clone, Copy)]
pub struct Biquad {
    c: Coefs,
    s1: f64,
    s2: f64,
}

impl Biquad {
    pub fn new(c: Coefs) -> Self {
        Self { c, s1: 0.0, s2: 0.0 }
    }

    pub fn lowpass(fs: f64, f0: f64, q: f64) -> Self {
        Self::new(Coefs::lowpass(fs, f0, q))
    }

    pub fn highpass(fs: f64, f0: f64, q: f64) -> Self {
        Self::new(Coefs::highpass(fs, f0, q))
    }

    pub fn bandpass(fs: f64, f0: f64, q: f64) -> Self {
        Self::new(Coefs::bandpass(fs, f0, q))
    }

    pub fn peaking(fs: f64, f0: f64, q: f64, gain_db: f64) -> Self {
        Self::new(Coefs::peaking(fs, f0, q, gain_db))
    }

    pub fn highshelf(fs: f64, f0: f64, q: f64, gain_db: f64) -> Self {
        Self::new(Coefs::highshelf(fs, f0, q, gain_db))
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let x64 = x as f64;
        let y = self.c.b0 * x64 + self.s1;
        self.s1 = self.c.b1 * x64 - self.c.a1 * y + self.s2;
        self.s2 = self.c.b2 * x64 - self.c.a2 * y;
        y as f32
    }

    #[inline(always)]
    pub fn process_f64(&mut self, x: f64) -> f64 {
        let y = self.c.b0 * x + self.s1;
        self.s1 = self.c.b1 * x - self.c.a1 * y + self.s2;
        self.s2 = self.c.b2 * x - self.c.a2 * y;
        y
    }

    #[inline(always)]
    pub fn process_slew(&mut self, x: f32, target: &Coefs, slew: f64) -> f32 {
        self.c.b0 += slew * (target.b0 - self.c.b0);
        self.c.b1 += slew * (target.b1 - self.c.b1);
        self.c.b2 += slew * (target.b2 - self.c.b2);
        self.c.a1 += slew * (target.a1 - self.c.a1);
        self.c.a2 += slew * (target.a2 - self.c.a2);
        self.process(x)
    }

    pub fn process_block(&mut self, block: &mut [f32]) {
        for s in block.iter_mut() {
            *s = self.process(*s);
        }
    }

    pub fn coefs(&self) -> Coefs {
        self.c
    }

    pub fn update_coefs(&mut self, c: Coefs) {
        self.c = c;
    }

    pub fn reset(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
    }
}

/// Linkwitz-Riley 4th Order Filter (Cascade of two 2nd-order Butterworth biquads).
#[derive(Debug, Clone, Copy)]
pub struct Lr4 {
    b0: Biquad,
    b1: Biquad,
}

impl Lr4 {
    pub fn lowpass(fs: f64, fc: f64) -> Self {
        let c = Coefs::lowpass(fs, fc, FRAC_1_SQRT_2);
        Self {
            b0: Biquad::new(c),
            b1: Biquad::new(c),
        }
    }

    pub fn highpass(fs: f64, fc: f64) -> Self {
        let c = Coefs::highpass(fs, fc, FRAC_1_SQRT_2);
        Self {
            b0: Biquad::new(c),
            b1: Biquad::new(c),
        }
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        self.b1.process(self.b0.process(x))
    }

    pub fn reset(&mut self) {
        self.b0.reset();
        self.b1.reset();
    }
}

/// 2-Way Linkwitz-Riley 4th Order Crossover Splitter.
/// Sum of LP and HP gives exact magnitude flatness and phase alignment.
#[derive(Debug, Clone, Copy)]
pub struct Lr4Crossover {
    pub lp: Lr4,
    pub hp: Lr4,
}

impl Lr4Crossover {
    pub fn new(fs: f64, fc: f64) -> Self {
        Self {
            lp: Lr4::lowpass(fs, fc),
            hp: Lr4::highpass(fs, fc),
        }
    }

    #[inline(always)]
    pub fn split(&mut self, x: f32) -> (f32, f32) {
        (self.lp.process(x), self.hp.process(x))
    }

    pub fn reset(&mut self) {
        self.lp.reset();
        self.hp.reset();
    }
}
