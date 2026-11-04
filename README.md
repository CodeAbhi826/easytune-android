# EasyTune for Samsung Galaxy A20 (SM-A205F)

[![Build EasyTune (Galaxy A20)](https://github.com/abhin/easytune-android/actions/workflows/build.yml/badge.svg)](https://github.com/abhin/easytune-android/actions/workflows/build.yml)
[![Target](https://img.shields.io/badge/Device-Samsung%20Galaxy%20A20%20(Exynos%207884)-blue.svg)](#)
[![License](https://img.shields.io/badge/License-Apache%202.0-green.svg)](#)

> **Zero-Latency Custom Audio DSP Engine & Magisk Module** tailored specifically for the **Samsung Galaxy A20 (`SM-A205F` / Exynos 7884)** running Android 9 (Pie), Android 10 (Q), or Android 11 (R) One UI / AOSP ROMs with the **Dual-Speaker (Earpiece + Down-firing) Hardware Mod**.

---

## 1. Acoustic & Engineering Rationale

The Samsung Galaxy A20 features an asymmetrical dual-speaker physical configuration when using the earpiece stereo mod:
1. **Primary Down-Firing Transducer**: Micro-transducer driven by an NXP TFA98xx / Cirrus Logic smart amplifier inside a small plastic acoustic cavity. Highly prone to chassis buzzing around 520 Hz and severe cone bottoming below 135 Hz.
2. **Secondary Earpiece Transducer**: Ultra-compact 0.8W earpiece speaker positioned at the top bezel. Severely bandwidth-limited with steep drop-offs below 300 Hz and an aggressive nasal peak between 1 kHz and 1.3 kHz.

Standard equalizer solutions either introduce unacceptable audio latency (>45 ms) through user-space media players or cause severe digital clipping and thermal throttling on the transducers.

**EasyTune Galaxy A20** solves this by embedding directly into the **AOSP Audio Server HAL (`audioserver`)** as an in-process native C ABI effect, running with **zero buffer latency** and strict real-time determinism.

---

## 2. DSP Engine Architecture (8-Stage Pipeline)

The audio engine (`rust-dsp/src/`) processes stereo PCM audio across 8 sequential, zero-allocation DSP stages:

```
Input PCM (Float/16/24/32-bit)
   │
   ▼
[1. Harmonic Bass Enhancer (EN-NLHG)] ──► 135 Hz LR4 Crossover, 145 Hz High-Pass +
   │                                      Chebyshev 2f+3f+4f psychoacoustic synthesis
   ▼
[2. Corrective 10-Band PEQ] ─────────────► TDF-II Biquads tuned to A20 acoustic impedance
   │                                      (plastic dampening, vocal core, anti-glare)
   ▼
[3. Equal-Loudness Compensator] ─────────► Dynamic Fletcher-Munson low/high contour tracking
   │
   ▼
[4. Dialogue & Vocal Clarifier] ─────────► 1950 Hz formant boost with stereo side ducking
   │
   ▼
[5. Asymmetric Stereo XTC] ──────────────► Head-related binaural crosstalk canceler (~6 samples @ 48kHz)
   │
   ▼
[6. Broadcast AGC & Peak Limiter] ───────► Continuous dual-band leveling with 24-sample lookahead
   │                                      and -0.45 dBFS safety clamp
   ▼
[7. Split-Band De-Esser] ────────────────► Dynamic 6.8 kHz sibilance suppression
   │
   ▼
[8. Equal-Power 20ms Crossfader] ────────► Seamless glitchless transition between DSP & bit-exact bypass
   │
   ▼
Output PCM (Direct to HAL)
```

### Key Technical Characteristics:
- **Zero Phase Jitter & Click-Free Slewing**: Filter coefficients dynamically slew per sample on parameter updates.
- **Micro-Speaker Protection**: 145 Hz Linkwitz-Riley 4th-order (LR4) high-pass filter prevents thermal damage and excursion distortion on the A20's speakers, replacing lost sub-bass with psychoacoustic 2nd, 3rd, and 4th harmonic generation.
- **Pre-Allocated Scratch Buffers**: Absolute zero heap allocations (`malloc`/`free`) in the real-time audio thread (`process_impl`).
- **Bit-Exact Bypass**: When bypassed, the input stream passes through with zero modification after a 20 ms equal-power crossfade.

---

## 3. Platform & HAL Integration

### Dual-ABI Support (`arm64-v8a` + `armeabi-v7a`)
Although the Exynos 7884 CPU supports 64-bit ARMv8 instructions, Samsung's proprietary vendor audio HAL (`android.hardware.audio@2.0-impl`) runs as a **32-bit executable** in many One UI firmware releases. EasyTune compiles and packages both:
- `/vendor/lib/soundfx/libeasytune_effect.so` (32-bit `armeabi-v7a`)
- `/vendor/lib64/soundfx/libeasytune_effect.so` (64-bit `arm64-v8a`)

### Samsung One UI XML Patching
Samsung audio stack prioritizes `/vendor/etc/audio_effects_sec.xml` over standard `/vendor/etc/audio_effects.xml`. The Magisk module `post-fs-data.sh` script dynamically identifies all present configuration files and injects the EasyTune UUID descriptor:
```xml
<libraries>
    <library name="easytune" path="libeasytune_effect.so"/>
</libraries>
<effects>
    <effect name="easytune" library="easytune" uuid="e8a1a205-7884-4d89-9a10-000000000001"/>
</effects>
```

### Dual-Path State Synchronization
The engine can be toggled without relying on brittle IPC or complex binder permissions:
1. **AOSP In-Process Commands**: Standard `AudioEffect.setEnabled(boolean)` calls via session 0.
2. **Direct Root File Sync**: The Android controller writes `0` (active) or `1` (bypass) to `/data/local/tmp/easytune.bypass`. The native engine polls this flag non-blockingly every 1024 frames, guaranteeing synchronization across SELinux boundaries even if the framework binder fails.

---

## 4. Repository Structure

```
easytune-android/
├── .github/workflows/
│   └── build.yml               # Automated CI/CD pipeline (Rust NDK + Gradle + Magisk)
├── android-app/                # Minimalist AMOLED 1-Button Controller & Tile
│   ├── app/src/main/
│   │   ├── AndroidManifest.xml # Permissions, TileService, BootReceiver
│   │   ├── java/com/easytune/a20/
│   │   │   ├── MainActivity.kt        # Dark UI (#0B0F17) with glowing ring toggle
│   │   │   ├── EasyTuneTileService.kt # Android Quick Settings Tile
│   │   │   ├── EasyTuneController.kt  # Root & AudioEffect dual-path state manager
│   │   │   └── BootReceiver.kt        # Boot persistence
│   │   └── res/                # Vector assets and layout resources
│   ├── build.gradle.kts
│   └── settings.gradle.kts
├── magisk-module/              # Flashable Magisk / KernelSU Module
│   ├── customize.sh            # Target architecture verification
│   ├── module.prop             # Module metadata
│   ├── post-fs-data.sh         # Dynamic audio_effects[_sec].xml injector
│   ├── service.sh              # Runtime permissions and bypass flag setup
│   └── system/vendor/          # Target library paths (lib/ & lib64/)
├── rust-dsp/                   # Core DSP AudioEffect Native Library
│   ├── Cargo.toml
│   ├── src/
│   │   ├── lib.rs              # AOSP C ABI symbols & JNI entry points
│   │   ├── engine.rs           # 8-stage audio pipeline & 20ms crossfader
│   │   ├── biquad.rs           # Transposed Direct Form II Biquads & LR4 filters
│   │   ├── harmonic_bass.rs    # Psychoacoustic bass generator
│   │   ├── eq.rs               # Galaxy A20 10-band acoustic correction PEQ
│   │   ├── loudness.rs         # RMS equal-loudness tracker
│   │   ├── dialogue.rs         # Vocal clarity boost & side clutter ducking
│   │   ├── stereo_xtc.rs       # Crosstalk cancellation
│   │   ├── dynamics.rs         # Broadcast AGC & lookahead limiter
│   │   └── deesser.rs          # 6.8 kHz split-band de-esser
│   └── tests/
│       └── dsp_tests.rs        # Test suite (4 formats, rejection, crackle test)
├── build_all.sh                # Local / CI automation build script
├── .gitignore
└── README.md
```

---

## 5. Building the Project

### Option A: GitHub Actions (Recommended)
All releases and artifacts are continuously compiled and tested in the cloud:
1. Push any commit or tag to `main` or `master`.
2. Navigate to **Actions** $\rightarrow$ **Build EasyTune (Galaxy A20)**.
3. Download the zipped artifact `EasyTune-GalaxyA20-Release` containing:
   - `EasyTune-GalaxyA20-Magisk.zip` (Flashable Magisk/KernelSU package)
   - `EasyTune-Toggle.apk` (Android controller application)

### Option B: Local Compilation
Ensure you have the following installed:
- Rust toolchain (`rustup target add aarch64-linux-android armv7-linux-androideabi`)
- Android NDK (r25c or newer) exported via `ANDROID_NDK_HOME`
- JDK 17 & Android SDK 34

Run the build script:
```bash
chmod +x build_all.sh
./build_all.sh
```
All outputs will be placed in `./build_output/`.

---

## 6. Installation & Verification

1. **Flash Magisk Module**:
   - Open **Magisk** or **KernelSU**.
   - Select **Modules** $\rightarrow$ **Install from storage**.
   - Choose `EasyTune-GalaxyA20-Magisk.zip` and reboot your Galaxy A20.
2. **Install Controller App**:
   - Install `EasyTune-Toggle.apk`.
   - Grant Root access when prompted.
   - Add the **EasyTune** Quick Settings tile to your notification panel.
3. **Verify Active Effect via ADB**:
   ```bash
   adb shell dumpsys media.audio_flinger
   ```
   Look for `easytune` in the global effects list, or check the bypass state:
   ```bash
   adb shell cat /data/local/tmp/easytune.bypass
   # 0 = DSP Active, 1 = Bypassed
   ```
