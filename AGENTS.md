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

## 规则

- 源码只写英文和 emoji；中文等文案放 `ui/locales/*.json`，key 是英文原文。
- 所有会改硬件的路径集中在 `crates/rm-core`，UI 不直接摸寄存器。
- 每个写操作都要：夹紧范围 → 写入 → 回读 → 不匹配就报错（返回 `Failure`，UI 翻译成 toast）。
- 测试不许改硬件状态：`cargo test -p rm-core` 只允许读，加一次「写回原值」的空写。
- `nsh test ui` 同样只读。
- 本机 PATH 上的 `cargo` 是包装器，直接构建 crate 时用
  `D:\SDK\rust\rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\cargo.exe`。

## 验证

```bash
nsh check ui
nsh test ui
D:/SDK/rust/rustup/toolchains/stable-x86_64-pc-windows-msvc/bin/cargo.exe test -p rm-core
```

`crates/rm-core/examples/probe_sample.rs` 打印一次真实采样，
`probe_display.rs` 打印显示枚举，排查「卡片显示 —」时先跑它们。

## 端口优先级（未实现部分）

1. 键盘灯效（EC 单区白光 `0x78C/0x767` + HID 单键 RGB）
2. 风扇曲线（EC 五点表 `0x743..0x747`，原版 `EcFanFivePoint.cs`）
3. GPU 直连 / 集显模式（ACPI 切换，需要重启）
4. 液冷、屏幕校色、GPU 超频
