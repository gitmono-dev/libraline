# LL-46 · 本地仓库兼容矩阵与交接清单

2026-12-31 UTC，LibraLine 3b00accb6d92c1d4801f583f3fd163a64d3823e29a4e3561c433c263bb860e3d，macOS arm64。依据[第五阶段计划](plan-20261231-local-repositories.md)、[原始探测](ll-34-baseline.md)和[四期验收](ll-45-acceptance.md)。本卡冻结输入并登记缺口，不授予新读取能力。

## T1 · 工具身份

| 来源 | 身份及证据 | 允许范围 |
| --- | --- | --- |
| Xcode Git | /Applications/Xcode.app/Contents/Developer/usr/bin/git，Apple 签名 com.apple.git，SHA-256 5a2701e55d3e440d1dea1ede8a5444eebdcd238fc620f205fe2b7b43269ddc65，与四期 2.54.0 Apple Git-157 一致 | 固定 Git 路径的历史通过项。/Applications 为 root:admin 0775，动态选择另须证明普通调用者不能置换，不能仅看摘要。 |
| 普通 Libra CLI | 历史 0.30.812 见 LL-34，存在写尝试。当前安装文件 SHA-256 f29874376a429c94041f9dfb2b53d05dcfa34be986a4556e6f4916f3e8a68fcc，版本与能力未核准 | 两者均关闭仓查询。未执行新候选。 |
| RFO-01 | Libra 独立工作树 feat/libraline-readonly-facts，基线 797ba1a119885517200bae8cd44ebbc300b69fe5，crates/libra-core/examples/libraline_facts，四期专用构建 ccaf6bf2c8e4ba79f21047907a3ee7d0c4727eeab6e2de43ed06501898a34c73 | 仅原授权的专用合成仓，macOS、storage-redb、无其他后端。旧包已清理。不可扩展到 P。 |
| 正式 U | 尚无经交接核准的构建或版本。支持条目为空 | 全部关闭。合成的成功格仅用于判断逻辑。 |

本轮用 shasum -a 256 核对安装文件，用 codesign --verify --strict 及 Apple 锚点、标识要求核对 Git。未用新工具启动进程、选择用户仓或创建测试授权。T1 的六个输入格见[封样](../tests/fixtures/local/capabilities.json)，git 列假设候选所在安装根已通过信任检查。缺程序、摘要不符、已信任但无协议、按操作部分支持、完全支持须分别判断。静态对照已完成，运行时启动计数和开关验收留 LL-48，正式支持格待 U。

## 依据现有接口核对的字段

- 公共限制见 [reader](../crates/libraline-adapter/src/reader.rs)、[binding](../crates/libraline-adapter/src/binding.rs)。仅本地规范独立根，一种元数据目录。混合、跳转、外部对象、linked worktree、未知布局拒绝。固定 argv，隔离 HOME，源禁写、禁联网、禁派生。单次 5 秒，整轮 15 秒，输出含诊断 2 MiB。失败无部分授权。
- Git 以 rev-parse 的 show-toplevel、absolute-git-dir、show-object-format 三项与选中根核对，解析器识别 sha1 和 sha256，S 只验 sha1。status --porcelain=v1 -z、diff 与 diff --cached、log 的完整 ID、有序父、标题组成动态页。固定端经 cat-file 和树内容验证。状态非原子，空仓、分支和游离展示待 LL-49。拒绝仅凭退出码判空仓。非零退出无可用结果，格式错 Invalid，身份不符停用，不能把无权限解释成干净。
- RFO 逐项对读上游 reader.rs、reader/objects.rs、reader/capture.rs 及本地 [libra](../crates/libraline-adapter/src/libra.rs)、[capture](../crates/libraline-adapter/src/capture.rs)。成功退出 0，version=1、algorithm=blake3、args 顺序原样回显、repo 为唯一 ID、data 按操作解码。读前后核对布局、身份。失败入口返回 1，无结构化错误原因，不能推断忙、未采集或不存在。仅松散对象，完整小写非零 64 位十六进制 ID。

| RFO 参数顺序 | data 的含义 |
| --- | --- |
| describe | fixed 为真，仅说明固定对象入口 |
| commit repo oid | tree 与有序 parents |
| diff repo base tip | 最多 100 项，标准 Base64 原路径，before 和 after 为 null 或 mode、oid |
| sessions repo | best_effort 及 rows，最多首屏 100，id、time、revision |
| checkpoints repo session | 同类页，增加 session、可空 parent、tree、traces。不能据 parent 推断创作关系 |

## 正式 U 缺口及阻塞

Libra 维护者提供独立审查的正式 redb 只读构建、源码提交、支持平台、安装根、签名和摘要、按版本固定的 argv 与响应样例、退出码字典、无写尝试及锁冲突实测。LibraLine 维护者逐操作复验再纳入清单。当前没有可依赖的 U 命令名、字段拼写和错误码，以下仅为所需语义。不得试探可写 CLI 或直接打开源数据库。

| 操作 | 必需输入、输出与一致性证明 | 未交付时 |
| --- | --- | --- |
| 诊断与识别 | 空目录验证版本，选定根返回协议、操作、请求回显、唯一仓 ID、redb、算法及读代次。后续带预期身份 | LL-48 仅可验诊断降级。LL-50–52 正式读阻塞 |
| 状态与历史 | 分支或游离或空、完整 HEAD、工作区、脏状态、上限 20、有序父、部分标志，前后复核代次 | LL-50 真仓页阻塞 |
| 固定提交及差异 | 完整 ID 或有序两端，验证对象类型与内容、原始路径、模式、前后 ID，超过 100 整次拒绝 | LL-51、LL-47 实读及 LL-54 完整对照阻塞 |
| 会话与明确关联 | 提交、会话、检查点及来源版本，关系类型、范围、完整性、采集状态，最多 100 项 | LL-52、T10 完整链阻塞 |

错误必须可区分未支持、拒绝、忙、需修复、身份变化、缺件、超时、不完整与格式错。未知值拒绝，不自动重试或修锁。LL-53 的真实路径、LL-55 和 LL-56 整体通过均依赖 U。任何变化先撤销受影响的工具与绑定，冻结交付，移除资格后重新验证。

## 输入、授权和恢复

S 的 A/B/C 与任务角色、初始修订、绑定代次和正反关系按 JSON 固定。沿用[三场景](../tests/fixtures/evidence/case.json)，实际 ID、工作区世代每次新建，按角色映射，三时点内固定，B/C 内容相同且绑定独立。C 不得取得 A/B 内容或额外计数。禁止字段按实际值检查。旧会话样本只能验证父关系，显式关系正例必须由独立真值与正式 U 一起证明。测试 JSON 不参与运行时信任。

P 未登记。本人须指定两个不同 ID 的既有低敏 redb 仓和独立 Git、授权时段、只读操作及本地清单范围、至少一组已知关联。范围不足记缺测。只在本机临时 Note 查看，禁止向 Agent 或评审方提供原始资料。撤销时锁定、结束请求与授权、关闭临时库、复核来源、清理测试副本。本人撤回或清单异常立即停用，不修复原仓。

复核时在 tests/fixtures/local 运行 `shasum -a 256 -c SHA256SUMS`，另核对 case_sha256 和原始场景。R 本次仅静态核对，无临时仓、导出、连接或输入源变更。
