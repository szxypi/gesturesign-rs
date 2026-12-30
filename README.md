# GestureSign RS 2.0

Windows 全局鼠标手势与多指触控手势工具的 **100% Safe Rust + GPUI** 重构实现。

## 默认特性
- **全中文界面**：所有设置页、手势模板库、动作规则、快捷轮盘与托盘菜单均完整中文化。
- **鼠标手势优先**：默认启用**鼠标右键**全局单笔手势（内置左滑/右滑/上滑/下滑/L形/反L形/V形/S形等模板及浏览器/资源管理器预设），触控板 TipTap 与边缘交互默认关闭以防误触。
- **默认浅色主题（Light）**：默认采用 Fluent 浅色瓷白主题，同时支持深色、高对比度与跟随系统。
- **系统托盘驻留与退出**：支持托盘左键/双击唤起设置窗口、切换识别状态、快捷轮盘与彻底退出程序。
- **Office 兼容与批量忽略**：兼容 Word / Excel / WPS 等桌面应用，支持常见软件分组一键禁用与多分隔符批量进程禁用。

## 日常软件的右键手势

开启「智能透传」后，微信、QQ、钉钉、浙政钉、WPS、DS Note RS、Navicat、Notepad++ 和 herdr 的主窗口保留全局手势。应用的独立弹出菜单、下拉列表和已捕获鼠标的内嵌控件优先接收原生右键。

选择「均衡 8px」时，上述软件的右键起手距离为 14 个逻辑像素。屏幕缩放为 150% 时，移动不足 21 个物理像素就松开右键，会在按下位置还原点击。选择「敏锐 6px」可缩短起手距离。中键、侧键和应用忽略规则不受这项防抖设置影响。

## GitHub Actions 自动编译打包
本仓库通过 [`.github/workflows/ci-release.yml`](.github/workflows/ci-release.yml) 在 GitHub Actions 中完成全量检查与 Windows 安装包构建：
- `ubuntu-24.04`：`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace`
- `windows-2022`：构建 `gs-ui.exe` 与纯原生 GPUI 安装包 `gesturesign-rs-setup.exe`，校验 GUI Subsystem、执行静默安装/卸载冒烟测试，并生成安装程序与便携压缩包。
