中文 | [English](README.md)

<p align="center">
  <img src="assets/libra-logo-without-words.svg" width="128" height="128" alt="LibraLine">
</p>

# LibraLine

LibraLine 是面向跨仓库开发的独立 [Libra](https://github.com/libra-tools/libra) 桌面客户端。我们想先验证一个问题。**需求变了，代码还没变，换人或换 Agent 后，接手者能否判断哪些工作仍然有效？**

**当前为 macOS 本地测试版。** [桌面编辑器](crates/libraline-desktop/README.md)支持层级块、富文本、双向引用、工作区搜索和左右分栏。两栏实时共享一份草稿和撤销历史。请先使用测试数据。工作区内的页面会自动保存。

**macOS 默认写作界面。** 启动即使用对齐 Roam 的布局，关闭每日日记也会保留这套界面。按 F6 进入按钮导航，Tab 或 Shift+Tab 切换，回车执行，Esc 返回。按 ⇧⌘B 快速切换文档，块首输入 / 或在编辑器按 ⌘/ 打开命令。Today 汇总本地任务。详见[界面对照和验收结果](docs/ll-65-ui-acceptance.md)。

在 All Pages 按标题、块数、反链数或修订排序。按 ⌘F 查找页面或块，回车打开，⌘Return 用唯一标题新建页面，⌘, 返回。按住 Shift 点击引用可在另一栏打开目标。编辑区不足 728 点宽时只显示活动栏，⌘J 切栏，⌘W 关闭一栏。

将光标放在块引用旁，按 ⌘/ 选择 Preview reference 可只读预览子树、路径或后代。在普通页用 Mark as template 标记父块，再到同页其他段落用 Insert template 搜索并插入独立副本。切换工作区或退出后需重新标记。用 Query pages 组合查询，用 Focus mode 隐藏导航。详见[操作示例与验收范围](docs/ll-93-roam-acceptance.md)。

**Graph Overview 页面关系图谱** 展示当前工作区内的页面链接和块引用，包含草稿。按标题搜索定位，悬停查看关联，点击节点打开页面。

桌面界面仅使用英文。按 ⇧⌘, 打开 Graphs and Settings，可修改工作区名称。旧语言偏好不再生效。中文输入、页面内容和工作区名称仍然支持中文。

**每日日记（macOS 预览，默认开启）。** 启动时自动创建或打开 `~/.libraline`。点左上角工作区名，可搜索最近使用的本地工作区、打开或新建工作区。选择 **Graphs and Settings** 修改当前名称，回车保存。改名不会移动数据库。系统自动显示当天写作页，向下滚动即可编辑历史记录。按 ⌘/ 选择 Go to date。空日只在首次编辑、保存或明确建页时成为文档，内容自动保存。此模式保留 `Daily · YYYY-MM-DD` 标题，已有同名文档会进入日记流。用 `--no-daily-notes` 重启可回到任务首页，按普通文档编辑。[使用和验收范围](docs/ll-74-daily-acceptance.md)。

在块首、空白后或选中文字时输入 `/` 打开命令菜单，输入 `h2` 或 `todo` 筛选，回车执行，Esc 取消。按 ⌘/ 可随时调用菜单，连按 `//` 输入一个斜杠。

**Today** 按系统本地日期汇总任务。未打开工作区时可以点 Open graph 或 New Graph。按 Esc 返回编辑器。在已保存的任务上按 ⌘/ 选择 Schedule，输入 YYYY-MM-DD 或留空取消，回车立即保存日期。用 ⌘/ 选择 Today 查看今日安排和未完成工作。每个任务只列一次，点击返回原块。日期仅在本地使用，随工作区一起备份。

## 构建和启动

在安装 Rust、完整 Xcode、Metal 工具链和 Python 3 的 macOS 上，从仓库根目录运行以下命令。初次构建需要下载依赖。已在 Apple Silicon 上构建，应用运行时无需安装 Libra。

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
cargo test --locked --workspace
bundle="$(sh crates/libraline-desktop/package-mac.sh release)"
open "$bundle"
```

本机签名的测试包位于临时目录。如需保留，可在 Finder 中复制到用户的“应用程序”目录。删除应用时保留文档目录。开发调试可运行 `cargo run --locked -p libraline-desktop`。

1. **新建与打开**　一个工作区对应一个 Roam Graph。可分别在不同目录创建多个工作区，一次打开一个。按 ⌘/ 选择 New graph，再选目录，也可在未挂库时按 ⌘S 选择存储目录。⌘O 选择已有目录。每个目录中的 `workspace.redb` 保存文档、块、引用和本地图片。
2. **编辑与保存**　⌘N 建文档，⌘R 改标题，⌘D 分栏，⌘J 切换焦点。点击普通页面标题可原地编辑，回车或点击正文确认，Esc 取消。工作区内所有页面自动保存，退出和切换工作区时会等待写入完成。⌘F 搜索整个工作区。
3. **可读副本**　保存当前文档后按 ⌘⇧M 选择目录。导出结果为 `LibraLine-文档ID/note.md` 及相对路径图片。引用保留标签或 ID，外部页面正文不会被展开。
4. **完整备份与恢复**　自动保存完成后按 ⌘⇧S，选择目录生成明文 `workspace.json`。按 ⌘⇧O 选择备份文件，再选一个空目录。恢复完成后按 ⌘O 打开新目录。恢复保留 ID 和修订，两个副本此后独立保存。所有导出均拒绝覆盖。

**默认新建工作区使用格式 3。** 关闭一期或二期程序，按 ⌘/ 选择 Upgrade graph，依次选原目录和另一个空目录。按 ⌘O 打开副本。JSON 恢复兼容 1 至 4 版，文件上限 512 MiB。备份含历史及已删除内容，请妥善保管。

**仓库证据实验默认关闭。** 在 macOS 上用 `cargo run --locked -p libraline-desktop -- --repo-evidence` 新建 v4 测试工作区，或用 Upgrade evidence copy 把 v3 另存到空目录。旧程序无法打开 v4，请保留原库。完整备份含私有定位信息。关闭开关仍可编辑，依赖证据的交付会停用。

**macOS 本地仓试用。** Git 可以独立使用，无需安装 Libra。在临时工作区保存未完成任务，输入 `/Evidence`，点 Detect Git 查看来源与版本。选 Later · Continue with pages or Git 继续写作，或点 Choose Git 打开独立本地测试仓。程序核对 Apple Git 的路径、身份与摘要，只看版本号无法确认兼容性。查看分支或游离 HEAD、分区状态和完整提交号，选择提交或与父提交的比较，复核后确认。状态未知时不能推断工作区干净。工具不可用时可选 Record manual evidence，该项未经核验。

关闭面板取消待处理读取，本次会话保留已登记许可。Unlink 移除引用，⌃⌘L 终止读取和协作。不带开关重启即可在关闭证据功能的情况下继续编辑。回退请单独打开保留的 v3 原库，新内容保留在 v4 和备份中。已经导出的副本无法收回。

普通包不读取 Libra 仓。redb 查询实验只用于限定合成样本。跨文档交接另需 `--cross-memory` 和两次确认。详见[第五阶段计划](docs/plan-20261231-local-repositories.md)与[支持范围和验收记录](docs/ll-56-acceptance.md)。

**本人记忆。** 保存 Decision 块，在 ⌘/ 菜单选 Memory 后按 ⌘F。回车检索，Tab 切换类别，↑↓ 逐条核对。选中原始记录，⌘Enter 填写范围、摘要和可选依赖块 ID，回车确认。⌘⌫ 撤回，⌘L 定位来源，⌘, 返回。升级或恢复后，旧决定需重新核对确认。详见[操作说明](crates/libraline-desktop/README.md)。

**跨文档摘录默认关闭。** 用 `--cross-memory` 启动[桌面实验](crates/libraline-desktop/README.md#限时跨文档摘录实验)。在 Search memory 选中已确认决定，按 ⌘G，核对目标任务 ID 和修订。只写必要的规则和范围，批准后还要在目标交接时再次勾选。最长有效 30 分钟。撤回只能阻止后续交付。详见[三期验收记录](docs/ll-33-acceptance.md)。

**任务交接仍处于实验阶段。** 将一段文字转为任务并保存。用 ⌘/ 搜索 Delegate 做本地预览，或选择 Connect agent 按[私密终端配对步骤](crates/libraline-mcp/README.md)连接。仅发送已保存、逐项批准的版本。默认只读，勾选追加后 Agent 也只可提交记录或建议。连接外部模型时，获准材料可能离开本机。请先用合成样本，禁用客户端其他工具。

用 Collaboration 对照提案与当前任务，记录决定。修改要求并保存后，依赖旧版的提案需重评。Memory 中的自动摘录仅供自己查看，过滤规则可能漏掉敏感信息。用 Lock collaboration 关闭连接，核对并结束旧授权，再用 Handoff 选择历史并预览 Markdown，导出或为接手者单独授权。已交付的副本无法撤回。

详见[编辑计划](docs/plan-20261230-work-note.md)、[协作计划](docs/plan-20261230-agent-collaboration.md)和[验收记录](docs/ll-22-acceptance.md)。下文介绍长期方向。

## 一次跨仓交接

假设团队同时维护 API 和客户端。开发到一半，团队决定客户端只能展示脱敏摘要，两个仓库都还没有新提交。

1. 在一份**工作文档（Work Note）**里，分别为 API 和客户端建立任务块，记录任务描述的修订版、选定的提交和相关会话或 Diff。Agent 的提案回到各自的任务块。
2. 修改展示要求后，标出依赖旧描述的提案，保留不受影响的工作。由开发者决定哪些提案仍可采用。
3. 把确认后的规则保存为**项目记忆**，记录来源、适用范围和状态。预览下一位 Agent 将收到的 Markdown，只向客户端仓库分享获准的摘要。

首轮实验将与现有的 Issue、Markdown 或 `AGENTS.md` 加 PR 流程对照，记录接手到首次采取正确行动的用时、遗漏的约束和维护记录的成本。

## 设计边界

- **默认保存在本地。** 先用两个相关仓库和一份手动选择的 Markdown 或架构决策记录（ADR）验证。链接不授予访问权。无关仓库看不到私有标题和反链数量。撤销授权影响后续访问，已经导出的副本无法收回。
- **Libra 管理仓库历史和 Agent 采集。** 按已安装版本探测能力，优先只读使用有文档的 CLI 结构化输出，缺少能力时保留手工录入。打开仓库不改配置、不装钩子、不直接操作私有数据库。
- **LibraLine 管理工作文档。** 块的稳定 ID、修订和授权与编辑器解耦。macOS 原型采用 GPUI Kit 和 gpui-rich，核心为同文档双栏提供共享内存会话。

首轮先用 Markdown 交接，暂不自动运行 Agent、同步到云端、迁移旧界面或改动 `libra agent mcp`。

## 编写计划

将[计划模板](docs/plan-template.md)复制为 `docs/plan-YYYYMMDD-topic.md`。先写明用户任务、对照流程和验收条件，再记录实际结果。

## 许可

项目采用 [Apache-2.0](LICENSE)。计划模板改编自 Libra，详见[许可范围与上游声明](LICENSES/README.md)。
