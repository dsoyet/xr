# XR M0 — Quest 3 原生渲染

在 CS64 上使用稳定版 Rust，面向 `aarch64-linux-android` 构建。在开启开发者模式、保持原厂系统的 Quest 3 上独立运行，无需 Root 或串流。本阶段为后续 Rust XR 应用建立最小可用基础。保持 Look 不变。

使用 android-activity 的 NativeActivity、Android NDK、随 APK 打包的 Android OpenXR 加载器、openxrs、通过 wgpu-hal 与 Vulkan 互操作的 wgpu，以及 WGSL。ash 仅用于必要的 Vulkan 接口。优先选用相互兼容的稳定版本并锁定依赖。不引入引擎、应用框架或界面库。

在黑色背景上绘制一个彩色三角形。初始位置在用户正前方，固定于三维空间中。追踪头部运动，使用双眼各自的预测姿态和非对称视场角渲染。与 OpenXR 同步图像所有权和帧提交。不添加菜单、文字、手柄交互或其他场景内容。

提供 `task build`、`task install`、`task run` 和 `task logs`，分别用于发布版 APK 打包、ADB 部署、启动和诊断。构建产物不纳入 Git。在 README.md 中说明前置条件和命令。

在 ACCEPTANCE.md 中记录发布版构建、安装、会话创建、通过 wgpu 进行 Vulkan 硬件渲染、双眼显示和头部追踪、至少连续渲染 10 秒且无崩溃或严重 Vulkan/OpenXR 错误，以及一次退出并重新启动。优先使用日志和头显截图。如果自动化证据无法确认双眼显示效果，保留应用运行状态，供佩戴者确认一次。不开展性能、耐久性或移植工作。

## 长期 GUI 验收原则

后续所有常规 GUI 开发、渲染回归及输入交互统一在 Quest 3 真机上结合 ADB、Meta VR CLI 和 Meta XR Operator 进行无人值守自动验收。无需用户佩戴头显或手动操作手柄。

- ADB 负责设备检查、APK 安装、应用启停、logcat 采集和本地端口转发。
- Meta VR CLI 负责应用状态查询、截图、按要求采集性能数据及收集验收证据。截图优先使用 `metavr capture screenshot --method metacam -o <output.png>`。
- Meta XR Operator 负责 OpenXR 会话状态查询、手柄姿态查询和模拟、扳机（Trigger）、握把（Grip）、按键（Button）、摇杆（Thumbstick）输入模拟及空间交互。

不将需要头显内确认的捕获方式作为前置条件。确实遇到授权阻塞时，记录限制并将受影响的检查保留为未通过。不得绕过授权。模拟手柄输入不能验证真实头部运动。Quest 跟随物理头显，无法任意覆盖头显姿态。模拟器及确定性头部运动测试留待后续。

## M0.1 — 集成 Operator

普通构建不得包含 Operator 代码、层资源、相关权限及运行时依赖。提供隔离的 `xr-operator` 测试构建，使用已安装的独立版 ARM64 库及隐式 API 层 JSON 清单，声明必要的 Android 网络权限和可选实验特性。不得提交 Meta 二进制文件。仅测试构建处理 OpenXR 扳机输入以改变三角形颜色。保持渲染架构和普通场景不变。

在 CS64 上提供 `task build:xr-test`、`task install:xr-test` 和 `task test:xr`，目标设备为序列号 `2G0YC5ZHB902K7` 的 Quest 3。复用已安装的工具。保留现有 ADB 任务、密钥、休眠设置、Root 状态和全局 SDK 配置。不执行设备测试环境配置命令，不将重启作为常规操作。即使测试失败也要恢复临时实验设置，仅移除测试创建的转发。

自动完成设备检查、测试构建、安装和启动。M0.1 验收须同时满足以下条件：CLI 发现运行中的 Operator，成功模拟右手扳机按下，日志及前后两张 MetaCam 截图确认三角形由彩色变为绿色。记录证据并释放模拟输入。不重复 M0 的渲染、性能、双眼、物理追踪及冷启动检查。不添加正式界面，不修改 Look。

## M1 — 可复用的 Rust XR 运行库

为后续 Look 移植及其他 XR 应用提供最小公共基础。运行库封装 Android 生命周期、OpenXR 会话、Vulkan 初始化、wgpu 设备与队列、交换链管理、双眼追踪及帧循环。公共接口向应用提供 GPU 渲染目标、预测显示时间、双眼姿态和视场角以及必要的输入能力。运行库负责交换链图像的获取、等待和释放，保证 GPU 提交同步和资源销毁顺序正确。图像归 OpenXR 所有。

将三角形绘制和扳机切换颜色逻辑保留在独立的 M0 示例中。保留 M0.1 的可选集成、普通包隔离、现有 Taskfile 命令及自动化入口。沿用 Rust、wgpu 31、OpenXR 和 Vulkan，不升级依赖，不引入新应用框架，不做超出本阶段需要的通用化设计。不修改 Look 或 Gallery。

仅验收运行库与示例编译、普通 APK 构建安装和启动、示例通过公共接口绘制三角形、普通 APK 不含 Operator，以及 `task test:xr` 通过并确认模拟输入仍能改变颜色。所有真机界面验收遵循上述无人值守原则。不重复 M0 专项验收，不增加性能、长期稳定性测试或其他实验。

本规范使用中文，其他文档、代码、注释、日志及提交信息使用英文。更新 README.md 和必要的验收记录，验收通过后提交并推送至 GitHub 的 main 分支。

## Look M4 / M6 扩展
在 M1 API 上按应用选择启用 Touch 输入。一次同步后按预测显示时间返回 LOCAL Aim Pose、Trigger、Grip、按钮及摇杆。无效追踪和失焦不沿用旧值。保留 M0 及 RIGHT_TRIGGER 接口、原有设备和帧循环所有权。为 M6 可选启用设备支持的 Android 外部硬件缓冲区、外部同步与 YCbCr 采样能力，仅使用原有 Vulkan 设备及队列，能力缺失须明确报告。wgpu 31.0.1。通过 Release、Clippy、原有示例及 Look 真机操作验证输入和双眼渲染。外部图像路径另以真实解码缓冲区和同步证据验收，未验证不作通过声明。

## M11、M12 空间合成接口
保留 wgpu 31.0.1、单 Vulkan Device/Queue、原有 Application、Projection、Session 与帧循环。Application 可选声明 QUAD_EXTENT 和 PASSTHROUGH。Gpu 公布运行时验证过的 Quad 像素尺寸及 sRGB 格式，Frame::quad 接受 LOCAL 姿态、米制尺寸、脏标记与限时绘制回调。运行库负责尺寸和格式协商、获取等待、提交释放、GPU 同步与静态图像复用。按需组合 Projection、Quad，原有双眼应用无需迁移。
Frame::set_passthrough 请求背景，默认关闭。查询 XR_FB_passthrough 扩展及系统能力，支持创建、启停、恢复和销毁，失败回退 VR。以透视、透明背景 Projection、Quad 的顺序合成，输入增加右摇杆按压。禁止原始相机访问。用原有示例、Release、Clippy、Look 真机日志及 MetaCam、Operator 核对实际图层和格式、静态复用、交互、MR 开关、VR180 切换恢复和资源释放。截图不证明光学质量或受隐私限制的环境画面。

## Look M15–M18 运行库接口
在 4b4e2b9 上保留 wgpu 31.0.1、原有示例和 API，所有应用图层共享一套 Vulkan Device、Queue、Session 与预测显示时间。M15 对 ANDROID_VIDEO 查询 OpenXR 扩展、实际交换链格式及可用色彩空间，记录当前输出契约。仅明确支持 HDR 传递函数的目标可称为原生 HDR，广色域/位深不足以证明。SDR 目标由媒体端在 GPU 映射。
M16 Application::HAND_TRACKING 默认关闭。可选启用 XR_EXT_hand_tracking 及 XR_FB_hand_tracking_aim，验证系统能力，在 LOCAL 采集双手关节、有效性、Aim 和捏合。Frame::hands 左右顺序返回可选状态，丢失或失焦清除。保留原 Touch 输入，由应用统一仲裁、去抖和映射。
M17/M18 Application::MAX_PANELS 默认一块。Gpu::panel_limit 和 cylinder 按设备尺寸、层数和扩展协商。Frame::panel 接收稳定槽号、Quad、水平弧度、脏标记及绘制回调。平面为零，曲面优先 XR_KHR_composition_layer_cylinder。无扩展时支持应用用 Projection 绘制保留 Canvas 曲面网格。支持 MR 背景、视频 Projection 与多窗组合，保持原生编码器独占及 GPU 提交同步，不新增设备或纹理复制。静态内容复用，Frame::release_panel 释放未用槽。沉浸式仅提交双眼视频。
验收原示例 Release 和 Clippy，通过 Look 串行核对 Quest 3 实际色彩能力、手部创建与采样、输入恢复、双窗层数与命中、曲面与 MR 切换、静态复用、VR180 往返及销毁，保存日志与图像。分别报告 Operator 能力、合成序列与真实手部追踪。无 Root、授权或全局 SDK 变更，清理测试资源。

## Quest 3 跨项目真机测试锁

CS64 上由 XR 提供唯一的 PowerShell 公共工具，使用 Windows Named Mutex `Global\Quest3-XR-Test`。XR、Look、Physics 和后续项目共用同一固定版本的协议，与工作目录、进程、设备序列号及 USB / Wi-Fi ADB 传输无关。沿用 Taskfile 命令，不增加常驻进程、调度服务或运行时依赖。

- 源码分析、编译、打包、单元测试及纯只读查询可并行。公共入口在第一次影响设备前获取锁，覆盖同一轮的 APK 安装、启动、停止和卸载，测试文件部署，ADB 转发及临时设置，Operator 连接与模拟输入，MetaCam 截图或录屏，性能采集和全部清理。独立部署或启动命令也要互斥。组合命令只在最外层获取一次，内部步骤同步完成，禁止子进程重新等待父进程持有的锁。
- 可配置等待上限，记录项目、等待耗时、获取、超时及释放。超时不操作设备。失败或取消仍在锁内释放输入、移除本轮转发和临时资源、恢复本轮修改，最后释放锁并传播失败。进程异常终止后由 Windows 回收所有权。发现弃锁或未完成的测试时，先只读核对设备身份、运行状态及测试资源，归属或安全性不明时停止，不覆盖其他项目状态。保持 MetaCam 静音、Root、休眠、授权和系统保护设置不变。
- 在 CS64 先离线用独立进程验证排他、等待交接、超时、失败、嵌套和异常退出恢复。再并发发起 Look 与 Physics 各一次最小真机测试，核对同名锁、安装至清理的时间区间无交叉、输入与截图归属、锁可再次获取且无新增残留。遵守各项目的采集限制，不重复功能或性能验收。

## Look M23–M26 设备协调
扩展 quest-test.ps1 可选 -Device ADB_ID，显式查询 ro.serialno，USB 与 Wi-Fi 同机共锁，普通设备 Global\Android-<serial>-Test，Quest 3 继续 Global\Quest3-XR-Test，兼容原调用和 Physics。不同设备独立并行，同机安装到清理全程互斥，异常释放并保留中断检查。验证别名互斥、异机并行与旧锁回归。仅允许唤醒和解除无密码锁，不更改保护配置。M24–M26 沿用 wgpu 31.0.1 共享设备双眼目标，允许视频提交后追加 GPU 字幕合成，遵守层数与交换链生命周期；验收 Quest 普通/VR180 字幕及定位。无 Physics 业务变更。

### M23–M26 补充 · HyperOS 无人值守安装

仅适用于 CS64 已授权的 Android 15 / HyperOS 2.0 平板 0708488005901540、手机 47301e5。保留既有命令、按物理设备独立互斥和 Quest 3 原 ADB 安装方式。XR 提供公共 Android 安装工具，Look 正式与测试安装共用。在持锁区间内以显式 ADB ID 复核物理序列号、型号、Android 版本及 su -c id 为 uid=0。每轮独立 /data/local/tmp 路径，普通 adb push，固定 su -c 'pm install -r …'（测试包允许 -t），检查退出状态和 Success。正常、失败、超时、取消都用非特权 shell rm -f 清理本轮文件并检查结果，异常明确报错，不回退交互安装。仅预检和安装使用 su，应用本身不要求 Root。不更改优化、安全中心、SELinux、签名验证或系统保护。
两机并行复用本轮测试 APK，分别持锁完成首次安装、启动、写入独立测试包专属数据标记、覆盖安装、校验标记及重启、清理本轮测试包和临时文件，验证锁释放。保留用户包与数据。记录脱敏时间、结果和无人值守情况，不重复媒体测试。

### M23–M26 补充 · 无人值守公共存储（优先于前段授权限制）

XR 公共工具在独立设备锁内统一完成连接与身份核对、亮屏、仅解除无密码锁、Root 安装、按需授权、启动、调用 GUI 验收与清理。先核对 APK 包名和 Manifest 声明。安装后查询 MANAGE_EXTERNAL_STORAGE 的 UID AppOp，仅未授权时普通 shell appops set --uid <包名> MANAGE_EXTERNAL_STORAGE allow，失败或无效才使用 su -c 的 cmd appops 设置同一项，并复查。Root 只用于身份预检、安装及这项必要授权回退。正式包覆盖升级保留授权及系统授权入口；独立测试包只操作本轮新装的实例，结束随卸载清理。Look 只读访问公共目录，不授予其他权限，不更改全局配置、Windows 或 Quest 机制。
验收两台设备并行无人工输入，检查首次和覆盖安装、数据保留、AppOps、应用实际访问 Favorites 或 Copy 已有视频、短播退出、正式授权保留、临时文件与测试包清理以及锁再次获取。不复制或生成媒体，不重跑既有功能、性能和零拷贝专项。

## Look M27–M29 · 公共运行时边界

保持单会话、单 Device/Queue 和既有应用接口兼容。允许为测试在成功提交 OpenXR 帧后提供最小观察点，区分真实双眼视频提交、应用 CPU 间隔、GPU 提交和预测显示时间，提交不代表实际显示。配合 Look 测量命中到首次真实视频提交，4K/8K P95 ≤1/2 秒，加载不阻塞追踪和输入。双轴球片和射线由 Look 实现，复用双眼 Projection，以五视角和几何数据核查。正式包排除 Operator 和测试探针。

沿用原物理设备锁及自动授权工具。K80 Ultra（25060RK16C、dali、MT6991）使用独立物理锁，按用户授权将该机加入 Android 15 安装工具的明确设备清单，设备端仍核对型号、代号和 SoC。保留原 Root 安装和自动授权默认行为。仅新装的独立测试包可显式跳过预授权，以便通过系统页面验证普通用户授权，应用无需 Root。保留 Quest 机制，严禁操作其他设备及更改安全配置。所有设备事务显式指定目标，清理后释放锁；仅保留脱敏证据。
