# Roam 写作与导航逐卡验收

[改进计划](plan-20270101-roam-writing-and-navigation.md) · macOS · 仅本地合成库。各提交关联审查输入，原始独立结论保存在库外。未列卡尚未验收。

## LL-75 · 对照组 A

2027-01-01 UTC。见[冻结身份、实机差异与读数](ll-75-roam-baseline.md)。A 使用计划原始 97 行清单及未跟踪模块，早于另审的基础修复。LL-75 只记录证据，无产品源码、配置、用户数据或安装包变更。

- 中文操作。在 Harbour 首块开头，⌘R 后 Esc 取消改名，输入 /h2 后回车，再按 ⌘F 输入 alpha 后回车，⌘, 返回。分栏另测 ⌘D、⌘J、⌘W。
- English. Start at the first block in Harbour. Press ⌘R and Esc to cancel a rename. Type /h2 and press Return. Find alpha with ⌘F and Return, then use ⌘, to go back. Use ⌘D, ⌘J and ⌘W to split, switch and close a pane.
- 预期与实测。基线可重放，保存失败能留稿，锁定拒绝交付，恢复内容相等。桌面 177 通过，根套件零失败，双版本重开及原生备份通过。V1 五尺寸双语截图，V2 五尺寸双语每组各三轮操作计数，另在 1150 英文核对分栏、空日、历史日、标题点击和输入法确认与取消，V5 四库 36 轮正式滚动、两组按键。退出测量进程并移除运行副本。A 的菜单组字已从独立初态复核，初版探针的停滚读数作废，修订包实测最慢填充上界 149.918 ms。B 的改善与启用结论仍待实测。

## LL-76 · Shared writing toolbar

The updated brief removes Pages and Calendar from the header, the LibraLine label at the bottom of the sidebar and persistent editor footers. Use All Pages in the sidebar or More → All Pages. Use More → Go to date for the date picker. Find, New, More, Split view and Commands share the same header. F6 focuses the controls, Tab advances, Escape returns to writing. Save errors and access warnings remain visible. The English-only interface follows separately.

按最新要求，顶栏去掉 Pages 和 Calendar，侧栏不再显示底部署名，编辑区不再常驻块数、层级与操作说明。更多菜单保留页面导航、跳转日期及收纳动作。快捷键 ⇧⌘B、⌘F 和 ⌘W 继续可用。

- In an isolated HOME, the offline locked desktop suite passed 192 tests with one ignored. shared_writing_toolbar switches Daily Notes and pages three times at each of 680, 727, 728, 1150 and 1745 points and cycles the sidebar at docked widths. It checks the 200 × 30 search control, 28 × 28 buttons in order, menu access and unchanged content. save_warning_belongs_to_its_page checks that a different page never suggests retrying the wrong save. workspace_header_alignment, controls_keyboard, controls_keyboard_protects_input, daily_more_overlay_keeps_page_in_place and disk_reconnect_after_full_disk passed. These are GPUI tests. Native visual and IME checks remain separate.
- The previous version reopened both closed v3 and v4 fixture copies, compared snapshots with restored backups, reproduced both backup digests and denied delivery. Revert the toolbar changes to restore the old controls without writing an earlier database over saved content.
