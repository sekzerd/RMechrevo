# AGENTS.md

工作约定，写给接手这个仓库的 agent / 开发者。

## 事实

- 目标机器：MECHREVO Yaoshi15Pro `GM5IX0A`（Intel i7-14650HX + RTX 4060，BIOS N.1.07MRO15）。
- 硬件通道：`\\.\ACPIDriver`（`UWACPIDriver.sys`，L-Mechrevo 安装时就位），
  只有 `0x700..=0x7FF` 这段 EC H2RAM 能读写；XMEM 地址（例如 EC 版本 `0x8410`）读不到。
- EC 读写 IOCTL：读 `0x9C40A488`，写 `0x9C40A48C`，输入/输出都是 u32。
- 写入必须回读校验：IOCTL 成功 ≠ 固件接受。
- 原版实现是唯一权威来源：`E:\Code\CS\L-Mechrevo`。寄存器语义、写入顺序、
  位保留规则都以它为准，不要凭猜测改地址。
- 键盘灯是单区 RGB（`0x766` bit2 = 1，本机实测）：`0x78C` = 开关 + 亮度档
  （bit1 关灯、bit4 更新位、bit5~7 档位），`0x769..=0x76B` = RGB（每通道 `0..=50`），
  `0x7C5` 低 3 位 = 呼吸色码，`0x767` bit5 = 锁存 / bit7 = 硬件彩虹
  （bit0、bit1~2、bit4 属快捷开关/USB 充电，只能读-改-写）。
- 风扇：转速 `0x464/0x465`、`0x46C/0x46B`（大端 16 位）；占空比 `0x75B/0x75C`
  （`0..=200`，除 2 得百分比，只读）。
- 本机 EC 窗口内**没有**风扇曲线或占空比写入口（实测记录见「风扇曲线」一节）。
- 显卡路线在 UEFI 变量 `UniWillVariable`（GUID `{9F33F85C-13CA-4FD1-9C4A-96217722C593}`）
  的 offset 98，本机实测读到 `2`（Intel 编码：`1` 仅核显 / `2` 独显直连 / `4` 混合），
  内屏挂在 NVIDIA 上（`\\.\DISPLAY1` → `NVIDIA GeForce RTX 4060`）。读写该变量需要
  **提权**（`SeSystemEnvironmentPrivilege`），非提权进程 `OpenProcessToken` 后拿不到。
- 风扇/灯效的 EC 写入之外，还有两条不需要管理员的路：NVAPI 读 P0 偏移（写要提权）、
  `SetDeviceGammaRamp` / `MagSetFullscreenColorEffect` / `SetICMProfileW`。

## 规则

- 源码只写英文和 emoji；中文等文案放 `ui/locales/*.json`，key 是英文原文。
- 所有会改硬件的路径集中在 `crates/rm-core`，UI 不直接摸寄存器或 Win32。
- 每个写操作都要：夹紧范围 → 写入 → 回读 → 不匹配就报错（返回 `Failure`，UI 翻译成 toast）。
  位共享的寄存器（`0x767`）只允许改自己那几位，其余位读回来原样写回。
- 固件变量写之前先落一份原始 blob 备份（`%LOCALAPPDATA%\RMechrevo\gpu-nvram-*.bin`），
  只改 offset 98，回读不一致就报错。
- NVAPI 进程内只 `NvAPI_Initialize` 一次，**永不 `NvAPI_Unload`**：同进程里厂商 wrapper
  共享同一份状态，unload 之后它会 0xC0000005（原版实测记录，已复现）。
- 测试不许改硬件状态：`cargo test -p rm-core` 只允许读，加一次「写回原值」的空写。
- `nsh test ui` 同样只读：可以导航到任何页，但不要按会写硬件/注册表的控件。
- 会写硬件的验证写成 `examples/` 而不是 test，并且必须在结尾把原始值写回
  （`keyboard_roundtrip.rs`、`graphics_roundtrip.rs`）。
- 本机 PATH 上的 `cargo` 是包装器，直接构建 crate 时用
  `D:\SDK\rust\rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\cargo.exe`。

## 验证

```bash
nsh check ui
nsh test ui
D:/SDK/rust/rustup/toolchains/stable-x86_64-pc-windows-msvc/bin/cargo.exe test -p rm-core
```

`nsh test ui` 要真读本机 EC（断言里有两路转速），**不进 CI**；CI 只跑两个工作区的
fmt / clippy / cargo test（硬件测试没有 EC 时会自己跳过）。

## 界面约定

- 左侧栏 6 个页面图标 + 底部固定的「设置」（原来的 EC 状态点已经去掉，EC 状态在设置页
  「本机」卡片里）。
- 右上角是 HUD 图标（`EC4A`，速度表），点开/点关 `overlay()` 里的悬浮面板
  （模式 / CPU / GPU / 风扇 / 电量）；`state::hud_open` / `hud_toggle`。
- 总览页卡片：每行三列等宽（外层 `view().flex_1().min_w(px(0.0))`，卡片用
  `ui::card_fill(id, …)` 撑满行高），所以同排卡片高度自动对齐、宽度随窗口伸缩；
  性能模式卡片的四个档位是 2×2 等分网格（每个格子 `flex_1`），任何窗口宽度都不换行、
  不裁切。布局回归断言在 `ui/App.test.tsx` 两条 dashboard 测试里（`id:card-*` 和
  四个档位格子的 x/y/w/h）。
- 功耗墙的数字分工：总览「功耗墙」卡显示**当前档位**的 PL1/PL2/PL4（内置档读 EC 各档表
  `perf::tier_limits`，自定义档读设置，拖动滑块时跟随），标题右侧是档位名；性能页标题下
  的小字常驻显示**自定义档**的三档值，性能模式卡右侧小字是当前档位固件里的三档值
  （读不到就不写）。
- 性能档位顺序统一 **Silent → Balanced → Turbo → Custom**，总览页和性能页两处都要改。
- 滑块一律用 `ui::slider_row(id, …)`：拖动过程中只写 `state::drag_slider` 的预览（行内数值和滑块
  跟着指针走），真正下发只在鼠标抬起 / 按键步进结束时（`on_change_end` → `on_commit`），
  所以一次拖动只改一次设置、只存一次盘；行内的数值读 `state::slider_value(id, 应用值)`。
- 设置里的主题、界面语言用 `nsh_base::select` 的 `combo()`（`ui/src/ui.rs`）：值是 slug
  （`system` / `light` / `dark`，语言 `system` / `en` / `zh-CN`），语言 `system` 存 `None`
  跟随系统。下拉样式靠 `render_item` + `popup_style` 自己画，别指望主题 token。
- 滑块统一用 `ui::slider_row()`（`nsh_base::slider`）：自定义 PL1/PL2/PL4、充电上限、
  NVIDIA 核心/显存偏移都是它，标签在左、读数在右，宽度自适应。
- 动效：卡片 hover 时边框/底色渐变过渡（`.motion(220.0)` + `wash`），主按钮和标题左侧
  竖条用 `bg_linear_*` + `gradient_*`；竖条的亮斑由 `state::phase()` 驱动（250 ms 一帧，
  设置里关掉动画就停）。别把相位循环调到几十毫秒一帧——`nsh test` 会等不到空闲而变慢。
- 界面缩放：`settings.zoom` = `system`（默认，1.0，nsh 已跟随 Windows DPI）或 `50`/`75`/`100`/`150`/`175`/`200`。
  `app.rs` 外层 root `.relative().overflow_hidden()` 用 `.on_layout` 记视口进 `state::set_viewport`，
  内层 stage 绝对定位、尺寸 = 视口/zoom、`.origin_top_left().scale(zoom)`，所有子项都在 stage 里。
- 下拉框是自己画的（`ui::combo` + `ui::dropdown_layer`），不能用 `nsh_base::select`——它的 popup 是
  锚定 overlay，按未变换坐标定位，缩放时必然错位。打开时量 trigger 的 `element_ref().measure()`，
  把 stage 坐标存进全局，stage 根节点上的 layer 画全屏点击关闭层 + 列表（高度 `行数*33+8`，不够放
  下面就近放上面）。选项/取值/落库都在 `state::ComboKind` + `combo_options/combo_value/combo_pick`。
- 关闭行为：`settings.close_action` = `ask`（默认，第一次点 × 弹 `close-dialog` 问一次，
  回答写回设置）/ `minimize`（隐藏窗口 + 托盘图标）/ `quit`。窗口用
  `WindowAttributes::close_on_press = Some(false)` + `.on_close_press(...)` 拦截。
  隐藏/恢复窗口必须用渲染时抓到的 `current_window()`（存在 `state` 的 thread_local 里）——
  `main_window()` 是隐藏的宿主 ref，`show()`/`focus()` 对它直接 return，什么都不做。
- 托盘：`state::show_tray()` 在启动时 `set_tray(Some(tray().menu([显示, 退出]).on_click(恢复窗口)))`；
  `ui/nsh.json` 的 `capabilities.application` 必须为 true（托盘、退出、开机自启都要它）。
- 开机自启：`launch_at_login()` 只读、`set_launch_at_login(bool)` 只在用户切换时写；`nsh run`
  里平台返回 `Unavailable`，会 toast「只在安装后的应用里有效」并把设置回滚。
- 设置页底部有版本号（`app_info().version`，打包前由 workflow 从 tag 写进 `ui/nsh.json`）
  和「检查更新」按钮：`fetch` 查 `api.github.com/repos/sekzerd/RMechrevo/releases/latest`，
  需要 `ui/nsh.json` 的 `capabilities.network.hosts` 与 `openUrl.schemes`；有新版就
  `open_url` 打开发布页，不自动下载安装。

## 发布

`.github/workflows/release.yml`：推 `v*.*.*` 标签触发。`check` 跑 fmt/clippy/test；
`release` 装 nsh、把 tag 版本写进 `ui/nsh.json` 与 `ui/Cargo.toml`、
`nsh package ui --target windows`，把 `.nsh/out/RMechrevo/RMechrevo.exe` 复制成
`RMechrevo-<version>.exe` 上传 GitHub Release。发布前本地先跑一遍两个工作区的
`cargo fmt --check` / `clippy`，并把 `ui/nsh.json`、`ui/Cargo.toml`、`crates/*/Cargo.toml`
和两个 `Cargo.lock` 的版本一起升好再打标签。

`crates/rm-core/examples/` 下：

- `probe_sample.rs` 打印一次真实采样，`probe_display.rs` 打印显示枚举，
  `probe_keyboard.rs` 打印键盘灯寄存器与解码结果，`probe_graphics.rs` 打印显卡路线、
  偏移范围、gamma 状态与 ICC 配置（都只读）；`probe_mode.rs` 打印档位寄存器
  （`0x7AB/0x767/0x751/0x787/0x45B/0x706/0x7A5/0x741/0x463`）、三套档位功耗默认值与解码
  （只读）。
- `mode_roundtrip.rs`：切平衡 → 切狂暴 → 把原始字节写回（会动硬件，跑完自己还原）。
- `firmware_tier_probe.rs`：按固件自己的 clamp 值（`0x30/0x20/0xA0`）逐个加载测吞吐与风扇，
  用来证明"写这些字节不切档"（会写 clamp，跑完还原）。
- `tier_watch.rs`：只读监听整个 EC 窗口的寄存器变化 —— 按机身性能键时用它抓固件自己的切档
  编码（参数 = 监听秒数）。
- `tier_register_diff.rs`：逐档切一遍再 diff 整个窗口，看固件对我们写的字节有没有反应。
- `keyboard_roundtrip.rs`：常亮 / 呼吸 / 彩虹 / 关灯 / 轮播，然后把原始寄存器写回。
- `graphics_roundtrip.rs`：显卡路线写回原值、频率偏移 +50/+100 再归零、色彩预设再还原
  （要提权：`elevate.py cmd.exe "/c <bat>"`）。

## 键盘灯效（已实现）

`crates/rm-core/src/keyboard.rs` + `ui/src/pages/lighting.rs`，对应原版
`EcKeyboardLight.cs` 与 `NucKeyboardLighting.cs` 的单区部分：

- 能力位：`0x766` bit2；不支持时 UI 显示「键盘灯不可用」，写操作直接失败，不盲写。
- 开关与档位：`0x78C` 必须在写档位的同时置 bit4，否则固件收下但灯不变；
  开灯还要清 bit1（电源禁用）和 bit0（单色白模式），否则「关过一次就点不亮」。
- 效果：常亮 = 清 bit7 → 清 `0x7C5` 低 3 位 → 写 RGB → 锁存 bit5；
  呼吸 = 写 `0x7C5` 最近色码 → 锁存 bit5 并清 bit7；
  彩虹 = 清呼吸 → 写种子色 `50/40/40` → 锁存 bit5 | bit7。
- 软件轮播：每帧写 RGB + 锁存，八档间隔 `1421/1267/1112/958/804/649/495/341 ms`；
  灯被关掉（连读两次 level=0）或能力位掉了就自己退出，代次号保证旧线程不会清掉新轮播的状态。
- 回读校验：开关与档位、RGB、呼吸色码都读回比对；锁存是脉冲，固件自己清零，不做校验。
- 还没做：单键 RGB（HID）。本机没有 ITE 灯控设备（`HID\VID_048D*` 一个都没有），
  原版的 `KeyboardRgb.cs` 在这台机器上用不上；灯带 / Logo 灯同样没有对应硬件。

## 显卡模式、频率偏移与屏幕色彩（已实现）

- 显卡路线：`crates/rm-core/src/gpu_mux.rs`。读：UEFI 变量 offset 98 + 内屏适配器判断
  （`EnumDisplayDevicesW` 看 `\\.\DISPLAY1` 的 DeviceString 有没有 NVIDIA）；写：提权后
  备份 → 改 offset 98 → 回读（重试 6 次）。非提权时 `readable=false`，UI 提示「需要管理员」。
  只写 UEFI，不重启就不生效，所以 `graphics_roundtrip` 写完立刻写回原值。
- 频率偏移：`crates/rm-core/src/nvapi_oc.rs`，走 `nvapi_QueryInterface`
  （`GetPstates20 0x6FF81213` / `SetPstates20 0x0F4DAE6B`，`EnumPhysicalGPUs 0xE5AC921F`），
  版本字 `size | 1<<16` = `0x00011C94`；只改 P0 的 `freq_delta.value`，其余字段原样带回；
  写后 80/250ms 重试回读。本机实测范围：核心 `-1000..1000`、显存 `-1000..3000` MHz，当前 0/0。
- 屏幕色彩：`crates/rm-core/src/colour.rs`。六个软件预设（鲜艳/网页/视频/低蓝光/影院/照片）
  写 gamma 曲线（读回逐点比对，容差 64）+ Magnification 5×5 色彩矩阵；「关闭」写回线性 ramp。
  ICC 只动关联（`SetICMProfileW` 后 `GetICMProfileW` 校验），本机 spool 里三个：
  `BOE0C8E_B025AA6E8639.icm`（当前内屏用的）、`RSWOP.icm`、`sRGB Color Space Profile.icm`。
  厂商的硬件校色开关走 GCU，这里没接，页面文案里写明了。
- 实测注意：这台机器接手的 gamma 本来就是非线性的（厂商/驱动设置过），
  `graphics_roundtrip` 会先存原 ramp 再还原；`reset()` 是「写线性」而不是「恢复厂商 ramp」。

## 风扇曲线：本机 EC 没有写入口（实测，不要照旧说法再试）

早先这里写「EC 五点表 `0x743..0x747`」，实测不成立：

- `0x743` 是动态加速控制字节（原版 `EcGpuPower.AddrDbCtrl` = 1859），本机读到 `0x05`；
  `EcFanFivePoint` 的基址默认值同样是 1859，但本机没有声明 `fanCurve.fivePoint`，
  `0x743..0x747` 读到 `05 00 00 19 00`，不是占空比序列。
- 16 点表（`0xF00` 温度轴 / `0xF20` 主扇占空比 / `0xF50` 副扇 13 槽 / `0xF5D..0xF5F` 阈值）
  在窗口外，读回全 0；`0xB20`（手动接管位）、`0xC83C/0xC83D`（目标）、`0xC834/0xC835`
  读回 `0xFF`，不可达。
- `0x730..0x737` 可写，但那是模式预设（原版 `PlDefaults.GamingAddresses` = 1840..1843，
  值 `75/75/100/1` 与 `45/45/100/1`）：改写后 `0x75B` 占空比与 PL1/PL2 都不变。
- `0x76D/0x76E` 写 `0x80`、`0x75B/0x75C` 写 `0xB4` 之后，占空比与转速都不跟随 ⇒ 不是控制口。
- 能真正改变风扇的只有档位字节组合（`0x751` clamp / `0x7AB` / `0x767` / `0x45B`，已实现）
  与 `0x751` bit6 强冷。
- 原版在本机型（`GCUBridge` 服务在位）走 `gcu:FanCurve` 通道，本来就不经 EC。

结论：风扇曲线要么接厂商 GCU 服务（TCP 13688），要么等一条能写 `0xB20`/`0xC83C` 的通道
（PawnIO 端口 I/O）再实现手动接管。⛔ 不要在本机往 `0xF00` 或 `0x743..` 盲写占空比。

## 性能档位（EC 直写 / 固件持有）

`crates/rm-core/src/perf.rs`，对照原版 `GcuEcExperimental.TryApplyMode`
（`MechrevoService.SwitchMode` 在 GCU 不在位时走它）。一档 = 几个字节：

| 档位   | mode `0x7AB` | trigger `0x767` | clamp `0x751` | ramp `0x787` | turbo `0x45B` |
| ------ | ------------ | --------------- | ------------- | ------------ | ------------- |
| 平衡   | `0x00`       | `0x20`          | `0x20`        | `0x83`       | `0`           |
| 狂暴   | `0x10`       | `0x20`          | `0x30`        | `0x00`       | `0`           |
| 静音   | `0x00`       | `0x28`          | `0xA0`        | `0x83`       | `1`           |
| 自定义 | `0x10`       | `0x20`          | `0x30`        | `0x81`       | `0`           |

- **clamp 的三个值来自固件本身**：按机身性能/风扇键时固件把 `0x751` 依次写成
  `0x30`（性能）/ `0x20`（标准）/ `0xA0`（节能），静音那一档还顺带改 `0x463`
  （`0x05`→`0x14`）和 `0x7CC` bit7（`0x81`→`0x01`）。**`0x7AB`/`0x767`/`0x787`
  固件一次都没碰过** —— `0x7AB` bit4 只是模式灯。
  （原版 C# 写的是 `0x10`/`0x00`/`0xA0`，那不是这块板子的编码，见下条。）
- ⛔ **软件写这些字节不切档**：本机实测（`examples/firmware_tier_probe.rs`）把固件自己
  用的三个 clamp 值、加不加 trigger 脉冲、连 `0x463`/`0x7CC` 一起照抄，满载吞吐都在
  6241–6442 / 风扇 25–41% 的同一区间；功耗槽 `0x783..0x785` 写 45 vs 140 也一样。
  `0x751` 是固件维护给系统看的**镜像**：写它最多改模式灯，真档位在固件内部。
- ✅ **真档位只认机身性能键**：`0x741`（1857）bit0 = AP 存在位。置 1 时固件不再自己消化
  按键、只上报 ACPI 事件 —— 没有程序监听时这个键就是死的（本机曾处于这个状态）。
  `perf::release_mode_key()` 在启动时把它清 0，键就交还固件；这是本机唯一真正切档的路。
  对照原版 `GcuEcExperimental.RestoreApBit`。
- 回读判定以 clamp 整字节为准（`0x30`/`0x20`/`0xA0`），不要只看高半字节：`0x30` 与
  `0x20` 高半字节相同，按半字节解码会把标准档读成性能档。mode bit4 只做兜底。
- `0x7AB` 高三位（键盘/Logo 亮度档）与 bit0（Logo 使能）保留；clamp bit6 是强冷，切档
  只读-改-写保留它。
- 内置档不写功耗槽（`0x783..0x785` 只属自定义档），档位功耗由固件自己决定。
- 原版进入自定义时 `0x706` 写 `0x41` 是在 trigger **之后**；这里目前的写法是在 trigger
  之前先写一次，若自定义档行为异常，先对回这个顺序。
- 要让软件也能改功耗，只剩两条路：PawnIO + `LMechrevo.IntelMSR.bin` 直接写 MSR `0x610`
  （原版 `PawnIO/IntelMsrPowerLimit.cs`；本机没装 PawnIO，所以原版也写不了，日志那句
  "本机：PL1/PL2 不可调" 就是这么来的），或者走 EC 命令口（`0x6C/0x68` 或 ACPI 方法），
  后者还没摸到入口。

## PawnIO / CPU 功耗墙（MSR 0x610）

资产在 `assets/PawnIO/`，编译时用 `include_bytes!`/`include_str!` 嵌进 exe（单文件发布不受影响）：

- `LMechrevo.IntelMSR.bin` — PawnIO.Modules 的 IntelMSR 模块（LGPL-2.1-or-later，可再分发），
  SHA-256 与上游 tag 0.2.11 记录在同目录 `LMechrevo.IntelMSR.bin.NOTICE.txt`。
  只导出 `ioctl_read_msr` / `ioctl_write_msr`，允许的 MSR 白名单有限：`0x610`、`0xCE`、`0x1AD`
  可读，`0x1A0`/`0x771`/`0x774`（HWP/boost 位）**读不出来**。
- `Install-PawnIO.ps1` — 本项目自写脚本：从 `namazso/PawnIO.Setup` 固定版本 2.2.0 下载，
  校验 SHA-256（`1F519A22…3032`）+ Authenticode 签名，再 `-install -silent`。**驱动本体
  GPL-2.0，不随包分发**，这一点和原版一致。脚本纯 ASCII（PS 5.1 会把 BOM-less UTF-8 当 ANSI）。

`crates/rm-core/src/pawnio.rs` 实现原版 `PawnIOWrapper` 的协议：打开
`\\?\GLOBALROOT\Device\PawnIO` → IOCTL `0x9C40…`（Load=2712805508 / Execute=2712805636）→
函数名 32 字节 ASCII + u64 参数。`set_pkg_power_limit` 只改 PL1/PL2，保留时间窗与其它位，
写后回读（±1 W 容差）。

⚠️ **需要管理员**：驱动 INF 的安全描述符是 `D:P(A;;GA;;;SY)(A;;GA;;;BA)`，只有 SYSTEM 和
Administrators 能开；普通权限 `CreateFile` 拿到的是拒绝访问（`PawnIoState::AccessDenied`）。
UI 在「设置 → CPU 功耗墙驱动」里显示状态并提供安装按钮（`ShellExecuteW runas`，UAC）。

档位与功耗值的关系：`perf::tier_watts()` 从固件自己的表取（平衡 `1840/1841`、静音
`1844/1845`、狂暴 `1959/1960`，本机 = 75/75、45/45、140/140 W），`perf::set()` 写完 EC 字节后
把这对值交给 MSR（PawnIO 不可用就跳过，不让档位切换因此报错）；`limits::read()` 有 PawnIO 时
以 MSR 为准，PL4 仍取 EC 槽。

本机实测（elevated 脚本跑 `examples/tier_apply_probe.rs`）：

```
Silent   : mode=0x00 0x08 0xA0 0x83 0x01 0x40 decode=Silent   msr=PL1=45 W PL2=45 W
Balanced : mode=0x00 0x00 0x20 0x83 0x00 0x40 decode=Balanced msr=PL1=75 W PL2=75 W
Turbo    : mode=0x10 0x20 0x30 0x00 0x00 0x40 decode=Turbo    msr=PL1=140 W PL2=140 W
```

⚠️ 已知边界：MSR 确实写进去了（回读一致、风扇随 PL 从 2715 → 3899 rpm），但**整机吞吐在
PL1=45/140/160 W 下几乎不变**，全核一直停在 ~2.0 GHz，`0x1AD` 里 turbo ratio 是 5.2/4.8x、
PL 也没锁 —— 说明还有上一层（EC 或 Intel DTT/DPTF，服务 `dptftcs` 在跑）在压频率，而压它的
那组 MSR（`0x1A0`/`0x771`/`0x774`）这个签名模块读不到。⛔ 不要因此改白名单或换未签名的
驱动；先把"这台上限到底是谁定的"查清。

⚠️ 测吞吐必须用 **elevated + 脱离 agent 作业对象**的进程（`elevate.py` 起 bat 再跑 exe）：
从本 agent 的 terminal 直接起负载只能拿到约 1/8 的 CPU 时间（12% ~ EcoQoS/作业限制），
早先那些"档位不影响性能"的结论里有一半是这个假象造成的。

## 端口优先级（未实现部分）

1. 液冷（BLE 水冷器 `WaterCoolerBle.cs`）—— 外部硬件，本机没接过水冷器
2. 其余原版功能：快捷键与托盘、悬浮窗、开机自启、自动更新、社区曲线、电池保养策略
