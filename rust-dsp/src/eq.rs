//! Stage 2: Pre-Tuned 10-Band Corrective PEQ for Galaxy A20 Dual-Speaker Mod.
//!
//! Acoustic target:
//! - Bottom micro-speaker + front earpiece receiver.
//! - Sub-130 Hz excursion protection (blocks rattle).
//! - 520 Hz plastic cavity resonance notch.
//! - 1150 Hz nasal notch.
//! - 3850 Hz cone-breakup anti-glare.
//! - 6800 Hz sibilance notch.
//! - 10 kHz & 14.5 kHz upper sparkle.

use super::biquad::Biquad;

pub const NUM_BANDS: usize = 10;

#[derive(Debug, Clone, Copy)]
pub enum FilterType {
    HighPass,
    Peaking,
    HighShelf,
}

#[derive(Debug, Clone, Copy)]
pub struct BandSpec {
    pub filter_type: FilterType,
    pub freq: f64,
    pub q: f64,
    pub gain_db: f64,
}

pub const GALAXY_A20_EQ_SPECS: [BandSpec; NUM_BANDS] = [
    // Band 0: Sub-130 Hz excursion cut
    BandSpec { filter_type: FilterType::HighPass,  freq: 130.0,   q: 0.70710678, gain_db: 0.0 },
    // Band 1: Psychoacoustic Bass Anchor
    BandSpec { filter_type: FilterType::Peaking,   freq: 210.0,   q: 1.30,       gain_db: 2.0 },
    // Band 2: Vocal Chest Warmth
    BandSpec { filter_type: FilterType::Peaking,   freq: 285.0,   q: 1.55,       gain_db: 2.2 },
    // Band 3: Phone Chassis Cavity Cut (anti-boxiness)
    BandSpec { filter_type: FilterType::Peaking,   freq: 520.0,   q: 2.20,       gain_db: -3.5 },
    // Band 4: Earpiece & Bottom Grille Nasal Notch
    BandSpec { filter_type: FilterType::Peaking,   freq: 1150.0,  q: 3.60,       gain_db: -4.8 },
    // Band 5: Intimate Vocal Core
    BandSpec { filter_type: FilterType::Peaking,   freq: 2050.0,  q: 1.30,       gain_db: 1.2 },
    // Band 6: Cone-Breakup Anti-Glare
    BandSpec { filter_type: FilterType::Peaking,   freq: 3850.0,  q: 1.80,       gain_db: -2.2 },
    // Band 7: Sibilance & Grille Diffraction Notch
    BandSpec { filter_type: FilterType::Peaking,   freq: 6800.0,  q: 2.20,       gain_db: -2.0 },
    // Band 8: Airy Sparkle
    BandSpec { filter_type: FilterType::HighShelf, freq: 10000.0, q: 0.70,       gain_db: 1.4 },
    // Band 9: Upper-Air Extension
    BandSpec { filter_type: FilterType::Peaking,   freq: 14500.0, q: 0.90,       gain_db: 0.8 },
];

pub struct GalaxyA20Eq {
    bands_l: [Biquad; NUM_BANDS],
    bands_r: [Biquad; NUM_BANDS],
}

impl GalaxyA20Eq {
    pub fn new(sample_rate: u32) -> Self {
        let fs = sample_rate as f64;
        let mut bands_l = [Biquad::highpass(fs, 130.0, 0.7071); NUM_BANDS];
        let mut bands_r = [Biquad::highpass(fs, 130.0, 0.7071); NUM_BANDS];

        for i in 0..NUM_BANDS {
            let spec = &GALAXY_A20_EQ_SPECS[i];
            let b = match spec.filter_type {
                FilterType::HighPass => Biquad::highpass(fs, spec.freq, spec.q),
                FilterType::Peaking => Biquad::peaking(fs, spec.freq, spec.q, spec.gain_db),
                FilterType::HighShelf => Biquad::highshelf(fs, spec.freq, spec.q, spec.gain_db),
            };
            bands_l[i] = b;
            bands_r[i] = b;
        }

        Self { bands_l, bands_r }
    }

    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        let mut sl = l;
        let mut sr = r;
        for i in 0..NUM_BANDS {
            sl = self.bands_l[i].process(sl);
            sr = self.bands_r[i].process(sr);
        }
        (sl, sr)
    }

    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let (sl, sr) = self.process_sample(*a, *b);
            *a = sl;
            *b = sr;
        }
    }

    pub fn reset(&mut self) {
        for i in 0..NUM_BANDS {
            self.bands_l[i].reset();
            self.bands_r[i].reset();
        }
    }
}
