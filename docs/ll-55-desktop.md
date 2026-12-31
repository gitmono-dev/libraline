# LL-55 · macOS 双栏与本地仓验证

2026-12-31 UTC，macOS arm64，完整 Xcode，离线 Cargo。仅限独立任务。普通包的真实双仓验收缺正式 redb 接口和获准试点。用户指定真实仓保留待验证，未选择或复制个人仓。下列测试均为合成输入。

## 构建边界

以下包摘要和合成样本结果对应 LL-55，早于整体复核发现的跨轮超时修订。修订后普通包的 G 与摘要另见修订提交回执。不得把此前的样本包计作修订版原生或正式接口验收。

桌面与 MCP 桥分别执行本机 ad hoc 签名和 `codesign --verify --strict`。构建和测试用独立源码目录，普通包不设置样本变量。桌面 SHA-256 如下，两包桥均为 `96baa1a7a1dcd5efd2a210139671e2d10b73cf3e9ab52c3366a75562c6dc491e`。

| 构建 | 桌面摘要 | 运行范围 |
| --- | --- | --- |
| 普通 Release | `2ae2b407bf2b23912b2ddeda2c7c3b4a6edbf7d8cda8a41afcc086a406ddfc7f` | 工程检查，未在真实仓启动 |
| 隔离测量 Release | `5aa2b92612ebbe5f295304f6cc4653e730db12f06ac969e1b39c343bae0f1be1` | 仅四期专用合成配置，不能用作正式接口 |

普通包在无样本变量的环境执行 `CARGO_NET_OFFLINE=true sh crates/libraline-desktop/package-mac.sh release`。测量包另设 `LL44_PIPE=1`，按[四期范围](ll-45-acceptance.md)固定 `LL_FACTS_EXE`、`LL_FACTS_SHA256`、`LL_FACTS_FIXTURE`、`LL_BASE`、`LL_TIP`、`LL_GIT_FIXTURE`、`LL_GIT_BASE`、`LL_GIT_TIP`，运行同一打包命令。两个根均为新造的独立临时目录，A 用旧 seed45 的两次提交和停止会话，B 用 CLT Git 和两个提交。没有正式 U 的显式关系与反例，不代替五期完整 S。

## GPUI 和只读样本

- `cargo test --locked --offline -p libraline-desktop ll55` 通过 ll55_delayed_selection_preserves_split_draft 一项。四种开关组合逐一检查，启用证据时挂起目录选择，切栏写入两字后才返回临时空目录。双栏正文、选区、焦点侧、持久序号与读取许可符合预期。首次脚本逐字输入但只撤销一次，修正测试按两次撤销、两次重做，产品逻辑未调整。该用例模拟选择回调延迟，不测真实查询时长。
- G 还覆盖 ll44_panel_selection_confirmation_and_lock、ll49_git_only、ll36_upgrade_and_open_without_experiment 与 ll42_evidence_barriers_and_replay。包括保存前拒绝、锁定后旧关联停用、原文不变、备份恢复和重开。
- 专用构建用 `cargo test --locked --offline --release -p <包名> <用例名> -- --ignored` 逐项运行。libraline-adapter 的 real_redb_commit_and_diff、libraline-desktop 的 ll44_native_readers 使用 A，后者交替选择 B 和 A 并确认、复核、解绑。libraline-adapter 的 real_redb_capture 和 libraline-service 的 real_redb_episode_rebuild 单独固定旧 session01 样本。四项均通过，每项一例。来源目录的相对名、类型、节点、权限、链接数、大小、时间及文件内容摘要前后一致。按测试路径筛选的系统日志未见源写拒绝，日志可见性不足以证明零写尝试，R 保留待验证。

## 原生窗口

当前测量守卫发现会话锁定，未发送 CGEvent。微信输入法、旧事件、空闲与交替复读各 100 键均未测。无原始行，不生成延迟 CSV，不沿用四期数值。T9、T11 及整体桌面验收仍待验证。
