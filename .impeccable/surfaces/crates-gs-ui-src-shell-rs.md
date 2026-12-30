---
version: 1
slug: "crates-gs-ui-src-shell-rs"
primary_target: "crates/gs-ui/src/shell.rs"
related_targets: ["crates/gs-ui/src/pages","crates/gs-installer/src/win_ui.rs","crates/gs-win32/src/trail_overlay.rs"]
---

# GestureSign RS 桌面界面

Mode: Operate

面向 Windows 中文用户，优先右键手势和应用规则。保留九个入口、快捷操作和配置兼容性。按 1280×800 与 720×540 验收。

## Direction contract

THESIS — 笔势图谱。把应用、笔画与命令放进同一工作区，选中动作后即可核对绑定。

OWN-WORLD — 日间办公室默认浅底。墨紫导航固定工作区，紫罗兰标出选中项。中文系统无衬线字。真实笔迹带起点和方向。

STORY — 选应用，按笔迹找动作，在旁边检查命令。切换动作时预览与命令同步更新。小窗口保持这个顺序。

FIRST VIEWPORT — 左侧分组导航，顶部显示识别状态与搜索，右上角新建动作。应用选择在列表之上，右侧放大手势并显示执行步骤。安装器沿用导航配色和主操作。

FORM — 3，动作轨迹图谱，seed:f30d9e6d5286b167

FINISH — "unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance"
