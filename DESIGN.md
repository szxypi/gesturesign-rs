---
name: GestureSign RS
description: Windows 手势工作区把应用范围、笔迹和执行命令放在一起。
colors:
  accent: "#5945b5"
  accent-soft: "#ece8ff"
  rail: "#29253f"
  rail-selected: "#50476f"
  rail-text: "#e3dff4"
  rail-accent: "#c7bbff"
  bg: "#f5f5fa"
  surface: "#f0eff7"
  card: "#ffffff"
  card-hover: "#e8e6f3"
  border: "#dbdae6"
  text: "#242238"
  muted: "#605e73"
  success: "#126d54"
  warning: "#904b07"
  danger: "#ae3044"
typography:
  title:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "24px"
    fontWeight: 700
  subhead:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "17px"
    fontWeight: 600
  body:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "14px"
  meta:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "14px"
rounded:
  badge: "5px"
  button: "7px"
  control: "8px"
  panel: "12px"
spacing:
  row-gap: "4px"
  control-gap: "8px"
  column-gap: "16px"
  panel-inset: "20px"
  workspace-inset: "28px"
components:
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.card}"
    rounded: "{rounded.button}"
    padding: "6px 12px"
  button-secondary:
    backgroundColor: "{colors.card}"
    textColor: "{colors.text}"
    rounded: "{rounded.button}"
    padding: "6px 12px"
  button-danger:
    backgroundColor: "{colors.card}"
    textColor: "{colors.danger}"
    rounded: "{rounded.button}"
    padding: "6px 12px"
  choice:
    backgroundColor: "{colors.accent-soft}"
    textColor: "{colors.accent}"
    rounded: "{rounded.button}"
    padding: "6px 12px"
  badge:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.success}"
    rounded: "{rounded.badge}"
    padding: "2px 6px"
  panel:
    backgroundColor: "{colors.card}"
    textColor: "{colors.text}"
    rounded: "{rounded.panel}"
    padding: "20px"
  search:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.muted}"
    rounded: "{rounded.control}"
    padding: "0 12px"
    height: "38px"
  nav-active:
    backgroundColor: "{colors.rail-selected}"
    textColor: "{colors.card}"
    rounded: "{rounded.control}"
    padding: "0 12px"
    height: "42px"
  action-active:
    backgroundColor: "{colors.accent-soft}"
    textColor: "{colors.accent}"
    rounded: "{rounded.control}"
    padding: "6px 8px"
---

# Design System: GestureSign RS

## Overview

**Creative North Star: "笔势图谱"**

用户先选应用，再按笔迹找动作。列表和详情显示同一手势，用户可以对照方向和执行命令。

墨紫导航固定在工作区一侧。浅色面板把配置项分组。窗口变窄时，详情移到列表下方，阅读顺序保持不变。

**Key Characteristics:**

- 导航图标与中文名称并排。
- 选中行与详情同步更新。
- 笔迹用圆点和箭头区分起止方向。

## Colors

日间工作区用冷灰底色衬托白色面板。上方令牌对应 `crates/gs-ui/src/theme.rs` 的浅色主题。

### Primary

紫罗兰（accent）用于主操作和第一笔轨迹。淡紫（accent-soft）标出当前选择。松绿（success）、琥珀色（warning）与红色（danger）区分状态和风险。

### Neutral

墨紫（rail）承载导航。正文用 text，说明用 muted。搜索框和大幅笔迹预览使用 bg，状态标签可用 surface。

| 主题 | 工作区 / 面板 | 正文 / 说明 | 强调色 / 选中底色 |
| --- | --- | --- | --- |
| 深色 | #171621 / #2a2939 | #f6f4ff / #c2bfd2 | #c0b3ff / #40375e |
| 高对比度 | #000000 / #090910 | #ffffff / #fff3ac | #55f4ff / #00353c |

### Named Rules

**The 主操作与选择 Rule.** 主按钮用实色，选中的设置用浅底和强调色边框。

**The 高对比度优先 Rule.** 高对比度模式覆盖轮盘自选配色，主按钮文字使用黑色。

## Typography

主窗口、独立轮盘和安装向导使用 Microsoft YaHei UI。主窗口按角色调整字号。行高和字距沿用 GPUI 的默认排版。

### Hierarchy

| 角色 | 常规 / 大控件（px） | 用途 |
| --- | --- | --- |
| title | 24 / 26 | 页面标题，字重 700 |
| subhead | 17 / 19 | 分组标题和编辑中的动作名称，字重 600 |
| body | 14 / 16 | 正文、导航和操作 |
| meta | 14 / 15 | 描述和状态 |

动作名称在只读详情中比 subhead 大 2px。次按钮用字重 500，主按钮用 600。

## Layout

尺寸使用 GPUI 逻辑像素。导航与内容分别滚动。常规导航宽 200px，内容内边距 28px。窗口宽度小于 880px 时，两者分别缩至 156px 和 16px。

应用选项换行排列。动作列表占内容宽度的 32%，与详情间隔 16px。窗口宽度小于 1160px 且仍为双栏时，缩略图宽度从 48px 降至 38px。

普通窗口宽度小于 960px 时改为单栏。大控件模式的切换点是 1080px。单栏列表高 184px。选中动作后，页面滚动到详情。

安装向导用墨紫页头和底部操作区。窗口高度小于 396px 时，向导缩减纵向留白。

## Elevation & Depth

面板用细边框和浅阴影分组。轮盘浮在工作区上方。列表行靠底色区分状态。

### Shadow Vocabulary

阴影使用 HSL（219.6°、35%、4%）。面板向下偏移 2px，模糊半径 8px。浅色主题的不透明度为 5%，深色和高对比度为 18%。轮盘向下偏移 8px，模糊半径 24px，不透明度 14%。

## Shapes

通用面板圆角 12px，内边距 20px，边框 1px。导航项、动作行和预览区用 8px 圆角。按钮用 7px，状态标签用 5px。导航图标用路径绘制。

## Components

### Buttons

主操作写明结果，如“新建动作”。次按钮用面板底色和细边框。删除操作用红色文字。按钮水平内边距 12px，垂直内边距在大控件模式下从 6px 增至 8px。

悬停时，主按钮的不透明度降至 90%。次按钮改用悬停底色和强调色边框。按下时按钮的不透明度为 78%。键盘焦点使用正文色边框和 1px 外圈。

### Navigation

导航项高 42px，大控件模式下高 48px。图标宽 18px。悬停和选中共用底色。选中项加粗，键盘焦点显示亮色边框。

### Inputs

搜索框高 38px，最大宽度 392px。编辑时使用面板底色和强调色边框。支持搜索的页面用 Ctrl+F 定位输入框。

### Choices and badges

设置选项沿用次按钮尺寸。状态标签用 6px 水平内边距和 2px 垂直内边距。应用选项用文字区分“已停用”和“未生效”。

### Gesture preview

动作行用 40px 高的缩略图。预览等比缩放并居中。宽度达到 96px 时，线宽从 2px 增至 3px。高度达到 100px 时，预览显示间隔 16px 的点阵。录制区点阵间隔为 24px。

多笔轨迹依次使用笔迹色、成功色、警告色、危险色和正文色。单点手势绘成方点。连续轨迹以圆点标出起点，末段能确定方向时画箭头。

### Quick actions

轮盘按按钮实际位置检查重叠。空间不足时改用圆角列表。默认浏览器动作显示“打开默认浏览器”。托盘使用系统菜单，桌面轨迹提示使用白字圆角背景。

## Do's and Don'ts

### Do:

- **Do** 用同一份轨迹数据绘制缩略图和详情预览。
- **Do** 在单栏模式下把动作详情放在列表之后。

### Don't:

- **Don't** 用实色主按钮表示已选设置。
- **Don't** 在高对比度模式下套用轮盘自选配色。
