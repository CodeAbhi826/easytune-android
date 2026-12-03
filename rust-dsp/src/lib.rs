//! EasyTune Native AOSP AudioEffect Library & JNI Bridge for Samsung Galaxy A20.
//!
//! Exports the standard AOSP AUDIO_EFFECT_LIBRARY_INFO_SYM symbol required by
//! audioserver and libaudioflinger, with dual-path ON/OFF synchronization:
//!   Path 1: Standard AOSP command() callbacks (EFFECT_CMD_ENABLE / DISABLE / SET_PARAM).
//!   Path 2: Periodic checking of /data/local/tmp/easytune.bypass file for bulletproof root toggling.
//!
//! Supports all Android PCM formats:
//! - AUDIO_FORMAT_PCM_FLOAT   (32-bit float [-1.0, 1.0])
//! - AUDIO_FORMAT_PCM_16_BIT  (16-bit signed integer [-32768, 32767])
//! - AUDIO_FORMAT_PCM_32_BIT  (32-bit signed integer)
//! - AUDIO_FORMAT_PCM_8_24_BIT (Q8.23 fixed-point used on Samsung Exynos 7884 HALs)

pub mod biquad;
pub mod deesser;
pub mod dialogue;
pub mod dynamics;
pub mod eq;
pub mod engine;
pub mod harmonic_bass;
pub mod loudness;
pub mod stereo_xtc;

use engine::{EasyTuneEngine, MAX_DSP_BLOCK_FRAMES};
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

// AOSP UUID Definitions
// Type UUID: ec7178ec-e5e1-4432-a3f4-4657e6795210
// Implementation UUID: f4a5c8d0-7e2b-49b1-9c6a-82d3e1b0a205
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectUuid {
    pub time_low: u32,
    pub time_mid: u16,
    pub time_hi_and_version: u16,
    pub clock_seq: u16,
    pub node: [u8; 6],
}

pub const FX_IID_EASYTUNE: EffectUuid = EffectUuid {
    time_low: 0xec7178ec,
    time_mid: 0xe5e1,
    time_hi_and_version: 0x4432,
    clock_seq: 0xa3f4,
    node: [0x46, 0x57, 0xe6, 0x79, 0x52, 0x10],
};

pub const EASYTUNE_IMPL_UUID: EffectUuid = EffectUuid {
    time_low: 0xf4a5c8d0,
    time_mid: 0x7e2b,
    time_hi_and_version: 0x49b1,
    clock_seq: 0x9c6a,
    node: [0x82, 0xd3, 0xe1, 0xb0, 0xa2, 0x05],
};

// AOSP Audio Formats
pub const AUDIO_FORMAT_PCM_16_BIT: u8 = 0x1;
pub const AUDIO_FORMAT_PCM_8_24_BIT: u8 = 0x2;
pub const AUDIO_FORMAT_PCM_32_BIT: u8 = 0x3;
pub const AUDIO_FORMAT_PCM_FLOAT: u8 = 0x5;

// Buffer Access Modes
pub const EFFECT_BUFFER_ACCESS_WRITE: u8 = 0;
pub const EFFECT_BUFFER_ACCESS_READ: u8 = 1;
pub const EFFECT_BUFFER_ACCESS_ACCUMULATE: u8 = 2;

// Command Codes
pub const EFFECT_CMD_INIT: u32 = 0;
pub const EFFECT_CMD_SET_CONFIG: u32 = 1;
pub const EFFECT_CMD_RESET: u32 = 2;
pub const EFFECT_CMD_ENABLE: u32 = 3;
pub const EFFECT_CMD_DISABLE: u32 = 4;
pub const EFFECT_CMD_SET_PARAM: u32 = 5;
pub const EFFECT_CMD_GET_PARAM: u32 = 6;
pub const EFFECT_CMD_SET_DEVICE: u32 = 7;
pub const EFFECT_CMD_SET_VOLUME: u32 = 8;
pub const EFFECT_CMD_GET_CONFIG: u32 = 22;

pub const EASYTUNE_PARAM_BYPASS: u32 = 0xEA57;

// AOSP Return Codes
pub const NO_ERROR: i32 = 0;
pub const EINVAL: i32 = -22;
pub const ENOSYS: i32 = -38;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioBuffer {
    pub frame_count: usize,
    pub raw: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BufferProvider {
    pub get_buffer: Option<unsafe extern "C" fn(cookie: *mut c_void, buffer: *mut AudioBuffer) -> i32>,
    pub release_buffer: Option<unsafe extern "C" fn(cookie: *mut c_void, buffer: *mut AudioBuffer) -> i32>,
    pub cookie: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BufferConfig {
    pub buffer: AudioBuffer,
    pub sampling_rate: u32,
    pub channels: u32,
    pub buffer_provider: BufferProvider,
    pub format: u8,
    pub access_mode: u8,
    pub mask: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct EffectConfig {
    pub input_cfg: BufferConfig,
    pub output_cfg: BufferConfig,
}

#[repr(C)]
pub struct EffectDescriptor {
    pub type_uuid: EffectUuid,
    pub uuid: EffectUuid,
    pub api_version: u32,
    pub flags: u32,
    pub cpu_load: u16,
    pub memory_usage: u16,
    pub name: [u8; 64],
    pub implementor: [u8; 64],
}

// Effect handle is a pointer to a pointer to EffectInterface
pub type EffectHandle = *mut *const EffectInterface;

#[repr(C)]
pub struct EffectInterface {
    pub process: unsafe extern "C" fn(self_handle: EffectHandle, in_buf: *mut AudioBuffer, out_buf: *mut AudioBuffer) -> i32,
    pub command: unsafe extern "C" fn(
        self_handle: EffectHandle,
        cmd_code: u32,
        cmd_size: u32,
        cmd_data: *mut c_void,
        reply_size: *mut u32,
        reply_data: *mut c_void,
    ) -> i32,
    pub get_descriptor: unsafe extern "C" fn(self_handle: EffectHandle, descriptor: *mut EffectDescriptor) -> i32,
    pub process_reverse: unsafe extern "C" fn(self_handle: EffectHandle, in_buf: *mut AudioBuffer, out_buf: *mut AudioBuffer) -> i32,
}

#[repr(C)]
pub struct AudioEffectLibrary {
    pub tag: u32,
    pub version: u32,
    pub name: *const libc::c_char,
    pub implementor: *const libc::c_char,
    pub create_effect: unsafe extern "C" fn(
        uuid: *const EffectUuid,
        session_id: i32,
        io_id: i32,
        handle: *mut EffectHandle,
    ) -> i32,
    pub release_effect: unsafe extern "C" fn(handle: EffectHandle) -> i32,
    pub get_descriptor: unsafe extern "C" fn(uuid: *const EffectUuid, descriptor: *mut EffectDescriptor) -> i32,
}

/// Global atomic fallback for bypass state across all instances
pub static GLOBAL_BYPASS: AtomicBool = AtomicBool::new(false);
/// Flag to ignore live system properties (used during standalone unit tests on live devices)
pub static IGNORE_SYSTEM_PROPERTIES: AtomicBool = AtomicBool::new(false);

#[repr(C)]
pub struct EasyTuneEffectContext {
    pub interface_ptr: *const EffectInterface,
    pub engine: EasyTuneEngine,
    pub config: EffectConfig,
    pub block_counter: u32,
    pub enabled: bool,
    pub scratch_l: [f32; MAX_DSP_BLOCK_FRAMES],
    pub scratch_r: [f32; MAX_DSP_BLOCK_FRAMES],
}

static EFFECT_INTERFACE: EffectInterface = EffectInterface {
    process: effect_process,
    command: effect_command,
    get_descriptor: effect_get_descriptor,
    process_reverse: effect_process_reverse,
};

fn make_fixed_str<const N: usize>(s: &str) -> [u8; N] {
    let mut buf = [0u8; N];
    let bytes = s.as_bytes();
    let len = bytes.len().min(N - 1);
    buf[..len].copy_from_slice(&bytes[..len]);
    buf
}

// Standard AOSP Audio Effect Flags
pub const EFFECT_FLAG_TYPE_INSERT: u32 = 0;
pub const EFFECT_FLAG_TYPE_POST_PROC: u32 = 4;
pub const EFFECT_FLAG_INSERT_ANY: u32 = 0;
pub const EFFECT_FLAG_INSERT_FIRST: u32 = 8;
pub const EFFECT_FLAG_HW_ACC_SIMPLE: u32 = 0x00000100;
pub const EFFECT_FLAG_HW_ACC_TUNNEL: u32 = 0x00000200;

pub fn get_easytune_descriptor() -> EffectDescriptor {
    EffectDescriptor {
        type_uuid: FX_IID_EASYTUNE,
        uuid: EASYTUNE_IMPL_UUID,
        api_version: 0x00020000, // EFFECT_CONTROL_API_VERSION = 2.0
        flags: EFFECT_FLAG_TYPE_INSERT | EFFECT_FLAG_INSERT_FIRST, // conn. mode: insert (required for AudioFlinger Mixer routing)
        cpu_load: 3,     // ~3 MIPS
        memory_usage: 1, // ~64 KB
        name: make_fixed_str("EasyTune Galaxy A20 DSP Engine"),
        implementor: make_fixed_str("EasyTune"),
    }
}

// C ABI Library Functions
pub unsafe extern "C" fn lib_create_effect(
    uuid: *const EffectUuid,
    _session_id: i32,
    _io_id: i32,
    p_handle: *mut EffectHandle,
) -> i32 {
    if p_handle.is_null() {
        return EINVAL;
    }

    if !uuid.is_null() {
        let u = *uuid;
        let is_null_uuid = u.time_low == 0 && u.time_mid == 0 && u.time_hi_and_version == 0 && u.clock_seq == 0 && u.node == [0; 6];
        if !is_null_uuid && u != EASYTUNE_IMPL_UUID && u != FX_IID_EASYTUNE {
            return EINVAL;
        }
    }

    let dummy_cfg = BufferConfig {
        buffer: AudioBuffer { frame_count: 0, raw: ptr::null_mut() },
        sampling_rate: 48000,
        channels: 2,
        buffer_provider: BufferProvider {
            get_buffer: None,
            release_buffer: None,
            cookie: ptr::null_mut(),
        },
        format: AUDIO_FORMAT_PCM_FLOAT,
        access_mode: EFFECT_BUFFER_ACCESS_WRITE,
        mask: 0,
    };

    let ctx = Box::new(EasyTuneEffectContext {
        interface_ptr: &EFFECT_INTERFACE,
        engine: EasyTuneEngine::new(48000),
        config: EffectConfig {
            input_cfg: dummy_cfg,
            output_cfg: dummy_cfg,
        },
        block_counter: 0,
        enabled: true,
        scratch_l: [0.0; MAX_DSP_BLOCK_FRAMES],
        scratch_r: [0.0; MAX_DSP_BLOCK_FRAMES],
    });

    let raw_ctx = Box::into_raw(ctx);
    *p_handle = raw_ctx as EffectHandle;
    NO_ERROR
}

pub unsafe extern "C" fn lib_release_effect(handle: EffectHandle) -> i32 {
    if handle.is_null() {
        return EINVAL;
    }
    let ctx_ptr = handle as *mut EasyTuneEffectContext;
    drop(Box::from_raw(ctx_ptr));
    NO_ERROR
}

pub unsafe extern "C" fn lib_get_descriptor(
    uuid: *const EffectUuid,
    descriptor: *mut EffectDescriptor,
) -> i32 {
    if descriptor.is_null() {
        return EINVAL;
    }
    if !uuid.is_null() {
        let u = *uuid;
        let is_null_uuid = u.time_low == 0 && u.time_mid == 0 && u.time_hi_and_version == 0 && u.clock_seq == 0 && u.node == [0; 6];
        if !is_null_uuid && u != EASYTUNE_IMPL_UUID && u != FX_IID_EASYTUNE {
            return EINVAL;
        }
    }
    *descriptor = get_easytune_descriptor();
    NO_ERROR
}

#[inline(always)]
unsafe fn enable_flush_to_zero() {
    #[cfg(target_arch = "aarch64")]
    {
        let mut fpcr: u64;
        std::arch::asm!("mrs {}, fpcr", out(reg) fpcr, options(nomem, nostack));
        fpcr |= 1 << 24; // FZ (flush-to-zero)
        std::arch::asm!("msr fpcr, {}", in(reg) fpcr, options(nomem, nostack));
    }
    #[cfg(target_arch = "arm")]
    {
        let mut fpscr: u32;
        std::arch::asm!("vmrs {}, fpscr", out(reg) fpscr, options(nomem, nostack));
        fpscr |= 1 << 24; // FZ (flush-to-zero)
        std::arch::asm!("vmsr fpscr, {}", in(reg) fpscr, options(nomem, nostack));
    }
}

/// Helper function to decode audio_channel_mask_t or plain channel count
pub fn decode_channel_count(channels_field: u32) -> usize {
    match channels_field {
        0 => 2, // default stereo
        1 => 1, // mono mask AUDIO_CHANNEL_OUT_MONO (0x1) or 1
        3 => 2, // stereo mask AUDIO_CHANNEL_OUT_STEREO (0x3)
        other => {
            // Count set bits if channel mask
            let count = other.count_ones() as usize;
            if count > 0 {
                count
            } else {
                2
            }
        }
    }
}

// Bionic system property getter
#[cfg(target_os = "android")]
extern "C" {
    fn __system_property_get(name: *const libc::c_char, value: *mut libc::c_char) -> libc::c_int;
}

unsafe fn check_system_property_bypass() -> Option<bool> {
    if IGNORE_SYSTEM_PROPERTIES.load(Ordering::Relaxed) {
        return None;
    }
    #[cfg(target_os = "android")]
    {
        let mut buf = [0 as libc::c_char; 92]; // PROP_VALUE_MAX = 92
        let key = b"persist.sys.easytune.enable\0";
        let len = __system_property_get(key.as_ptr() as *const libc::c_char, buf.as_mut_ptr());
        if len > 0 {
            let val = buf[0] as u8;
            if val == b'0' {
                return Some(true); // bypassed
            } else if val == b'1' {
                return Some(false); // active
            }
        }
    }
    None
}

unsafe fn is_file_bypass_active(path: *const libc::c_char) -> bool {
    let fd = libc::open(path, libc::O_RDONLY);
    if fd < 0 {
        return false;
    }
    let mut byte: u8 = 0;
    let n = libc::read(fd, &mut byte as *mut u8 as *mut libc::c_void, 1);
    libc::close(fd);
    if n <= 0 {
        return true; // Empty file existence defaults to bypass
    }
    byte != b'0' // '0' means active (not bypassed); '1' or others mean bypass
}

// Effect Interface Callbacks
pub unsafe extern "C" fn effect_process(
    self_handle: EffectHandle,
    in_buf: *mut AudioBuffer,
    out_buf: *mut AudioBuffer,
) -> i32 {
    if self_handle.is_null() || in_buf.is_null() || out_buf.is_null() {
        return EINVAL;
    }

    enable_flush_to_zero();

    let ctx = &mut *(self_handle as *mut EasyTuneEffectContext);
    let total_frames = (*in_buf).frame_count;
    if total_frames == 0 {
        return NO_ERROR;
    }

    let in_raw = (*in_buf).raw;
    let out_raw = (*out_buf).raw;
    if in_raw.is_null() || out_raw.is_null() {
        return EINVAL;
    }

    // Triple-Path SELinux-Safe Toggle Synchronization:
    // Check every 32 blocks (~160 ms @ 256 frames)
    ctx.block_counter = ctx.block_counter.wrapping_add(1);
    if ctx.block_counter % 32 == 0 {
        let mut bypass_determined = false;

        // Path 1: Bionic system property persist.sys.easytune.enable
        if let Some(prop_bypass) = check_system_property_bypass() {
            ctx.engine.set_bypass(prop_bypass);
            bypass_determined = true;
        }

        // Path 2: SELinux-labeled bypass files (/data/misc/audioserver and /data/vendor/audio)
        if !bypass_determined {
            let flag_audioserver = is_file_bypass_active(b"/data/misc/audioserver/easytune.bypass\0".as_ptr() as *const _);
            let flag_vendor_audio = is_file_bypass_active(b"/data/vendor/audio/easytune.bypass\0".as_ptr() as *const _);

            if flag_audioserver || flag_vendor_audio {
                ctx.engine.set_bypass(true);
                GLOBAL_BYPASS.store(true, Ordering::Relaxed);
            } else {
                let bp = GLOBAL_BYPASS.load(Ordering::Relaxed) || !ctx.enabled;
                ctx.engine.set_bypass(bp);
            }
        } else {
            GLOBAL_BYPASS.store(ctx.engine.is_bypassed(), Ordering::Relaxed);
        }
    } else {
        // Sync with GLOBAL_BYPASS across instances
        let global_bp = GLOBAL_BYPASS.load(Ordering::Relaxed) || !ctx.enabled;
        if ctx.engine.is_bypassed() != global_bp {
            ctx.engine.set_bypass(global_bp);
        }
    }

    let format = ctx.config.input_cfg.format;
    let access_mode = ctx.config.output_cfg.access_mode;
    let channels = decode_channel_count(ctx.config.input_cfg.channels);

    let mut frame_offset = 0;
    while frame_offset < total_frames {
        let chunk_frames = (total_frames - frame_offset).min(MAX_DSP_BLOCK_FRAMES);

        // Deinterleave and convert input format into scratch f32 planar buffers
        match format {
            AUDIO_FORMAT_PCM_FLOAT => {
                let src = (in_raw as *const f32).add(frame_offset * channels);
                if channels >= 2 {
                    for i in 0..chunk_frames {
                        ctx.scratch_l[i] = *src.add(i * channels);
                        ctx.scratch_r[i] = *src.add(i * channels + 1);
                    }
                } else {
                    for i in 0..chunk_frames {
                        let s = *src.add(i);
                        ctx.scratch_l[i] = s;
                        ctx.scratch_r[i] = s;
                    }
                }
            }
            AUDIO_FORMAT_PCM_16_BIT => {
                let src = (in_raw as *const i16).add(frame_offset * channels);
                const INV_16: f32 = 1.0 / 32768.0;
                if channels >= 2 {
                    for i in 0..chunk_frames {
                        ctx.scratch_l[i] = *src.add(i * channels) as f32 * INV_16;
                        ctx.scratch_r[i] = *src.add(i * channels + 1) as f32 * INV_16;
                    }
                } else {
                    for i in 0..chunk_frames {
                        let s = *src.add(i) as f32 * INV_16;
                        ctx.scratch_l[i] = s;
                        ctx.scratch_r[i] = s;
                    }
                }
            }
            AUDIO_FORMAT_PCM_32_BIT => {
                let src = (in_raw as *const i32).add(frame_offset * channels);
                const INV_32: f32 = 1.0 / 2147483648.0;
                if channels >= 2 {
                    for i in 0..chunk_frames {
                        ctx.scratch_l[i] = *src.add(i * channels) as f32 * INV_32;
                        ctx.scratch_r[i] = *src.add(i * channels + 1) as f32 * INV_32;
                    }
                } else {
                    for i in 0..chunk_frames {
                        let s = *src.add(i) as f32 * INV_32;
                        ctx.scratch_l[i] = s;
                        ctx.scratch_r[i] = s;
                    }
                }
            }
            AUDIO_FORMAT_PCM_8_24_BIT => {
                // Samsung Q8.23 fixed-point format (packed in 32-bit int)
                let src = (in_raw as *const i32).add(frame_offset * channels);
                const INV_24: f32 = 1.0 / 8388608.0; // 2^23
                if channels >= 2 {
                    for i in 0..chunk_frames {
                        let l_samp = (*src.add(i * channels) << 8) >> 8;
                        let r_samp = (*src.add(i * channels + 1) << 8) >> 8;
                        ctx.scratch_l[i] = l_samp as f32 * INV_24;
                        ctx.scratch_r[i] = r_samp as f32 * INV_24;
                    }
                } else {
                    for i in 0..chunk_frames {
                        let s_samp = (*src.add(i) << 8) >> 8;
                        let s = s_samp as f32 * INV_24;
                        ctx.scratch_l[i] = s;
                        ctx.scratch_r[i] = s;
                    }
                }
            }
            _ => {
                // Fallback: copy in to out directly
                if in_raw != out_raw {
                    ptr::copy_nonoverlapping(in_raw as *const u8, out_raw as *mut u8, total_frames * channels * 4);
                }
                return NO_ERROR;
            }
        }

        // Process chunk through the 8-stage zero-latency engine
        ctx.engine.process_block(&mut ctx.scratch_l[..chunk_frames], &mut ctx.scratch_r[..chunk_frames]);

        // Re-interleave and convert back to output buffer
        match format {
            AUDIO_FORMAT_PCM_FLOAT => {
                let dst = (out_raw as *mut f32).add(frame_offset * channels);
                if channels >= 2 {
                    if access_mode == EFFECT_BUFFER_ACCESS_ACCUMULATE {
                        for i in 0..chunk_frames {
                            *dst.add(i * channels) += ctx.scratch_l[i];
                            *dst.add(i * channels + 1) += ctx.scratch_r[i];
                        }
                    } else {
                        for i in 0..chunk_frames {
                            *dst.add(i * channels) = ctx.scratch_l[i];
                            *dst.add(i * channels + 1) = ctx.scratch_r[i];
                        }
                    }
                } else {
                    if access_mode == EFFECT_BUFFER_ACCESS_ACCUMULATE {
                        for i in 0..chunk_frames {
                            *dst.add(i) += 0.5 * (ctx.scratch_l[i] + ctx.scratch_r[i]);
                        }
                    } else {
                        for i in 0..chunk_frames {
                            *dst.add(i) = 0.5 * (ctx.scratch_l[i] + ctx.scratch_r[i]);
                        }
                    }
                }
            }
            AUDIO_FORMAT_PCM_16_BIT => {
                let dst = (out_raw as *mut i16).add(frame_offset * channels);
                if channels >= 2 {
                    if access_mode == EFFECT_BUFFER_ACCESS_ACCUMULATE {
                        for i in 0..chunk_frames {
                            let vl = (ctx.scratch_l[i] * 32767.0).clamp(-32768.0, 32767.0) as i16;
                            let vr = (ctx.scratch_r[i] * 32767.0).clamp(-32768.0, 32767.0) as i16;
                            *dst.add(i * channels) = dst.add(i * channels).read().saturating_add(vl);
                            *dst.add(i * channels + 1) = dst.add(i * channels + 1).read().saturating_add(vr);
                        }
                    } else {
                        for i in 0..chunk_frames {
                            *dst.add(i * channels) = (ctx.scratch_l[i] * 32767.0).clamp(-32768.0, 32767.0) as i16;
                            *dst.add(i * channels + 1) = (ctx.scratch_r[i] * 32767.0).clamp(-32768.0, 32767.0) as i16;
                        }
                    }
                } else {
                    if access_mode == EFFECT_BUFFER_ACCESS_ACCUMULATE {
                        for i in 0..chunk_frames {
                            let vm = (0.5 * (ctx.scratch_l[i] + ctx.scratch_r[i]) * 32767.0).clamp(-32768.0, 32767.0) as i16;
                            *dst.add(i) = dst.add(i).read().saturating_add(vm);
                        }
                    } else {
                        for i in 0..chunk_frames {
                            *dst.add(i) = (0.5 * (ctx.scratch_l[i] + ctx.scratch_r[i]) * 32767.0).clamp(-32768.0, 32767.0) as i16;
                        }
                    }
                }
            }
            AUDIO_FORMAT_PCM_32_BIT => {
                let dst = (out_raw as *mut i32).add(frame_offset * channels);
                if channels >= 2 {
                    if access_mode == EFFECT_BUFFER_ACCESS_ACCUMULATE {
                        for i in 0..chunk_frames {
                            let vl = (ctx.scratch_l[i] * 2147483647.0).clamp(-2147483648.0, 2147483647.0) as i32;
                            let vr = (ctx.scratch_r[i] * 2147483647.0).clamp(-2147483648.0, 2147483647.0) as i32;
                            *dst.add(i * channels) = dst.add(i * channels).read().saturating_add(vl);
                            *dst.add(i * channels + 1) = dst.add(i * channels + 1).read().saturating_add(vr);
                        }
                    } else {
                        for i in 0..chunk_frames {
                            *dst.add(i * channels) = (ctx.scratch_l[i] * 2147483647.0).clamp(-2147483648.0, 2147483647.0) as i32;
                            *dst.add(i * channels + 1) = (ctx.scratch_r[i] * 2147483647.0).clamp(-2147483648.0, 2147483647.0) as i32;
                        }
                    }
                } else {
                    if access_mode == EFFECT_BUFFER_ACCESS_ACCUMULATE {
                        for i in 0..chunk_frames {
                            let vm = (0.5 * (ctx.scratch_l[i] + ctx.scratch_r[i]) * 2147483647.0).clamp(-2147483648.0, 2147483647.0) as i32;
                            *dst.add(i) = dst.add(i).read().saturating_add(vm);
                        }
                    } else {
                        for i in 0..chunk_frames {
                            *dst.add(i) = (0.5 * (ctx.scratch_l[i] + ctx.scratch_r[i]) * 2147483647.0).clamp(-2147483648.0, 2147483647.0) as i32;
                        }
                    }
                }
            }
            AUDIO_FORMAT_PCM_8_24_BIT => {
                let dst = (out_raw as *mut i32).add(frame_offset * channels);
                if channels >= 2 {
                    if access_mode == EFFECT_BUFFER_ACCESS_ACCUMULATE {
                        for i in 0..chunk_frames {
                            let vl = (ctx.scratch_l[i] * 8388607.0).clamp(-8388608.0, 8388607.0) as i32;
                            let vr = (ctx.scratch_r[i] * 8388607.0).clamp(-8388608.0, 8388607.0) as i32;
                            *dst.add(i * channels) = dst.add(i * channels).read().saturating_add(vl);
                            *dst.add(i * channels + 1) = dst.add(i * channels + 1).read().saturating_add(vr);
                        }
                    } else {
                        for i in 0..chunk_frames {
                            *dst.add(i * channels) = (ctx.scratch_l[i] * 8388607.0).clamp(-8388608.0, 8388607.0) as i32;
                            *dst.add(i * channels + 1) = (ctx.scratch_r[i] * 8388607.0).clamp(-8388608.0, 8388607.0) as i32;
                        }
                    }
                } else {
                    if access_mode == EFFECT_BUFFER_ACCESS_ACCUMULATE {
                        for i in 0..chunk_frames {
                            let vm = (0.5 * (ctx.scratch_l[i] + ctx.scratch_r[i]) * 8388607.0).clamp(-8388608.0, 8388607.0) as i32;
                            *dst.add(i) = dst.add(i).read().saturating_add(vm);
                        }
                    } else {
                        for i in 0..chunk_frames {
                            *dst.add(i) = (0.5 * (ctx.scratch_l[i] + ctx.scratch_r[i]) * 8388607.0).clamp(-8388608.0, 8388607.0) as i32;
                        }
                    }
                }
            }
            _ => {}
        }

        frame_offset += chunk_frames;
    }

    NO_ERROR
}

pub unsafe extern "C" fn effect_command(
    self_handle: EffectHandle,
    cmd_code: u32,
    cmd_size: u32,
    cmd_data: *mut c_void,
    reply_size: *mut u32,
    reply_data: *mut c_void,
) -> i32 {
    if self_handle.is_null() {
        return EINVAL;
    }

    let ctx = &mut *(self_handle as *mut EasyTuneEffectContext);

    match cmd_code {
        EFFECT_CMD_INIT | EFFECT_CMD_RESET => {
            ctx.engine.reset();
            if !reply_data.is_null() && !reply_size.is_null() && *reply_size >= 4 {
                *(reply_data as *mut i32) = NO_ERROR;
                *reply_size = 4;
            }
            NO_ERROR
        }
        EFFECT_CMD_ENABLE => {
            ctx.enabled = true;
            ctx.engine.set_bypass(false);
            GLOBAL_BYPASS.store(false, Ordering::Relaxed);
            if !reply_data.is_null() && !reply_size.is_null() && *reply_size >= 4 {
                *(reply_data as *mut i32) = NO_ERROR;
                *reply_size = 4;
            }
            NO_ERROR
        }
        EFFECT_CMD_DISABLE => {
            ctx.enabled = false;
            ctx.engine.set_bypass(true);
            GLOBAL_BYPASS.store(true, Ordering::Relaxed);
            if !reply_data.is_null() && !reply_size.is_null() && *reply_size >= 4 {
                *(reply_data as *mut i32) = NO_ERROR;
                *reply_size = 4;
            }
            NO_ERROR
        }
        EFFECT_CMD_SET_CONFIG => {
            if cmd_data.is_null() || cmd_size < std::mem::size_of::<EffectConfig>() as u32 {
                return EINVAL;
            }
            let cfg = *(cmd_data as *const EffectConfig);
            ctx.config = cfg;
            let fs = cfg.input_cfg.sampling_rate;
            if fs != ctx.engine.sample_rate() && fs >= 8000 && fs <= 192000 {
                ctx.engine = EasyTuneEngine::new(fs);
            }
            if !reply_data.is_null() && !reply_size.is_null() && *reply_size >= 4 {
                *(reply_data as *mut i32) = NO_ERROR;
                *reply_size = 4;
            }
            NO_ERROR
        }
        EFFECT_CMD_GET_CONFIG => {
            if reply_data.is_null() || reply_size.is_null() || *reply_size < std::mem::size_of::<EffectConfig>() as u32 {
                return EINVAL;
            }
            *(reply_data as *mut EffectConfig) = ctx.config;
            *reply_size = std::mem::size_of::<EffectConfig>() as u32;
            NO_ERROR
        }
        EFFECT_CMD_SET_PARAM => {
            if cmd_data.is_null() {
                return EINVAL;
            }
            // Parse both 20-byte standard AOSP effect_param_t and 8-byte legacy
            let (param_id, param_val) = if cmd_size >= 16 {
                let psize = *(cmd_data.add(4) as *const u32);
                let pid_offset = 12usize;
                let val_offset = pid_offset + (((psize as usize) + 3) & !3);
                if cmd_size >= (val_offset + 4) as u32 {
                    let pid = *(cmd_data.add(pid_offset) as *const u32);
                    let pval = *(cmd_data.add(val_offset) as *const i32);
                    (pid, pval)
                } else if cmd_size >= 8 {
                    (*(cmd_data as *const u32), *(cmd_data.add(4) as *const i32))
                } else {
                    return EINVAL;
                }
            } else if cmd_size >= 8 {
                (*(cmd_data as *const u32), *(cmd_data.add(4) as *const i32))
            } else {
                return EINVAL;
            };

            if param_id == EASYTUNE_PARAM_BYPASS {
                let bypass = param_val == 0;
                ctx.enabled = !bypass;
                ctx.engine.set_bypass(bypass);
                GLOBAL_BYPASS.store(bypass, Ordering::Relaxed);
            }
            if !reply_data.is_null() && !reply_size.is_null() && *reply_size >= 4 {
                *(reply_data as *mut i32) = NO_ERROR;
                *reply_size = 4;
            }
            NO_ERROR
        }
        EFFECT_CMD_GET_PARAM => {
            if cmd_data.is_null() || reply_data.is_null() || reply_size.is_null() {
                return EINVAL;
            }
            if *reply_size >= 20 && cmd_size >= 16 {
                // Parse 20-byte AOSP effect_param_t
                let psize = *(cmd_data.add(4) as *const u32);
                let pid_offset = 12usize;
                let val_offset = pid_offset + (((psize as usize) + 3) & !3);
                let param_id = *(cmd_data.add(pid_offset) as *const u32);

                if param_id == EASYTUNE_PARAM_BYPASS {
                    // Copy header from cmd_data
                    ptr::copy_nonoverlapping(cmd_data as *const u8, reply_data as *mut u8, 12 + psize as usize);
                    *(reply_data as *mut i32) = NO_ERROR;
                    *(reply_data.add(8) as *mut u32) = 4; // vsize = sizeof(int32_t)
                    *(reply_data.add(val_offset) as *mut i32) = if ctx.engine.is_bypassed() { 0 } else { 1 };
                    *reply_size = (val_offset + 4) as u32;
                }
            } else if *reply_size >= 8 && cmd_size >= 4 {
                let param_id = *(cmd_data as *const u32);
                if param_id == EASYTUNE_PARAM_BYPASS {
                    *(reply_data as *mut u32) = param_id;
                    *(reply_data.add(4) as *mut i32) = if ctx.engine.is_bypassed() { 0 } else { 1 };
                    *reply_size = 8;
                }
            } else {
                return EINVAL;
            }
            NO_ERROR
        }
        _ => {
            if !reply_data.is_null() && !reply_size.is_null() && *reply_size >= 4 {
                *(reply_data as *mut i32) = NO_ERROR;
                *reply_size = 4;
            }
            NO_ERROR
        }
    }
}

pub unsafe extern "C" fn effect_get_descriptor(
    self_handle: EffectHandle,
    descriptor: *mut EffectDescriptor,
) -> i32 {
    if self_handle.is_null() || descriptor.is_null() {
        return EINVAL;
    }
    *descriptor = get_easytune_descriptor();
    NO_ERROR
}

pub unsafe extern "C" fn effect_process_reverse(
    _self_handle: EffectHandle,
    _in_buf: *mut AudioBuffer,
    _out_buf: *mut AudioBuffer,
) -> i32 {
    ENOSYS
}

// Global AOSP Audio Effect Library Export Symbols
// Standard macro AUDIO_EFFECT_LIBRARY_TAG is 'A' 'E' 'L' 'T' = 0x41454C54
pub const AUDIO_EFFECT_LIBRARY_TAG: u32 = 0x41454C54;

static LIB_NAME: &[u8] = b"EasyTune Audio Effects\0";
static LIB_IMPLEMENTOR: &[u8] = b"EasyTune\0";

#[no_mangle]
pub static mut AUDIO_EFFECT_LIBRARY_INFO_SYM: AudioEffectLibrary = AudioEffectLibrary {
    tag: AUDIO_EFFECT_LIBRARY_TAG,
    version: 0x00030000,
    name: LIB_NAME.as_ptr() as *const libc::c_char,
    implementor: LIB_IMPLEMENTOR.as_ptr() as *const libc::c_char,
    create_effect: lib_create_effect,
    release_effect: lib_release_effect,
    get_descriptor: lib_get_descriptor,
};

/// AOSP symbol lookup via dlsym(handle, AUDIO_EFFECT_LIBRARY_INFO_SYM_AS_STR)
/// searches specifically for "AELI"
#[no_mangle]
pub static mut AELI: AudioEffectLibrary = AudioEffectLibrary {
    tag: AUDIO_EFFECT_LIBRARY_TAG,
    version: 0x00030000,
    name: LIB_NAME.as_ptr() as *const libc::c_char,
    implementor: LIB_IMPLEMENTOR.as_ptr() as *const libc::c_char,
    create_effect: lib_create_effect,
    release_effect: lib_release_effect,
    get_descriptor: lib_get_descriptor,
};

// JNI Bridge for direct Android App binding (if instantiated via JNI)
#[no_mangle]
pub unsafe extern "C" fn Java_com_easytune_a20_EasyTuneController_nativeSetBypass(
    _env: *mut c_void,
    _thiz: *mut c_void,
    bypass: u8,
) {
    GLOBAL_BYPASS.store(bypass != 0, Ordering::Relaxed);
}

#[no_mangle]
pub unsafe extern "C" fn Java_com_easytune_a20_EasyTuneController_nativeIsBypassed(
    _env: *mut c_void,
    _thiz: *mut c_void,
) -> u8 {
    if GLOBAL_BYPASS.load(Ordering::Relaxed) { 1 } else { 0 }
}
