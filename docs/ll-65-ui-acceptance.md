# LL-65 · macOS 写作界面对照

2026-12-31 UTC。[验收计划](plan-20261231-roam-ui-alignment.md) · [原版基线](ll-57-ui-baseline.md) · [桌面操作](../crates/libraline-desktop/README.md)

**结论为保留待验证。** 源码包含候选界面，直接从当前源码构建即可看到。保留原有安装，不切换分发默认版本，不发布。这里只对照计划中已测的 Roam 样式和本地交互约定。「今天」仍是任务视图，不会生成每日写作页。第五阶段的正式只读产物与真实仓试点继续[待验证](ll-56-acceptance.md)。

## 冻结点与命令

A 为 372b70e740409f533ccbd9f0f414cf1ae9d342eb0a193783e92a18e3c4a6df31，B 为 14ecd3ad99965be74c41bb76d2d207919fc76f9dd9c08d7ffae4bf819f01deea。macOS 27.2.1 arm64，Xcode 27.3，离线锁定依赖，独立 HOME 和构建目录。测试包仅用合成工作区，sandbox-exec 禁网并排除开发仓库路径。未向审核方发送用户文档或原图。

| 检查 | B 结果 |
| --- | --- |
| cargo test --locked -p libraline-desktop | 110 通过，0 失败，1 忽略。A 为 96 通过、1 忽略 |
| cargo test --locked --workspace | 301 通过，0 失败，7 忽略。仅计顶层测试目标，从汇总的 306 中扣除服务层 4 条和存储层 1 条子进程结果 |
| cargo clippy --locked -p libraline-desktop --all-targets -- -D warnings | 通过 |
| cargo build --release --locked -p libraline-desktop | 通过。签名前主程序 SHA-256 为 fe67e03b8d7639802d83a81b9c5b47c82ef8f6e4a19ac5904dcb0c7c921edd8e |
| sh crates/libraline-desktop/package-mac.sh release | 本地临时签名及严格校验通过。主程序 SHA-256 为 24cf7796b47eab17b91418feb2fc0a3fe1aed135ad305f229a2812b72984bf7d，MCP 为 96baa1a7a1dcd5efd2a210139671e2d10b73cf3e9ab52c3366a75562c6dc491e |

七个忽略项包含桌面的 ll44_native_readers，另有 real_redb_capture、real_redb_commit_and_diff、real_redb_episode_rebuild、pinned_hosts、cross_recall_limit_is_applied_after_selection、ll47_pairs。分别依赖专用读端或样本、固定客户端、物理桥接边界和获批提供方。未计为通过。

## 几何与交互

三种尺寸均以内容区左上角为原点，单位为逻辑点。A、B 独立副本用 GPUI TestAppContext 绘制两帧，通过临时选择器、BlockBounds 和 CaretBounds 测量。B 的原生窗口另以 2× 截图抽查，宽 1150，含系统标题栏高 792。未取得原生 1× 或另外两种原生宽度。模拟布局数据不能证明所有字形或系统浮窗位置。

| 宽 × 高 | A 日期 x,y 及宽 | B 日期 x,y 及宽 | B 标题外框 x、宽 | A → B 正文根行首 x | B 子行首 x |
| --- | --- | --- | --- | --- | --- |
| 1745 × 987 | 32,70.5 · 1681 | 514.5,81 · 716 | 472.5、800 | 76 → 527.67 | 554.67 |
| 1150 × 760 | 32,70.5 · 1086 | 217,81 · 716 | 175、800 | 76 → 230.17 | 257.17 |
| 680 × 700 | 32,70.5 · 616 | 42,81 · 596 | 0、680 | 76 → 55.17 | 82.17 |

B 根行首按实测子行首减 27 计算，1150 宽另有四级实测。相对宽屏基准和窄屏公式，日期位置偏差 0，正文 x 约 +0.17。A 无独立编辑标题。日期行高 22.5 → 45，「今天」起点 y 为 93 → 158。单栏顶栏高 45，文档标题 y 为 81。十个「中文 Ab😀」普通块的首行 y 为 65.17 → 158，文字框高 24.22 → 21，相邻起点差 29.55 → 28，首尾间距 265.97 → 252。前三层位移 26.67 → 27，随后四级每级约 5.33，再深以层级提示补充。60 层和多行见 outline_deep_zoom_hit、wrapped_outline_keeps_all_lines。

A 为原生列表字形，未测直径。B 绘制 5 点圆心标记，1150 原生首块约 10 个物理像素宽，中心 x 约 217。字体优先本机 Inter，本机未找到该字体，回退苹方，未对逐字字形做同一性判断。正文 #202B33 白底，圆点 #394B59，侧栏 #182026。按 sRGB 相对亮度抽算，正文 14.44、底部提示 5.79、活动按钮 5.50、选中导航 6.90、选中结果说明 5.22，均超过 4.5。已测侧栏与结果的当前项指示，未逐个验证所有按钮的键盘焦点和所有交互态色对。

### 三次重放的最大操作数

在独立副本用相同三文档、唯一任务和唯一正文词重放，逐次恢复操作起点。一次组合键、一次点击或整段固定文本各计一次。鼠标列中需要输入文本、Esc 或返回键时为混合路径。表中数字不代表真人耗时。

| 路径 | 键盘 A → B | 指针或混合 A → B | B 操作 |
| --- | --- | --- | --- |
| 今天进入任务 | 无直接可比路径 | 1 → 1 | 点任务 |
| 第一份切到第二份 | A 无直接路径 | 1 → 2 | 文档、第二项。键盘可用 ⇧⌘B、↓、回车 |
| 改名取消 | 2 → 2 | 2 → 2 | ⌘R 或点标题，再 Esc |
| 块首改二级标题 | 3 → 3 | 3 → 3 | /、h2、回车，或点命令、输入 h2、点结果 |
| 查唯一正文并返回 | 4 → 4 | 4 → 4 | ⌘F、输入、回车、⌘,。可点查找和命中项 |
| 同文分栏对照后关闭 | 3 → 3 | 3 → 3 | ⌘D、⌘J、⌘W，或分栏、切栏、关栏 |

常态横向文档标签和格式条均为零。切换文档多一次展开，达到计划预算上限。按 ⌘S 或点底部状态手动保存，切库或退出时可逐份保存、全部放弃或取消。

## 矩阵复核

- LL-57～59。reading_column、navigation_focus_and_drafts、navigation_shields_title、calendar_launch_jump_and_switch 覆盖标题、导航、取消和任务跳转。560 点另测收边。日期页导航不写历史。
- LL-60。临时探针在中文、ABC、三个 emoji 的每行首、中、尾点选，再从第一行第一字后拖到第三行第一字后。三块加粗后撤销恢复。另试退格合并该部分跨块选区，首次预期合为一块的断言失败。独立复跑 A、B 均提示 Structure 并保留三块原文。该操作仍不支持。
- LL-61。A 菜单固定顶部。B 在两栏各 19 行的首尾打开，四处离块边均为 4 点，翻页后筛选 h2 执行、撤销、重新打开取消。另测切栏、修订变化和组字，见 slash_in_active_pane、slash_stale_target_cancels、slash_native_input。
- LL-62。临时扩展 click_second_search_page 至 16 个命中，点第二页第十项定位正确。search_references、backlink_same_selection、stale_search_does_not_follow_same_text 分开验证引用、返回与同名重建。
- LL-63。千块样本从 1150 缩到 680，切两次再恢复，双栏选区和锚块相同，两栏偏移差均为 0。另测左右输入撤销、聚焦时删锚并在上方插入十二行、窄屏证据面板及迟到回调，见 split_and_keyboard、zoom_deleted_top_returns_to_successor、compact_panel_protects_editor、ll55_delayed_selection_preserves_split_draft。不同场景分开运行。
- LL-64。disk_inflight_timeout、disk_reconnect_after_full_disk、exchange_pickers_and_dirty_guards 验证超时、失败重试、再次编辑和取消切库。cross_keyboard_lock_preserves_marked_text、today_and_navigation_retain_emergency_lock、cross_desktop_preview_and_stop、ll44_panel_selection_confirmation_and_lock 覆盖组字、今天及导航锁定、跨文档撤回和证据确认。ll55_delayed_selection_preserves_split_draft 运行两个开关的四种组合。另在临时服务测试中使用 cross_fixture，分别正常撤回和注入 fail_end。授权前、预览、授权后、撤回或冻结、重试、锁定六处检查 selectable_cross，B 的记录数为 0、0、1、0、0、0，C 始终为零。服务验证与桌面流程分开计。

## LL-65 · 微信输入法与 R0

隔离签名 B 前台逐键核对进程、可执行路径、窗口、解锁和微信拼音输入源。正文、⌘/、⌘F 各输入 nihao、空格确认，再输入 nihao、Esc 取消。组字下划线分别位于正文、命令浮层和搜索栏，命令及查找显示正在输入。确认及取消后各保留一个「你好」，正文仅从 r1 到 r2，无误命令。窗口身份检查首次遇到额外小窗即停止，限定原窗口号与宽度后继续。输入源前后相同。应用截图未包含独立候选窗，另按授权补测几何。

复用签名哈希相同的 B，空白草稿，仅读两类窗口的几何信息。测试窗口左上角 (352,224)，1150 × 792。微信候选框 484 × 30，逐次输入 nihao 后的屏幕左上角依次为正文第一行 (583,442)、取消并回车后的第二行 (583,470)、第二行命令 (621,511)、查找 (467,344)。扣除窗口原点和 32 点系统标题栏，候选框起点分别为 (231,186)、(231,214)、(269,255)、(115,88)。正文跟随一行正好 28 点，命令与查找移至各自输入框。全部取消后正文仅有两个空块。此时窗口列表仍可读到末次矩形，不能仅凭矩形判定候选框是否隐藏。

B 保存到空目录，重启后 ⌘O 打开并从今天返回，仍为 r2 和「你好」。原版直接包装时窗口无法连接，改用相同原版主程序临时本地签名，签名前后 Mach-O UUID 相同。用 A 打开独立副本核对同一标题、修订和内容，再读另一份合成富文本副本，确认标题、已勾选任务、子块和多行代码。原版未使用 CGEvent。

另用 B 测试进程保存 H2、加粗中文和 emoji、任务、嵌套外链与代码。A 测试进程重开复制的 redb，双方对照磁盘快照，改名取消及查找取消不改文档。完整 Document 调试输出逐字相等，SHA-256 同为 6a7efcf3f4c2e7b0d0dd6873b4ca5bc211059a7f83d141b3779edabe833c79d6，含 ID、顺序、深度、样式、链接和修订。第二组合成样本先保存章节 A，在文档 B 插入指向 A 的页面引用、3 × 4 PNG 和公式，再保存并用 A 版重开副本。按 ID 排序的两份文档及图片表逐字一致，SHA-256 同为 01fba88096d26ed5260c5e670ef61ac02b254f36d375583386a69ee1c58cd275。摘要用于同一对副本内部比较，新建样本会生成不同的 ID。

## 审核和启用边界

LL-57 至 LL-64 的提交依次为 155a41a、ccf4208、e7c9588、76f59d5、ac05759、6b08fd7、9b594f3、14ecd3a。逐卡隔离 Codex 与 agy Gemini Neon 均已通过，对应快照摘要见提交信息。LL-65 的审查回执随本卡提交，整体双审在推送后独立记录。评审通过仅表示实现和证据表述通过审核。未测项保留，暂不给出整体验收通过结论。
