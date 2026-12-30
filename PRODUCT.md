# GestureSign RS

<!-- impeccable:product-schema 1 -->

## Platform

Windows 桌面应用，使用 Rust 和 GPUI。安装与卸载向导也使用 GPUI。

## Users

同时服务首次使用者和熟练用户。优先支持右键手势和按应用设置动作规则。

## Product Purpose

用户在常用软件中画出手势来执行命令。用户需要能看懂已有绑定，录制手势并确认它在哪些应用中生效。

## Operating Context

用户在全局规则和应用规则之间切换。用户可以忽略指定应用，通过托盘暂停或恢复识别，或调出快捷轮盘。

## Capabilities and Constraints

- 默认启用鼠标右键手势。点按和边缘操作默认关闭。
- 保留本地配置、手势模板、命令序列和应用匹配方式。
- 保留中文操作界面、浅色、深色、系统主题、高对比度和大控件选项。

## Evidence on Hand

默认手势和动作见 `assets/defaults`。产品标识见 `assets/images`。使用场景和默认行为见 `README.md`。
