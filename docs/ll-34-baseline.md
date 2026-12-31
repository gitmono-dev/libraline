# LL-34 · 双仓样本与只读能力基线

2026-12-31 UTC · macOS arm64 · [四期计划](plan-20261231-repository-evidence.md) 基线 908c605。只验收探测与封样，不启用生产读取。

## 复现

在 macOS 和 Xcode 下用受信 PATH 指向 Libra 0.30.812 stable。实测二进制 SHA-256 为 `3f1f094627b521f7284ddfed0967344e50b3fba38ae4c224cf641d954c2384ea`，与当时安装文件相同，使用签名校验通过的独立副本。Git 为 Xcode 2.54.0 (Apple Git-157)。同版本不同构建须重新测。Libra 仓使用该程序的默认后端，本构建显式要求 redb 初始化返回 129，未编入该特性。LibraLine 工作区仍用 redb。

```sh
cd tests/fixtures/evidence
shasum -a 256 -c SHA256SUMS
python3 -B probe.py
/usr/bin/log show --last 1m --style compact --predicate 'eventMessage CONTAINS "ll34-probe-" AND eventMessage CONTAINS "deny(1)"'
```

脚本只用于本机合成数据。随机临时目录、独立 HOME、清空环境、禁网。构造阶段允许写临时目录，先建两个真实仓各两次提交，再将 B 的文件完整复制到 C，保留对象号。一次导入本轮生成的四行合成 Codex 数据，不安装钩子。读阶段只允许写 scratch 与空设备，只允许执行选定程序本身。禁止访问其他仓正文。按相对路径、类型与权限、链接目标和文件内容校验前后清单，临时树退出自动删除。脚本断言验证输出，不以脚本退出成功替代系统日志复核。日志可能合并或遗漏事件，不能证明无尝试。

## 本轮结果

两次连续完整运行均返回 0。A、B、C 前后清单逐仓相同。合计观察到源库写权限请求被拒 56 条、对象索引修复锁 18 条、采集库 4 条、创建采集目录 2 条、维护锁 2 条。含故意拒绝用例，计数仅为本次日志行数。另按进程对照确认常规 log、show、diff、会话、检查点与身份读取也有写权限请求。文件未改动，仍按 T1 禁用这些组合。无放宽写权限的回退。Git 两项未见源写拒绝，仍需 LL-37/38 做完整边界验证。

| 能力 | 实测与诊断 | 启用条件 |
| --- | --- | --- |
| F1 | Libra 全部使用 `--offline --json=compact`。config get 请求维护锁失败 128。config --default '' libra.repoid 返回 local、default_applied=false、非空原生 ID。rev-parse --show-object-format 返回 blake3。status 在受限目录返回 0 但 complete=false 且 io_blocked 非空 | 原生 ID、仓根和算法必须各自核对。无写尝试的读取入口复测前保持关闭。状态不能报告干净 |
| F2 | log -2 有完整父子 ID，op log 显示操作元数据。未证实完整 Change 版本和因果 | 需要明确的 revision、操作关联和稳定分页，不能从相邻日志推断 |
| F3 | 无采集时 session list 失败 128，不能创建目录。导入后 session show 有 stopped 和 as_of_checkpoint，checkpoint list 有匹配的 session_id、checkpoint_id、parent_commit 和范围。所读字段未命中合成私密正文。返回可含本机目录 | 仅合成观测，须白名单投影和真实修订。无采集证明不足时显示读取失败。不能凭 ID 和同秒时间证明最新 |
| F4 | 未发现已验证的运行与产物只读契约 | unavailable，另验 manifest、缺件及恢复后再开启 |
| F5 | facts describe 返回 129。列表提供 next_cursor，未证实跨页 token | best_effort，不能据此同步删除。重测变更中分页 |
| F6 | Libra show 完整 ID 与 diff 老新 ID 返回预期两行，仍有写权限尝试。Git rev-parse 与 diff-tree -r -z 取回相同对象号及预期路径 | 分别复测固定对象、原始路径、越界和无写入，逐项开通 |

空 PATH 和旧版本标识为合成拒绝对照，未启动旧应用。真实禁读返回非零。上游最小缺口为不申请源写权限、不创建锁或迁移的只读身份、对象、会话与检查点入口，附准确可用性和版本。重测沿用本样本及 T1，不能仅凭机器输出成功启用。未取得可信的旧 Episode 金样，旧语义比对标未测。case.json 中 capture 仅是本次合成数据的预期，不作为旧实现结果。

## LL-45 封样

[case.json](../tests/fixtures/evidence/case.json) SHA-256 为 `eae1ad508c21b04c85652c1f1ea5c51a71cf0763092fd04ec5108b48c240a3ed`。三组各用 v1 和 v2 作为同一 ADR 的两个选段版本，未选区放入私密哨兵。按 initial、replace、withdraw 顺序固定两仓 first → second，不再推进。每次按对应阶段的 current 和 next 判题，review 中 affected 展开为场景对应提案，stable 始终不受影响。撤回时本人仍能回查，B/C 无权，接收端不得再收到规则和下一步。每轮动态记录的真实 ID 只用于本人核对，接收端另查实际 ID、路径和禁止字段零泄露。两条路径各九格，交替先后，逐格全对，超 120 秒判负。计时、重复录入及收益阈值按计划 T12，未执行对照。

### 首轮反馈复验

[新增一次观测](../tests/fixtures/evidence/observation.txt) 记录子命令退出码和逐仓前后 SHA-256。脚本整体为 0。第一对 A 属于导入前，其后依次为导入后的 A、B 和同内容的独立副本 C。禁读 log 返回 128。两次 config 依次为 get 与带空默认值的查询。两次成功 agent 依次为 session show 与 checkpoint list。每轮重新生成仓身份、提交时间和采集 ID，仅在同一轮内比较摘要。旧格式以真实 checkpoint 页变换出 schema_version=0 和缺失版本/游标的两个合成负例，同一分页检查拒绝两者，不代表已经读取旧仓。前文日志计数对应此前两次运行，不含本次。

## LL-39 · redb 限定复测

2026-12-31 UTC。用户另行授权 Libra 上游 RFO-01 仅做 redb 只读入口。LL-34 的安装版调查保留原样。该入口使用 Libra 基线 797ba1a119885517200bae8cd44ebbc300b69fe5、仅 storage-redb、redb 5.0.1、macOS arm64 和协议 v1。它是隔离验收使用的独立 example。常规构建关闭 Libra 读取，不寻找 PATH 或启动常规 Libra。普通 Git 与本地 Note 不依赖该入口。

- F1 仅在编译时一起固定 LL_FACTS_EXE 绝对路径、LL_FACTS_SHA256 程序摘要、LL_FACTS_FIXTURE 隔离合成仓根时启用。本人仍须显式选中该目录。核验原生 repo-rb06、blake3、已终结的同代双库和每次请求回显。未授权用户库、外部对象库与链接工作树不在许可内。
- F2/F6 两个完整提交 ID 和整体文件变化可用。合成仓由上游原生 redb 初始化器预置，generation 1，基础文件 policy 两版，固定两端 13e6f533834c82a53476b6c46fa48724793647a3790ac9f238a1943788b3200d 和 0657841988601cac8bfdcf48a4c6fe7649677027a53c392db8d4b365288b56b7。核对真实进程返回的有序父、原路径字节、模式和两侧对象 ID。损坏、错仓、错类型及缺库拒绝。支持松散对象，整树最多 100 项变化。行级、pack、工作区状态、历史列表、Change 修订与 Operation 因果都未开放。amend、rebase 和隐藏版测试仅为合成降级检查，不从历史猜测第二版。
- F5 不接受分页游标，不承诺全集和同步。201 条同秒记录仅在 redb 采集样本验证有序首 100 条。F7 未启用。未实测的用户仓组合保持关闭。

在上述隔离环境内提供 LL_BASE 和 LL_TIP 两个真值，执行 cargo test --locked --offline -p libraline-adapter real_redb_commit_and_diff -- --ignored。该实测与普通工作区全套测试分列。上游候选程序 SHA-256 为 8622b9cc9062f12a8db9ee1db2ae7d6ad2785d5a9c3cea85777176066e4f9407。首轮首屏实测与每次查询前后清单核对详见上游 RFO-01。禁止将本次许可用于真实用户仓。

### LL-40 · RFO v1 采集投影

- F3 在 LL-39 相同的隔离 redb 样本上运行 cargo test --offline --locked -p libraline-adapter -p libraline-service real_redb -- --ignored。session01 与其唯一检查点分别固定，逐条复读，清空后重建逐字段相同。绑定包含原生仓键与本机登记，类型与稳定键由 Target 区分，ProjectionV1 覆盖来源时间、修订、归属和许可字段。没有父项保持未知。撤权、过期或重新读取失败后不再展示。上游另验 erase、prune 和 201 条同秒首屏。无连续快照，不提供游标、全集或删除推断。
- 替身测试覆盖同秒恢复、迟到及同键修改、错误归属、空页、重复项、游标重放与错误完整性声明。F4 的 review、investigate、manifest 和 findings 分开标记不支持。缺件、恢复、外来游标均作协议拒绝测试，不声称可读取运行。旧样本的停止状态、原生采集范围没有投影，时间不补因果。旧 Memory、FTS 不参与读取。缺可信旧实现输出，旧版语义等价未测，不作为兼容结论。
