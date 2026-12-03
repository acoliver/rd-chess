#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")"
android_dir=$PWD
: "${ANDROID_HOME:?set ANDROID_HOME to the Android SDK directory}"
ndk=${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/30.0.16248370}
if [[ -z ${ANDROID_NDK_HOST_TAG:-} ]]; then
    case $(uname -s) in
        Darwin) ANDROID_NDK_HOST_TAG=darwin-x86_64 ;;
        Linux) ANDROID_NDK_HOST_TAG=linux-x86_64 ;;
        *) printf 'Set ANDROID_NDK_HOST_TAG to the installed NDK host tag.\n' >&2; exit 2 ;;
    esac
fi
toolchain="$ndk/toolchains/llvm/prebuilt/$ANDROID_NDK_HOST_TAG"
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$android_dir/build/rust}
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$toolchain/bin/aarch64-linux-android24-clang"
export CC_aarch64_linux_android="$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
export CXX_aarch64_linux_android="${CC_aarch64_linux_android}++"
export AR_aarch64_linux_android="$toolchain/bin/llvm-ar"

cd ..
"${CARGO_BIN:-cargo}" "$@" build --locked --manifest-path "$android_dir/launcher/Cargo.toml" --target aarch64-linux-android
stage=${CHESS_ANDROID_NATIVE_DIR:-$android_dir/build/jni-arm64}
mkdir -p "$stage/arm64-v8a"
cp "$CARGO_TARGET_DIR/aarch64-linux-android/debug/libchess3d_android.so" "$stage/arm64-v8a/"
cp "$toolchain/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so" "$stage/arm64-v8a/"
"${GRADLE_BIN:-gradle}" --no-daemon -p "$android_dir" -PchessNativeDir="$stage" \
    -Pandroid.aapt2FromMavenOverride="$ANDROID_HOME/build-tools/36.0.0/aapt2" :app:assembleDebug
printf 'APK: %s\n' "$android_dir/app/build/outputs/apk/debug/app-debug.apk"
