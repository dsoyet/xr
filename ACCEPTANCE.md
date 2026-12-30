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
