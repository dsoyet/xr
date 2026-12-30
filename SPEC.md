# XR M0 — Quest 3 native rendering

Build on CS64 with stable Rust for aarch64-linux-android. Run standalone on a stock developer-mode Quest 3 without root or streaming. This milestone establishes the smallest working base for future Rust XR applications. Leave Look unchanged.

Use android-activity NativeActivity, the Android NDK, a packaged Android OpenXR loader, openxrs, wgpu with wgpu-hal Vulkan interop, ash only for necessary Vulkan interfaces, and WGSL. Prefer compatible stable releases and lock dependencies. No engines, application frameworks, or UI libraries.

Render one colored triangle against black, initially ahead of the viewer and fixed in 3D space. Track head motion and render both eyes with their predicted poses and asymmetric fields of view. Synchronize image ownership and frame submission with OpenXR. No menus, text, controllers or other scene content.

Provide task build, install, run and logs for release APK packaging, ADB deployment, launch and diagnostics. Keep build products out of Git. Document prerequisites and commands in README.md.

Record in ACCEPTANCE.md the release build, install, session creation, hardware Vulkan rendering through wgpu, stereo and head tracking, at least ten seconds of continuous rendering without crashes or serious Vulkan/OpenXR errors, and one exit and relaunch. Prefer logs and headset capture. Leave the application running for one wearer check if automatic evidence cannot establish binocular appearance. No performance, endurance or portability work.
