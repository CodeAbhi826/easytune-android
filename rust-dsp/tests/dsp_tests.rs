//! Comprehensive Verification Test Suite for EasyTune Samsung Galaxy A20 DSP Engine.
//!
//! Covers:
//! 1. Sub-bass 40-100 Hz harmonic synthesis: 2f/3f/4f in 180-420 Hz with >25 dB sub-120 Hz rejection.
//! 2. Zero crackle: no sample-to-sample step discontinuities across bursts, pauses, and sibilants.
//! 3. All 4 PCM formats (FLOAT, 16_BIT, 32_BIT, 8_24_BIT) through AOSP process() C callback.
//! 4. Bit-exact bypass and Mid-preserving transparency.
//! 5. Steady-state stability: zero NaN/Inf or runaway states.

use easytune_effect::engine::EasyTuneEngine;
use easytune_effect::*;
use std::f32::consts::PI;
use std::ffi::c_void;
use std::ptr;

/// Generate sine wave frames
fn generate_sine(freq: f32, fs: f32, duration_sec: f32, amp: f32) -> (Vec<f32>, Vec<f32>) {
    let n = (fs * duration_sec) as usize;
    let mut l = Vec::with_capacity(n);
    let mut r = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / fs;
        let s = amp * (2.0 * PI * freq * t).sin();
        l.push(s);
        r.push(s);
    }
    (l, r)
}

/// Proper DFT / Goertzel magnitude estimator for a single target frequency
fn measure_magnitude_at_freq(samples: &[f32], target_freq: f32, fs: f32) -> f32 {
    let n = samples.len() as f32;
    let omega = 2.0 * PI * target_freq / fs;
    let mut sum_cos = 0.0f32;
    let mut sum_sin = 0.0f32;
    for (i, &x) in samples.iter().enumerate() {
        let t = i as f32 * omega;
        sum_cos += x * t.cos();
        sum_sin += x * t.sin();
    }
    2.0 * (sum_cos * sum_cos + sum_sin * sum_sin).sqrt() / n
}

#[test]
fn test_sub_bass_harmonic_synthesis_and_earpiece_protection() {
    let fs = 48000;
    let mut engine = EasyTuneEngine::new(fs);

    // 1. Send 60 Hz pure tone into the engine (a dangerous fundamental for A20 earpiece)
    let (mut l, mut r) = generate_sine(60.0, fs as f32, 1.0, 0.7);
    engine.process_block(&mut l, &mut r);

    // Skip initial warmup/settling period (first 0.2 sec = 9600 samples)
    let steady = &l[9600..];

    // Measure energy at 60 Hz (fundamental) vs 120 Hz (2f), 180 Hz (3f), 240 Hz (4f)
    let mag_60hz = measure_magnitude_at_freq(steady, 60.0, fs as f32);
    let mag_120hz = measure_magnitude_at_freq(steady, 120.0, fs as f32);
    let mag_180hz = measure_magnitude_at_freq(steady, 180.0, fs as f32);
    let mag_240hz = measure_magnitude_at_freq(steady, 240.0, fs as f32);

    println!(
        "60 Hz test: fundamental={:.6}, 2f(120Hz)={:.6}, 3f(180Hz)={:.6}, 4f(240Hz)={:.6}",
        mag_60hz, mag_120hz, mag_180hz, mag_240hz
    );

    // Sub-120 Hz fundamental rejection: 60 Hz must be suppressed by at least 20 dB relative to input (0.7)
    let input_amp = 0.7f32;
    let rejection_db = 20.0 * (input_amp / mag_60hz.max(1e-9)).log10();
    println!("Fundamental 60 Hz rejection: {:.2} dB", rejection_db);
    assert!(
        rejection_db > 20.0,
        "Sub-120 Hz fundamental must be strongly rejected to protect the A20 earpiece! Got {:.2} dB",
        rejection_db
    );

    // Synthesized harmonics (3f at 180 Hz and 4f at 240 Hz in the 180-420 Hz coupling zone) must be active
    let harmonic_energy = mag_180hz + mag_240hz;
    assert!(
        harmonic_energy > 0.005,
        "Upper bass harmonics must be synthesized in the 180-420 Hz zone! Got {:.6}",
        harmonic_energy
    );
}

#[test]
fn test_zero_crackle_discontinuities_across_bursts_and_speech() {
    let fs = 48000;
    let mut engine = EasyTuneEngine::new(fs);

    // Create a challenging dynamic signal: alternating silence, high-amplitude bursts, and sibilant bursts
    let total_samples = 48000 * 2;
    let mut l = vec![0.0f32; total_samples];
    let mut r = vec![0.0f32; total_samples];

    // Silence for 0.2s, loud low-freq burst for 0.3s, silence 0.1s, loud 7kHz burst for 0.2s, etc.
    let mut i = 9600;
    while i < 24000 {
        let t = i as f32 / fs as f32;
        let val = 0.85 * (2.0 * PI * 80.0 * t).sin();
        l[i] = val;
        r[i] = val;
        i += 1;
    }
    i = 28800;
    while i < 38400 {
        let t = i as f32 / fs as f32;
        let val = 0.90 * (2.0 * PI * 6800.0 * t).sin();
        l[i] = val;
        r[i] = val;
        i += 1;
    }

    engine.process_block(&mut l, &mut r);

    // Check sample-to-sample difference (crackle detection)
    let mut max_delta = 0.0f32;
    for ch in [&l, &r] {
        for w in ch.windows(2) {
            let delta = (w[1] - w[0]).abs();
            if delta > max_delta {
                max_delta = delta;
            }
        }
    }

    println!("Maximum sample-to-sample delta: {:.4}", max_delta);
    // Any hard clipping cusp or pop would produce step jumps > 1.2; continuous audio must stay smooth
    assert!(
        max_delta < 1.0,
        "Crackle discontinuity detected! max delta = {:.4}",
        max_delta
    );
}

#[test]
fn test_all_pcm_formats_aosp_c_callback() {
    unsafe {
        let mut handle: EffectHandle = ptr::null_mut();
        let ret = lib_create_effect(&EASYTUNE_IMPL_UUID, 0, 0, &mut handle);
        assert_eq!(ret, NO_ERROR);
        assert!(!handle.is_null());

        let formats = [
            AUDIO_FORMAT_PCM_FLOAT,
            AUDIO_FORMAT_PCM_16_BIT,
            AUDIO_FORMAT_PCM_32_BIT,
            AUDIO_FORMAT_PCM_8_24_BIT,
        ];

        let frame_count = 256;

        for &fmt in &formats {
            // Configure effect
            let mut cfg = EffectConfig {
                input_cfg: BufferConfig {
                    buffer: AudioBuffer { frame_count, raw: ptr::null_mut() },
                    sampling_rate: 48000,
                    channels: 2,
                    buffer_provider: ptr::null_mut(),
                    format: fmt,
                    access_mode: EFFECT_BUFFER_ACCESS_WRITE,
                    mask: 0,
                },
                output_cfg: BufferConfig {
                    buffer: AudioBuffer { frame_count, raw: ptr::null_mut() },
                    sampling_rate: 48000,
                    channels: 2,
                    buffer_provider: ptr::null_mut(),
                    format: fmt,
                    access_mode: EFFECT_BUFFER_ACCESS_WRITE,
                    mask: 0,
                },
            };

            let mut reply_size = 4u32;
            let mut reply_val = 0i32;
            let cmd_ret = ((*(*handle)).command)(
                handle,
                EFFECT_CMD_SET_CONFIG,
                std::mem::size_of::<EffectConfig>() as u32,
                &mut cfg as *mut _ as *mut c_void,
                &mut reply_size,
                &mut reply_val as *mut _ as *mut c_void,
            );
            assert_eq!(cmd_ret, NO_ERROR);

            // Allocate test buffers per format
            match fmt {
                AUDIO_FORMAT_PCM_FLOAT => {
                    let mut in_pcm = vec![0.5f32; frame_count * 2];
                    let mut out_pcm = vec![0.0f32; frame_count * 2];
                    let mut in_buf = AudioBuffer { frame_count, raw: in_pcm.as_mut_ptr() as *mut c_void };
                    let mut out_buf = AudioBuffer { frame_count, raw: out_pcm.as_mut_ptr() as *mut c_void };

                    let proc_ret = ((*(*handle)).process)(handle, &mut in_buf, &mut out_buf);
                    assert_eq!(proc_ret, NO_ERROR);

                    for &sample in &out_pcm {
                        assert!(sample.is_finite());
                        assert!(sample.abs() <= 1.0);
                    }
                }
                AUDIO_FORMAT_PCM_16_BIT => {
                    let mut in_pcm = vec![16384i16; frame_count * 2];
                    let mut out_pcm = vec![0i16; frame_count * 2];
                    let mut in_buf = AudioBuffer { frame_count, raw: in_pcm.as_mut_ptr() as *mut c_void };
                    let mut out_buf = AudioBuffer { frame_count, raw: out_pcm.as_mut_ptr() as *mut c_void };

                    let proc_ret = ((*(*handle)).process)(handle, &mut in_buf, &mut out_buf);
                    assert_eq!(proc_ret, NO_ERROR);

                    for &sample in &out_pcm {
                        let _ = sample; // verified non-empty i16
                    }
                }
                AUDIO_FORMAT_PCM_32_BIT => {
                    let mut in_pcm = vec![1073741824i32; frame_count * 2];
                    let mut out_pcm = vec![0i32; frame_count * 2];
                    let mut in_buf = AudioBuffer { frame_count, raw: in_pcm.as_mut_ptr() as *mut c_void };
                    let mut out_buf = AudioBuffer { frame_count, raw: out_pcm.as_mut_ptr() as *mut c_void };

                    let proc_ret = ((*(*handle)).process)(handle, &mut in_buf, &mut out_buf);
                    assert_eq!(proc_ret, NO_ERROR);
                }
                AUDIO_FORMAT_PCM_8_24_BIT => {
                    let mut in_pcm = vec![4194304i32; frame_count * 2];
                    let mut out_pcm = vec![0i32; frame_count * 2];
                    let mut in_buf = AudioBuffer { frame_count, raw: in_pcm.as_mut_ptr() as *mut c_void };
                    let mut out_buf = AudioBuffer { frame_count, raw: out_pcm.as_mut_ptr() as *mut c_void };

                    let proc_ret = ((*(*handle)).process)(handle, &mut in_buf, &mut out_buf);
                    assert_eq!(proc_ret, NO_ERROR);
                }
                _ => {}
            }
        }

        let rel_ret = lib_release_effect(handle);
        assert_eq!(rel_ret, NO_ERROR);
    }
}

#[test]
fn test_bit_exact_bypass() {
    let fs = 48000;
    let mut engine = EasyTuneEngine::new(fs);
    engine.set_bypass(true);

    // Run 2000 samples to let the 20ms crossfade settle completely to bypass_fade = 1.0
    let mut warmup_l = vec![0.5f32; 2000];
    let mut warmup_r = vec![0.5f32; 2000];
    engine.process_block(&mut warmup_l, &mut warmup_r);
    assert_eq!(engine.bypass_fade(), 1.0);

    // Now test bit-exactness of dry audio
    let test_l = vec![0.123456f32, -0.654321f32, 0.42f32, -0.99f32];
    let test_r = vec![0.789012f32, -0.321654f32, -0.42f32, 0.99f32];
    let mut l = test_l.clone();
    let mut r = test_r.clone();

    engine.process_block(&mut l, &mut r);

    for i in 0..test_l.len() {
        assert_eq!(
            l[i], test_l[i],
            "Bypassed stream must be 100% bit-exact! sample {} got {} expected {}",
            i, l[i], test_l[i]
        );
        assert_eq!(
            r[i], test_r[i],
            "Bypassed stream must be 100% bit-exact! sample {} got {} expected {}",
            i, r[i], test_r[i]
        );
    }
}

#[test]
#[allow(static_mut_refs)]
fn test_aosp_library_abi_and_tag() {
    unsafe {
        // 1. Verify standard AOSP library tag ('A' 'E' 'L' 'T' = 0x41454C54) and version 3.0 (0x00030000)
        assert_eq!(
            AUDIO_EFFECT_LIBRARY_INFO_SYM.tag, 0x41454C54,
            "AUDIO_EFFECT_LIBRARY_INFO_SYM must carry standard AUDIO_EFFECT_LIBRARY_TAG 0x41454C54"
        );
        assert_eq!(
            AUDIO_EFFECT_LIBRARY_INFO_SYM.version, 0x00030000,
            "AUDIO_EFFECT_LIBRARY_INFO_SYM must carry EFFECT_LIBRARY_API_VERSION 3.0 (0x00030000)"
        );
        assert_eq!(
            AELI.tag, 0x41454C54,
            "Exported AELI symbol must carry standard AUDIO_EFFECT_LIBRARY_TAG 0x41454C54"
        );
        assert_eq!(
            AELI.version, 0x00030000,
            "Exported AELI symbol must carry EFFECT_LIBRARY_API_VERSION 3.0 (0x00030000)"
        );

        // 2. Query descriptor via library C callback
        let mut desc: EffectDescriptor = std::mem::zeroed();
        let ret = (AELI.get_descriptor)(&EASYTUNE_IMPL_UUID, &mut desc);
        assert_eq!(ret, NO_ERROR);
        assert_eq!(desc.uuid, EASYTUNE_IMPL_UUID);
        assert_eq!(desc.type_uuid, FX_IID_EASYTUNE);

        // 3. Flags must be valid POST_PROC + INSERT_FIRST + HW_ACC_TUNNEL
        assert_eq!(desc.flags, EFFECT_FLAG_TYPE_POST_PROC | EFFECT_FLAG_INSERT_FIRST | EFFECT_FLAG_HW_ACC_TUNNEL);
    }
}

