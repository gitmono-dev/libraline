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
