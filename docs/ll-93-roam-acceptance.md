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

## English-only desktop

The user requested English throughout the interface. This supersedes the system language picker and dual-language UI checks for future candidates. Open Graphs and Settings with ⇧⌘, to rename the graph. Use More → Go to date or ⇧⌘B for navigation. Text input, search and IME support remain multilingual. The original graph schema, Markdown export format and existing user content are unchanged.

- With a temporary HOME, locked offline dependencies and synthetic data, 191 desktop tests and 43 core tests passed. One desktop test was ignored. english_settings_ignore_legacy_preference, legacy_preference_survives_default_store_failure and shortcuts_available_without_graph check legacy startup, renaming in Chinese and keyboard access. The previous code opened the v3 and v4 copies and verified both backups and denied delivery.
- A signed Release launched offline in an isolated HOME with a zh-Hans legacy preference. The English Daily Notes screen retained the graph name and sidebar navigation. The window had no Pages or Calendar icons in the toolbar, sidebar footer or editor status strip. The language file was unchanged and the test process exited. This is a startup check only.

操作说明（验收文档）　点击左上角工作区名称，选择 Graphs and Settings 修改工作区名称。工具栏的更多菜单可用 Go to date 跳转日期，侧栏的 All Pages 可查看页面。界面固定为英文，保留中文输入、搜索和已有内容。旧版语言偏好无需删除。

## LL-77 · Save feedback

Watch the dot beside Find while typing. A gray dot means a draft is unsaved or a write is in progress. Hover for details on a narrow screen. Green means the graph has confirmed every edit. If a write fails, open the indicated page, correct the disk issue and press ⌘S. A delayed confirmation is not a reason to submit twice. A daily note shows Return to the active date only when that date leaves the viewport.

输入时观察查找框旁的状态点，窄屏可悬停查看。灰色表示还有草稿或正在写入，绿色表示已确认全部修改。保存失败时打开提示中的页面，排除磁盘问题后按 ⌘S 重试。等待确认时不要重复提交。当前编辑的日记滚出视区后可跳回。

- With offline locked dependencies, a temporary HOME and synthetic graphs, 192 desktop tests passed with one ignored. write_status_tracks_closed_pane_and_duplicate_receipts checks detached state, wide and narrow labels, closing the submitting pane during a paused write, continuing in the other pane, a stale receipt during and after the second save, marked text and title cancellation. autosave_inline_title_and_background_pages, autosave_switch_waits_for_all_pages, autosave_title_ime_body_click_and_quit and disk_reconnect_after_full_disk cover background drafts, graph switching, title input, a failed write, retry and reopening. Native checks remain in LL-93.
- The preceding version reopened closed v3 and v4 graph copies, matched the restored snapshots and backup digests and denied delivery. Roll back the desktop changes only after pending writes settle. Preserve the current graph.

## LL-78 · Find or create

Click Find or press ⌘F. Page titles precede matching blocks. Use ↑↓ or Page Up and Page Down, press Return to jump, and use ⌘, to go back. Click Create page or press ⌘Return to create a unique title. Escape cancels.

点击查找或按 ⌘F，先看标题再看正文路径和片段。方向键选择，翻页键浏览，回车跳转，⌘, 返回。点击新建行或按 ⌘回车创建唯一标题，Esc 取消。

- In an isolated HOME with locked offline dependencies, 195 desktop tests passed with one ignored. search_popover_keeps_editor_in_place checks three cycles in an empty day, a written day and both sides of a split editor using mouse and keyboard at 1150 × 760. The original block row stays within two points after navigation and cancellation. Selection and content are unchanged. search_popover_paging_and_guarded_creation checks 20 hits, two page advances, one move, a jump, stale actions, one new page with Chinese and emoji, empty and duplicate titles. search_snippet_preserves_graphemes verifies both cut points with emoji and combining accents. search_preedit, click_second_search_page, search_thousand, search_paths_jump_back and stale_search_does_not_follow_same_text also passed. Native V2 remains separate.
- The LL-77 source reopened the closed v3 and v4 copies, matched the restored snapshots and backup digests and denied delivery. Reverting the search UI leaves created pages intact.

## LL-79 · Slash commands

Type / at a word boundary for writing commands. Type a keyword such as backup to include graph operations, or open Commands with ⌘/ for the full list. Search View remains a keyword for Find. Choose with ↑↓ and Return or click a row. Escape cancels. Type // for a literal slash.

正文中用 / 打开写作命令。输入关键词仍可找到工作区与协作操作，⌘/ 或工具栏命令按钮显示全部可用项。方向键选中后按回车，或点击一行。Esc 取消，连续两个斜杠输入单个斜杠。

- In an isolated HOME with locked offline dependencies and synthetic pages, 197 desktop tests passed with one ignored. slash_click_visible_rows_and_keyboard checks the 400 × 298 menu with 32-point rows, clicks the first, middle and last visible actions, undoes each and reproduces it with the keyboard. slash_modes_and_stale_mouse_rows checks scope, keyword lookup, Find and stale clicks. slash_in_active_pane, daily_slash_menu_shows_rows_at_the_editor, slash_paging_and_literal_contexts and slash_native_input also passed. Real input method tests remain separate.
- The preceding version reopened both closed v3 and v4 copies, checked restored snapshots and backup digests and denied delivery. Revert only the menu and its action routing to restore the previous menu.

## LL-80 · Block menu

Right-click a bullet or press Shift-F10 on the current block. Choose Focus, Collapse or Expand, Copy block reference, Toggle task or a heading level. A leaf explains why it cannot collapse. Use the arrow keys and Return, or press Escape to cancel.

右击块圆点或在当前块按 Shift-F10。可聚焦、折叠或展开、复制引用、切换任务或设置标题。没有子块时折叠项禁用。方向键和回车选择，Esc 取消。

- In a temporary HOME with synthetic data and offline locked dependencies, 202 desktop tests passed with one ignored. bullet_hit_and_keyboard checks center and ±5 points on both axes, first-character exclusion, fold/expand, heading and undo. bullet_scrolled_right_and_stale targets a depth-60 row in the scrolled right pane, applies a task, undoes it and deletes the target before another action. bullet_mounted_day activates an older mounted date without changing today. bullet_small_window_keyboard_scroll checks scrolling in a 180-point-high window. bullet_ime_and_copy checks cross-block selection preservation, clipboard metadata, text and the reference ID and preserves composition across right-click. These are GPUI events, not native input measurements.
- The preceding version reopened closed v3 and v4 copies, matched snapshots and backup digests, and denied delivery. To roll back, revert the entire LL-80 commit including action handling, drawing and all menu types, then rebuild the desktop. No document migration is needed.

## LL-81 · Settings and hotkeys

Open Settings with ⇧⌘, and select Hotkeys or press ⌘F inside Settings. Search by action. Labels and bindings are read-only. Return to Preferences to apply a graph name. Escape discards unconfirmed changes. The English-only brief replaces the language picker and earlier language switching checks.

按 ⇧⌘, 打开设置，点击 Hotkeys 或在设置中按 ⌘F 查找快捷键。输入中文关键词或英文动作名可筛选英文列表。切回 Preferences 确认工作区名称，按 Esc 放弃未确认的修改。

- With an isolated HOME, locked offline dependencies and synthetic graphs, 204 desktop tests passed with one ignored. hotkeys_filter_keeps_graph_name_separate exercises clicks, ⌘F, a Chinese keyword, English action names, Return and Escape at 680 and 1150 points. hotkeys_without_graph, english_settings_ignore_legacy_preference, controls_keyboard_lock and shortcuts_available_without_graph cover startup without a graph, legacy settings, name editing and emergency access. Native tests remain separate.
- The preceding version reopened the closed v3 and v4 copies, matched the snapshots and backup digests, and denied delivery. The filter is transient. Revert the added section without changing graph settings.

## LL-82 · All Pages

Choose All Pages in the sidebar or More. Filter by title, summary or ID. Click Title, Blocks, Backlinks or Revision to sort. Enter opens the selected page, ⌘, returns, Esc dismisses, and ⇧⌘B still opens the quick switcher. Backlinks counts distinct source blocks linking directly to a page.

从侧栏或更多菜单打开 All Pages。按标题、摘要或 ID 筛选，点击列头切换排序。回车打开，⌘, 返回，Esc 取消。⇧⌘B 保留快速切换。反链数只计算直接链接到页面的不同来源块。

- In an isolated HOME with synthetic graphs and offline locked dependencies, 206 desktop tests passed with one ignored. all_pages_v3_table checks both entries at 680 and 1150 points, placeholder exclusion, saved station and guide IDs, two sources despite a repeated link and a plain mention, empty search, mouse and keyboard navigation, return, cancellation and a changed draft. controls_keyboard checks toolbar and switcher focus. pages_projection_order checks 1,000 distinct synthetic page IDs, both directions for every column, raw A/a/a/岸 order, decomposed accents, stable ties, duplicate links and excluded block references against independent expected sequences.
- The preceding version reopened closed v3 and v4 copies, matched snapshots and backup digests, and denied delivery. To roll back, revert LL-82 and rebuild. No persistent table or schema change.

## LL-83 · Open a reference beside its source

Shift-click a resolved page or block reference. Use ⌘J to switch sides, ⌘, to go back one step, and ⌘W to leave the preview. At widths below 728 points only the active pane is shown. Returning to Daily Notes restores the stream.

按住 Shift 点击已解析的页或块引用，⌘J 换栏，⌘, 返回一步，⌘W 退出旁览。窄屏只显示当前栏，放宽恢复。日记旁览返回时恢复连续流。

- Isolated HOME, synthetic data, locked offline dependencies. 209 desktop tests passed with one ignored. paired_reference_returns checks Shift-click on native page and block boxes, 727/728/1160 points, A→B→C, return to the original split, wind text, independent edits, immediate switching and closing, then autosave receipts and three complete documents after reopening redb. paired_reference_same_document checks shared edits and undo. paired_reference_daily checks day, stream top, offset, selection and document after return. These are GPUI events.
- The preceding desktop sources passed the service check on closed v3 and v4 copies with matching snapshots and backup digests and denied delivery. Revert the complete LL-83 change and rebuild to restore single-target navigation. No schema change.

## LL-84 · Linked References

Expand Linked References below the active page or single day, then click a source block to see its original context. Use ⌘, to return. Block backlinks remain separate. The scrolling Daily Notes feed does not expand each day's sources.

在活动页或单日下方展开 Linked References。按来源页分组，点击来源块跳回原位置，⌘, 返回。块反链保留原有命令，连续日记不逐日展开。

- In a temporary HOME with synthetic data and offline locked dependencies, 211 desktop tests passed with one ignored. linked_sources_single_day_self covers a repeated self-link and the boundary between one day and the continuous feed. linked_sources_v3 checks two exact source IDs in document order, a repeated page reference, parent path, plain mention exclusion, separate block backlink, click and return, dynamic title with preserved alias and unchanged source, stale results after rename and block deletion and after undo, and collapse.
- The preceding version reopened closed v3 and v4 snapshots, verified backup digests and denied delivery. Revert LL-84 and rebuild to remove the transient drawer. No stored index or schema change.

## LL-85 · Link one unlinked mention

Expand Linked References. Review the source, block, grapheme range and target ID under Unlinked References. Click Link, then Confirm link to change only that occurrence. The editor opens its source for inspection. Undo with ⌘Z and return with ⌘,. Wait for autosave before retrying.

展开 Linked References，在 Unlinked References 里核对来源、块、字素范围和目标 ID。先选 Link，再点 Confirm link，只转换这一处。打开来源后可用 ⌘Z 撤销，⌘, 返回。待自动保存回执后再试。

- In an isolated HOME on synthetic graphs with locked offline dependencies, 214 desktop tests passed with one ignored. mention_one_at_a_time verifies the V3 A/B/C source IDs, a nested plain mention, failed and dirty save guards, two explicit clicks, native link and surrounding text, exact undo, stale rename, retry and redb reopen. mention_url_boundaries covers scheme-relative paths, data URIs, adjacent punctuation and 10,000 matches. mention_ranges_and_exclusions checks two occurrences, combining characters, split and styled runs, code, URL, formula, image and native link exclusions.
- The preceding version reopened closed v3/v4 snapshots, matched backup digests and denied delivery. Roll back the interface by reverting LL-85 and rebuilding. Existing links use the ordinary page reference format.

Address boundaries for plain prose are heuristic. Marked links are always excluded. Unmarked addresses recognize scheme://, //, www., common scheme prefixes and ASCII mailboxes with dotted domains. An ideographic full stop separates prose after an unwrapped bare address when no further path, query, fragment or escape follows. Query strings and fragments keep punctuation up to whitespace, markup or a closing wrapper. Put spaces around ambiguous addresses or use an explicit link to identify its exact extent. Each preview page shows up to 50 matches.

## LL-86 · Insert a date

Use /Insert date to pick a local day, or /Insert today, /Insert yesterday or /Insert tomorrow. Confirm saving an uncommitted target with Enter. Esc cancels insertion. A save already submitted can still complete. Go to date, Today and Schedule remain separate.

用 /Insert date 选日期，或用 /Insert today、/Insert yesterday、/Insert tomorrow。目标尚未保存时按回车确认写入整篇日记。Esc 取消插入，已提交的写入仍可完成。跳转日期、今天任务和安排日期各自独立。

- Isolated synthetic graphs, locked offline build. 217 desktop tests passed with one ignored. insert_date_relative covered New Year and leap day. insert_date_picker verified cancellation, ordinary same-date title, first blank edit and repeated insertion between A and B using the same native ID. insert_date_cancel_saved_target, daily_links_cancel_inflight and daily_links_save_source_changed verified cancellation during a write (including a missing source day), target retention and moved carets. daily_home_empty_and_navigation verified /daily still opens Daily Notes.
- Previous build reopened closed v3/v4 snapshots, matched backup digests and denied delivery. Revert LL-86 and rebuild to remove the commands. Existing page links remain intact.

## LL-87 · Focus mode

Run Focus mode from ⌘/ or the slash menu. The sidebar and ordinary toolbar disappear. Finish composition and dismiss popovers before pressing Esc to exit. The exit control, save warnings and emergency lock remain available.

使用 ⌘/ 搜索 Focus mode 或专注。先结束组字、关闭浮层，再按 Esc、点击退出提示或重新执行命令。专注期间仍可紧急锁定，写入异常继续显示。

- Isolated synthetic graphs, locked offline build. 220 desktop tests passed, one ignored. focus_writing_daily verified English and Chinese command queries, search before exit, click at 680 pt, expanded and collapsed sidebar preferences, retained failure and the daily caret. focus_writing_scroll checked the same block and less than two points of drift in a 140-row document. focus_writing_lock_and_preedit exercised an active grant, emergency keyboard lock and marked text.
- Previous build reopened closed v3/v4 snapshots, matched backup digests and denied delivery. Restart to clear focus mode. Revert LL-87 and rebuild to remove it.

## LL-88 · Page filters

Click the funnel on a page or an individual daily note. Click a linked page to include it or Shift-click to exclude its branch. Context rows show the ancestors of a match. Clear & close or Esc returns to the original selection.

普通页或单日日记点漏斗，单击包含、Shift 单击排除整个分支。Context 仅显示命中行的祖先。点击清空并关闭或按 Esc 返回原光标。

- Locked, offline synthetic V3 fixture. 44 core tests passed. filter_paths_v3 checked the five-row answer, zero results, unresolved targets and exclusion priority. 221 desktop tests passed with one ignored. filter_page_click_v3 used real GPUI click dispatch on the funnel and the resolved IDs, matched rows a,c with b as context, then none, then d,e. Document, selection, fold state, history and saved revision were unchanged after closing.
- The preceding build reopened the closed v3/v4 snapshots, matched backup digests and denied delivery. No stored filter state. Revert LL-88 and rebuild to remove the view.

## LL-89 · Temporary queries

Use ⌘/ → Query pages. Pick pages with AND, OR or AND NOT. After choosing P, start AND (OR) with Q, then add R with OR for P AND (Q OR R). OR extends the last positive group. For (P OR Q) AND (R OR S), select P, OR Q, AND R, OR S. Click a selected page to remove it. Click a result to open its block, then ⌘, to go back. Esc closes the query. Up to eight pages and the first 200 matches are shown.

用 ⌘/ 搜索 Query pages。按 AND 选 P，再按 AND (OR) 选 Q，并用 OR 添加 R。OR 扩展末组，多组间取交集。重复点击页面可移除，点击结果定位到块，⌘, 返回。Esc 丢弃临时条件。最多八项，显示前 200 条。

- Locked offline synthetic workspace. 45 core tests passed. query_pages_v3 compared ordered document and block IDs for all four expressions, empty intersection, extra sibling, invalid targets, capacity and truncation. 223 desktop tests passed with one ignored. query_pages_builder_bounds verified operator and size limits. query_pages_temporary clicked the group and result controls, located row c, then returned to the original caret with the same document.
- Previous build reopened closed v3/v4 snapshots, matched backup digests and denied delivery. Revert LL-89 and rebuild. No query data is persisted.

## LL-90 · Local graph

Open Graph Overview and scroll the top controls to Local graph. Search for a page, then Set center to include a second page. Toggle Hide daily notes or Linked only. In and Out cycle independently from 0 to 5. All nodes clears the centers and structural filters. Click a local result to open the original, then ⌘, to go back.

在 Graph Overview 顶栏横向滚到 Local graph，从当前页进入局部图；按标题搜索并用 Set center 选择第二中心。In 和 Out 分别在 0 至 5 层循环。All nodes 清除中心与图过滤，点击节点打开原文，⌘, 返回。

- Locked offline synthetic graphs. 225 desktop tests passed with one ignored. local_graph_v3_and_limits checked A,B,C,J,K, correct directional reachability, journal filtering, isolated centers, center priority, zoom and 505 distinct nodes with 3,535 edges capped at 500 and 2,000. local_graph_navigation checked 0 outgoing hops, pinning an adjacent page outside the current depth, reset, opening a local result and returning without changing the document. overview_links_search_and_jump exercised clicking and linked-only behavior.
- Previous build reopened closed v3/v4 snapshots, matched backup digests and denied delivery. Revert LL-90 and rebuild. No new data is stored.

## LL-91 · Preview a block reference

Select a block reference or place the caret beside it. Press ⌘/ and choose Preview reference. Subtree shows the block and its descendants. With path adds the page and ancestors. Children omits the root. Esc closes the preview. Open original jumps to the editable source and ⌘, returns.

选中块引用或把光标放到它旁边，用 ⌘/ 选择 Preview reference。Subtree 看目标与后代，With path 补上页面和祖先，Children 只看后代。Esc 关闭，Open original 打开原文，⌘, 返回。

- Locked offline desktop tests in isolated HOME with synthetic documents. 227 passed with one ignored. preview_block_v3 checked the aliased equipment list and telescope in all three scopes, live changes, a circular label, selection restoration, jump and undo in the target. preview_block_limit checked empty children, stale controls, 201 children capped at 200 and a removed original. The view never creates a block or an Agent payload.
- Previous build reopened closed v3/v4 snapshots, matched backup digests and denied delivery. Revert LL-91 and rebuild to remove the command. There is no new storage format.

## LL-92 · Session templates

In an ordinary page, put the caret on a named parent and choose Mark as template from ⌘/. Put the caret in another paragraph on that page and choose Insert template. Type part of its name, then Enter. The children are copied after the destination subtree. ⌘Z undoes one insertion. Mark a changed definition again. Changing workspaces or restarting clears the list.

普通页面中把光标放在有名称的父块，用 ⌘/ 选择 Mark as template。在同页另一普通段落选择 Insert template，输入部分名称，回车插入所有子项。⌘Z 一次撤销。定义变化后需重新标记，切库及重启清空列表。

- Locked offline synthetic tests in isolated HOME. 228 desktop tests passed with one ignored. template_session_v3 checked name search, rejection inside the definition, two independent copies, styled text, internal and external targets, undo, redo, editing the first copy, stale source rejection and redb reopen. Ten editor tests passed including template_boundaries and template_revalidates_and_nests. They cover 100 descendants and 64 KiB of text, deeper levels, invalid content, protected rows and removed targets.
- The previous build reopened closed v3/v4 snapshots, matched backup digests and denied delivery. Revert LL-92 and rebuild to remove the commands. Inserted blocks remain ordinary document content.

## LL-93 · 验收候选 B

范围为 macOS 本地写作与导航。下列数据来自本轮隔离合成库，不能推断真人节省时间，也不能作为第五阶段真实仓接入的证据。按后续要求，B 界面只用英文，保留中文正文、搜索和输入法。左下角品牌字样、编辑区常驻状态说明、顶栏 Pages 与 Calendar 已移除。页面列表、日期跳转、保存告警和锁定入口保留。两种界面语言的测试结果仅适用于 A。

- English. Open Daily Notes, use ⌘F to find a block and ⌘, to return. Shift-click a reference for a second pane. For a read-only view choose Preview reference from ⌘/. To leave Focus mode, close popovers and press Esc.
- 中文操作。打开 Daily Notes 后用 ⌘F 查找块，⌘, 返回。按住 Shift 点引用可在另一栏打开。只读预览从 ⌘/ 选择 Preview reference，专注写作时先收起浮层再按 Esc 退出。

### 冻结与复查

产品提交 `79ca041dcda11577c012bbffdb281f74d6760d879da068935c01024a7e34a95e`。交接只改文档。LL-75 到 LL-92 和英文专项共 19 份独立审查输入及两路原始结论摘要见库外 receipts.json，完整提交逐一对应。逐卡操作、可撤销范围和退回上版的结果见上文。基线及计时定义见 [LL-75](ll-75-roam-baseline.md)。

| B 的 SHA-256 对象 | 摘要 |
| --- | --- |
| sources，102 个 Rust 与 Cargo 文件 | d99819531c58c59e0b9873d3de25e11c3d6bfeaedab6d4d26642d96b980d50bd |
| full，150 个文件，沿用 A 的范围 | 15f472d1ec7941d2d6e79601f162cb32eb322e52b08e0d074a6ae8efb033a1f4 |
| Cargo.lock | aeb2bdda326d1cc9750961cf262e95ff06cd643ddcdc529f0d16916780134ae9 |
| 普通 Release，与安装版逐字节一致 | 1bfcd679e0cc318a0caaf15eff1d06ca50a7acd5edb347ddce0d22412d188de7 |
| 统一实机测量 Release | 11d49e9e192cdbe23c1fd6147bab8381b1969ceec7f606b4252aca7fe20acd02 |
| 两包 libraline-mcp | 96baa1a7a1dcd5efd2a210139671e2d10b73cf3e9ab52c3366a75562c6dc491e |
| seed-hashes，含 A 的独立 depth=60 种子 | e9ee000e49410ddb6533d0c9306706852ed467d9a8b6e3831b13626355248ac5 |
| receipts.json | c145d0dd1e6908499220eb1d0af8d8337610076c513ca62777e9817042d9c429 |

本机归档 ll-writing.GWd1Vda3/b97。macOS 27.2.1 (26B131)，Apple M4 Max，Retina 2×。两包均在独立副本用 `sh crates/libraline-desktop/package-mac.sh release` 构建并以 codesign 严格校验。普通安装包未用于计时。复查时在 frozen 中执行 `shasum -a 256 -c ../full`，在归档根核对 seed-hashes。相对 A 的锁文件仅移除桌面直接依赖 sys-locale，探针删掉已移除的语言初始化调用，位于开始计时前。Metal 回调、滚动填充核验、时间边界和样本沿用 A。每次启动复核种子并复制到全新 HOME，禁止联网与访问项目、真实工作区和用户文稿。系统时间未改。微信输入法与按键只作用于本轮隔离测量包。

- 两个包的标识都是 dev.gitmono.libraline，ad hoc 签名，无 Team ID。普通及测量包的 CandidateCDHashFull 分别为 `b1a3a2eefe4ecf78427c104dbf380d2ab05b590bbe7c38a04417952849f64ad9`、`4a120dc060bb3d7c1753aa3ad794c505a0397c141fd662e890b553e69cd2ef52`。AppKit 实查未列 Inter，系统字体 .AppleSystemUIFont，另有 PingFangSC-Regular、Menlo-Regular。A 的公式字体资源清单 saved-font-hashes 摘要为 `588605a65247500159cbcf61411050fc316ead780c27216fdf66b4bb57068a43`，已复核。
- probe-index 为 `289da3f9e4854ea88c204a4f2da432813a7391c0099b4098bf1a17841ea085ad`。逐文件对比 A，只有 probe/run 移除计时前的语言加载，probe/build 另加 touch 刷新两个源文件的编译时间戳。测量代码在全套 B 采集前固定。签名包身份以可执行文件摘要为准。
- helpers93 为 `6b29f9aae0086b14d90f831cb0f6b6c8a2d5cae68e2ad9ddcc11ebab9da13713`。库外追加断言与产品测试分别统计，不能直接在仓库按下列新增名称筛选。每项从干净副本重建，隔离 HOME，离线锁定依赖。先在归档根按 SHA-256 逐项核验 helpers93 和 probe-index。
- reopenB 在服务层 policy/tests.rs 末尾加 read.rs、verifyClosed.rs、saved-depth.rs，分别运行 writing_check_keys、writing_verify_closed_views、writing_depth_check。桌面 tests.rs 追加 dates.rs 与 saved-history.rs 后过滤 writing_，从 229 增至 232 个测试，8 通过、224 被过滤。edge-run 在独立副本仅加 edges93.rs，aliases-run 由 aliases.py 生成 aliases.rs、overview93.rs、query93.rs 并分别追加到桌面 tests.rs、ui/overview.rs、核心 graph.rs。日志见 logs/edges222、logs/alias93。
- pair-extra.rs 追加到服务层 policy/tests.rs，W75 指向内含 frozen 的合成目录，w75_closed_pair 写出 pairs 下的关闭副本。writing_reopen_closed_pair 从 PAIR 读副本，B 检查 A 时含终止授权断言。回退则用 saved-rollback.rs 单独追加到 A 与 LL-92，读取 B 的 check/pairs。均为测试副本，未加入签名程序或 V5 根测试计数。

### V1 布局与视觉

按窗口内容区量，截图扣掉标题栏 64 个物理像素，再除以 2。五种宽度下逐一保留日记、普通页、查找、命令、设置和分栏原图。复查像素用 pixelsB.py。布局常量与实际文字墨迹分开记录。

- 顶栏 45，标题 36/45，正文 14/21。普通页和日记标题框从 y=81 开始，首行 y=158，标题墨迹从 y=90 开始。1150、1745 宽的根圆点中心 x 分别为 329.5、627，左栏 225，正文宽 716，居中误差 0。680、727、728 单栏根圆点 x=42，首字墨迹在其右 13.5。727 分栏只见活动栏，728 分栏的两组圆点左缘墨迹从 x=17.5、386 开始，布局宽 360+8+360，窄栏内距 20。
- geometry 截图中四级圆点中心从 (329.5,168.5) 到 (410.5,252.5)，相邻缩进 27、节距 28。bullet_hit_and_keyboard 在 GPUI 中右击中心及上下左右偏 5 均打开同一菜单，偏右 14 的首字未打开。画布、正文、左栏、圆点使用 #FFFFFF、#202B33、#182026、#394B59，色彩配置下左栏、圆点像素为 #1A2025、#3D4B58。字体沿用 A 的回退环境，代码用 Menlo。
- 命令框 y=183 至 481，400×298，距行底 4，首行选区 390×32。1150 打开菜单、悬停及开关查找后，标题和圆点像素区域相同。选中色 #D6DADE，悬停 #E9EDF0。键盘测试 F6、Tab、Shift+Tab、Esc、查找、命令与设置均已留图。系统输入源切换徽标可短暂覆盖局部内容。

| 手册 | 边框与阴影 | 留白与层级 | 保留的差异 |
| --- | --- | --- | --- |
| 02 | 顶栏胶囊下有浅边白色浮层及外阴影 | 覆盖在正文上，标题和块保留 | 单独的输入行和 Esc，标题先于块结果，不含云端预览 |
| 16 | 细边、白底和投影，灰色选中行 | 列表靠光标，边缘内留 5 点，右列显示快捷键 | 前三项为 TODO、页面引用、块引用，后续只列本地命令 |
| 32 | 深色双栏和遮罩，输入框描边 | 左列分类，右侧内容与底部操作分层 | 仅 Preferences 与 Hotkeys，保留图名确认，不提供账户或云端同步设置 |

补充实机见 B-hit 系列。在 1150 内容区首块中心及上下左右偏 5 点分别右击，五次均见菜单，无法折叠的单块显示 Collapse · No children。右偏 14 点未打开菜单。728 的 B-sideA、B-sideB、B-findSplit 与 B-back 显示命令和查找边框在活动栏内，另一栏保持原位。680 编辑长标题，在输入 64 个 a 后，⌘←、⌘→、b 可见最后一行只露出局部，与 A 同类。B-title-scroll 向下、向上、再向下滚动，分别可见完整尾行、首行和完整尾行。滚动可达，自动跟随光标仍有裁切，保留为已知缺陷。

- 命中边界由 ui/block_menu.rs 的两个绝对偏差分别不超过 6.5 决定。库外 GPUI 补测 extra93_edges 核对 x、y 各取 −6.5、0、6.5 的九个组合全部命中，四向偏 6.6 均不命中。extra93_dock 在普通页 680×450 的第九行测到行中心 y=392.5，菜单 y=158～378，选择上侧。在 680×222，正文两侧剩余空间都放不下一行，列表停靠在 y=176～218，按七次下键后第八行 y=186～218 完整可见。见 logs/edges222。另测从日记进入正文后窗口为 187、210 高的场景。130 高的模拟窗口无可定位行，未取得菜单数据，保留在 interrupted，不作为通过依据。
- 长标签规则由 ui.rs 的命令行渲染代码核对。可用宽度低于 56 加名称字符数乘 8 加快捷键字符数乘 7 时不显示快捷键。名称容器允许缩至零并截断，keyboard 使用完整名称。按字符数估算，不能保证每种字形的像素宽度，未做 VoiceOver 朗读验证。

shared_writing_toolbar 在五个宽度对日记和普通页各切换三轮，搜索胶囊位置一致。B-728-en-split 只见一排顶栏。非颜色提示包括锁定与禁用的文字说明、当前项的图标、未保存时的 Unsaved 和空标题错误文字。实际操作可在 Graphs and Settings 点击 Hotkeys，或在该弹窗内用 ⌘F，ui.rs 的设置分支会调 ShortcutTab(true)。

### V2 输入、焦点与回退

- 五种窗口各三轮。普通页 Harbour 首块开头，⌘R、Esc 取消改名，/、h2、回车应用二级标题，再 ⌘F、alpha、回车、⌘, 返回。按组合键、连续文本、点击、滚动段各一次计，最差分别为 2、3、4 步，均等于 A。1150 加测 ⌘D、⌘J、⌘W，三轮恢复原栏。逐轮断言分别见 logs/checkB 和 checkB.py。728 第一组第 2 轮退出时日志仅收到 9/14 个 KEY，原因未确定。原组三轮均保留于 interrupted。随后在相同包和种子上完整重测三轮，逐轮都是 14/14。按键计数不是人类计时。
- 1150 各三次鼠标与键盘操作。普通页输入标题 a，连续点正文两次只提交一个新修订。日记空日首字 b 后点击历史日，另从历史日进入并输入 a。普通页通过 `((log` 选择一个块引用，⌘/ → Preview reference，每轮均从 r7 进入只读视图，Esc 返回 r7，恢复正文焦点。搜索 bay 在正文上方显示 Create page。分组原图见 B-click、B-preview、B-v2。独立打开 / 后点击窗口内 (410,236) 与 (410,492)，首末完整行都关闭菜单，r1→r2，原图为任务与提案样式。
- 微信拼音在正文、标题、搜索、命令、空日分别输入 nihao，每组取消与确认各自从新副本开始。10 次均有组字和候选窗，注入跨日与过期修订均记录 `INJECT true Err(Stale)`，焦点未被抢走。取消零个「你好」，确认恰好一个，标题、搜索、命令只改相应字段。搜索取消另有两次、命令确认另有一次未出现候选，保留于 interrupted。不能保证刚切换输入源即能组字。
- 单独跟随检查 B-follow-0，正文首尾各输入取消一次，测试窗口 (351,224,1150,792)，候选窗 (694,442,484,30) 移到 (799,442,484,30)，顶缘位于首行下方，正文仍为 r1。标题、查找、命令、空日各自的候选窗左上角为 (681,390)、(969,345)、(705,444)、(694,445)，只读取两类窗口的几何。
- 确认命令检索词后按 Esc、⌘Z、⇧⌘Z、⌘/。q0 从首行加 b 再左移打开菜单，字段一个「你好」，正文零，r2。撤销回到 r3 原文，重做 r4 恢复 b，重开菜单检索词为空。history 在 b 后输入 / 是字面输入，menuHistory 未有正文历史，两组都不作该断言的依据。
- 680 的 depth60 从第 0 块向下移动 60 次，End、b，屏幕可见 Depth 43 至 Depth 60b。混合库的深度只有 59，在首块按 ⌘↓ 后输入 b 仍改首块，不能代替上述用例。连续 110 个 a 后左移插入 b，长词换行。B-extra-ime-en 是组字，B-extra-error-en 为空标题确认时显示错误，B-extra-overflow-en 与 end、start、title 为长标题边界。


实机退出后，writing_check_keys 重开副本逐字核对普通与混合两组各 100 个字符及原首块余文，均为 r101，长词为 r112。writing_verify_closed_views 核对 61 个块的全文与深度、q0 的 r4 正文、64 个 a 加 b 的 r2 标题、三次点击改名的标题与原首块，以及三次预览返回后均为 r7 单块单引用。截图与落盘结果分别核对。

**输入源切换补查**　同一隔离包、初始工作区和窗口尺寸，分别在空字段与先填入 abc 后输入 nihao。每处三次，切换后延长至三个 350 ms 等待段。每次查看组字标志、候选窗并截取测试窗口，再在搜索及标题按 Esc，在命令按空格。日志为 logs/fields、logs/FF-*。以下横坐标、纵坐标使用屏幕逻辑点，比较相同窗口原点的独立副本，非拖动中的连续轨迹。

| 输入位置 | 无前缀时左上角 | abc 后左上角 | abc 后编辑行深色墨迹最下点 | 有组字和候选的次数 |
| --- | --- | --- | --- | --- |
| 搜索 | 969,345 | 994,345 | 338 | 3/3 |
| 命令 | 705,444（来自 B-ime-menu-space） | 730,443 | 437 | 1/3 |
| 标题 | 681,390 | 742,395 | 381.5 | 2/3 |

有效组字的位置变化与前缀宽度一致，候选窗在文字下方。命令 FF-menu-0 和 FF-menu-2、标题 FF-title-1 的截图显示普通拉丁字母 nihao，输入源标识仍为微信拼音，但没有任何组字帧或候选窗。与此前三次异常相同，bench.rs 在组字帧才发出 INJECT，这六次均未发出。因此原 13 次中有 10 次、补查 9 次中有 6 次可检验中文组字，未进入组字的样本没有计作取消或确认成功。无法单靠输入源标识判定微信内部中英文模式，尚未定位间歇直输的原因。已进入组字的样本未观察到丢字或重复确认。

### V3 关系

每组使用独立的合成数据。下表使用候选自带的核心和 GPUI 测试，精确日期与下方别名、撤销后重开追加断言使用库外副本，实机截图只补充观察。字母是固定输入中的角色，测试断言用本次创建的实际文档与块 ID。

| 复核入口 | 实测结果 |
| --- | --- |
| linked_sources_v3、mention_one_at_a_time | 站点链接来源 a、b，a 的重复链接不增来源数。仅 c 未链接。确认后增至 a、b、c，撤销恢复。另测失效范围、样式和 URL 排除。 |
| filter_paths_v3、filter_page_click_v3、query_pages_v3、query_pages_temporary | P 与 Q 命中 a、c，b 作路径上下文。排除 P 剩 d、e。Q 或 R 得 a、c、d，P 排除 Q 得 b，P 且 (Q 或 R) 得 a、c，P 与 R 交集空。独立变体加 f，分组查询增 f，P 与 Q 不变。 |
| local_graph_v3_and_limits、local_graph_navigation | A 入 1 为 A、C、J，排除日记后 A、C。出 2 为 A、B、C。双中心零深度为 A、K。稠密图保留至多 500 节点与 2000 边。 |
| preview_block_v3、preview_block_limit、template_session_v3 | [p,t]、[g,p,t]、[t]，最后只见望远镜。另测兄弟互引、深层祖先回指、空范围和截断。两次模板副本分别由 v1 指 u1、v2 指 u2，均保持对 w 的外引用。修改 u1 不动定义与第二份，撤销重做及重开后复查。 |
| insert_date_relative、insert_date_picker、insert_date_cancel_saved_target | 本地 2027-01-01 的相对日为 2026-12-31、2027-01-01、2027-01-02。取消不写链接，已确认保存的目标可以保留。另测过期响应。writing_dates_exact_ids 逐项匹配日期与目标文档 ID，含 2028-02-28 加一日为 2028-02-29。四个独立副本均先试无效的 2027-02-29，文档 ID 列表和原文不变。 |

paired_reference_returns、paired_reference_same_document、paired_reference_daily 覆盖旁览进退。stale_search_does_not_follow_same_text、workspace_switch_search_and_dirty_cancel、cross_lock_preserves_marked_text_and_dirty_source_blocks_delivery、daily_links_flags_lock 分别复核旧结果、换库、锁定和旧权限。不得用新建同名内容顶替失效 ID。

本轮独立副本 ID 对照保存在 logs/alias93，摘要 `c69874c54bfc69627c874940bb8a5a9db765f715eb8be760c2928526ddcf4671`。补测复用已有测试，增加输出别名与撤销后重开断言。实测核心 1 个和桌面 7 个，零失败。每行是同一副本内部的映射，重新建库时核对角色与关系，勿跨库套用随机 ID。

```text
 core 1 BBBBBBBBBBBB
 core 2 CCCCCCCCCCCC
 core 3 DDDDDDDDDDDD
 core 4 EEEEEEEEEEEE
 core 5 FFFFFFFFFFFF
 core 6 GGGGGGGGGGGG
 core 7 HHHHHHHHHHHH
 core 8 IIIIIIIIIIII
 core 9 JJJJJJJJJJJJ
 core 10 KKKKKKKKKKKK
 linked_sources_v3 page=DrrOiN3WAW_x a=NtG-TQdmw-72 b=aNK9JDXDiWcP c=xheJkysnZz1x
 linked_sources_v3 Station page=Qnuvvwa8oQCS wind=jqWA7m8vPwY3
 mention_one_at_a_time page=FLaF0LQb9Lne a=eqXqDyeQ_ldW b=lYvvdLK2pBFT c=R_WNEvEJK_SV
 mention_one_at_a_time Station page=hp1SN8uJ2EsJ wind=lQy2oamnda1T
 preview_block_v3 page=NrVehA5RNc46 g=BVnZmmgK2zMp p=0-hxQimQFa24 t=lcy-nzCSPm2Z
 preview_block_v3 Notes page=Y9aWEo5PJlF3 ref=L5FsNrpGDbg5
 query_pages_temporary page=Oh6kLcudG47w a=viUKdNrlXmX_ b=0Bi8VmEQlK87 c=L8Xb07Czg5zm d=DookAbb3_KXk e=62HO0253I3nz
 pages P=4tCijXIjbiWs Q=sb7wbopbuflJ R=CiTXKA9k3z6L
 template_session_v3 page=NSZI49rZnlcc root=EcosSKwpLg54 u=2uvyIpG6kwp0 v=IIXB3BY-uOEu w=dWqb4NRCmL5d u1=bqDwjfnuOf_U v1=FTCY5uiZVbSX u2=Q7ckMOGb7RPo v2=C3OP7JRfDq6R
 undo page=VtPaqCdHJcfs a=ZRsIGN-_9f7x b=3hWHA9MvQtZs c=UDAYIDNlY-Ju
 undo Station page=Qu-MfTQtEsub wind=HA0bXGjRkFq_
 graph A=AAAAAAAAAAAA B=BAAAAAAAAAAA C=CAAAAAAAAAAA J=DAAAAAAAAAAA K=EAAAAAAAAAAA
2027-01-01 -1 2026-12-31 = 9r-03X7a21T2
2027-01-01 +0 2027-01-01 = gzYMM4xDUBs3
2027-01-01 +1 2027-01-02 = UamMH9-cpdS2
2028-02-28 +1 2028-02-29 = 1w3KdvD0P11U
```

核心查询 1～10 依次为 P、Q、R、手册、a、b、c、d、e、变体 f。mention_one_at_a_time 转换并撤销后重试，保存再关闭，重开时逐块匹配转换结果。另一个 alias93_undo_reopen 副本在撤销后直接保存并关闭，按 ID 取回手册与站点，两个块列表都与转换前完全一致。

### V4 持久、边界与回退

- 断网沙箱内用 B 的 w75_closed_pair 新建 v3 和 v4，分别关闭并复制。使用 A 的服务层与 writing_reopen_closed_pair 重开，逐项比对原生恢复快照和重导出字节。覆盖文档及块 ID、修订、顺序、深度、中英文、emoji、强调、任务、引用和图片。v3 的规范备份 SHA-256 为 `9816d394119a07c2bc829d3b679f83723a7e946c75845c8df2105aa58349bcb9`，v4 为 `750daca00d4dc0a838cdd5fbce5e69b90783e1a1570ae11dede9c9b8b3edf1f7`。两次重开均一致。反向另由 B 打开 A 的关闭副本，两个版本各有一项已终止授权，交付均被拒绝。原生备份和授权历史分开核对。
- logs/fault 中 disk_inflight_timeout 在 r7 写入期间追加至 r10，重试只留下最新正文。disk_reconnect_after_full_disk 对 r3→r5 注入 ENOSPC，退出被阻止，继续输入至 r7 后重试，重新读取只有一个文档且等于 r7。process_boundaries 覆盖另一个进程占用，denied_and_full_disk 覆盖目录拒绝及磁盘满。失败时保持会话，等待重试回执再退出或换库。
- Markdown 适用于阅读与交换。块身份与修订、原生引用目标、样式与特殊块语义、附件原件、任务排期、来源证据及授权历史不能依赖 Markdown 完整恢复。仅对原生内容备份做往返断言，恢复后须单独核对权限。回退时保留已确认的笔记，关闭后复制验证，绝不把旧库写回覆盖新内容。

- LL-93 仅更新交接文档，回退为 LL-92 文档即可。另用 LL-92 的 writing_reopen_closed_pair 重开上述 B 的两个关闭副本，快照和重导出摘要均相同，锁定后未交付，见 logs/LL92-reopen-B。实机测试进程退出，恢复微信拼音，保留只读种子和关闭快照。

### 验收范围

V1 的指定尺寸和命中、V2 的操作与有效组字样本、V3 的关系断言、V4 的持久与回退均达到本轮规定的核对项。切换输入源后间歇直输、长标题自动跟随裁切及超长重名模板的区分问题保留为局限。V5 开库按用户批准的同场口径通过，原对照的失败项完整列在下表。逐卡与整体审查结论由独立审查记录给出。

### V5 性能和回归

临时 HOME，锁定依赖，`cargo fmt --all --check` 通过，`cargo test --locked --offline` 合计 423 通过、7 忽略（排除有过滤的子进程重复结果）。另跑 `cargo test --locked --offline -p libraline-desktop`，228 通过、1 忽略。两套均零失败。忽略项包括独立的真实仓、外部程序和物理桥接试验，不作为本轮验证结果。

打开耗时单位为毫秒。1150×760。各自一次预热后三轮，从 open_for 前直至挂载且已确认焦点的首帧编码。A 的中位数固定为 LL-75 表中值。上限为每个比值 1.25。稀疏、千块、混合三库的冷开及稀疏、混合两库的复开超预算。原始门槛未通过。

| 样本 | 冷开三轮 | 中位 | B/A | 同进程复开三轮 | 中位 | B/A |
| --- | --- | --- | --- | --- | --- | --- |
| dense | 351.556 / 331.689 / 323.835 | 331.689 | 1.142 | 326.791 / 361.949 / 322.786 | 326.791 | 1.211 |
| sparse | 110.289 / 113.81 / 120.368 | 113.81 | 1.473 | 166.444 / 141.028 / 161.423 | 161.423 | 1.811 |
| long | 134.97 / 132.319 / 131.382 | 132.319 | 1.330 | 192.739 / 158.851 / 148.34 | 158.851 | 1.204 |
| mix | 115.055 / 119.917 / 115.253 | 115.253 | 1.464 | 146.364 / 166.028 / 128.294 | 146.364 | 1.761 |

#### 同场重放与诊断

原始固定值比较中有 5 项失败。为排查时间差异，2027-01-01 22:20–22:22（UTC+7）再次使用 LL-75 的 A 原包和本轮 B 原包。每次独立启动校验签名、可执行文件完整摘要、相同种子及还原副本字节，使用新 HOME，窗口与计时边界不变。冷开按 AB、BA、AB、BA 顺序，首对预热。复开先 A 后 B，各在自己的进程内先预热再测三轮。下表以毫秒计，见 diagnose.py 与 logs/diagnostic*。两轮独立列出，不混合样本。相同 A 包本轮也有耗时变化，无法据此确定具体环境因素。

| 样本 | 项目 | A 三轮 | A 中位 | B 三轮 | B 中位 | B/A |
| --- | --- | --- | --- | --- | --- | --- |
| mix | 冷开 | 121.803 / 121.906 / 119.131 | 121.803 | 113.526 / 126.842 / 120.036 | 120.036 | 0.985 |
| mix | 复开 | 155.982 / 158.519 / 153.599 | 155.982 | 148.059 / 161.849 / 132.881 | 148.059 | 0.949 |
| sparse | 冷开 | 112.182 / 121.235 / 118.723 | 118.723 | 124.27 / 124.132 / 121.771 | 124.132 | 1.046 |
| sparse | 复开 | 137.446 / 122.751 / 139.212 | 137.446 | 154.196 / 130.742 / 151.974 | 151.974 | 1.106 |
| long | 冷开 | 139.426 / 131.843 / 144.612 | 139.426 | 131.185 / 131.33 / 140.548 | 131.33 | 0.942 |
| long | 复开 | 188.786 / 131.527 / 199.67 | 188.786 | 198.884 / 172.634 / 194.03 | 194.03 | 1.028 |
| dense | 冷开 | 346.331 / 317.566 / 345.295 | 345.295 | 331.982 / 335.023 / 323.798 | 331.982 | 0.961 |
| dense | 复开 | 330.591 / 360.274 / 329.463 | 330.591 | 344.846 / 359.695 / 335.203 | 344.846 | 1.043 |

2027-01-01 用户明确批准“允许，采用同场 A/B 并保留原失败记录”。仅对开库时间改用本轮同场 A/B 比值。原 LL-75 数值对照有 5 项超标，保留为原始失败记录。按新口径逐项核对，同场 8 项为 0.942～1.106，全部不超过 1.25。固定的 A 和 B 可执行文件、计时方法、窗口、种子和阈值均未改变。按键仍对比 LL-75 固定数值，滚动仍按原逐轮门槛。

另在临时源码副本中对 checked_open 分段计时，脚本首次直接复制只读权限导致拒绝访问，保留于 interrupted/trace-readonly。仅为新副本设置 0600 并复核字节后，预热一次再跑三次。连续库 open_for 中位 270.118 ms，其中校验副本与主库的元数据检查及索引重建段中位分别为 77.977 和 80.726 ms。混合库对应值为 96.202、12.671、15.320 ms。各段独立统计，未计入 V5，不改产品校验或持久化逻辑。复核见 logs/trace 与 analysistrace.py。

#### 滚动和输入

每个尺寸与样本单独预热，再做三轮，每轮 400 步。表内依次为去重后的非零呈现帧数、相邻帧最近秩 p95 毫秒、停滚填充上界毫秒、回顶第 2→10 次挂载数。用 audit.py 逐轮核对稳定窗、各可见正文和回顶位置。原始记录见 logs/metrics、logs/results。

| 样本 | 宽度 | 第 1 轮 | 第 2 轮 | 第 3 轮 |
| --- | --- | --- | --- | --- |
| dense | 1150 | 400/8.333/149.899/5→5 | 400/8.333/149.916/5→5 | 400/8.333/149.899/5→5 |
| dense | 680 | 399/8.333/149.885/5→5 | 400/8.333/149.883/5→5 | 400/8.333/149.875/5→5 |
| dense | 1745 | 400/8.333/149.912/7→7 | 400/8.333/149.902/7→7 | 400/8.333/149.898/7→7 |
| sparse | 1150 | 400/8.333/149.905/5→5 | 400/8.333/149.903/5→5 | 400/8.333/149.902/5→5 |
| sparse | 680 | 400/8.333/149.886/5→5 | 400/8.333/149.905/5→5 | 400/8.333/149.88/5→5 |
| sparse | 1745 | 400/8.333/149.894/7→7 | 400/8.333/149.919/7→7 | 400/8.333/149.906/7→7 |
| long | 1150 | 400/8.333/149.886/3→3 | 400/8.333/149.895/3→3 | 400/8.333/149.918/3→3 |
| long | 680 | 400/8.333/149.89/3→3 | 400/8.333/149.912/3→3 | 400/8.333/149.903/3→3 |
| long | 1745 | 400/8.333/149.898/3→3 | 399/8.333/149.892/3→3 | 400/8.333/149.911/3→3 |
| mix | 1150 | 400/8.333/149.899/2→2 | 400/8.333/149.893/2→2 | 400/8.333/149.865/2→2 |
| mix | 680 | 400/8.333/149.903/2→2 | 400/8.333/149.761/2→2 | 400/8.333/149.774/2→2 |
| mix | 1745 | 400/8.333/149.76/2→2 | 400/8.333/149.915/2→2 | 400/8.333/149.777/2→2 |

普通与混合各 100 键，按顺序键入十遍 abcdefghij。按 present.py 逐键关联 KEY、对应正文修订及下一键前第一个非零 Metal 呈现，要求 100 个不同呈现时间。p95 分别为 51.323 与 51.189 ms，相对 A 的 49.098 与 49.083 ms 分别为 1.045 和 1.043 倍，均未超过 1.25 倍。

### 差异和后续

当前只含本地工作区、手动链接一条提及、临时查询、只读单层引用预览和同页会话模板。没有云端托管、多人同步、持久查询、可编辑嵌入、跨库模板或浏览器账户设置。付费、发布、扩展与 Desk 不在本轮范围内。重名超长模板的 ID 后缀可能被截断，建议用不同的名称前缀。按名称搜索时 ASCII 忽略大小写，其余字符原样匹配。

原始合成截图清单 images 共 110 张，SHA-256 `81317645437a12778a5392a895a21668dfd55faf1fdfeb5223db6924a047b3fc`。日志、关闭副本和失败尝试清单 run-index 为 `843ae7d6d7f620cb7a6dd7e15d0ab96bab771c8eb5bfae6d31c0383924dab952`。两份清单均在归档根用 `shasum -a 256 -c` 复核。

## LL-83 · 整体复查修订

首轮整体审核 agy 通过、Codex 未通过。两方都发现同页分栏转跨页后，右侧块的菜单可能出现在左栏。另一处是 Search memory 关闭后 ⌘J 没有切到跨页另一栏。本次仅修订这两处视图定位和切换。上述 B 的实机矩阵仍属于原包。

先用 ⌘D 在来源页分栏，从左栏按住 Shift 点引用。按 ⌘J 返回左栏，右击右栏圆点。菜单应在右栏。打开 Search memory 后按 ⌘J 应关闭检索并切栏。⌘, 恢复原来的同页双栏。
Split the source page with ⌘D. Shift-click a link from the left pane. Switch back with ⌘J and right-click the bullet on the right. Its menu stays on the right. In Search memory, ⌘J closes search and switches panes. Use ⌘, to return.

- paired_reference_bullet_bounds 在 728 点窗口先复现 x=388.67 的菜单错误落在 136～360。按可见视图定位后，两种活动侧分别右击两栏，弹窗完整处于各自边界内。两次从 Search memory 切栏都按目标文档 ID 核对，退出旁览后来源文档未变。临时 HOME 下桌面测试 229 通过，1 忽略。额外禁用所有网络的试跑也阻止了本地端点与工具检测，四项失败。按计划以离线依赖运行整套桌面测试，四项均通过。
- 回退到 36454eb 时只恢复两处视图路由，保留现有笔记。strong-reopen.rs 追加在服务层 policy/tests.rs 的独立副本中，A 和 LL-93 分别读取 B 的 v3、v4 关闭副本，逐库核对完整快照与规范化备份、恰有一项历史授权且 ID 在终止集合、锁定后拒绝交付。日志见库外 logs/strong-A 和 logs/rollbackx83b。

## LL-91 · 空日引用预览修订

在普通页引用块旁用 ⌘/ 选择 Preview reference。退出预览，进入未建页的空日，再执行同一命令。此时不应读取后台页面的引用。此限制同时适用于重新解析预览来源。
Choose Preview reference next to a block link. Close the preview and open an empty, unbound day. Repeating the command must not show a reference from the previous page.

- blank_day_cannot_preview_background_reference 在原实现复现了错误预览。加入来源检查后，普通页仍可预览，空日不打开预览。临时 HOME 桌面测试 230 通过、1 忽略。未改存储，回退 LL-83 修订版读取关闭的 v3 和 v4 副本，快照、备份及终止授权均符合预期。原 B 的实机数据不代表本修订。
- V4 补证用 bound-reopen.rs 在 A、LL-92 和 LL-83 修订版分别重开同一批 B 关闭副本。v3、v4 各一条历史授权，三次读取的授权、接收方、文档、任务 ID 逐项相同。另核对授权键、工作区世代、所属文档中的任务、终止集合和完整备份。见库外 logs/bound-a2、logs/bound-a92r32、logs/bound-x83b。

## LL-82 · 锁定后清除检索结果

在 Search 或 All Pages 打开时执行紧急锁定。先执行撤权，随后关闭列表。检索正在组字时，点击正文后再继续编辑。标题和正文草稿保留。
Use emergency lock while Search or All Pages is open. The list closes. If you were composing a query, click the editor to resume. Your title and body drafts remain intact.

- lock_drops_transient_results_but_keeps_drafts 复现原搜索结果残留。修订后同时验证页面表、图谱、普通记忆检索、工作区切换和命令菜单清除。保留正在操作的记忆编辑或确认字段。lock_detaches_marked_query_before_late_commit 模拟旧搜索框的延迟上屏，仍无检索结果，正文未变。正文组字保留的两条既有锁定测试也通过。
- 隔离桌面 232 通过、1 忽略。回退至 LL-91 修订版复核两版关闭副本的完整快照、备份、历史授权终止状态。没有持久格式变化。以上为自动化回归，实机矩阵仍属于原 B。

## EN · 委派提示修订

选中已完成的任务，按 ⌘/ 选择 Delegate。应显示 Select an unfinished task，原正文不变。要开始委派，请选择已保存的未完成任务。
Choose Delegate from ⌘/ on a completed task. The app prompts you to select an unfinished task without changing the text. Select a saved, unfinished task to continue.

- delegate_completed_task_reports_english 用中文正文复现服务错误原样上屏。修订后已完成任务不会进入预览，保留中文内容及既有的段落转换流程。委派状态不再拼接底层错误链，遇到非 ASCII 诊断改用英文通用提示，可能少显示底层详情。
- 隔离桌面测试 233 通过，1 忽略。回退至锁定修订版打开两份关闭副本，完整快照、规范化备份、历史授权终止状态一致。实机数据仍按构建分别记录。

## LL-83 · 窄屏下失去目标栏的块菜单

在 728 点的跨页双栏里右击非活动栏的圆点，缩至 727 点。目标栏与菜单应一同消失。交换两边再试。
Right-click a bullet in the inactive pane. Shrink the editor from 728 to 727 points. The menu closes when its pane disappears. Repeat with the other pane active.

- 扩展 paired_reference_bullet_bounds，先复现菜单残留。修订后双向缩放均关闭菜单，活动页不变，两个文档的存储快照未变。打开、绘制时及鼠标和键盘共用的执行入口均检查可见性。
- 桌面 233 通过、1 忽略。回退到 6fb21989 打开 v3 和 v4 关闭副本，完整快照、备份和授权终止检查通过。以上为隔离自动化结果，未沿用旧包实机结果。

## LL-82 · Evidence 与查找浮层

在 v4 合成库保存未完成任务，拆分为左右两栏。从右栏打开 Evidence 再按 ⌘F。查找在左侧编辑器内，窄屏查找期间暂时隐藏 Evidence。
Save an unfinished task in a v4 graph. Split the view, open Evidence from the right pane and press ⌘F. Search stays in the visible editor. A compact window hides Evidence while searching.

- evidence_keeps_search_in_actual_editor 在 728 点复现原查找框覆盖右侧面板。按实际编辑器位置与面板内部边距确定浮层边界，命令菜单定位也使用相同布局。单栏与双栏分别在 728、727、1150、728 点检查查找框、页标题边界及文档未变。
- 桌面 234 通过、1 忽略。回退到前一张菜单修订版重开 v3、v4 关闭副本，快照、规范化备份和授权终止检查通过。上述结果来自自动化测试。

## EN · 图谱和记忆诊断

用 New Graph 选择含有现有数据库的文件夹，应提示用 Open Graph。跨页摘要包含路径时应显示英文操作建议。正文和用户输入保留原文。
Choose an existing graph folder in New Graph. The message suggests Open Graph. An invalid summary with a path shows guidance in English. Document text stays unchanged.

- graph_creation_diagnostic_is_english 与 invalid_excerpt_diagnostic_is_english 在修订前分别复现了建库和预览提示中包含中文诊断。普通中文摘要本身可以预览，负例使用 invalid/path。其余文件操作和保存提示保留英文主说明，非 ASCII 系统错误改用简短建议，可能减少诊断细节。
- 桌面 236 通过、1 忽略。用上一张 Evidence 修订版回退读取两个关闭副本，完整快照、规范化备份和授权终止检查一致。上述为自动化结果。

## LL-93 · 重新冻结与全量复测

本节覆盖两轮整体复审后的产品，前文各包结果保留在各自的构建下。按用户决定，七项修订一同冻结，在同一签名包全量复测。英文界面支持中文内容及组合输入。审查结论另附，未纳入本轮的产品功能与原 B 范围相同。

To check the revised editor, open a reference in the other pane, switch panes with ⌘J and right-click a bullet. The menu stays with its target and closes when that pane disappears. Try a preview on an empty day and lock the workspace during a search. Neither action should reveal results from the previous view.

### 构建与记录

- 2027-01-01，macOS 27.2.1（26B131），Apple M4 Max。产品提交 `169898a2949ce1c55fbb6b8f25466af5872cbb61f6759ba5c57c5256da8d58b4`。末次仅补交接文档。核对 150 个冻结文件（不含 docs 目录）的清单 full，SHA-256 为 `8f2c9440882e5227410523171a430e82742ac5f397ba71e462f492ad02836c79`。其中 crates 清单 sources 摘要 `18ae3477f4cac839986586f856a52a5e9086225b0262b7d6e00ebaf4da021e95`。
- 库外 b99 沿用原 B 的测量探针和方法，probe-index 摘要 `289da3f9e4854ea88c204a4f2da432813a7391c0099b4098bf1a17841ea085ad`。隔离、禁网、逐次还原关闭副本。原九份种子见 seed-hashes-all，增加 pair、done、active 三份定向回归样本，见 new-hashes。日常安装包未加探针，不用于计时。
- 签名测量包主程序 SHA-256 `fb5095a5f64c0ecd5c5af1e350f353539a02bda4f116baa21582778c6b9ffb97`，MCP `96baa1a7a1dcd5efd2a210139671e2d10b73cf3e9ab52c3366a75562c6dc491e`。同场对照仍用 LL-75 的 A。外部证据目录 proof/final 含 logs、脚本、截图与关闭副本的摘要清单。原图和原库只留本机。
- 第一次整体审查发现跨页块菜单落错栏、记忆检索切栏、空日误用后台引用、锁定后结果残留、委派错误提示及授权身份核对缺口。过渡包定向探查中，两个准备样本在自动发键前各有一次来源不明的额外输入，排除并保留。第二次审查又发现收窄后隐藏栏菜单、Evidence 中查找框定位、建库及记忆预览诊断问题，且当时尚未重跑全量。各项修订及回退记录见上文。旧包未通过的审查随本轮记录保留。

### V1 与 V2 · 窗口、写作和输入

- 本轮使用 1150×760、680×700、727×700、728×700、1745×987，界面仅英文。见 logs/views、pixelsB 和 focus-run。Inter 缺失，系统字体、苹方及 Menlo 可用。1150 宽普通页首块圆点中心 (329.5,168.5)，文字墨迹左边 343，四级圆点逐级偏移 27，纵向节距 28。标题墨迹始于 y=90，布局框与墨迹分开。菜单选中条高 32，菜单边线 y=183 和 480。普通、打开、悬停、返回时标题与圆点取样区像素一致。727 仅一栏，728 两栏，命令和搜索跟随当前栏。F6、Tab、返回与设置退出见 logs/focus-run。
- 中心和四向偏移 5 点均打开块菜单，正文首字未触发。点击斜杠菜单首末完整行均到 r2。680 宽长标题手动滚动可看到尾字，自动跟随仍有裁切。系统输入源蓝色浮标在部分截图遮住少许文字，菜单位置以实际边线为准。图 02、16、32 的样式差异沿用原 B 对照，未声称与浏览器逐像素相同。
- 五种尺寸各三轮，取消标题、二级标题、查找返回最差仍为 2、3、4 步。1150 宽另测三轮拆分、切栏、关栏，标题改为 a 后重复点击正文仅增加一个修订，空日输入和历史日点击均到达目标。三轮只读预览 Esc 后都回到 r7。见 checkB.py、logs/full-preview 和 logs/writing_verify_closed_views。
- 微信拼音主矩阵 10/10 进入组字。正文、标题、搜索、命令和空日各自从新副本输入 nihao，取消与确认各一次，均出现候选。跨日时焦点保留，注入旧事件逐次得到 Stale。确认仅对应字段出现一次「你好」，取消零次。正文首尾两处候选窗左上角从 (694,442) 移至 (799,442)。另测 q0 命令确认、Esc、撤销和重做后重开命令，查询为空，正文仍只增加 b。见 logs/ime、full-followB、full-runfinal 与 checkB。

### 整体复审回归

- 728×700 实机，Harbour 左栏 Shift 点击引用，右栏显示 Guide。Search memory 中按 ⌘J 回到左栏，右击右栏圆点，菜单留在右栏。728→727 时双向关闭隐藏栏菜单另由 paired_reference_bullet_bounds 自动化验证。普通页预览显示引用，空日再次调用未显示后台内容，仅提示 Action failed · Stale，提示仍可细化。
- 对已完成任务委派，显示 Select an unfinished task。该样本没有启用紧急锁定，按键无效，未计入锁定通过。另用 active1，右栏活动时打开 Evidence，⌘F 搜索 task，搜索框在左侧编辑器内。⌃⌘L 之后面板及结果消失，出现 Disabled 提示，正文保留。728 点下 Evidence 的部分横排操作文字靠右被截断，搜索框边界符合预期。英文建库与摘要错误由自动化验证。
- 见 logs/revised-* 及截图 paired4、memory、switched、bullet、delegate、preview、noref、panel、before-lock、after-lock。四组定向操作后重开 pair4、pair5、done3、active1，逐项比对文档快照、授权和终止集合，见 logs/extra-read-*。
- 23:56 解锁后，按 LL-75 的 check/go.py 重新准备两个独立副本。两组均右移再左移到初始位置，随后测 100 次输入。正式结果见下表和 logs/resumeKeys、latencies、writing_check_keys。三份完整但准备不同的样本及一份中断样本另列在末尾。所有实机操作完成后已关闭隔离进程，确认微信拼音为当前输入源。
- 同包补测 8 次候选位置，6 次进入组字。对照空前缀与 abc，搜索候选窗左上角从 (969,345) 到 (994,345)，命令从 (705,444) 到 (730,443)，标题从 (681,390) 到 (742,395)。各自编辑行取样区深色文字最下点为 338、437、381.5，候选窗均在下方。FF-menu-1 与 FF-title-1 直接输入 nihao，未见组字、候选或注入记录，分别保留失败截图，不计入有效组字。原因未定。见 logs/fields 和 fieldcheck。

### V3 与 V4 · 关系、回退和重开

- 按原 V3 预期在临时副本断言，使用新生成的 ID，别名表与原 B 分开，见 logs/aliases。引用、单次提及、预览、查询、会话模板、撤销重开、局部图合计核心 1 项、桌面 7 项通过。边缘命中和浮层 2 项通过。日期、深度、命令历史及其余 writing_ 检查见 logs/writing_。跨年、闰日按固定输入验证。
- 本轮新建 v3 和 v4，分别关闭后在 A、前一代码版本 1f9d212 和最终版本重开。恢复出的文档快照相同，重导出的规范化内容备份逐字节相等，摘要分别为 `d6000da3cfc9056e69996d6ad0b8e78cf912d5246f6bc28bc6ce53ef6ad4db54`、`42729479b043c8ad09660782679f68cc6feb8a5ccb67e72bb6daa3153d398061`。
- 每库单独检查原生历史，均有一条已终止授权，授权键、世代和任务所属文档匹配，锁定前后都没有交付。逐项核对三次读取的授权、接收方、文档、任务 ID，见 logs/reopen-a2、reopen-ay82r1、reopen-ayENr1。最终版本也重开了 A 的两份关闭副本，见 logs/reopen-A。备份不替代授权核对。回退仍只读副本，Markdown 损失同前。
- 写入超时期间从 r7 追加至 r10、模拟磁盘满后继续编辑再重试均通过，见 logs/fault。普通、混合按键与长词、混合日记正文逐字重开核对。标题末尾为第 65 个字符 b，深度 60 仅末块追加 b，三份重复失焦和三份预览关闭副本符合预期。
- 临时 HOME 执行 `cargo fmt --all --check` 通过。`cargo test --locked --offline` 排除有过滤的子进程重复结果，431 通过、7 忽略。另跑 `cargo test --locked --offline -p libraline-desktop`，236 通过、1 忽略。均零失败，覆盖有重叠。忽略项仍不计入。脚本按同一冻结源码的临时副本追加断言，额外测试与实机数据分别记录。

### V5 · 重新测量

同场开库 8 项为 0.904～1.072 倍。36 轮正式滚动最少 400 个有效帧，最大帧间隔 p95 为 8.333 ms，停滚填充上界最大 149.932 ms。普通、混合各 100 键，p95 分别为 52.974 和 49.266 ms。

仅开库按用户批准的同场对照判定。1150×760，单位毫秒，沿用上文的计时起止点和预热规则。先列本包独立测量与历史 LL-75 的比值。各项均未超出 1.25。上文原 B 的五项失败保持原样。

| 样本 | 冷开三轮 | 中位 | 比值 | 复开三轮 | 中位 | 比值 |
| --- | --- | --- | --- | --- | --- | --- |
| dense | 303.721 / 292.657 / 294.891 | 294.891 | 1.015 | 272.756 / 303.12 / 255.421 | 272.756 | 1.011 |
| sparse | 81.699 / 80.915 / 92.783 | 81.699 | 1.058 | 106.127 / 95.981 / 90.483 | 95.981 | 1.077 |
| long | 102.597 / 116.484 / 111.286 | 111.286 | 1.119 | 141.012 / 112.257 / 101.633 | 112.257 | 0.851 |
| mix | 85.329 / 77.519 / 86.692 | 85.329 | 1.084 | 108.288 / 101.37 / 89.503 | 101.37 | 1.219 |

下表为同场 A 与最终包。冷开顺序 AB、BA、AB、BA，首对预热。复开在各自进程中先 A 后 B，各一次预热及三次正式。逐项通过，无跨表挑选样本。diagnose.py 负责采集，recheck93.py 重算每次首帧。

| 样本 | 项目 | A 三轮 | A 中位 | 最终包三轮 | 最终包中位 | 比值 |
| --- | --- | --- | --- | --- | --- | --- |
| mix | 冷开 | 91.875 / 82.377 / 82.095 | 82.377 | 79.966 / 81.939 / 86.941 | 81.939 | 0.995 |
| mix | 复开 | 97.162 / 109.777 / 101.757 | 101.757 | 91.947 / 110.578 / 66.042 | 91.947 | 0.904 |
| sparse | 冷开 | 80.814 / 82.421 / 76.945 | 80.814 | 83.034 / 86.902 / 86.644 | 86.644 | 1.072 |
| sparse | 复开 | 104.902 / 85.966 / 104.099 | 104.099 | 119.327 / 72.526 / 98.79 | 98.79 | 0.949 |
| long | 冷开 | 100.417 / 102.273 / 111.548 | 102.273 | 110.581 / 106.586 / 100.53 | 106.586 | 1.042 |
| long | 复开 | 148.749 / 127.164 / 129.983 | 129.983 | 139.199 / 118.553 / 131.96 | 131.96 | 1.015 |
| dense | 冷开 | 283.502 / 282.861 / 288.69 | 283.502 | 293.647 / 289.719 / 288.032 | 289.719 | 1.022 |
| dense | 复开 | 285.237 / 313.799 / 274.541 | 285.237 | 276.388 / 306.072 / 278.882 | 278.882 | 0.978 |

滚动仍按每组预热一轮、正式三轮，每轮 400 步，十次往返回顶。单元格依次为有效帧数、帧间隔 p95、停滚填充上界、第 2 次至末次回顶常驻数。audit.py 同时检查稳定窗口内的实际内容、空洞和视图数量。

| 样本 | 宽度 | 第 1 轮 | 第 2 轮 | 第 3 轮 |
| --- | --- | --- | --- | --- |
| dense | 1150 | 400/8.333/149.905/5→5 | 400/8.333/149.898/5→5 | 400/8.333/149.884/5→5 |
| dense | 680 | 400/8.333/149.879/5→5 | 400/8.333/149.889/5→5 | 400/8.333/149.932/5→5 |
| dense | 1745 | 400/8.333/149.928/7→7 | 400/8.333/149.895/7→7 | 400/8.333/149.924/7→7 |
| sparse | 1150 | 400/8.333/149.893/5→5 | 400/8.333/149.87/5→5 | 400/8.333/149.9/5→5 |
| sparse | 680 | 400/8.333/149.854/5→5 | 400/8.333/149.91/5→5 | 400/8.333/149.886/5→5 |
| sparse | 1745 | 400/8.333/149.914/7→7 | 400/8.333/149.891/7→7 | 400/8.333/149.916/7→7 |
| long | 1150 | 400/8.333/149.892/3→3 | 400/8.333/149.855/3→3 | 400/8.333/149.878/3→3 |
| long | 680 | 400/8.333/149.92/3→3 | 400/8.333/149.884/3→3 | 400/8.333/149.862/3→3 |
| long | 1745 | 400/8.333/149.884/3→3 | 400/8.333/149.931/3→3 | 400/8.333/148.804/3→3 |
| mix | 1150 | 400/8.333/149.787/2→2 | 400/8.333/149.836/2→2 | 400/8.333/149.913/2→2 |
| mix | 680 | 400/8.333/149.89/2→2 | 400/8.333/149.89/2→2 | 400/8.333/149.878/2→2 |
| mix | 1745 | 400/8.333/149.841/2→2 | 400/8.333/149.884/2→2 | 400/8.333/149.918/2→2 |

按键仍与 LL-75 固定值比较。present.py 按修订逐键匹配下一键前的独立呈现，关闭后重开核对全部字符与原文。

| 样本 | 键数 | 固定 A p95 | 最终包 p95 | 最终包最大 | p95 比值 |
| --- | --- | --- | --- | --- | --- |
| keys-B-normal | 100 | 49.098 | 52.974 | 55.031 | 1.079 |
| B-keys-mix | 100 | 49.083 | 49.266 | 57.521 | 1.004 |

### 中断、样本归属和边界

最初 go.py 漏掉 LL-75 脚本的右移、左移准备步骤，普通页读到 49.210 ms，混合页两次的首键均只有零呈现时间。三次启动都完整保存了 100 键，但全部仅作诊断。恢复方向键准备后，第一次混合测试第 40 键时系统锁屏，保护程序停止发键，测试驱动直接终止了该隔离进程。日志最后为 r41，重开仅前 37 个字符落盘，末 3 个未保存，见 logs/early-read。该次不完整，不计入验收。直接终止未等待保存完成，不能推出单独锁屏会丢字，也不保证强制退出能保留未落盘输入。正常退出和错误重试另有自动测试。

长标题尾字、重名模板、简化错误详情及原 B 的输入法异常仍列为局限。未外推真人效率。第五阶段真实仓验收继续待验证。

本次仅更新验收记录，文档回退至 169898a2949c 即可。V1 至 V5 的规定样本均已取得，按键与滚动使用原门槛，开库使用批准的同场口径。逐卡审查及最终整体结论另附。

## LL-80 · 日记菜单与视区变更

在日记流右击昨天首块，选择任务动作前缩矮窗口。菜单关闭，今天和昨天的内容均保留。调整窗口后请重新打开菜单。菜单打开时日记流不响应背景滚动。
Right-click a bullet in yesterday’s note and reduce the window height. The menu closes. Reopen it on a visible block to continue.

- daily_bullet_closes_on_resize 在旧实现复现 1150×760 缩至 1150×300 后仍有菜单。修订后窗口尺寸改变会取消块菜单。日记同时按已绘制编辑器和日记流的裁剪区域检查实际块圆点，打开、重新绘制与选择操作都校验。测试经鼠标打开、键盘移动、缩窗、检查操作项消失与延迟菜单确认，核对两个日期及重开后的完整快照。原 bullet_mounted_day 保留可见历史日的正常操作。
- 隔离桌面测试 237 通过、1 忽略。用 d4c849de 对上一轮 v3、v4 关闭副本核对原生快照、备份、任务归属及历史授权终止。上文实机读数归属 169898a2。

## LL-78 · 写作反馈与正文位置

复制块引用或保存模板后，成功提示显示在顶栏可用区域，长提示可能截断。打开查找或命令菜单后按 Esc，标题与正文位置保持不变。保存失败等告警仍单独显示。
After copying a block reference or saving a template, open Find or the command menu and press Escape. The title and text stay in place. Long confirmations may be truncated in the toolbar.

- copied_reference_keeps_editor_in_place 在原实现复现查找打开后正文上移 22.5 px。调整后在 680 和 1150 px 下核对提示出现、打开查找或命令菜单、取消时的标题、块圆点、搜索框位置和文档快照。另查草稿保留告警不进入顶栏成功提示。
- 根测试 433 通过、7 忽略，桌面测试 238 通过、1 忽略。用上一卡 LL-80 版本重开上轮关闭的 v3、v4 副本并核对快照、备份、任务和授权。上文实机数据仍仅对应原测量包。

## LL-80 · 切换已计划任务与日记可见行

块菜单 Toggle task 在非任务块上创建任务。已有任务只切换完成状态，日期随任务保留。滚动到其他日记后，可对当前可见圆点操作。
Use Toggle task on a bullet to create a task or switch its completion state. A scheduled task keeps its date. After scrolling, use the menu on a visible bullet.

- 第四轮复审的日期丢失已复现。原块菜单在已完成任务上再次切换，会转为普通段落。保存、撤销、再保存并重开后，2028-02-29 的计划日期丢失。修订后测了新建、计划、完成、重开任务、撤销、持久化后重新读取日期映射与完整块。原有显式类型转换与普通段落的日期清理语义不变。
- 另复现原光标在视区外时历史日菜单被拒绝。现在目标可见且选区定位成功后，使用新目标的编辑状态。测试滚动后右击昨天圆点，核对目标确实成为任务，今天的内容不变。
- 桌面测试 240 通过、1 忽略。a25f4b14 重开 v3、v4 副本通过。实机验收仍待同包重测。

## LL-78 · 任务日期反馈

在命令菜单使用 Schedule 修改日期，成功提示显示在顶栏。查找与命令浮层打开、关闭时标题和正文保持原位。
Use Schedule to update the task date. The toolbar confirms the change. Find and the command menu leave the title and text in place.

- 第四轮复审指出日期成功提示仍占正文行。修订前 680 点窗口标题位置从 81 变成 103.5。修订后在 680、1150、1745 点宽度使用命令菜单选择 Schedule，两次修改日期，分别断言查找、命令面板实际打开及 Esc 退出，核对标题、圆点、文档和顶栏成功提示。日期输入错误路径保留。
- 桌面测试 241 通过、1 忽略。上一卡 LL-80 重开 v3、v4 副本通过。实机读数不沿用。


## LL-93 · 任务日期与日记菜单修订后全量复测

本节对应产品提交 `f64cf99e5b3dcc699e2c71df4700405f0771fc1738be26d2b1caece523b46e4b`。前文的计时和异常各归原包，以下复测使用同一份新签名 Release。第五轮整体双审只覆盖代码和自动回归，本次实机证据随最终整体审查单独核对。

To check the changes, schedule a task, mark it done, then use Toggle task on its bullet. Undo, wait for autosave and reopen the page. The date should still be there. In Daily Notes, scroll to yesterday, use the menu on a visible bullet, then resize the window with the menu open. It should close without changing another block.

### 版本与隔离

- 2027-01-02，macOS 27.2.1（26B131），Apple M4 Max，Retina 2×。测试窗口从独立临时 HOME 启动，沙箱禁网并隔离真实工作区。当地时间已过午夜，在 A 和 B 的测试进程中使用 `TZ=Etc/UTC`，两者的日历日期同为合成库基准日 2027-01-01。未改系统时间、时区或种子库。每轮单独复制已关闭的 redb 并核对字节。
- 库外测量目录 b101。源码、资源和依赖共 150 个文件，排除 docs。工作区、审查副本及测量源码逐一比对。full 的 SHA-256 为 `d567534573bbb04c0fdf878ae3c39c4d1e86d653c350489f0b82b6a0989b06b4`，sources 为 `77e7ff72f0d8ae90f2dee3b2a03eab2876996f0d3efe8bb69f2b490072365e90`，Cargo.lock 为 `aeb2bdda326d1cc9750961cf262e95ff06cd643ddcdc529f0d16916780134ae9`。
- 同一套探针，probe-index 为 `289da3f9e4854ea88c204a4f2da432813a7391c0099b4098bf1a17841ea085ad`。签名测量主程序为 `6dce7001d461c2687aa631b5a4bb78f8ad9090df916085dfa94155e32ae66670`，MCP 为 `96baa1a7a1dcd5efd2a210139671e2d10b73cf3e9ab52c3366a75562c6dc491e`。日常安装版未插桩。终审材料中 `proof/latest/acceptance` 保存本轮日志、脚本、样本和截图摘要，原图和原库仅保留于本机。

### V1 与 V2 · 窗口与键鼠

- 英文界面。1150×760、680×700、727×700、728×700、1745×987 五种窗口各三轮。普通页取消改标题、命令设二级标题、查找返回分别为 2、3、4 步。另在 1150 宽重放拆分、切栏和关栏，重复点击正文、空日写入、历史日点击和只读预览返回各三轮。三次只读预览均从 r7 回到 r7。见 logs/views、checkB、full-preview。
- Inter 不可用，系统字体、苹方和 Menlo 可用。截图扣除标题栏后按 2× 换算。1150 宽普通页标题墨迹自 y=90 开始，首块圆点中心 (329.5,168.5)，正文墨迹自 x=343 开始。四级圆点每级右移 27，行间节距 28。菜单上、下边线位于 y=183、480，选中行高 32。打开、悬停、退出时标题和圆点取样像素不变。与浏览器手册图 02、16、32 的差异仍按前文分项说明。见 logs/fonts、pixelsB、geometry-run。
- 727 宽只显示活动栏，728 宽显示两栏。命令、查找在活动栏打开。圆点中心及四向偏移 5 点的右击均打开菜单，正文首字没有触发。斜杠菜单首末完整行点击后均到 r2。另测 F6、Tab、Esc、标题错误、长词与 60 级缩进。见 logs/focus-run、full-bounds、full-go、full-more、full-runfinal。
- 原生微信拼音主矩阵共 14 次输入，正文、标题、搜索、命令、空日各取得取消和确认各一次，共 10 个有效组合输入样本。各次跨日注入均拒绝旧事件，保留焦点，确认仅向对应位置写入一次「你好」，取消零次。命令取消和确认各有两次未组字且无候选，未计入成功。额外的 680 宽 menuHistory 也有一次未进入组字。保留 logs/ime、menu-run、checkB 与 interrupted 日志，原因未定。
- 正文光标首尾候选窗左上角由 (694,442) 移到 (799,442)。另用 q0 在命令中确认中文，随后退出、撤销、重做，再开命令时查询为空，见 logs/full-followB 和 full-runfinal。


### 分栏与锁定复查

- 728×700 的 pair4 由 Harbour 打开 Guide，从 Search memory 用 ⌘J 切回左栏。右击右栏圆点，菜单位于 Guide 一侧。pair5 普通页预览正常，空日执行时没有暴露后台内容，但错误仍为通用 Stale。完成任务委派提示 Select an unfinished task。done3 未启用紧急锁定，不作锁定证据。
- 另在 active1 打开 Evidence 并查找 task，查找位于编辑区，紧急锁定后结果消失、正文保留。见 logs/revised-* 及截图 bullet、before-lock、after-lock。窄屏面板已获焦点时仍需先按 Esc 再查找。680 宽长标题自动跟随和 728 宽 Evidence 横排文字仍有裁切。
- 复制引用、保存模板、设置任务日期后开关浮层的坐标检查，依赖同一提交的 GPUI 自动回归。实机测量另见 logs/pixelsB。关闭副本重开后核对两组 100 键与原文、长词、65 字符标题、深度 60 末块、中文命令撤销重做、重复失焦及预览。见 logs/reopen99 与对应 writing_ 日志。
- 标题、搜索、命令另做 7 次候选窗位置检查，6 次有效。空前缀与 abc 前缀分别测得搜索 (969,345) 与 (994,345)，命令 (705,444) 与 (730,443)，标题 (681,390) 与 (742,395)。文字最下方分别为 y=338、437、381.5，候选窗在其下方。FF-menu-1 未组字，排除并保留。见 logs/fields、fieldcheck。主矩阵、窄屏历史和位置补查的未组字现象分开统计，不推断成因。
- pair4、pair5、done3、active1 分别由 A、9b77d99e 和本版重开，文档快照、授权与终止集合均与对应种子一致。见 logs/extra-read-a2、extra-read-au80r1、extra-read-au78r1。实机共保留 121 张测试窗口截图和 78 份关闭副本的摘要，见 images、closed-hashes。

### V3 与 V4 · 数据与回退

- 独立样本核对原 V3 固定答案，映射详见 logs/aliases。查询、反链、逐条转换、预览、模板、撤销重开和局部图共核心 1 项、桌面 7 项，另测边缘与浮层 2 项。根测试 436 通过、7 忽略，桌面单独 241 通过、1 忽略。两者有交叠，均无失败。格式检查通过，忽略项不计通过。
- 新建 v3 与 v4 样本，在 LL-75 的 A、前一版 9b77d99e 和本版读取关闭副本。各版本核对文档快照和规范化原生备份，摘要分别为 `97fe1ae9b51db371c842147ad14da20b86c70cc39d5ade0479e6515a67af9d7c`、`8cf709d03ded75fba1b410af171c8ef53bcf9b12d486be8594a4b5c63b20be9c`。各库独立核对一项终止授权及对应接收方、文档和任务。反向使用本版读取 A 的两份关闭副本。详见 logs/pairs、reopen-a2、reopen-au80r1、reopen-au78r1、reopen-A。Markdown 损失与前文一致，仅原生备份用于往返。
- 写入超时时继续从 r7 编辑至 r10，模拟磁盘满时阻止退出并继续至 r7，重试后各自仅保存一份最新结果，见 logs/fault。新增回归见 logs/desktop。缩窗和延迟回调不误写其他日期，原光标离屏后可以更改当前可见的历史日任务。已计划任务完成后通过块菜单切换、保存、撤销、再保存并重开，保留 2028-02-29。该检查限块菜单，⌘Enter 保留原有三态循环。

### V5 · 重新测量

同场开库 8 项为 0.925～1.127 倍。36 轮正式滚动最少 398 个有效帧，最大帧间隔 p95 为 8.333 ms，停滚填充上界最大 149.932 ms。普通、混合各 100 键，p95 分别为 50.662 和 51.24 ms。

仅开库按用户批准的同场对照判定。1150×760，单位毫秒，沿用上文的计时起止点和预热规则。先列本包独立测量与历史 LL-75 的比值。超出 1.25 的共 0 项（无）。上文原 B 的五项失败保持原样。

| 样本 | 冷开三轮 | 中位 | 比值 | 复开三轮 | 中位 | 比值 |
| --- | --- | --- | --- | --- | --- | --- |
| dense | 293.633 / 288.645 / 296.094 | 293.633 | 1.011 | 284.63 / 295.119 / 276.19 | 284.63 | 1.055 |
| sparse | 90.002 / 88.906 / 84.013 | 88.906 | 1.151 | 107.039 / 98.993 / 99.077 | 99.077 | 1.111 |
| long | 104.028 / 103.134 / 109.825 | 104.028 | 1.046 | 113.23 / 114.856 / 130.015 | 114.856 | 0.87 |
| mix | 81.12 / 93.112 / 77.216 | 81.12 | 1.031 | 74.313 / 113.503 / 88.622 | 88.622 | 1.066 |

下表为同场 A 与最终包。冷开顺序 AB、BA、AB、BA，首对预热。复开在各自进程中先 A 后 B，各一次预热及三次正式。逐项通过，无跨表挑选样本。diagnose.py 负责采集，recheck93.py 重算每次首帧。

| 样本 | 项目 | A 三轮 | A 中位 | 最终包三轮 | 最终包中位 | 比值 |
| --- | --- | --- | --- | --- | --- | --- |
| mix | 冷开 | 90.284 / 91.616 / 94.372 | 91.616 | 91.538 / 89.252 / 86.697 | 89.252 | 0.974 |
| mix | 复开 | 102.498 / 101.94 / 87.586 | 101.94 | 98.846 / 110.056 / 98.921 | 98.921 | 0.97 |
| sparse | 冷开 | 85.752 / 90.931 / 80.976 | 85.752 | 88.258 / 91.915 / 85.438 | 88.258 | 1.029 |
| sparse | 复开 | 106.808 / 93.568 / 76.286 | 93.568 | 112.178 / 96.461 / 105.46 | 105.46 | 1.127 |
| long | 冷开 | 110.06 / 110.484 / 110.796 | 110.484 | 106.401 / 102.15 / 100.951 | 102.15 | 0.925 |
| long | 复开 | 132.129 / 110.437 / 139.778 | 132.129 | 152.102 / 118.414 / 135.619 | 135.619 | 1.026 |
| dense | 冷开 | 291.699 / 294.642 / 293.234 | 293.234 | 285.34 / 291.746 / 285.556 | 285.556 | 0.974 |
| dense | 复开 | 289.257 / 306.006 / 275.097 | 289.257 | 279.204 / 289.434 / 285.156 | 285.156 | 0.986 |

滚动仍按每组预热一轮、正式三轮，每轮 400 步，十次往返回顶。单元格依次为有效帧数、帧间隔 p95、停滚填充上界、第 2 次至末次回顶常驻数。audit.py 同时检查稳定窗口内的实际内容、空洞和视图数量。

| 样本 | 宽度 | 第 1 轮 | 第 2 轮 | 第 3 轮 |
| --- | --- | --- | --- | --- |
| dense | 1150 | 400/8.333/149.916/5→5 | 400/8.333/149.901/5→5 | 400/8.333/149.901/5→5 |
| dense | 680 | 400/8.333/149.892/5→5 | 400/8.333/149.888/5→5 | 400/8.333/149.766/5→5 |
| dense | 1745 | 400/8.333/149.827/7→7 | 400/8.333/149.871/7→7 | 400/8.333/149.884/7→7 |
| sparse | 1150 | 400/8.333/149.819/5→5 | 400/8.333/149.884/5→5 | 400/8.333/149.776/5→5 |
| sparse | 680 | 400/8.333/149.879/5→5 | 400/8.333/149.794/5→5 | 400/8.333/149.773/5→5 |
| sparse | 1745 | 400/8.333/149.932/7→7 | 398/8.333/149.887/7→7 | 400/8.333/149.787/7→7 |
| long | 1150 | 399/8.333/149.867/3→3 | 400/8.333/149.809/3→3 | 400/8.333/149.853/3→3 |
| long | 680 | 400/8.333/149.884/3→3 | 399/8.333/149.879/3→3 | 400/8.333/149.823/3→3 |
| long | 1745 | 399/8.333/149.895/3→3 | 400/8.333/149.892/3→3 | 400/8.333/149.891/3→3 |
| mix | 1150 | 400/8.333/149.886/2→2 | 400/8.333/149.897/2→2 | 400/8.333/149.802/2→2 |
| mix | 680 | 400/8.333/149.795/2→2 | 400/8.333/149.827/2→2 | 400/8.333/149.886/2→2 |
| mix | 1745 | 400/8.333/149.899/2→2 | 400/8.333/149.913/2→2 | 400/8.333/149.909/2→2 |

按键仍与 LL-75 固定值比较。present.py 按修订逐键匹配下一键前的独立呈现，关闭后重开核对全部字符与原文。

| 样本 | 键数 | 固定 A p95 | 最终包 p95 | 最终包最大 | p95 比值 |
| --- | --- | --- | --- | --- | --- |
| keys-B-normal | 100 | 49.098 | 50.662 | 55.129 | 1.032 |
| B-keys-mix | 100 | 49.083 | 51.24 | 60.909 | 1.044 |

### 验收边界与回退

- 00:45 至 01:04 完成前台测试。主流程、定向补测各自返回 0。外层 zsh 在结束后误用只读变量 status，未写出总返回码文件。两段的独立返回码、结束时输入源、原始读数及逐项复算均已核对。测试实例已退出，临时 HOME 已清理，输入源与启动前同为微信拼音。
- 未组字、窄屏文本裁切、超长同名模板区分困难及通用错误提示仍保留为局限。旧包在锁屏后被测试驱动强制终止、仅落盘 37/40 字符的样本仍见上文。本次正常按键用例不证明强制终止时可恢复全部未落盘编辑。不据自动重放推算真人效率。第五阶段真实仓验收仍待验证。
- 此次仅补交接记录，回退文档可还原至 `f64cf99e`。产品回退按上文逐卡记录，仅使用已关闭副本。整体双审结论在库外另附。

## LL-78 · Memory 展开时的浮层

展开 Memory 后，点击顶栏查找或按 ⌘/ 打开命令菜单，原文和选区保持原位。按 Esc 返回。
With Memory open, use the toolbar search or press ⌘/ for commands. Esc returns to the same text and selection.

- 第六轮整体审查 B9。在 1150 点宽窗口，修订前的 GPUI 测试复现了打开查找时标题从 315.5 点跳至 81 点。修订后保留 Memory 的布局，浮层期间禁用面板按钮和键盘入口。
- GPUI 回归覆盖 680、1150、1745 点，核对已保存任务页的标题、首块圆点、选区焦点、文档和面板状态。另在宽窗口验证点击 Hide memory 所在位置只关闭命令菜单，第二次点击才隐藏面板。桌面 242 通过、1 忽略。上一版本重开 v3、v4 合成副本通过。实机验收单独记录。

## LL-82 · 协作锁定后的键盘焦点

在预览、查询、页面过滤、块菜单、日记更多菜单中按 ⌃⌘L，撤销连接后可以继续输入。锁定时仍在组字的查询保持隔离。
Press ⌃⌘L to disable connections from a navigation panel. You can keep typing in the editor. Late input from a dismissed query stays separate.

- 第七轮整体审查指出导航焦点可能停留在已关闭面板，命令锁定路径还可能留下展开的引用。修订前，查询界面锁定后焦点断言失败，命令锁定清理检查失败。
- 修订后，五种入口均通过带有效授权的快捷键测试，分别检查停止交付、正文未变、编辑焦点和下一次输入。命令锁定清理引用，组字和延迟回调回归通过。桌面 244 通过、1 忽略，上一版本重开 v3 和 v4 合成副本通过。

## LL-78 · 在委派预览和操作提示上打开浮层

在委派预览、引用候选或操作提示可见时，可以查找或浏览命令。Esc 回到原状态。退出确认优先，先按 Esc 取消确认再查找。
Search and browse commands without losing a delegation preview, reference suggestions or action feedback. Press Esc to return. Dismiss a pending exit prompt first.

- 第七轮整体审查 B10、B11。修订前，打开查找会清掉段落转任务的确认栏。现在按浏览、翻页或取消区分临时操作，保留原布局及反馈。实际执行命令仍使原预览和引用候选失效。紧急锁定继续优先。
- 在 1150 × 900 的 GPUI 窗口分别检查转换确认、转换成功、记忆确认成功、页面引用候选、任务委派预览。逐项经顶栏点击及 ⌘/ 打开、键入、Esc 退出，核对标题、首块圆点、完整选区、文档及原生编辑焦点，并执行锁定命令。另测退出确认。桌面 248 通过、1 忽略，上一版本重开 v3、v4 合成副本通过。
- 复审补测在两个浮层内反复按 ⌘F、⌘/，原查询字段和位置保持不变。调整委派内容选取、写权限与时长后，打开和取消两个浮层均保留完整授权草稿，未发出授权。
- 标题校验提示改在顶栏显示，悬停可查看完整内容。输入重复标题后修正，点击查找提交标题并打开浮层。测试核对提示、标题、正文和 Esc 返回的位置。

## LL-78 · 取消更多菜单和无匹配回车

展开 More actions 后按 Esc、在空查找或无匹配命令中按回车，均保留未提交的委派选项。选中实际命令、创建页面或跳转后清除旧预览。
Dismiss More actions or press Return without a result to keep your delegation choices. Selecting a command, creating a page or opening a search result clears the previous preview.

- 第八轮整体审查 B12。修订前 GPUI 测试确认，打开更多菜单会让任务委派页标题从 272 点移到 81 点，无匹配回车会丢失转换确认。
- 修订后，在 More actions 开关和两个空结果回车路径中，检查标题和首块圆点、附加内容、写权限、有效期与整份授权草稿。五类前置状态补查无匹配项回车，执行锁定仍清除候选和旧预览。桌面测试 248 通过、1 忽略。上一版本重开 v3、v4 合成副本通过。

## LL-78 · 隐藏的 Memory 与键盘查找

先打开 Memory，再进入委派预览。此时 ⌘F 和顶栏查找均打开普通查找。按 Esc 关闭查找保留委派选择，再按 Esc 取消委派。Memory 恢复显示后可用 ⌘F 搜索记忆。
With Memory hidden by a delegation preview, ⌘F opens Find. Esc closes Find without losing your choices. Press Esc again to cancel the preview and return to Memory.

- 第九轮 B13。修订前，已调整委派的任务先前打开过 Memory 时，⌘F 进入记忆检索，测试无法再定位普通页标题。修订后，键盘分派和显示采用同一可见性条件。
- 增补 GPUI 操作覆盖 More、空结果回车、命令菜单、⌘F、顶栏点击与 Esc，前后比对调整过的完整授权草稿。委派期间从 More 请求 All Pages 被拒时，恢复编辑焦点。桌面 248 通过、1 忽略，上一版重开 v3、v4 副本通过。

## LL-93 · Memory 与委派修订后全量复测

本轮产品提交 `cb8a8f31daffb8d69ce708ef23c742a8f43af7e5eff3574e603a339f3cc7c411`。第十轮整体双审覆盖代码和自动回归。本节单独记录修订后的实机结果，前文各版读数只归原包。最终审查记录另附。

Open Memory, then use Find and the command menu. Closing either should leave the title and first bullet where they were. In a delegation preview, use Find and press Esc to return without losing the options you selected. Press Esc again to return to Memory.

### 候选与隔离

- 2027-01-02，macOS 27.2.1（26B131），Mac16,6，Retina 2×。A、B 的测试进程均使用 `TZ=Etc/GMT+8`（UTC−8），日历日期与相同合成种子 2027-01-01 一致。未修改系统时钟和时区。临时 HOME 禁网，隔离真实工作区，每次启动前逐字节比对 redb 副本。仅 B 接收测试按键。只截取隔离测试窗口，微信候选窗仅取几何信息。
- 库外目录 b106。工作区、审查副本和冻结源码共核对 150 项，排除文档。清单 full 的 SHA-256 为 `07ad34f4c137a3c8335252d656786e8730bd4ee32633d4f4a3438ea089eebbf2`，sources 为 `c67ed2a353defc7732519cd4a5689f2a6480cfc6bc4f8483ed204cfb77a841a6`，Cargo.lock 为 `aeb2bdda326d1cc9750961cf262e95ff06cd643ddcdc529f0d16916780134ae9`。
- 沿用 LL-75 探针，probe-index 为 `289da3f9e4854ea88c204a4f2da432813a7391c0099b4098bf1a17841ea085ad`。本轮签名 Release 测量包的主程序为 `23a448ec20c370e7b18fe92024081e06d8f8d36135950cdd088061c4f3de1981`，MCP 为 `96baa1a7a1dcd5efd2a210139671e2d10b73cf3e9ab52c3366a75562c6dc491e`。安装版无测量探针。终审材料中的 `proof/latest/acceptance` 保存脚本、日志和摘要，原图与库留在本机。

### V1 与 V2 · 窗口、输入和分栏

- 1150×760、680×700、727×700、728×700、1745×987 五档英文界面各三轮。标题取消、命令设置二级标题、查找返回依次为 2、3、4 步。在 1150 宽另测拆分、切栏、关闭和正文点击、空日输入、历史日点击各三次，见 logs/views 和 checkB。
- 系统字体、苹方、Menlo 可用，Inter 不可用。扣除标题栏后按 2× 换算。727 宽仅活动栏，728 宽两栏。1150 宽普通页首块圆点中心 (329.5,168.5)，四级缩进步长 27、行距 28。斜杠菜单边线 y=183 和 480。打开、悬停与关闭时标题、首块圆点取样像素不变。见 logs/fonts、pixelsB 和 geometry-run。
- 原生微信拼音在正文、标题、搜索、命令和空日各确认和取消一次。11 次尝试取得 10 个有效样本，确认只在目标处出现一次「你好」，取消零落字。注入跨日旧事件均被拒绝，组字期间焦点保留。命令确认发生一次未进入组字，排除并保留记录。见 logs/ime、checkB、validate106 和 interrupted。
- 正文候选窗由 (694,442) 移到 (799,442)。在 q0 确认中文，退出命令并撤销、重做，再开菜单时查询已清空。三个只读预览均从 r7 返回 r7。见 logs/full-followB、full-runfinal、full-preview。
- 圆点中心及四向偏移 5 点的右击均打开菜单，正文首字未触发。菜单首末完整行点击后都进入 r2。另测两栏查找与命令、F6、Tab、Esc、标题错误、长词与 60 级缩进。见 logs/full-bounds、full-go、focus-run、full-more 和 extra-run。

### 输入法位置与修订项复核

- 候选窗位置补查与上述 11 次输入分开统计。首批及追加 FF 共 10 次。FF-menu-0、2、4 未进入组字。FF-title-1 和 FF-menu-3 曾有候选窗，操作分段时已退出组字。后者按空格后没有「你好」，原校验报错，见 logs/fields、fieldcheck-original。驱动在两段之间会恢复原输入源，原输入源为 ABC 时可能中断组字。保留上述异常，不据此推断所有未组字的原因。
- 在同一包另做完整 FU 六次。先切微信拼音，按键、读候选位置、截图、确认或取消期间保持输入源，结束逐次恢复 ABC。空前缀和 abc 前缀各一次。标题候选窗左上角 (681,390) 与 (742,395)，搜索 (969,345) 与 (994,345)，命令 (705,444) 与 (730,443)。三处文字底部分别为 381.5、338、437，均未被遮挡。六次截图前均在组字。标题和搜索取消零落字，命令确认只落在查询字段一次。见 follow106.py、fieldfollow106.py、logs/fields-follow 和 fieldcheck。
- 1150×760 打开 Memory，点击顶栏查找后关闭，再开关命令菜单。五次记录均为 r18。标题墨迹左上角 (332,324.5)，首个任务框中心 (325.5,402.5)，五张截图位置一致。见 logs/revised-memory106、Memory-bounds。焦点、委派选项和不同窗口宽度的额外检查使用 GPUI 回归。
- 728 宽下 pair4 从记忆检索切回左栏，右击右栏的 Guide 块，菜单在右栏。pair5 的普通页只读预览显示 Station Alpha，空日没有暴露后台内容，提示仍为通用 Stale。done3 已完成任务提示 Select an unfinished task，未启用紧急锁定。另在 active1 打开 Evidence 并查找 task，紧急锁定后查找结果消失，正文保留在 r14。见 logs/revised-rev4、revised-v91 和 revised-panel99。
- 上述 layout106、pair4、pair5、done3、active1 副本均由基线、上一版与本版重开，文档和授权与种子一致。见 logs/extra-read-a2、extra-read-an78r1 和 extra-read-am78br1。两组按键重开后均为 r101，原文和新增的 100 个字符逐字匹配。另核对长词、长标题、深度 60、中文命令撤销重做与预览，见 logs/reopen99 和 writing_ 系列日志。

### V3 与 V4 · 关系、授权及回退

- 使用独立样本逐项检查查询、反链、手工补链、预览、模板、撤销重开和局部图。固定映射见 logs/aliases，核心 1 项、桌面 7 项通过。另有边界与浮层 2 项通过，见 logs/edges。格式检查通过。根测试 443 通过、7 忽略，桌面单独 248 通过、1 忽略。两者有重合，均无失败。
- 对本版关闭的 v3、v4 副本，分别用 LL-75 基线、上一版 `28f9f88` 和本版重开。三者核对文档快照和规范化原生备份，摘要依次为 `7f93abe3097e6fdb88fb574b420655455654b84a7804c8c597bafbf6e237e78f` 和 `d5f4c767e1a5fa29cb4faf8fb6a056c88483ce1fb24924e9197b94dfb486eb00`。各库一项已终止授权，其接收方、文档和任务一致。反向由本版读取基线的两份关闭副本。见 logs/pairs、reopen-a2、reopen-an78r1、reopen-am78br1 和 reopen-A。仅原生备份用于往返，Markdown 损失沿用前文说明。
- 写入超时和磁盘满两条故障路径均保留未保存的编辑，恢复后检查最新内容。见 logs/fault。GPUI 回归覆盖锁定后恢复焦点、已隐藏的 Memory 不接管委派查找、取消查找和空结果回车保留调整后的委派草稿。见 logs/desktop。委派参数逐项比对由自动回归完成。

### V5 · 重新测量

同场开库 8 项为 0.938～0.998 倍。36 轮正式滚动最少 397 个有效帧，最大帧间隔 p95 为 8.333 ms，停滚填充上界最大 149.924 ms。普通、混合各 100 键，p95 分别为 49.259 和 51.254 ms。

仅开库按用户批准的同场对照判定。1150×760，单位毫秒，沿用上文的计时起止点和预热规则。先列本包独立测量与历史 LL-75 的比值。超出 1.25 的共 0 项（无）。上文原 B 的五项失败保持原样。

| 样本 | 冷开三轮 | 中位 | 比值 | 复开三轮 | 中位 | 比值 |
| --- | --- | --- | --- | --- | --- | --- |
| dense | 283.925 / 282.11 / 285.51 | 283.925 | 0.977 | 281.073 / 301.291 / 276.224 | 281.073 | 1.041 |
| sparse | 82.437 / 81.456 / 88.279 | 82.437 | 1.067 | 118.165 / 102.886 / 110.58 | 110.58 | 1.24 |
| long | 100.249 / 97.666 / 100.274 | 100.249 | 1.008 | 148.762 / 115.25 / 123.589 | 123.589 | 0.936 |
| mix | 82.333 / 81.471 / 90.944 | 82.333 | 1.046 | 100.856 / 114.48 / 90.891 | 100.856 | 1.213 |

下表为同场 A 与最终包。冷开顺序 AB、BA、AB、BA，首对预热。复开在各自进程中先 A 后 B，各一次预热及三次正式。逐项通过，无跨表挑选样本。diagnose.py 负责采集，recheck93.py 重算每次首帧。

| 样本 | 项目 | A 三轮 | A 中位 | 最终包三轮 | 最终包中位 | 比值 |
| --- | --- | --- | --- | --- | --- | --- |
| mix | 冷开 | 79.988 / 89.733 / 86.314 | 86.314 | 82.21 / 83.828 / 81.466 | 82.21 | 0.952 |
| mix | 复开 | 99.846 / 113.885 / 105.083 | 105.083 | 90.421 / 109.099 / 99.025 | 99.025 | 0.942 |
| sparse | 冷开 | 85.33 / 84.081 / 81.343 | 84.081 | 81.176 / 81.444 / 81.723 | 81.444 | 0.969 |
| sparse | 复开 | 89.248 / 90.88 / 102.08 | 90.88 | 89.271 / 68.292 / 98.264 | 89.271 | 0.982 |
| long | 冷开 | 107.265 / 101.432 / 107.551 | 107.265 | 101.331 / 100.585 / 99.11 | 100.585 | 0.938 |
| long | 复开 | 136.414 / 115.432 / 132.315 | 132.315 | 135.537 / 123.001 / 131.918 | 131.918 | 0.997 |
| dense | 冷开 | 292.109 / 282.308 / 283.512 | 283.512 | 283.03 / 282.784 / 283.225 | 283.03 | 0.998 |
| dense | 复开 | 284.733 / 312.95 / 272.671 | 284.733 | 280.842 / 305.99 / 276.228 | 280.842 | 0.986 |

滚动仍按每组预热一轮、正式三轮，每轮 400 步，十次往返回顶。单元格依次为有效帧数、帧间隔 p95、停滚填充上界、第 2 次至末次回顶常驻数。audit.py 同时检查稳定窗口内的实际内容、空洞和视图数量。

| 样本 | 宽度 | 第 1 轮 | 第 2 轮 | 第 3 轮 |
| --- | --- | --- | --- | --- |
| dense | 1150 | 400/8.333/149.893/5→5 | 400/8.333/149.917/5→5 | 399/8.333/149.893/5→5 |
| dense | 680 | 400/8.333/149.87/5→5 | 399/8.333/149.779/5→5 | 400/8.333/149.9/5→5 |
| dense | 1745 | 400/8.333/149.812/7→7 | 400/8.333/149.887/7→7 | 400/8.333/149.911/7→7 |
| sparse | 1150 | 400/8.333/149.899/5→5 | 400/8.333/149.908/5→5 | 400/8.333/149.89/5→5 |
| sparse | 680 | 399/8.333/149.893/5→5 | 399/8.333/149.858/5→5 | 400/8.333/149.893/5→5 |
| sparse | 1745 | 400/8.333/149.797/7→7 | 400/8.333/149.901/7→7 | 400/8.333/148.994/7→7 |
| long | 1150 | 400/8.333/149.876/3→3 | 400/8.333/149.924/3→3 | 397/8.333/149.914/3→3 |
| long | 680 | 399/8.333/149.907/3→3 | 400/8.333/149.907/3→3 | 400/8.333/149.905/3→3 |
| long | 1745 | 400/8.333/149.818/3→3 | 400/8.333/149.811/3→3 | 399/8.333/149.913/3→3 |
| mix | 1150 | 400/8.333/149.893/2→2 | 400/8.333/149.909/2→2 | 400/8.333/149.905/2→2 |
| mix | 680 | 400/8.333/149.899/2→2 | 398/8.333/149.892/2→2 | 399/8.333/149.861/2→2 |
| mix | 1745 | 400/8.333/149.894/2→2 | 400/8.333/149.904/2→2 | 400/8.333/149.921/2→2 |

按键仍与 LL-75 固定值比较。present.py 按修订逐键匹配下一键前的独立呈现，关闭后重开核对全部字符与原文。

| 样本 | 键数 | 固定 A p95 | 最终包 p95 | 最终包最大 | p95 比值 |
| --- | --- | --- | --- | --- | --- |
| keys-B-normal | 100 | 49.098 | 49.259 | 53.338 | 1.003 |
| B-keys-mix | 100 | 49.083 | 51.254 | 57.419 | 1.044 |

### 验收边界与回退

- 当地时间 08:34:11 至 08:52:53 完成前台测试。测试进程均已退出，临时 HOME 已清理，输入源恢复为 ABC。135 张测试窗口截图和 88 份关闭副本的摘要见 images、closed-hashes。主流程、补测与重开分别记录返回码。脚本正常退出和样本有效性分开判断。
- 保留未组字、窄屏文字裁切、超长同名模板难以区分和部分通用错误提示等局限。第十轮静态审查另提示单栏下在委派预览中依次按 ⌘/、⌘J 可能重置临时选项，祖先路径可能截断组合表情，开启查找可能取消尚未确认的补链。此轮未改这些行为。正常重开不保证强制终止时可找回未落盘编辑。未推算真人效率，第五阶段真实仓试点仍待验证。
- 本次只追加交接记录，文档可回退至 `cb8a8f31`。产品按前文逐卡回退，仅使用关闭副本。最终整体双审结论在库外另附。
