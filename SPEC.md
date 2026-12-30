# XR M0 — Quest 3 native rendering

Build on CS64 with stable Rust for aarch64-linux-android. Run standalone on a stock developer-mode Quest 3 without root or streaming. This milestone establishes the smallest working base for future Rust XR applications. Leave Look unchanged.

Use android-activity NativeActivity, the Android NDK, a packaged Android OpenXR loader, openxrs, wgpu with wgpu-hal Vulkan interop, ash only for necessary Vulkan interfaces, and WGSL. Prefer compatible stable releases and lock dependencies. No engines, application frameworks, or UI libraries.

Render one colored triangle against black, initially ahead of the viewer and fixed in 3D space. Track head motion and render both eyes with their predicted poses and asymmetric fields of view. Synchronize image ownership and frame submission with OpenXR. No menus, text, controllers or other scene content.

Provide task build, install, run and logs for release APK packaging, ADB deployment, launch and diagnostics. Keep build products out of Git. Document prerequisites and commands in README.md.

Record in ACCEPTANCE.md the release build, install, session creation, hardware Vulkan rendering through wgpu, stereo and head tracking, at least ten seconds of continuous rendering without crashes or serious Vulkan/OpenXR errors, and one exit and relaunch. Prefer logs and headset capture. Leave the application running for one wearer check if automatic evidence cannot establish binocular appearance. No performance, endurance or portability work.

## Standing GUI acceptance policy

Use ADB, Meta VR CLI and Meta XR Operator together for unattended acceptance of all routine GUI development, rendering regressions and input interactions on a physical Quest 3. Require no wearer or manual controller operation. Use ADB for device checks, APK installation, start/stop, logcat and local forwarding. Use Meta VR CLI for application state, captures, performance data when requested and evidence. Prefer `metavr capture screenshot --method metacam -o <output.png>`. Use Meta XR Operator for OpenXR session state, controller pose queries and simulation, Trigger, Grip, Button and Thumbstick simulation and spatial interactions.

Do not require capture methods that prompt inside the headset. Document any genuine authorization blocker and leave the affected check unpassed. Never bypass consent. Simulated controller input does not verify physical head movement. Quest follows the physical headset and cannot arbitrarily override its pose. Defer simulator and deterministic head-motion tests.

## M0.1 — Operator integration

Keep normal builds free of Operator code, layer assets, permissions and runtime dependencies. Provide an isolated xr-operator test build using the installed Standalone ARM64 library and implicit layer JSON, with the required Android network permission and optional experimental feature. Never commit Meta binaries. Only the test build handles an OpenXR trigger to change the triangle color. Keep the rendering architecture and normal scene unchanged.

Provide task build:xr-test, install:xr-test and test:xr on CS64. Target Quest 3 serial 2G0YC5ZHB902K7. Reuse installed tools. Preserve existing ADB work, keys, sleep settings, root status and global SDK configuration. Do not run device testing setup or routinely reboot. Restore temporary experimental settings and remove only forwards created by the test, including on failure.

Automate device check, test build, install and launch. Accept M0.1 only when the CLI discovers the running Operator, a simulated right Trigger press succeeds, and logs plus before/after MetaCam captures confirm the triangle changes from multicolor to green. Record evidence and release simulated input. Do not repeat M0 rendering, performance, stereo, physical tracking or cold-start checks. No production UI or Look changes.
