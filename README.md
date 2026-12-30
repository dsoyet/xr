# XR M0

Standalone Quest 3 triangle. See [SPEC.md](SPEC.md) and [device evidence](ACCEPTANCE.md).

On CS64 use PowerShell 7, Task, stable Rust with the aarch64-linux-android target, JDK, curl, Windows tar and adb. Set ANDROID_HOME to the SDK with platform android-36 and build-tools 36.0.0, and ANDROID_NDK_HOME to the NDK root (tested with 30.0.16248370). Connect one authorized Quest 3.

```powershell
adb devices
task build
task install
task run
task logs
```

The steps are independent. Build downloads the pinned Khronos loader and signs the release APK at `dist/xr-m0.apk` with a local test key. Keep `dist/local.p12` for replacement installs. Its password is public, so use it only for local testing.

Wear the headset and face forward before launch. The first valid stereo pose places the triangle 1.6 m ahead in LOCAL space. To reset placement, run `adb shell am force-stop com.dsoyet.xr.m0` and then `task run`.
