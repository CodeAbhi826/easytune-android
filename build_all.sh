#!/usr/bin/env bash
set -euo pipefail

# EasyTune for Samsung Galaxy A20 - Automated Build Script
# Designed for GitHub Actions CI and local development environments.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OUTPUT_DIR="${ROOT_DIR}/build_output"
mkdir -p "${OUTPUT_DIR}"

echo "====================================================="
echo "   EasyTune Galaxy A20 Dual-Speaker Build System     "
echo "====================================================="

# 1. Check or locate Android NDK
if [ -z "${ANDROID_NDK_HOME:-}" ] && [ -z "${ANDROID_NDK_ROOT:-}" ]; then
    if [ -d "${HOME}/Android/Sdk/ndk" ]; then
        LATEST_NDK=$(ls -d "${HOME}/Android/Sdk/ndk"/* 2>/dev/null | sort -V | tail -n1 || true)
        if [ -n "${LATEST_NDK}" ]; then
            export ANDROID_NDK_HOME="${LATEST_NDK}"
        fi
    fi
fi

if [ -z "${ANDROID_NDK_HOME:-}" ]; then
    echo "ERROR: ANDROID_NDK_HOME is not set and could not be detected."
    echo "Please set ANDROID_NDK_HOME to your NDK directory."
    exit 1
fi

echo "Using NDK: ${ANDROID_NDK_HOME}"

# Determine LLVM toolchain path
LLVM_BIN="${ANDROID_NDK_HOME}/toolchains/llvm/prebuilt/linux-x86_64/bin"
if [ ! -d "${LLVM_BIN}" ]; then
    LLVM_BIN=$(ls -d "${ANDROID_NDK_HOME}"/toolchains/llvm/prebuilt/*/bin 2>/dev/null | head -n1 || true)
fi

# 2. Build Rust DSP Core for dual ABIs (arm64-v8a and armeabi-v7a)
echo "-----------------------------------------------------"
echo "Step 1/3: Compiling Native DSP Core (arm64 + armv7)..."
echo "-----------------------------------------------------"

cd "${ROOT_DIR}/rust-dsp"

# Add Rust Android targets if rustup is present
if command -v rustup &>/dev/null; then
    rustup target add aarch64-linux-android armv7-linux-androideabi
fi

# Build 64-bit arm64-v8a
echo "Building aarch64-linux-android (arm64-v8a)..."
RUSTFLAGS="-C linker=${LLVM_BIN}/aarch64-linux-android29-clang" \
    cargo build --target aarch64-linux-android --release

# Build 32-bit armeabi-v7a (Required by Samsung Exynos 7884 audio HAL)
echo "Building armv7-linux-androideabi (armeabi-v7a)..."
RUSTFLAGS="-C linker=${LLVM_BIN}/armv7a-linux-androideabi29-clang" \
    cargo build --target armv7-linux-androideabi --release

# 3. Assemble Magisk / KernelSU Flashable ZIP
echo "-----------------------------------------------------"
echo "Step 2/3: Packaging Flashable Magisk / KernelSU Module..."
echo "-----------------------------------------------------"

MAGISK_DIR="${ROOT_DIR}/magisk-module"
mkdir -p "${MAGISK_DIR}/system/vendor/lib/soundfx"
mkdir -p "${MAGISK_DIR}/system/vendor/lib64/soundfx"

cp -f "${ROOT_DIR}/rust-dsp/target/aarch64-linux-android/release/libeasytune_effect.so" \
      "${MAGISK_DIR}/system/vendor/lib64/soundfx/libeasytune_effect.so"

cp -f "${ROOT_DIR}/rust-dsp/target/armv7-linux-androideabi/release/libeasytune_effect.so" \
      "${MAGISK_DIR}/system/vendor/lib/soundfx/libeasytune_effect.so"

chmod +x "${MAGISK_DIR}/post-fs-data.sh" "${MAGISK_DIR}/service.sh" "${MAGISK_DIR}/customize.sh"

cd "${MAGISK_DIR}"
ZIP_NAME="EasyTune-GalaxyA20-Magisk.zip"
zip -r9 "${OUTPUT_DIR}/${ZIP_NAME}" . -x "*.git*" -x "*.DS_Store"

echo "Generated Magisk Module: ${OUTPUT_DIR}/${ZIP_NAME}"

# 4. Build Android APK
echo "-----------------------------------------------------"
echo "Step 3/3: Building Minimalist 1-Button App & Tile APK..."
echo "-----------------------------------------------------"

cd "${ROOT_DIR}/android-app"
if [ -f "./gradlew" ]; then
    chmod +x ./gradlew
    ./gradlew assembleDebug --no-daemon
elif command -v gradle &>/dev/null; then
    gradle assembleDebug --no-daemon
fi
APK_SRC=$(find app/build/outputs/apk -name "*.apk" 2>/dev/null | head -n1 || true)
if [ -n "${APK_SRC}" ] && [ -f "${APK_SRC}" ]; then
    cp -f "${APK_SRC}" "${OUTPUT_DIR}/EasyTune-Toggle.apk"
fi

echo "====================================================="
echo "Build complete! Artifacts located in: ${OUTPUT_DIR}"
ls -lh "${OUTPUT_DIR}"
echo "====================================================="
