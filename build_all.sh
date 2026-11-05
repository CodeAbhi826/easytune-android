#!/usr/bin/env bash
set -euo pipefail

# EasyTune Android - Automated Cross-Compilation & Packaging Script
# Cross-compiles native Rust AOSP soundfx library, Magisk module & Android APK.
# Fully avoids using system /tmp.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OUTPUT_DIR="${ROOT_DIR}/build_output"
TMP_DIR="${ROOT_DIR}/.tmp"

mkdir -p "${OUTPUT_DIR}"
mkdir -p "${TMP_DIR}"

# Isolate temp directory away from /tmp
export TMPDIR="${TMP_DIR}"
export TEMP="${TMP_DIR}"
export TMP="${TMP_DIR}"
export CARGO_TARGET_DIR="${TMP_DIR}/target"

# Include user cargo binaries in PATH
if [ -d "${HOME}/.cargo/bin" ]; then
    export PATH="${HOME}/.cargo/bin:${PATH}"
fi

echo "====================================================="
echo "      EasyTune Android Audio Engine Build System     "
echo "====================================================="
echo "Work directory: ${ROOT_DIR}"
echo "Output directory: ${OUTPUT_DIR}"
echo "Temp directory: ${TMP_DIR}"

# 1. Check or locate Android NDK
if [ -z "${ANDROID_NDK_HOME:-}" ] && [ -z "${ANDROID_NDK_ROOT:-}" ]; then
    if [ -d "${HOME}/Android/Sdk/ndk" ]; then
        LATEST_NDK=$(ls -d "${HOME}/Android/Sdk/ndk"/* 2>/dev/null | sort -V | tail -n1 || true)
        if [ -n "${LATEST_NDK}" ]; then
            export ANDROID_NDK_HOME="${LATEST_NDK}"
        fi
    elif [ -d "/opt/android-sdk/ndk" ]; then
        LATEST_NDK=$(ls -d "/opt/android-sdk/ndk"/* 2>/dev/null | sort -V | tail -n1 || true)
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

# Locate suitable JDK for Gradle (Gradle 8.9 requires JDK 17 or 21, fails on JDK 27)
if [ -z "${JAVA_HOME:-}" ] || "${JAVA_HOME}/bin/javac" -version 2>&1 | grep -q "27\."; then
    if [ -d "/home/abhin/.tlauncher/mojang_jre/java-runtime-gamma/linux/java-runtime-gamma" ]; then
        export JAVA_HOME="/home/abhin/.tlauncher/mojang_jre/java-runtime-gamma/linux/java-runtime-gamma"
        export PATH="${JAVA_HOME}/bin:${PATH}"
    elif [ -d "/usr/lib/jvm/java-17-openjdk" ]; then
        export JAVA_HOME="/usr/lib/jvm/java-17-openjdk"
        export PATH="${JAVA_HOME}/bin:${PATH}"
    elif [ -d "/usr/lib/jvm/java-21-openjdk" ]; then
        export JAVA_HOME="/usr/lib/jvm/java-21-openjdk"
        export PATH="${JAVA_HOME}/bin:${PATH}"
    fi
fi
if [ -n "${JAVA_HOME:-}" ]; then
    echo "Using JDK: ${JAVA_HOME}"
fi

# Locate Android SDK
if [ -z "${ANDROID_HOME:-}" ]; then
    if [ -d "${HOME}/Android/Sdk" ]; then
        export ANDROID_HOME="${HOME}/Android/Sdk"
    elif [ -d "/opt/android-sdk" ]; then
        export ANDROID_HOME="/opt/android-sdk"
    fi
fi
if [ -n "${ANDROID_HOME:-}" ]; then
    echo "Using Android SDK: ${ANDROID_HOME}"
fi

# 2. Build Rust DSP Core for dual ABIs (arm64-v8a and armeabi-v7a)
echo "-----------------------------------------------------"
echo "Step 1/3: Compiling Native DSP Core (arm64 + armv7)..."
echo "-----------------------------------------------------"

cd "${ROOT_DIR}/rust-dsp"

# Add Rust Android targets if rustup is present
if command -v rustup &>/dev/null; then
    rustup target add aarch64-linux-android armv7-linux-androideabi || true
fi

# Build 64-bit arm64-v8a
echo "Building aarch64-linux-android (arm64-v8a)..."
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="${LLVM_BIN}/aarch64-linux-android29-clang"
cargo build --target aarch64-linux-android --release

# Build 32-bit armeabi-v7a (Required by Samsung Exynos 7884 audio HAL)
echo "Building armv7-linux-androideabi (armeabi-v7a)..."
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="${LLVM_BIN}/armv7a-linux-androideabi29-clang"
cargo build --target armv7-linux-androideabi --release

# Verify both output libraries exist
SO_ARM64="${CARGO_TARGET_DIR}/aarch64-linux-android/release/libeasytune_effect.so"
if [ ! -f "${SO_ARM64}" ]; then
    SO_ARM64="${ROOT_DIR}/rust-dsp/target/aarch64-linux-android/release/libeasytune_effect.so"
fi
SO_ARMV7="${CARGO_TARGET_DIR}/armv7-linux-androideabi/release/libeasytune_effect.so"
if [ ! -f "${SO_ARMV7}" ]; then
    SO_ARMV7="${ROOT_DIR}/rust-dsp/target/armv7-linux-androideabi/release/libeasytune_effect.so"
fi
if [ ! -f "${SO_ARM64}" ] || [ ! -f "${SO_ARMV7}" ]; then
    echo "ERROR: Native libraries were not built successfully!"
    exit 1
fi

# 3. Assemble Magisk / KernelSU Flashable ZIP
echo "-----------------------------------------------------"
echo "Step 2/3: Packaging Flashable Magisk / KernelSU Module..."
echo "-----------------------------------------------------"

MAGISK_DIR="${ROOT_DIR}/magisk-module"
mkdir -p "${MAGISK_DIR}/system/vendor/lib/soundfx"
mkdir -p "${MAGISK_DIR}/system/vendor/lib64/soundfx"

cp -f "${SO_ARM64}" "${MAGISK_DIR}/system/vendor/lib64/soundfx/libeasytune_effect.so"
cp -f "${SO_ARMV7}" "${MAGISK_DIR}/system/vendor/lib/soundfx/libeasytune_effect.so"

chmod +x "${MAGISK_DIR}/post-fs-data.sh" "${MAGISK_DIR}/service.sh" "${MAGISK_DIR}/customize.sh"

cd "${MAGISK_DIR}"
ZIP_NAME="EasyTune-Magisk.zip"
ZIP_NAME_V2="EasyTune-GalaxyA20-Magisk.zip"
rm -f "${OUTPUT_DIR}/${ZIP_NAME}" "${OUTPUT_DIR}/${ZIP_NAME_V2}"
zip -r9 "${OUTPUT_DIR}/${ZIP_NAME}" . -x "*.git*" -x "*.DS_Store"
cp -f "${OUTPUT_DIR}/${ZIP_NAME}" "${OUTPUT_DIR}/${ZIP_NAME_V2}"

echo "Generated Magisk Module: ${OUTPUT_DIR}/${ZIP_NAME}"
echo "Generated Magisk Module: ${OUTPUT_DIR}/${ZIP_NAME_V2}"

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
else
    echo "ERROR: Neither ./gradlew nor gradle binary found in system."
    exit 1
fi

APK_SRC=$(find app/build/outputs/apk -name "*.apk" 2>/dev/null | head -n1 || true)
if [ -z "${APK_SRC}" ] || [ ! -f "${APK_SRC}" ]; then
    echo "ERROR: Android APK build failed to produce an output file."
    exit 1
fi

cp -f "${APK_SRC}" "${OUTPUT_DIR}/EasyTune-Toggle.apk"
echo "Generated Android App APK: ${OUTPUT_DIR}/EasyTune-Toggle.apk"

echo "====================================================="
echo "Build complete! Artifacts located in: ${OUTPUT_DIR}"
ls -lh "${OUTPUT_DIR}"
echo "====================================================="
