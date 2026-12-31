# LL-56 · 本地仓库支持范围与验收记录

2026-12-31 UTC，macOS arm64。**部分完成，保持默认关闭，不发布。** 本轮逐卡交付 LibraLine 可独立验证的部分。用户将另行提供正式只读产物 U，目前没有获准的真实仓试点 P。未在 Libra 上游开发，未为试点读取、复制或保存个人仓。当前提交和双审只覆盖各卡写明的范围。

## 如何使用与退出

用临时 HOME 和新目录测试，不要在已有笔记上试验。按[中文说明](../README.zh-CN.md)构建，在新进程传入 `--repo-evidence`，新建 v4 工作区并保存未完成任务。输入 `/证据`，先检测 Git，或选「稍后」继续写作。检查 Git 测试仓时核对完整 ID、读取时间、分支和状态，确认提交或对应父项。若工具不可用，在正文记录理由，保存后选择「记录手填依据」。该引用不能支持自动交付。跨文档还需 `--cross-memory`，批准至目标任务后再逐项确认对外文本。

关闭面板取消当前请求，已有许可留在本次会话。换 Git 程序会撤销相关许可。「解绑」移除引用，⌃⌘L 终止协作与仓访问。导出的副本不能收回。退出后不带开关重开仍可编辑，再次读取需重选和重新批准。v3 升级只在空目录另存，保留原库。回退用原 v3，后续工作另存 v4。备份含私密定位信息，恢复到空目录后重新核对工作区与批准状态。

**English quick check.** Follow the [build instructions](../README.md) in a disposable macOS account or temporary home. Start a fresh process with `--repo-evidence`, create a format 4 workspace and save an unfinished task. Type `/证据`, check Git or skip setup. Inspect a local test repository and verify the full IDs before confirming. Use 记录手填依据 for an unverified manual note. Cross-document delivery also needs `--cross-memory` and both approvals. Close the panel to cancel pending reads. Remove a reference with 解绑 and press ⌃⌘L to lock. Exported copies cannot be recalled. Restart without either flag to edit without repository access. Restore private backups into an empty directory. Keep the original format 3 workspace for rollback and save subsequent edits separately in format 4.

## 支持矩阵

| 来源 | 本轮证据 | 限制 |
| --- | --- | --- |
| Command Line Tools Git | Apple Git-157，2.54.0，`/Library/Developer/CommandLineTools/usr/bin/git`，SHA-256 `5c5d6527325adcf024e229a9eb540cc0bdd21e1e23ce8f125cf3d8b3704e2659` | [工具检查](../crates/libraline-adapter/src/tool.rs)还要求路径权限、节点、签名及版本探测通过。版本相同不代表可用。 |
| Xcode Git | [初始矩阵](ll-46-compatibility.md)中的固定构建仍用于隔离回归 | 新选仓路径同样检查祖先目录。本机 /Applications 允许组写，不能据旧固定入口推断新入口可选。 |
| Git 浏览 | LL-49 改用 porcelain v2，显示空仓、游离、分支、最近至多 20 条提交、每条最多 8 个有序父项及差异 | 独立根，未递归子模块，未跟踪目录可合并。状态最多列 100 项，预览限 4096 字节，单次进程输出上限 2 MiB。失败显示未知。 |
| Libra | 普通包无可用正式构建。[旧 redb 专用合成验证](ll-55-desktop.md)与合成响应契约单列 | 版本、仓 ID 与只读保证未交接。普通包不能浏览 Libra 历史、固定差异或按关系追查会话。不启用 SQLite、可写查询或私有样本回退。 |

## 逐项结果

| 项 | 结果与未完成部分 |
| --- | --- |
| T1、T3 | 工具诊断、拒绝不可信候选、取消与选仓按 Git 路径测试。支持版 U 及完整外部审计缺测。 |
| T2 | [方法与输入](ll-47-method.md)。封样摘要及两项 Python 自测重跑通过，文件驱动九格可独立运行。历史重算不计作本期对照。 |
| T4 | 合成 Git 空仓、损坏引用、脏状态、游离、合并、浅边界、原始路径与超限用例通过。P 待验证。 |
| T5–T7 | LL-50–52 仅测试合成契约，含同代次 HEAD 改变、父序、缺项、错版本和首屏。正式只读、忙锁、修复、真实关联及试点未验证。 |
| T8 | Git 暂停后替换、撤权、旧连接、导出、恢复及独立绑定回归通过。旧样本可重建。正式 U 需重跑全链。 |
| T9 | 无获准的双仓试点，未测。 |
| T10 | 无正式 U、正式构造器和两套冻结环境。三路各 27 格全未运行，正确性没有分母，未生成 ll-56-pairs.csv。仅有[单仓原始计时](ll-54-profile.md)。 |
| T11 | [桌面记录](ll-55-desktop.md)。GPUI 及限定样本已测，锁屏时未发送原生按键。 |
| T12 | 回归覆盖复制升级、关闭实验重开、恢复备份、终止许可。完整普通包双仓流程未测。 |
| G、R | G 使用[计划命令](plan-20261231-local-repositories.md)，最终结果与双审清单摘要随提交记录。桥的两项 ignored 在两种配置显式运行。旧样本四项仅专用 Release 运行，正式 pairs 缺 U。来源清单相符，无法据此证明所有路径零写尝试，R 未签通过。 |

## 三项决定

- **技术验收待完成。** 正式 U、P、原生桌面及完整外部观察仍有缺口。
- **工程收益无法判定。** 未做优化，缺 O/N 逐格数据，无法判定两段中位数是否均改善至少 20%。
- **不扩大试验。** 缺 F/N 正确性、配对时间与重复操作数据，不能推断节时。

接收 U 时按 ADR-20、21 分项复核来源、构建、权限与协议，再补 LL-47、48a、50–55 和同版全量验收。获准试点前不操作真实仓。最终阶段验收须在同版补齐后重新双审。随后按用户要求，以 Roam Research 实际页面为参照整理编辑器排版、块层级、两侧面板与斜杠菜单，保留双栏共享草稿和明确授权。
