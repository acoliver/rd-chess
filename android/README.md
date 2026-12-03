# Chess3D Android debug APK

The launcher packages the same retained Chess3D game as a `NativeActivity` for
`arm64-v8a`. It compiles against Android API 36 and supports installation from
API 24. The build uses Rust 1.97.0 with `aarch64-linux-android`, NDK
30.0.16248370, Android SDK and Build Tools 36, JDK 21, and Gradle 8.13.

From the Chess checkout, with `ANDROID_HOME` and `JAVA_HOME` set and Cargo and
Gradle on `PATH`:

```sh
bash android/build-arm64-debug.sh
```

The script builds the locked launcher, stages its native libraries, and runs
Gradle `:app:assembleDebug`. The output is
`android/app/build/outputs/apk/debug/app-debug.apk`. Set `CARGO_TARGET_DIR`,
`GRADLE_USER_HOME`, and `ANDROID_USER_HOME` to keep generated files on a
separate volume. `ANDROID_NDK_HOME` and `GRADLE_BIN` select existing tool installs.

Both builds use the engine revision recorded in `engine-revision`. When it is
available on Hubnot but not yet mirrored, point Cargo's Git fetch at the
approved Hubnot remote for Real Disunity. Keep the recorded engine URL and
commit unchanged. In the ext2 lab, `android-lab/build-chess.sh` sets up the
tool paths without replacing the pinned engine source.

The APK component is `org.acoliver.chess3d/android.app.NativeActivity`. Use a
headless ARM64 emulator to check the title, touch input, and whether the rendered
board and save survive Home and resume in the same process. APK alignment alone
does not establish behavior on a 16 KB page-size device.
