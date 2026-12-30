中文 | [English](README.md)

# LibraLine

LibraLine 是面向跨仓库开发的独立 [Libra](https://github.com/libra-tools/libra) 桌面客户端。我们想先验证一个问题。**需求变了，代码还没变，换人或换 Agent 后，接手者能否判断哪些工作仍然有效？**

**第一阶段开发中，验收平台为 macOS。** [桌面编辑器](crates/libraline-desktop/README.md)支持左右分栏编辑。草稿仅在内存中，退出后丢失。运行 `cargo test --locked` 验证[文档核心](crates/libraline-core/README.md)、编辑命令和测试窗口。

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
