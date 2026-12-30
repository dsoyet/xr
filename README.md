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

## Composition layers for spatial applications

Set Application::QUAD_EXTENT to Some([width, height]) in pixels. Inspect Gpu::quad for the actual render view format. The runtime checks the dimensions and RGBA8 sRGB capability before creating a mono swapchain. A mutable UNORM view accepts encoded sRGB. The fallback sRGB view takes linear output. Frame::quad takes a centre pose in LOCAL coordinates, width and height in metres and a dirty bit. Only draw inside its callback. A clean frame submits the previous image without GPU work. Use Frame::projection before accessing eye targets in a quad client. Set Quad::over_projection when both layers should appear. Existing projection-only applications acquire the eyes automatically.

Set Application::PASSTHROUGH to true and call Frame::set_passthrough(true) on each frame that needs an XR_FB_passthrough underlay. The application manifest should declare com.oculus.feature.PASSTHROUGH as optional. Use transparent clear outside opaque content in a projection. The runtime submits the underlay first, then projection and finally the quad. It releases passthrough on disable or session stop and falls back to VR on unsupported systems. No camera image enters the application. Controller::stick_click exposes the right thumbstick press for full Touch clients.

## Colour capabilities and hand input

`Application::ANDROID_VIDEO` logs advertised colour extensions, Vulkan swapchain formats, and available `XR_FB_color_space` values. The runtime leaves the session gamut at the system default and uses RGBA8 sRGB eyes. A gamut name does not specify an HDR transfer function. Clients presenting PQ or HLG to these eyes must map the result to SDR in the shader.

Set `Application::HAND_TRACKING` to request `XR_EXT_hand_tracking` and, when present, `XR_FB_hand_tracking_aim`. For Quest declare the optional `oculus.software.handtracking` feature and the `com.oculus.permission.HAND_TRACKING` permission. `Frame::hands` contains two optional samples, left then right. Each sample holds the predicted LOCAL joint poses and flags, optional aim and pinch strengths, and a system-gesture flag. Check joint validity and tracking flags before use. Ignore application gestures while the system owns the hand. Loss of focus or tracking clears the sample. Applications arbitrate Touch and hand input, cancel pending presses and wait for a neutral sample on recovery.

## Multiple retained panels

Set `QUAD_EXTENT` and `MAX_PANELS` together. The default count is one. Use `Gpu::panel_limit` after runtime negotiation. Slot zero is ready at startup. Other slots allocate on the first `Frame::panel(slot, quad, angle, dirty, draw)`. Submit only visible slots in back-to-front order. A clean slot reuses the last image at the new pose. Call `Frame::release_panel` on an unused slot to drop its swapchain.

For a flat Quad pass zero radians and its centre pose. If `Gpu::cylinder` is true, pass a positive horizontal arc in radians, arc length as width, and the cylinder axis pose. Add local +Z times width divided by angle to the centre of the surface. Otherwise `Frame::mesh` records both eyes of the projected fallback. Consecutive meshes share a transparent layer. The runtime uses the existing eye targets unless a native eye renderer already owns them.

Acquire and record video first, then panels. `Frame::set_projection_front(true)` puts transparent windowed video over the other panels. `Frame::has_projection()` identifies the application projection for `Quad::over_projection`. Native video and panel draw calls use separate encoders on one queue. Keep draw callbacks inside the frame and submit no extra devices or sessions.

## Shared Quest 3 test lock on CS64

Use PowerShell 7.4+ and [quest-test.ps1](quest-test.ps1) for every automated device window. XR, Look and Physics share the Windows named mutex `Global\Quest3-XR-Test`. Select the authorized transport with `ANDROID_SERIAL` when multiple devices are attached or when using Wi-Fi for the XR Trigger test. Physics selects its own wireless target. USB and Wi-Fi contend for the same mutex.

Existing tasks acquire automatically. Build APKs and prepare local fixtures first. Keep installation, launch, Operator input, deployment, forwarding, capture, performance sampling and cleanup in **one** synchronous action. Separate install and launch commands each get their own window. A new project can wrap its device script like this.

```powershell
$env:QUEST3_TEST_TIMEOUT_SECONDS = '120'
& ../xr/quest-test.ps1 -Project Example -Action {
    try {
        & ./start-device-test.ps1
    } finally {
        & ./clean-owned-resources.ps1
    }
}
```

A standalone worker with its own cleanup can use `pwsh -NoProfile -File ../xr/quest-test.ps1 -Project Example -Executable python test.py`. Pin the XR commit and verify the LF-normalized script SHA-256 as in Look and Physics. Use direct steps inside the owner. Nested wrappers fail immediately. Do not detach work. Wait defaults to 300 seconds, with `-TimeoutSeconds` overriding the environment and zero allowing one immediate attempt. UTC logs show project, PID, status and wait in milliseconds. A timeout skips the action. Run `task test:lock` for an offline check with fake ADB.

Windows releases ownership on owner termination. The CS64 test account keeps `Quest3-XR-Test.owner` under its temporary directory until success so an interruption is visible even without a waiter. After an abandoned mutex or unfinished action, the next holder checks device identity, focus, child processes, packages, test processes, Operator forwards, temporary properties and the codec probe before starting. On refusal, inspect the reported run and its resources. Restore only verified leftovers belonging to that run and retry. If an intentional baseline triggers the guard, reconcile the record only after confirming the previous worker has ended and every resource is accounted for. Never force-stop another project or clear shared forwards.

## Physical device locks and retained text

Use `& ./quest-test.ps1 -Project Look -Device $id -Action { adb -s $id shell wm size }` in PowerShell 7.4+. Select an authorized ADB transport explicitly. The script resolves and rechecks ro.serialno, so wired and wireless aliases contend on the same Windows global mutex. Quest 3 keeps Global\Quest3-XR-Test, including calls without -Device. Set ANDROID_SERIAL for legacy Quest recovery. Use one synchronous host process per device and keep installation through cleanup inside the same action.

Frame::foreground accepts one premultiplied transparent quad in a dedicated retained panel slot. Submit it last after acquiring a projection. Include that slot in MAX_PANELS. The projection and any mesh count towards the layer budget. The application supplies a LOCAL pose each frame and redraws only when content changes. Omit the call during gaps. Existing opaque panels retain their flags.

## Unattended Android 15 installation

Use the pinned [Android deployment module](android_install.py) within one synchronous `quest-test.ps1 -Device` action. The Windows host needs ADB and the Android SDK build-tools 36.0.0 under ANDROID_HOME. Device(serial) checks the physical serial, model and API level against the authorized CS64 HyperOS devices. On the K80 Ultra it also checks the device code and SoC. Call wake(), install(apk_path, package, test=True) and start(package, *extras) before the app-specific GUI check. For release omit test. Keep owned test cleanup in a finally block inside the same lock. Quest continues to use its original installer.

The helper requires an APK that declares MANAGE_EXTERNAL_STORAGE. It checks the manifest package, verifies shell Root, stages a unique APK, runs pm install -r (adding -t for tests), removes and verifies the staging file, then checks the UID storage AppOp. Only a missing grant triggers a shell change. Root is used for that change only if the shell attempt fails to take effect. No app runs as Root. Check granted(package) and exercise actual storage access. Preserve release data and permissions. Only remove a test instance created for the current run.

For a fresh, independent test APK whose package name ends in `.test`, `install(apk_path, package, test=True, authorize=False)` skips the AppOp step. This lets Look exercise the user's settings flow. Existing test installs and release packages cannot use that option. Installation still requires the authorized shell and the device mutex.
