# RMechrevo

机械革命（同方系）笔记本控制台的 Rust 重写版，基于 [Native Shell (nsh)](https://nsh.dev)：
窗口与布局是 Rust，硬件访问在 `crates/rm-core` 里。

原项目：[L-Mechrevo](../../CS/L-Mechrevo)（C# / WPF，57k 行）。

## 目录

```
RMechrevo/
├─ Cargo.toml              workspace（crates/*，排除 ui）
├─ .cargo/config.toml      release 体积配置（nsh 打包时在仓库根跑 cargo）
├─ crates/
│  ├─ rm-types/            数据模型：Telemetry / PerfMode / PowerLimits / BatteryState / DisplayState
│  └─ rm-core/             Windows 后端：
│     ├─ ec.rs               \\.\ACPIDriver 的 EC 读写（IOCTL_EC_READ / IOCTL_EC_WRITE）
│     ├─ perf.rs             性能档位（mode / trigger / clamp / turbo 四个寄存器）
│     ├─ limits.rs           PL1 / PL2 / PL4
│     ├─ battery.rs          充电上限（门控 0x7C3 + 上限 0x7B9 + 复充下限 0x7D0）
│     ├─ fans.rs             双风扇转速（0x464/0x465、0x46C/0x46B）
│     ├─ display.rs          刷新率（EnumDisplaySettings/ChangeDisplaySettings）+ 亮度（DDC）
│     ├─ machine.rs          机型身份、是否提权
│     ├─ nvml.rs             GPU 遥测（nvml.dll）
│     └─ telemetry.rs        CPU 负载/频率/温度（PDH 热区）、内存、汇总采样
└─ ui/                     nsh 应用（纯 Rust root）
   ├─ nsh.json               name/id/version，rust "."，root "App"
   ├─ locales/               en.json、zh-CN.json（key 是英文原文）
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

性能档位不是单一枚举，是四个寄存器组合（详见 `crates/rm-core/src/perf.rs` 的表）：

| 档位 | mode 0x7AB | trigger 0x767 | fan clamp 0x751 | turbo 0x45B |
|---|---|---|---|---|
| 静音 | 0x00 | 0x28 | 0xA0 | 1 |
| 平衡 | 0x10 | 0x20 | 0x10 | 0 |
| 狂暴 | 0x00 | 0x20 | 0x00 | 0 |
| 自定义 | 0x10 | 0x20 | 0x10 | 0 |

写入后逐字节回读校验；`0x7AB` 高三位（键盘亮度）、使能位、trigger 快捷键位、clamp 强冷位
都按读-改-写保留。

## 已实现 / 未实现

已实现（v1）：

- 总览：档位切换、CPU 负载/频率/温度、GPU 负载/温度/功耗/频率、双风扇、内存、
  电池与充电上限、功耗墙、屏幕信息
- 性能页：四档切换、自定义 PL1/PL2/PL4（步进 + 应用 + 回读校验）、强冷开关
- 电池页：充电上限（40–100%，100 = 不限制），写后门控自动还原
- 屏幕页：按面板支持的刷新率切换、亮度（面板支持时）
- 设置：浅色/深色/跟随系统、强调色、语言（中文/英文/跟随系统）、动画、采样间隔
- 全部用户文案走 `locales/`，源码里只有英文 key

未实现（原版有）：

- 键盘灯效 / 灯带 / Logo 灯的软件渲染
- 风扇曲线编辑器、风扇独立控制
- 液冷（外接水冷机）、GPU 直连切换、屏幕校色、电池保养策略
- 快捷键与托盘、悬浮窗、开机自启、自动更新、社区曲线

## 构建与运行

需要 nsh 0.11 与 .NET 无关；Windows 10/11 x64。

```bash
nsh check ui                 # Rust + TSX 类型检查
nsh test ui                  # 无头测试（只读硬件）
nsh run ui                   # 真实窗口
nsh package ui --target windows
```

也可以直接跑 Rust 二进制（不经 nsh）：

```bash
cargo run --manifest-path ui/Cargo.toml
```

注意：本机 PATH 上的 `cargo` 是包装器，构建后端 crate 时请用 rustup 工具链的 cargo。

## 需要驱动

`\\.\ACPIDriver` 由 `UWACPIDriver.sys` 提供，通常随 L-Mechrevo / 机械革命控制中心安装。
没有它时应用会显示「EC 通道不可用」，遥测仍可用（CPU/GPU/内存/电池）。

CPU 温度来自 PDH 的 `\Thermal Zone Information(*)\Temperature`（不需提权）；
GPU 温度/功耗来自 NVIDIA 驱动自带的 `nvml.dll`。
