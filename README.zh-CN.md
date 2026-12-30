中文 | [English](README.md)

# LibraLine

LibraLine 是面向跨仓库开发的独立 [Libra](https://github.com/libra-tools/libra) 桌面客户端。我们想先验证一个问题。**需求变了，代码还没变，换人或换 Agent 后，接手者能否判断哪些工作仍然有效？**

**第一阶段提供 macOS 本地测试版。** [桌面编辑器](crates/libraline-desktop/README.md)支持层级块、富文本、双向引用、工作区搜索和左右分栏。两栏实时共享一份草稿和撤销历史。请先使用测试数据，并手动保存。

在块首、空白后或选中文字时输入 `/` 打开命令菜单，输入 `h2` 或“任务”筛选，回车执行，Esc 取消。按 ⌘/ 可随时调用菜单，连按 `//` 输入一个斜杠。

## 构建和启动

在安装 Rust、完整 Xcode 和 Metal 工具链的 macOS 上，从仓库根目录运行以下命令。初次构建需要下载依赖。已在 Apple Silicon 上构建，应用运行时无需安装 Libra。

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
cargo test --locked --workspace
bundle="$(sh crates/libraline-desktop/package-mac.sh release)"
open "$bundle"
```

本机签名的测试包位于临时目录。如需保留，可在 Finder 中复制到用户的“应用程序”目录。删除应用时保留文档目录。开发调试可运行 `cargo run --locked -p libraline-desktop`。

1. **新建与打开**　一个工作区对应一个 Roam Graph。可分别在不同目录创建多个工作区，一次打开一个。按 ⌘/ 选择“新工作区”选择目录，或在初始文档按 ⌘S 选择存储目录。⌘O 选择已有目录。每个目录中的 `workspace.redb` 保存文档、块、引用和本地图片。
2. **编辑与保存**　⌘N 建文档，⌘R 改标题，⌘D 分栏，⌘J 切换焦点。⌘S 只保存当前文档，待标签的圆点消失后再退出。⌘F 搜索整个工作区。
3. **可读副本**　保存当前文档后按 ⌘⇧M 选择目录。导出结果为 `LibraLine-文档ID/note.md` 及相对路径图片。引用保留标签或 ID，外部页面正文不会被展开。
4. **完整备份与恢复**　逐份保存后按 ⌘⇧S，选择目录生成明文 `workspace.json`。按 ⌘⇧O 选择备份文件，再选一个空目录。恢复完成后按 ⌘O 打开新目录。恢复保留 ID 和修订，两个副本此后独立保存。所有导出均拒绝覆盖。

下面是长期产品方向。当前可用范围和实机验收进度见[第一阶段计划](docs/plan-20261230-work-note.md)。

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
