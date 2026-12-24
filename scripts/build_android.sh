#!/bin/zsh
# Build the Rust library for each ABI and one APK per ABI.
#   scripts/build_android.sh [release|debug] [abi ...]   -> dist/doomscroll-<version>-<abi>.apk
#   SHOP=play scripts/build_android.sh debug arm64-v8a   -> the Google Play build as an APK
#   scripts/build_android.sh bundle                      -> dist/doomscroll-<version>-play.aab
# A debug build opens its pages to devtools (chrome://inspect).
set -euo pipefail
ROOT=${0:A:h:h}
MODE=${1:-release}
ABIS=(${@:2})
(( $#ABIS )) || ABIS=(arm64-v8a armeabi-v7a x86_64)
[[ -d /opt/homebrew/opt/rustup/bin ]] && export PATH=/opt/homebrew/opt/rustup/bin:$PATH
SDK=${ANDROID_HOME:-$HOME/Library/Android/sdk}
NDK=${ANDROID_NDK_HOME:-$(ls -d $SDK/ndk/* | sort -V | tail -1)}
BIN=$(echo $NDK/toolchains/llvm/prebuilt/*/bin)
API=26
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$BIN/aarch64-linux-android$API-clang
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER=$BIN/x86_64-linux-android$API-clang
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER=$BIN/armv7a-linux-androideabi$API-clang
export RUSTFLAGS="--remap-path-prefix=$HOME=~ --remap-path-prefix=$ROOT=."
typeset -A TRIPLE=(arm64-v8a aarch64-linux-android armeabi-v7a armv7-linux-androideabi x86_64 x86_64-linux-android)
cd "$ROOT"
JNI=android/app/src/main/jniLibs
rm -rf $JNI
for abi in $ABIS; do
  cargo build --quiet --release -p doomscroll-android --target $TRIPLE[$abi]
  mkdir -p $JNI/$abi
  cp target/$TRIPLE[$abi]/release/libdoomscroll.so $JNI/$abi/
done
cd android
if [[ -d /opt/homebrew/opt/openjdk@17 ]]; then export JAVA_HOME=${JAVA_HOME:-/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home}; fi
echo "sdk.dir=$SDK" > local.properties
V=$(grep -m1 'versionName =' app/build.gradle.kts | sed -E 's/.*"(.*)".*/\1/')
mkdir -p "$ROOT/dist"
if [[ $MODE == bundle ]]; then
  ./gradlew -q bundlePlayRelease -Pbundle ${=GRADLE_ARGS:-}
  cp app/build/outputs/bundle/playRelease/app-play-release.aab "$ROOT/dist/doomscroll-$V-play.aab"
  echo "built dist/doomscroll-$V-play.aab"
  exit
fi
SHOP=${SHOP:-github}
./gradlew -q assemble${(C)SHOP}${(C)MODE} ${=GRADLE_ARGS:-}
for abi in $ABIS; do
  suffix=; if [[ $SHOP == play ]]; then suffix=-play; fi; if [[ $MODE == debug ]]; then suffix+=-debug; fi
  out="$ROOT/dist/doomscroll-$V-$abi$suffix.apk"
  cp app/build/outputs/apk/$SHOP/$MODE/app-$SHOP-$abi-$MODE.apk "$out"
  echo "built ${out#$ROOT/}"
done
