//! Device preferences are independent of the currently open graph.
use super::*;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) enum Language {
    #[default]
    System,
    English,
    Chinese,
}
impl Language {
    fn code(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::English => "en",
            Self::Chinese => "zh-Hans",
        }
    }
    fn chinese(self, system: Option<&str>) -> bool {
        match self {
            Self::System => system
                .and_then(|s| s.split(['-', '_', '.']).next())
                .is_some_and(|s| s.eq_ignore_ascii_case("zh")),
            Self::English => false,
            Self::Chinese => true,
        }
    }
}
pub(crate) struct Locale {
    file: Option<PathBuf>,
    choice: Language,
    chinese: bool,
}
impl gpui_kit::Global for Locale {}
impl Locale {
    pub(super) fn session_only() -> Self {
        Self {
            file: None,
            choice: Language::System,
            chinese: Language::System.chinese(sys_locale::get_locale().as_deref()),
        }
    }
    pub(super) fn read_choice(file: &Path) -> anyhow::Result<Option<Language>> {
        let metadata = match file.symlink_metadata() {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        anyhow::ensure!(
            metadata.is_file() && metadata.len() < 64,
            "Unexpected language.txt"
        );
        Ok(Some(match std::fs::read_to_string(file)?.trim() {
            "zh-Hans" => Language::Chinese,
            "en" => Language::English,
            "system" => Language::System,
            _ => anyhow::bail!("Unrecognized language.txt"),
        }))
    }

    pub fn load(home: &Path) -> Self {
        let file = home.join("language.txt");
        let choice = if home.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            Self::read_choice(&file).ok().flatten().unwrap_or_default()
        } else {
            Language::System
        };
        Self {
            file: Some(file),
            choice,
            chinese: choice.chinese(sys_locale::get_locale().as_deref()),
        }
    }
    pub(super) fn save(&mut self, choice: Language) -> anyhow::Result<()> {
        if choice != self.choice
            && let Some(file) = &self.file
        {
            let dir = file.parent().unwrap();
            anyhow::ensure!(
                dir.symlink_metadata()?.is_dir(),
                "Preferences directory unavailable"
            );
            let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
            writeln!(tmp, "{}", choice.code())?;
            tmp.as_file().sync_all()?;
            match Self::read_choice(file)? {
                Some(current) => {
                    anyhow::ensure!(
                        current == self.choice,
                        "Language changed. Reopen LibraLine."
                    );
                    tmp.persist(file)?;
                }
                None => {
                    tmp.persist_noclobber(file)?;
                }
            }
        }
        self.choice = choice;
        self.chinese = choice.chinese(sys_locale::get_locale().as_deref());
        Ok(())
    }
}
pub fn temporary(cx: &App) -> bool {
    cx.try_global::<Locale>().is_some_and(|l| l.file.is_none())
}
pub fn choice(cx: &App) -> Language {
    cx.try_global::<Locale>()
        .map(|l| l.choice)
        .unwrap_or_default()
}
pub fn zh(cx: &App) -> bool {
    cx.try_global::<Locale>().is_some_and(|l| l.chinese)
}
pub fn save(language: Language, cx: &mut App) -> anyhow::Result<()> {
    if cx.has_global::<Locale>() {
        cx.global_mut::<Locale>().save(language)?;
    } else if language != Language::System {
        anyhow::bail!("Preferences directory unavailable")
    }
    Ok(())
}
pub fn tr<'a>(cx: &App, en: &'a str, cn: &'a str) -> &'a str {
    if zh(cx) { cn } else { en }
}
pub fn english(s: &str) -> &str {
    match s {
        "保存一份并留在此处" => "Save one and stay",
        "放弃全部并继续" => "Discard all and continue",
        "页面链接" => "Page Reference",
        "块引用" => "Block Reference",
        "分栏" => "Split view",
        "关栏" => "Close pane",
        "查找" => "Find",
        "查找文档或块" => "Find a page or block",
        "⌕  查找文档或块   ⌘F" => "⌕  Find a page or block   ⌘F",
        "/  命令" => "/  Commands",
        "切换工作区" => "Switch graph",
        "收起侧栏" => "Hide sidebar",
        "切换当前页快捷方式" => "Toggle shortcut",
        "更多操作" => "More actions",
        "清空搜索" => "Clear search",
        "命令" => "Commands",
        "今天 · 任务" => "Today · Tasks",
        "跳转日期" => "Go to date",
        "前一天" => "Previous day",
        "后一天" => "Next day",
        "打开原件" => "Open original",
        "从快捷方式移除" => "Remove shortcut",
        "添加到快捷方式" => "Add shortcut",
        "回到今天" => "Back to today",
        "日历" => "Calendar",
        "新建" => "New",
        "展开侧栏" => "Show sidebar",
        "工作区" => "Graph",
        "新建工作区" => "New Graph",
        "回到编辑器 Esc" => "Back to editor Esc",
        "确定 ↵" => "Confirm ↵",
        "取消" => "Cancel",
        "取消 Esc" => "Cancel Esc",
        "创建此页面" => "Create page",
        "上一页" => "Previous",
        "下一页" => "Next",
        "加载失败 · 重试" => "Load failed · Retry",
        "建立草稿并分栏" => "Create draft and split",
        "建立单日草稿" => "Create daily draft",
        "‹ 返回" => "‹ Back",
        "搜索工作区" => "Search graph",
        "跳转日期 · YYYY-MM-DD" => "Go to date · YYYY-MM-DD",
        "日期 YYYY-MM-DD · 留空取消安排" => "Date YYYY-MM-DD · Clear to unschedule",
        "公式源码 · LaTeX" => "LaTeX source",
        "图片替代文本" => "Image description",
        "文档标题" => "Page title",
        "按规范标题识别 · 与原文共享草稿" => "Shared draft with the original page",
        "已离开编辑位置 · 点击日期跳回" => "Click the date to return to your edit",
        "正在组合输入" => "Composing",
        "输入 / 查看命令 · F6 选择按钮" => "Type / for commands · F6 for controls",
        "保存中" => "Saving",
        "已保存" => "Saved",
        "未保存" => "Unsaved",
        "保存失败" => "Save failed",
        "结果待确认" => "Pending confirmation",
        "保存失败 · 重试" => "Save failed · Retry",
        "☰  文档" => "☰  Pages",
        "‹  本地文档   ⇧⌘B" => "‹  Local pages   ⇧⌘B",
        "已到最早记录" => "Start of history",
        "尚未选择工作区。打开已有工作区，或在空文件夹中开始。" => {
            "Open an existing graph or start in an empty folder."
        }
        "暂无任务" => "No tasks",
        "↑ ↓ 选择相邻日 · 回车跳转 · Esc 取消" => {
            "↑ ↓ Change day · Enter to go · Esc to cancel"
        }
        "正在输入" => "Composing",
        "没有匹配的命令" => "No matching commands",
        "输入标题或正文片段" => "Search by page title or text",
        "没有匹配项" => "No results",
        "未找到匹配页面" => "No matching pages",
        "拖动画布平移，滚轮缩放，点击节点打开页面" => {
            "Drag to pan, scroll to zoom, click a node to open its page"
        }
        "还没有页面。写下第一篇笔记后再来查看。" => {
            "Write your first note to see it here."
        }
        "暂无跨页引用，点击 Linked only 显示所有页面。" => {
            "No links yet. Turn off Linked only to show all pages."
        }
        "选取本地资料" => "Choose local source",
        "公式" => "Formula",
        "本地图片" => "Local image",
        "替代文本" => "Alt text",
        "链接" => "Link",
        "打开链接" => "Open link",
        "移除链接" => "Remove link",
        "删除线" => "Strikethrough",
        "清除样式" => "Clear formatting",
        "勾选任务" => "Toggle task",
        "缩进" => "Indent",
        "提升" => "Outdent",
        "上移" => "Move up",
        "下移" => "Move down",
        "折叠或展开" => "Collapse or expand",
        "聚焦" => "Focus",
        "返回" => "Back",
        "删除子树" => "Delete subtree",
        "复制" => "Copy",
        "复制子树" => "Copy subtree",
        "复制引用" => "Copy reference",
        "打开引用" => "Open reference",
        "引用别名" => "Alias",
        "移除引用" => "Remove reference",
        "块反链" => "Block backlinks",
        "页反链" => "Page backlinks",
        "粘贴" => "Paste",
        "粘贴纯文本" => "Paste as plain text",
        "撤销" => "Undo",
        "重做" => "Redo",
        "新建文档" => "New page",
        "改名" => "Rename",
        "左右分栏" => "Split view",
        "关闭当前栏" => "Close pane",
        "切换栏" => "Switch pane",
        "保存" => "Save",
        "新工作区" => "New graph",
        "打开工作区" => "Open graph",
        "导出 Markdown" => "Export Markdown",
        "备份" => "Back up",
        "记忆" => "Memory",
        "检索记忆" => "Search memory",
        "重建记忆索引" => "Rebuild memory index",
        "交接" => "Handoff",
        "协作" => "Collaboration",
        "升级证据副本" => "Upgrade evidence copy",
        "升级工作区" => "Upgrade graph",
        "恢复" => "Restore",
        "每日日记" => "Daily Notes",
        "今天" => "Today",
        "安排日期" => "Schedule",
        "粗体" => "Bold",
        "斜体" => "Italic",
        "高亮" => "Highlight",
        "标签 | https://…" => "Label | https://…",
        "类型 | 标签 | 定位符" => "Type | Label | Locator",
        "类别 | 标签 | 位置" => "Category | Label | Location",
        _ => s,
    }
}
pub fn label<'a>(cx: &App, s: &'a str) -> &'a str {
    if !zh(cx) {
        return english(s);
    }
    match s {
        "Daily Notes" => "每日日记",
        "Graph Overview" => "页面关系图谱",
        "All Pages" => "所有页面",
        "★    SHORTCUTS" => "★    快捷方式",
        "Find or Create Page" => "查找或创建页面",
        "LOCAL GRAPHS" => "本地工作区",
        "No matching graphs" => "没有匹配的工作区",
        "Open Graph…" => "打开工作区…",
        "New Graph…" => "新建工作区…",
        "⚙︎  Graphs and Settings" => "⚙︎  工作区和设置",
        "Reset" => "重置",
        "Linked only" => "仅有链接",
        _ => s,
    }
}

#[test]
fn locale_fallback_and_explicit_choice() {
    for tag in [None, Some("de-DE"), Some("en-US"), Some("zho")] {
        assert!(!Language::System.chinese(tag));
        assert!(Language::Chinese.chinese(tag));
    }
    for tag in ["zh-Hans-CN", "zh_CN.UTF-8", "ZH"] {
        assert!(Language::System.chinese(Some(tag)));
        assert!(!Language::English.chinese(Some(tag)));
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("language.txt");
    for bytes in [b"unknown".as_slice(), &[b'x'; 65], &[0xff]] {
        std::fs::write(&path, bytes).unwrap();
        let mut l = Locale::load(dir.path());
        assert_eq!(l.choice, Language::System);
        assert!(l.save(Language::English).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    std::fs::remove_file(&path).unwrap();
    for choice in [Language::English, Language::Chinese, Language::System] {
        Locale::load(dir.path()).save(choice).unwrap();
        assert_eq!(Locale::load(dir.path()).choice, choice);
    }
}
