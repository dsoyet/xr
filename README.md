# XR runtime for Quest 3

The root package is the Android Rust library [xr-runtime](src/lib.rs). The [M0 example](examples/m0) is a separate NativeActivity cdylib that uses the public API. See [SPEC.md](SPEC.md) and [device evidence](ACCEPTANCE.md).

## Use the runtime

Add a path dependency on the repository root to an Android cdylib. The library re-exports `AndroidApp`, `wgpu` and `openxr`. The APK must supply a NativeActivity entry point, Android manifest and Khronos OpenXR loader as in the M0 build.

1. Implement `xr_runtime::Application`. In `new`, create pipelines and buffers using `Gpu::device`, the color format and per-eye extent.
2. Call `xr_runtime::run::<YourApp>(app, "Your app")` from `android_main`. The runtime owns the lifecycle, session, Vulkan device, swapchain and frame loop.
3. In `render`, use `frame.predicted_display_time` and `frame.views` for the predicted LOCAL poses and FOVs. Write uniforms through `frame.gpu.queue`. Record one pass per eye with `frame.begin_eye(index, clear_color)` (0 left, 1 right). End each pass before starting the next. Leave submission and image release to the runtime.
4. For right Trigger input, set `Application::RIGHT_TRIGGER` to true. The frame carries an optional analog value. The [example](examples/m0/src/triangle.rs) enables this action only in its test build and handles press transitions itself.

## Build and launch M0

On CS64 use PowerShell 7, Task, stable Rust with the aarch64-linux-android target, JDK, curl, Windows tar and adb. Set ANDROID_HOME to the SDK with platform android-36 and build-tools 36.0.0, and ANDROID_NDK_HOME to the NDK root (tested with 30.0.16248370). Connect one authorized Quest 3.

```powershell
adb devices
task build
task install
task run
task logs
```

The steps are independent. Build downloads the pinned Khronos loader and signs the release APK at `dist/xr-m0.apk` with a local test key. Keep `dist/local.p12` for replacement installs. Its password is public, so use it only for local testing.

The first valid stereo pose places the triangle 1.6 m ahead in LOCAL space. To reset placement, run `adb shell am force-stop com.dsoyet.xr.m0` and then `task run`.

## Unattended Trigger test

Run `task test:xr` on CS64 with PowerShell 7.4+, the authorized awake Quest 3 and the installed Meta VR CLI and XR Operator Standalone 207.0.1. Leave the headset stationary. No headset or controller interaction is required. The task builds and installs `com.dsoyet.xr.m0.test`, checks a simulated right Trigger against logs and MetaCam pixels, then releases input, stops the test app and restores temporary settings. Find each run under `dist/xr-<timestamp>/`.

For separate steps use `task build:xr-test` and `task install:xr-test`. Keep `dist/xr-test.apk` local. The layer comes from the installed Meta package under APPDATA. Ordinary `task build` needs no Meta tools.

## Right Touch input

Set Application::RIGHT_CONTROLLER to receive Frame::controller with the synchronized LOCAL aim pose, trigger and squeeze values, A/B and stick axes. The action set is attached once. Unfocused frames or invalid aim return None. RIGHT_TRIGGER alone retains the single-action path. The example opts into the full sample in its Operator build.

## Optional Android video integration

Applications setting Application::ANDROID_VIDEO request hardware buffer import, foreign queue family transfer and YCbCr conversion on the runtime-selected Vulkan device. A missing capability is logged and leaves normal rendering available. Frame::with_eye_targets is unsafe. Use it only for exclusive native recording through the fresh wgpu Vulkan encoder. A native renderer must finish both eye layers in color attachment layout, respect the submission and swapchain lifetimes and leave submission to the runtime. Ordinary clients keep using begin_eye.
