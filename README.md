# RMechrevo

机械革命笔记本控制台的 Rust 版

## 截图

| 深色 | 浅色 |
| ---- | ---- |
| ![总览（深色）](images/dark_1.png) | ![总览（浅色）](images/light_1.png) |
| ![灯效（深色）](images/dark_4.png) | ![性能（浅色）](images/light_2.png) |

## 目录

```
RMechrevo/
├─ Cargo.toml              workspace（crates/*，排除 ui）
├─ .cargo/config.toml      release 体积配置（nsh 打包时在仓库根跑 cargo）
├─ images/                 README 截图（深色 / 浅色）
├─ crates/
│  ├─ rm-types/            数据模型：Telemetry / PerfMode / PowerLimits / BatteryState / DisplayState
│  └─ rm-core/             Windows 后端：
│     ├─ ec.rs               \\.\ACPIDriver 的 EC 读写（IOCTL_EC_READ / IOCTL_EC_WRITE）
│     ├─ perf.rs             性能档位（mode / trigger / clamp / turbo 四个寄存器）
│     ├─ limits.rs           PL1 / PL2 / PL4
│     ├─ battery.rs          充电上限（门控 0x7C3 + 上限 0x7B9 + 复充下限 0x7D0）
│     ├─ fans.rs             双风扇转速（0x464/0x465、0x46C/0x46B）+ 占空比（0x75B/0x75C，只读）
│     ├─ keyboard.rs         键盘背光（单区：0x78C 开关/亮度、0x769~76B RGB、0x7C5 呼吸、0x767 锁存）+ 软件轮播
│     ├─ gpu_mux.rs          显卡路线（UEFI 变量 offset 98，Intel/AMD 编码）+ 内屏适配器判断
│     ├─ nvapi_oc.rs         NVIDIA 频率偏移（NVAPI P-States 20，P0 core/memory）
│     ├─ colour.rs           屏幕色彩（gamma 曲线 + 5×5 色彩矩阵 + ICC 关联）
│     ├─ display.rs          刷新率（EnumDisplaySettings/ChangeDisplaySettings）+ 亮度（视频电源设置，DDC 兜底）
│     ├─ machine.rs          机型身份、是否提权、CPU 厂商、内屏适配器
│     ├─ nvml.rs             GPU 遥测（nvml.dll）
│     └─ telemetry.rs        CPU 负载/频率/温度（PDH 热区）、内存、汇总采样
└─ ui/                     nsh 应用（纯 Rust root）
   ├─ nsh.json               name/id/version，rust "."，root "App"
   ├─ locales/               en.json、zh-CN.json（key 是英文原文）
   ├─ icon.svg               应用图标（SVG，nsh package 嵌入 exe）
   ├─ App.test.tsx           nsh test：只读硬件，不改任何寄存器
   └─ src/                   app/shell/pages/state/theme/ui/i18n/settings
```

## 硬件路径

原版通过 `UWACPIDriver` 的 `\\.\ACPIDriver` 访问 EC（同方 H2RAM 窗口 `0x700..=0x7FF`）。
本项目直接复用这台机器上已安装的该驱动，不引入新的内核组件：

- 读：`[u32 address]` → `[u32 value]`，`IOCTL_EC_READ = 0x9C40A488`
- 写：`[u32 address, u32 value]` → `[u32 value]`，`IOCTL_EC_WRITE = 0x9C40A48C`

同一台机器上 `cargo test -p rm-core` 会真读 EC：功耗墙、双风扇、充电上限、热区温度、
NVIDIA 遥测、显示模式；只有一次「写回原值」的空写测试，不改状态。

性能档位不是单一枚举，是几个寄存器组合（详见 `crates/rm-core/src/perf.rs` 的表）：

| 档位   | mode 0x7AB | trigger 0x767 | clamp 0x751 | ramp 0x787 | turbo 0x45B |
| ------ | ---------- | ------------- | ----------- | ---------- | ----------- |
| 平衡   | 0x00       | 0x20          | 0x20        | 0x83       | 0           |
| 狂暴   | 0x10       | 0x20          | 0x30        | 0x00       | 0           |
| 静音   | 0x00       | 0x28          | 0xA0        | 0x83       | 1           |
| 自定义 | 0x10       | 0x20          | 0x30        | 0x81       | 0           |

`0x751` 的三个值就是固件自己切档时写的值（`0x30` 性能 / `0x20` 标准 / `0xA0` 节能），
`0x7AB` bit4 是模式灯。实测（elevated 下同一 24 线程负载）：`0x20` 时 CPU 风扇 49 %、`0x30`
时 75 % —— 固件风扇表跟着 clamp 走；但功耗墙不受它影响，CPU 功耗墙只认 MSR `0x610`。

CPU 功耗墙走 PawnIO：`assets/PawnIO/` 里有 PawnIO 的安装脚本（下载 + SHA-256 + 签名校验，
驱动本身不随包分发）和 `LMechrevo.IntelMSR.bin` 模块（LGPL-2.1-or-later，随包分发，
NOTICE 里记了 SHA-256）。两者编译时嵌进 exe；设置页的「CPU 功耗墙驱动」负责显示状态、
安装驱动。⚠️ 驱动设备只允许 Administrators 打开，所以读写 MSR 需要本程序以管理员身份运行。

写入后逐字节回读校验；`0x7AB` 高三位（键盘亮度）、使能位、trigger 快捷键位、clamp 强冷位
都按读-改-写保留。

## 已实现 / 未实现

已实现（v1）：

- 总览：档位切换、CPU 负载/频率/温度、GPU 负载/温度/功耗/频率、双风扇、内存、
  电池与充电上限、功耗墙、屏幕信息
- 性能页：四档切换、自定义 PL1/PL2/PL4（步进 + 应用 + 回读校验）、强冷开关
- 电池页：充电上限（40–100%，100 = 不限制），写后门控自动还原
- 屏幕页：按面板支持的刷新率切换、亮度（面板支持时）、六个软件色彩预设 + 关闭、
  ICC 配置关联（读回校验）
- 灯效页：键盘背光开关、四档亮度、常亮颜色、呼吸 / 彩虹、软件轮播（八档速度）
- 显卡页：仅核显 / 混合 / 独显直连（UEFI 变量，重启生效，写前备份、写后回读）、
  NVIDIA 核心/显存频率偏移（驱动范围校验 + 回读）
- 设置：主题（跟随系统 / 浅色 / 深色，下拉框）、强调色、界面语言（跟随系统 / English / 简体中文，
  下拉框，默认跟随系统）、动画、采样间隔、关闭按钮行为（首次询问 / 最小化到托盘 / 完全退出，
  第一次点 × 会弹窗问一次）、开机自启（写进 `HKCU\…\Run`，装与不装都能用；自启时带
  `--tray`，只在托盘出现）、版本号与「检查更新」（查 GitHub 最新 release，有新版打开下载页）
- 界面缩放：设置里可选跟随系统 / 50 / 75 / 100 / 150 / 175 / 200 %，默认跟随系统；
  窗口默认 1420×1000 物理像素（`default_size` 是逻辑点，本机 150% 缩放下写 946.7×666.7）
- 滑块：自定义 PL1/PL2/PL4、充电上限、NVIDIA 核心/显存偏移、屏幕亮度都用滑块
  （拖动跟手，松手才下发）
- 总览与性能页的四个档位带自绘 SVG 图标；下拉框、HUD 等浮层有淡入淡出
- 屏幕亮度走系统视频电源设置，与 Windows 亮度滑块同一个值，总览页实时同步
- 动效：卡片 hover 渐变过渡、主按钮渐变、标题竖条渐变亮斑流动（关掉动画即停）
- 托盘：窗口隐藏后托盘图标单击恢复、右键菜单「显示 / 退出」
- 壳层：左侧栏底部固定「设置」（替代原来的 EC 状态点），右上角是 HUD 图标，点开是
  模式 / CPU / GPU / 风扇 / 电量 的悬浮面板
- 性能档位 Silent → Balanced → Turbo → Custom（总览页与性能页）
- i18n支持 `locales/`

未实现（原版有）：

- 单键 RGB（HID，本机没有 `VID_048D` 灯控设备）、灯带 / Logo 灯
- 风扇曲线编辑器：本机 EC 窗口里没有曲线表，也没有占空比写入口
  （`0xB20`/`0xC83C` 读回 `0xFF`），原因与实测数据见 `AGENTS.md`；原版在本机型走厂商 GCU 服务
- 液冷（外接水冷机）、厂商硬件校色开关（走 GCU）、电池保养策略
- 悬浮窗、社区曲线

## 构建与运行

需要 nsh (https://nsh.dev)

```bash
nsh check ui                 # Rust + TSX 类型检查
nsh test ui                  # 无头测试（只读硬件）
nsh run ui                   # 真实窗口
nsh package ui --target windows
```

直接cargo构建：

```bash
cargo run --manifest-path ui/Cargo.toml
```

注意：本机 PATH 上的 `cargo` 是包装器，构建后端 crate 时请用 rustup 工具链的 cargo。

## 发布

`.github/workflows/release.yml` 在推送 `v*.*.*` 标签（例如 `v0.1.0`）时触发：

1. `check`：两个工作区的 `cargo fmt --check`、`cargo test`、`cargo clippy`；
2. `release`：装 nsh、把标签版本写进 `ui/nsh.json` 与 `ui/Cargo.toml`、
   `nsh package ui --target windows`，把 `.nsh/out/RMechrevo/RMechrevo.exe` 复制成
   `RMechrevo-<tag>.exe`（例如 `RMechrevo-v0.2.0.exe`），发布到 GitHub Release（带 sha256 说明）。

`nsh test ui` 依赖本机 EC 桥，不在 CI 里跑。

```bash
git tag -a v0.1.0 -m "RMechrevo 0.1.0"
git push origin main v0.1.0
```

## 需要驱动

`\\.\ACPIDriver` 由 `UWACPIDriver.sys` 提供，通常随 L-Mechrevo / 机械革命控制中心安装。
没有它时应用会显示「EC 通道不可用」，遥测仍可用（CPU/GPU/内存/电池）。

CPU 温度来自 PDH 的 `\Thermal Zone Information(*)\Temperature`（不需提权）；
GPU 温度/功耗来自 NVIDIA 驱动自带的 `nvml.dll`。
