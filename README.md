# EasyTune Android

[![License](https://img.shields.io/badge/License-Apache%202.0-green.svg)](LICENSE)

> Low-latency native AOSP `AudioEffect` DSP engine and Magisk/KernelSU module for Android device speaker acoustic optimization.

---

## ✨ Features

- **Speaker Acoustic Protection**: 130 Hz Linkwitz-Riley 4th-order (LR4) high-pass filter prevents distortion, cone bottoming, and chassis rattle on compact device speakers.
- **Psychoacoustic Harmonic Bass**: Synthesizes centered Chebyshev 2nd, 3rd, and 4th harmonics ($H_2, H_3, H_4$) into the 180–420 Hz zone using an algebraic soft-normalizer, delivering deep perceived bass without exceeding speaker excursion limits.
- **Sibilance De-Esser**: Dynamic 6.8 kHz sidechain filter suppresses harsh treble and sibilant peaks.
- **Binaural Crosstalk Cancellation (XTC)**: Calibrated stereo processing to expand the soundstage on device speakers while keeping vocal center image clear.
- **Dual-ABI Native Library (`libeasytune_effect.so`)**: Built for both `arm64-v8a` and `armeabi-v7a` to support both 64-bit and 32-bit vendor audio HAL implementations.
- **Zero-Allocation Audio Thread**: Real-time DSP callback (`process_impl`) executes with pre-allocated buffers (<190 µs block latency, minimal CPU overhead).
- **Minimal AMOLED App & QS Tile**: Single-button toggle app and Android Quick Settings pull-down tile with root-backed state synchronization.

---

## 📦 Installation

1. **Flash Magisk / KernelSU Module**:
   - Flash the module ZIP in Magisk or KernelSU.
   - Reboot your device.
2. **Install Companion App**:
   - Install `EasyTune-Toggle.apk`.
   - Grant root permission when prompted.
   - Tap the center button to toggle active / bypassed, or use the Quick Settings tile.

---

## 🛠️ Building

### Local Build
Requires Rust toolchain (`aarch64-linux-android`, `armv7-linux-androideabi`), Android NDK (r25c+), and JDK 17:

```bash
chmod +x build_all.sh
./build_all.sh
```

Outputs are saved in `./build_output/`.

### Cloud CI (GitHub Actions)
Pushing to `main` or `master` triggers `.github/workflows/build.yml` to compile the dual-ABI native `.so` files, package the flashable Magisk module, and build the APK automatically.

---

## 📄 License

Licensed under the [Apache License, Version 2.0](LICENSE).
