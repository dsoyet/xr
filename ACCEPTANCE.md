# M1 runtime extraction

Passed unattended on CS64 and Quest 3 on 2026-12-30.

| Check | Evidence |
|---|---|
| Library and example | `task build` compiled `xr-runtime` and the separate `xr_m0` cdylib for aarch64-linux-android in release mode. Only local package entries changed in Cargo.lock. |
| Normal app | `task install` returned Success and `task run` returned ok for com.dsoyet.xr.m0. The runtime logged session focus in PID 29284. [MetaCam capture](evidence/m1/normal.png) shows the colored triangle drawn by the example using the public eye passes. |
| Isolation | The normal APK contained only libxr_m0.so and libopenxr_loader.so under lib/. No layer JSON, INTERNET permission, experimental feature or Operator ELF dependency was present. |
| Operator regression | `task test:xr` passed. The [log](evidence/m1/input.log) shows the simulated right Trigger followed by one green transition in xr_m0::triangle. All three [sampled colors](evidence/m1/result.json) changed to #00FF01. The test released the input devices and cleaned up its forward and temporary setting. |

[Before Trigger](evidence/m1/before.png) · [After Trigger](evidence/m1/after.png)

Earlier milestone results below are historical. M1 did not repeat physical tracking, stereo, sustained rendering or restart checks.

# Quest 3 M0.1 unattended input acceptance

Passed on CS64 on 2026-12-30 using `task test:xr`, Meta VR CLI 1.12.1.48.12 and Meta XR Operator Standalone 207.0.1. No wearer or manual controller input was required.

| Check | Evidence |
|---|---|
| Discovery | CLI detected AgenticXR_MCP_Server over a temporary ADB forward with input enabled. The live session reported XR_SESSION_STATE_FOCUSED. |
| Simulated input | openxr_set_controller_input succeeded for the right Trigger at 1.0. Operator logged it at 17:06:26.781 and the app logged exactly one `green=true` transition at 17:06:26.787. |
| Visual change | MetaCam samples near the top, bottom left and bottom right changed from #F95F55, #01E479 and #548BE6 to #00FF01 at all three locations. |

[Input log](evidence/m0.1/input.log) · [Result](evidence/m0.1/result.json)

| Before | After |
|---|---|
| ![Multicolor triangle](evidence/m0.1/before.png) | ![Green triangle](evidence/m0.1/after.png) |

The test released the simulated devices, stopped the test app, removed its forward and restored the experimental property. APK inspection found the ARM64 layer, implicit JSON, INTERNET permission and optional experimental feature only in the test package. The standalone layer logged missing optional MediaProjection Java classes. Both screenshots came from MetaCam. M0 checks below are historical. This simulation does not exercise physical head motion.

# Quest 3 M0 acceptance

Passed on CS64 with one ADB-authorized Quest 3 (Android API 34), 2026-12-30. Times below are device log times. No root or PC streaming was used.

| Check | Observed evidence |
| --- | --- |
| Release | Rust 1.101.0, locked arm64 release, signed APK 3,093,037 bytes |
| Install | adb streamed install returned Success. First launch returned COLD, status ok, PID 21280 |
| OpenXR | Khronos loader 1.1.67 found the system runtime via the ODM manifest. Session created at 16:53:33.908 and reached FOCUSED at 16:53:34.046 |
| Hardware | wgpu 31.0.1 reported Vulkan, IntegratedGpu, Adreno (TM) 740, Qualcomm Adreno Vulkan driver |
| Stereo | Two 1680 × 1760 array layers, distinct eye poses 69.7 mm apart. Both eyes show the colored triangle in the compositor capture below |
| Tracking | ViewStateFlags(15) included position and orientation, each valid and tracked. Both pose components changed across samples. The model stayed at its first LOCAL transform |
| Continuity | 16:53:34.017 to 16:53:54.021, 1,440 submitted stereo frames in 20.00 s. No crash or serious Vulkan/OpenXR error in app logs |
| Restart | adb am force-stop removed PID 21280. A second COLD launch returned ok, PID 21623, FOCUSED at 16:53:54.818, 1,080 stereo frames after 14.98 s |

The frame count advances after successful xrEndFrame with a stereo projection layer. It resets on skipped rendering, invalid views, session stop or a gap over 500 ms. Tracking evidence comes from runtime poses. No wearer assessment of subjective depth was made. System logs also reported an absent OEM variant file and an HzOS SDK metadata warning from VolumetricWindowManager.

APK SHA-256 `13d38ee29291bd8dccfb9c4e8bbe42eff10fb9e6a7411f53db0056d9647ec158`

![Quest 3 dual-eye compositor capture from adb exec-out screencap -p](quest3.png)

## Reference review

The implementation was written independently. [wgpu-example](https://github.com/matthewjberger/wgpu-example/tree/0cb88bb) and [na-openxr-wgpu](https://github.com/rust-mobile/rust-android-examples/tree/dfb0b90/na-openxr-wgpu) were technical references only for Android startup and swapchain import because no clear license was found. [bevy_oxr](https://github.com/awtterpip/bevy_oxr/tree/18b64be) and [openxrs](https://github.com/Ralith/openxrs/tree/8da9f5d) carry MIT and Apache-2.0 licenses and informed Vulkan creation and frame ordering. [Meta samples](https://github.com/meta-quest/Meta-OpenXR-SDK/tree/bbed2f2) are under the Oculus SDK License Agreement and were consulted only for Quest manifest conventions. The APK includes the Khronos loader license from its AAR.

## Look M4 Touch, 2026-12-30

CS64 ARM64 Release, workspace Clippy and task test:xr passed. Quest 3 reached FOCUSED. The simulated Trigger toggled the example once, verified against the [MetaCam samples](evidence/look-m4/result.json). [Look input](evidence/look-m4/input.log) records right aim hits on adjacent cells, grip selection, tree toggle and return, stick paging and resizing. Look retains the captures. No physical controller or wearer assessment.

## M6 and M7 integration, 2026-12-30

ARM64 workspace Clippy and Release example passed on CS64. The Android-only library has no host unit test suite. Quest 3 exposed AHB, FOREIGN and samplerYcbcrConversion on the session device. Look and Gallery drew two 1680 × 1760 layers through the runtime-owned wgpu encoder. [Predicted stereo poses, FOVs and submissions](evidence/look-m6/stereo.log) cover static projection, ordinary video and SBS. Look retains the paired compositor images. Automated tests establish eye routing, with no wearer or physical head movement assessment.

## Look M11 and M12 integration, 2026-12-30

CS64 built the original M0 release example and passed Android workspace Clippy with all features. The [Look Quad trace](evidence/look-m11/quad.log) shows a Quest 3 runtime limit of 8192×8192 and 32 layers, a three-image 1280×960 RGBA8 sRGB swapchain with a mutable UNORM render view, and 1680×1760 stereo views. After loading, the update count stayed at four across frames 180–1080. Look retained the same Vulkan device and queue. The previous projection-only API still builds.

The [MR trace](evidence/look-m12/layers.log) and [state sequence](evidence/look-m12/result.json) show extension and system support, two starts and releases, Quad with passthrough, flat video with passthrough, VR180 without passthrough and restoration on return. Right thumbstick presses came from Meta XR Operator. Look holds the MetaCam VR captures. MR evidence is aggregate only. No room images, wearer assessment, unsupported-device test or physical display timing.

## Look M15–M18 · Quest 3, 2026-12-30

CS64 built the original M0 release APK and passed Android workspace Clippy with all features on wgpu 31.0.1. The [session excerpts](evidence/look-m18/session.log) cover separate serial runs of Look Test on Android 14. The corresponding Look evidence directories hold the full result sets and MetaCam images.

* M15 enumerated swapchain formats including R16G16B16A16_SFLOAT and all eight XR_FB_color_space choices including REC709, REC2020 and P3. The session used R8G8B8A8_SRGB and the runtime gamut. It exposed no verified native PQ or HLG presentation contract. Look and Gallery verified GPU HDR-to-SDR output.
* M16 created both EXT trackers, with FB aim enabled. [Runtime samples](evidence/look-m18/hands.log) show both hands changing to active under Operator injection. The [synthetic sequence](evidence/look-m18/m16.json) scrolled, hit the fifth item once, opened a picture, resized and transformed the window. Deterministic Look tests cover lost tracking, neutral recovery, arbitration and modifier pinches. No real hands or wearer assessment.
* M17 negotiated two retained slots and native cylinders. [Controller sequence](evidence/look-m18/m17.json) verified a 1.2 rad arc, static reuse across multiple submissions, directory and picture hits, MR, VR180 and reset. A temporary test build omitted the cylinder extension on this same headset. The [mesh sequence](evidence/look-m18/mesh.json) and [layer trace](evidence/look-m18/mesh.log) verified projection fallback and native slot reallocation. The shipping runtime requests the extension when present.
* M18 [two-window run](evidence/look-m18/m18.json) used one session and one Vulkan adapter. Each browser compared its device and queue with the session handles. Two native panels were submitted together, then one with a video projection, then just the immersive projection. Returning restored both transforms. Closing the local video window released slot one while slot zero remained visible. No application video copies, room capture or sustained load tests.

## Shared Quest 3 lock · 2026-12-31, CS64

`task test:lock` passed using separate PowerShell processes and simulated ADB. A waiter stayed outside through cleanup, a one-second timeout skipped its action, and the waiter continued after release. A thrown error released the mutex. Nested acquisition was rejected. Killing the owner produced an abandoned mutex. The next holder rejected a simulated Operator forward, retained the interruption record and allowed a clean retry. A separate read-only check with a simulated interruption record also passed on the idle headset.

With the real mutex held, zero-timeout checks rejected XR install, run and test install, Look install, hands and lock smoke, and Physics script and verify before device work. Source version of [the shared tool](quest-test.ps1) by SHA-256 with LF endings is `d6a10cb5473ac3f388fe172486af5e5e979903ef5dc459505f09036c7d7ea837`.

Concurrent task launches on the same Wi-Fi Quest 3 produced these UTC events on 2026-12-30 (local date above). Both returned zero.

| Task | Waiting | Acquired | Released | Wait (ms) |
| --- | --- | --- | --- | ---: |
| Physics `task script` | 18:59:21.4044251 | 18:59:21.4319006 | 18:59:50.6727899 | 28 |
| Look `task test:xr-lock` | 18:59:22.0632479 | 18:59:50.6744444 | 19:00:07.3143109 | 28612 |

Physics installed its isolated APK, launched, injected in-app script inputs through exit stage 10, collected evidence and uninstalled before Look acquired. Physics used no capture. Look installed its test APK, deployed one image, launched, recorded an Operator trigger hit on image 0 and captured one muted 1024×1024 MetaCam PNG. Its input release, stop, forward removal, property restoration, fixture removal and uninstall finished before unlock.

A zero-timeout postflight acquired and released immediately. No new test packages, processes, file roots, forwards, temporary flags or owner record remained. The pre-existing XR test APK, ordinary packages and cached processes were preserved. MetaCam PLAY_AUDIO stayed at ignore. Logs and capture stayed local. No historical feature, performance or endurance suites were rerun.

## Look M23–M26 · 2026-12-31

The offline Windows mutex suite passed alias exclusion, independent transport concurrency, handoff, timeout, failure, nesting, abandonment and recovery. Two independent device test processes overlapped for 63.176 s. Look timed out once behind Physics, then acquired the original Quest mutex after 381.828 s on retry. The abandoned-owner check found the device idle before allowing the next action. No Physics process was stopped or changed by Look.

Release ARM64 Look builds and XR Clippy passed. With Meta XR Operator, the retained foreground layer rendered an in-memory text probe over existing 1080p AVC and 8192×4096 HEVC video. Both sessions returned to the spherical wall. Each recorded 13 seek draws, all with a matching caption timestamp. The HEVC session logged one drop. This probe verifies rendering, separate from sidecar discovery. See [aggregate metrics](evidence/m26.json).

## M23–M26 unattended deployment · 2026-12-31

Both Android 15 / HyperOS 2.0 devices completed independent locked runs concurrently without manual input. On the 25053RT47C phone and 25053RP5CC tablet, all eight root preflights returned UID 0. Each device installed and replaced the release and isolated test APKs. The four first grants succeeded via ordinary shell. Both replacement pairs detected existing authorization and skipped writes. Each test-only file marker survived the update. Both release apps scanned Favorites, presented at least 60 frames of existing video and returned to Grid.

Reacquisition confirmed the release APK digest, UID allow, no test package and no staged APK on either device. The privileged AppOps fallback, cancellation and failed-install cleanup were checked offline. No system protection or Quest permissions were changed. See [structured observations](evidence/m26-install.json).

## K80 Ultra deployment and system grant · 2026-12-31

On Android 15 (25060RK16C, dali, MT6991), the XR lock covered identity verification, Root installation, application checks and cleanup. The M29 fresh test install skipped preauthorization. Look opened its own system settings, returned ungranted, then reopened settings and received the grant through the system switch. The same process refreshed and presented at least 60 frames. A subsequent cold start retained access. The M26.3 test used the default automatic grant and read six existing clips. Both temporary installations were removed and the lock was reacquired. See [Look storage results](https://github.com/dsoyet/look/blob/main/evidence/m29.json) and [media results](https://github.com/dsoyet/look/blob/main/evidence/m26-3-mtk.json). No other phone or tablet was used.
