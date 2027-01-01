//! Local workspace bootstrap and display preferences. The name is never a path.
use super::*;
use anyhow::{Context as _, ensure};
use libraline_service::NoteService;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const SETTINGS: &str = "libraline-settings.txt";
#[derive(Default)]
pub(super) struct Preferences {
    pub name: String,
    pub stars: Vec<String>,
    pub collapsed: bool,
}

fn valid(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 64 && !name.chars().any(char::is_control)
}

impl Preferences {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(SETTINGS);
        let mut prefs = Self {
            name: dir
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| *n != ".libraline" && valid(n))
                .unwrap_or("LibraLine")
                .to_string(),
            ..Default::default()
        };
        if let Ok(m) = path.symlink_metadata()
            && m.is_file()
            && m.len() <= 65536
            && let Ok(data) = fs::read_to_string(path)
        {
            let mut lines = data.lines();
            if let Some(name) = lines.next().filter(|s| valid(s)) {
                prefs.name = name.into();
                prefs.stars = lines.map(str::to_owned).collect();
            }
        }
        prefs
    }
    fn save(&self, dir: &Path, name: &str, stars: &[String]) -> anyhow::Result<()> {
        let data = format!("{}\n{}", name, stars.join("\n"));
        ensure!(data.len() <= 65536, "快捷方式已满");
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(data.as_bytes())?;
        tmp.as_file().sync_all()?;
        tmp.persist(dir.join(SETTINGS))?;
        Ok(())
    }
}

fn open(home: &Path, evidence: bool) -> anyhow::Result<(PathBuf, NoteService)> {
    ensure!(home.is_absolute() && home.is_dir(), "HOME 不可用");
    let path = home.join(".libraline");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    if let Err(e) = builder.create(&path) {
        ensure!(
            e.kind() == std::io::ErrorKind::AlreadyExists && path.symlink_metadata()?.is_dir(),
            "无法使用默认工作区 · {e}"
        );
    }
    let db = path.join(libraline_store::FILE);
    let store = if db.try_exists()? {
        ensure!(db.symlink_metadata()?.is_file(), "数据库路径异常");
        NoteService::open_for(&path, evidence)?
    } else {
        // Settings remain available even if the graph could not open.
        // Only a recognized, regular preference file can precede first creation.
        for entry in fs::read_dir(&path)? {
            let entry = entry?;
            ensure!(
                entry.file_name() == "language.txt"
                    && locale::Locale::read_choice(&entry.path())?.is_some(),
                "目录非空且未找到数据库"
            );
        }
        NoteService::create_for(&path, evidence)?
    };
    Ok((path, store))
}

impl Desktop {
    pub fn start_home(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.open_home(std::env::var_os("HOME").as_deref().map(Path::new), w, cx);
    }
    pub(super) fn open_home(
        &mut self,
        home: Option<&Path>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let home = home.filter(|p| p.is_absolute() && p.is_dir());
        if home.is_none() {
            cx.set_global(locale::Locale::session_only());
        }
        let result = home
            .context("找不到 HOME")
            .and_then(|home| {
                let result = open(home, self.repo_evidence);
                let dir = home.join(".libraline");
                cx.set_global(locale::Locale::load(&dir));
                result
            })
            .and_then(|(path, store)| {
                self.recents = Recents::load(&path);
                self.attach(path, store, w, cx)
            });
        if let Err(e) = result {
            self.status = format!("默认工作区未打开 · {e:#} · 可用 ⌘O 选择其他工作区");
        }
    }
    pub fn show_settings(&mut self, cx: &mut Context<Self>) {
        self.show_field_with_margins(None, None, self.prefs.name.clone(), (6., 3.), cx);
        let f = self.field.as_mut().unwrap();
        f.settings = Some(locale::choice(cx));
        f.view.update(cx, |v, c| {
            v.set_theme_customizer(
                Some(Rc::new(|theme, _| {
                    *theme = RichTheme::dark();
                    theme.scrollbar.visibility =
                        gpui_rich::gpui::theme::ScrollbarVisibility::Hidden;
                    theme.canvas.surface_background = gpui_kit::rgb(0x182026).into();
                    theme.canvas.text = gpui_kit::rgb(0xe1e8ed).into();
                })),
                c,
            )
        });
    }
    pub fn settings(&mut self, op: Op, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let f = self.field.as_ref().ok_or(Error::Missing)?;
        if f.view
            .update(cx, |v, c| v.marked_text_range(w, c))
            .is_some()
        {
            return Err(Error::Composing);
        }
        match op {
            Op::Cancel => self.field = None,
            Op::SetLanguage(language) => self.field.as_mut().unwrap().settings = Some(language),
            Op::Apply | Op::Enter => {
                let language = f.settings.ok_or(Error::Missing)?;
                if self.disk.store.is_none() {
                    match locale::save(language, cx) {
                        Ok(()) => self.field = None,
                        Err(e) => {
                            self.status = format!(
                                "{} · {e}",
                                tr(cx, "Could not save language", "语言保存失败")
                            )
                        }
                    }
                    return Ok(());
                }
                let blocks = f.view.read(cx).document().blocks();
                let name = blocks
                    .first()
                    .map(text)
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                if blocks.len() != 1 || !valid(&name) {
                    self.status = tr(
                        cx,
                        "Use 1–64 characters on a single line.",
                        "工作区名称需为 1–64 个字符，不能换行",
                    )
                    .into();
                    return Ok(());
                }
                let renamed = self.prefs.name != name;
                if renamed {
                    if let Err(e) = self.prefs.save(&self.disk.path, &name, &self.prefs.stars) {
                        self.status = format!(
                            "{} · {e}",
                            tr(cx, "Could not save graph name", "工作区名称保存失败")
                        );
                        return Ok(());
                    }
                    self.prefs.name = name;
                    self.recents.remember(&self.disk.path, &self.prefs.name);
                }
                if let Err(e) = locale::save(language, cx) {
                    self.status = format!(
                        "{} · {e}",
                        if renamed {
                            tr(
                                cx,
                                "Graph name saved. Could not save language",
                                "工作区名称已保存，语言保存失败",
                            )
                        } else {
                            tr(cx, "Could not save language", "语言保存失败")
                        }
                    );
                } else {
                    self.field = None;
                }
            }
            _ => return Err(Error::Stale),
        }
        Ok(())
    }
    pub fn toggle_star(&mut self, id: Id) {
        let mut stars = self.prefs.stars.clone();
        let key = id.to_string();
        if stars.contains(&key) {
            stars.retain(|s| s != &key)
        } else {
            stars.push(key)
        }
        if let Err(e) = self.prefs.save(&self.disk.path, &self.prefs.name, &stars) {
            self.status = format!("快捷方式未保存 · {e}");
        } else {
            self.prefs.stars = stars
        }
    }
}

#[test]
fn home_reopens_without_overwriting() {
    let home = tempfile::tempdir().unwrap();
    let (dir, store) = open(home.path(), false).unwrap();
    let prefs = Preferences::load(&dir);
    assert_eq!(prefs.name, "LibraLine");
    prefs.save(&dir, "写作 / Home", &["a".into()]).unwrap();
    drop(store);
    let (same, _) = open(home.path(), false).unwrap();
    assert_eq!(same, dir);
    let p = Preferences::load(&same);
    assert_eq!(p.name, "写作 / Home");
    assert_eq!(p.stars, ["a"]);
    let other = tempfile::tempdir().unwrap();
    let occupied = other.path().join(".libraline");
    fs::create_dir(&occupied).unwrap();
    fs::write(occupied.join("keep"), "x").unwrap();
    assert!(open(other.path(), false).is_err());
    assert!(!occupied.join(libraline_store::FILE).exists());
}

// Only a successfully opened workspace enters this local list. Never scan the
// filesystem or open a recent store just to draw the menu.
#[derive(Default)]
pub(super) struct Recents {
    file: Option<PathBuf>,
    pub entries: Vec<(PathBuf, String)>,
}
impl Recents {
    pub(super) fn load(home: &Path) -> Self {
        let file = home.join("recent-workspaces.tsv");
        let mut list = Self {
            file: Some(file.clone()),
            entries: vec![],
        };
        if file
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= 65536)
            && let Ok(data) = fs::read_to_string(file)
        {
            for line in data.lines().take(12) {
                let Some((name, path)) = line.split_once('\t') else {
                    continue;
                };
                let path = PathBuf::from(path);
                if valid(name)
                    && path.is_absolute()
                    && !list.entries.iter().any(|(p, _)| p == &path)
                {
                    list.entries.push((path, name.into()));
                }
            }
        }
        list
    }
    pub fn remember(&mut self, path: &Path, name: &str) {
        if self
            .entries
            .first()
            .is_some_and(|(p, n)| p == path && n == name)
        {
            return;
        }
        self.entries.retain(|(p, _)| p != path);
        self.entries.insert(0, (path.into(), name.into()));
        self.entries.truncate(12);
        if let Some(file) = &self.file
            && self.entries.len() > 1
            && let Err(e) = self.persist(file)
        {
            eprintln!("Failed to update recent workspaces: {e}");
        }
    }
    fn persist(&self, file: &Path) -> anyhow::Result<()> {
        let mut tmp =
            tempfile::NamedTempFile::new_in(file.parent().context("missing settings directory")?)?;
        for (path, name) in &self.entries {
            if let Some(p) = path.to_str().filter(|p| !p.chars().any(char::is_control)) {
                writeln!(tmp, "{name}\t{p}")?;
            }
        }
        tmp.persist(file)?;
        Ok(())
    }
    pub fn matching(&self, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(i, (_, name))| name.to_lowercase().contains(&q).then_some(i))
            .collect()
    }
}

#[derive(Default)]
pub(super) struct Switcher {
    pub query: String,
    pub selected: usize,
    pub scroll: gpui_kit::ScrollHandle,
}
impl Desktop {
    pub(super) fn show_filter(&mut self, hint: &'static str, cx: &mut Context<Self>) {
        self.show_field_with_margins(None, None, String::new(), (3., 1.), cx);
        let f = self.field.as_mut().unwrap();
        f.view.update(cx, |v, c| {
            v.set_placeholder(Some(hint.into()), c);
            v.set_theme_customizer(
                Some(Rc::new(|theme, _| {
                    *theme = RichTheme::light();
                    theme.scrollbar.visibility =
                        gpui_rich::gpui::theme::ScrollbarVisibility::Hidden;
                    theme.canvas.muted_text = gpui_kit::rgb(0x9aaab7).into();
                    theme.canvas.surface_background = gpui_kit::rgb(0xffffff).into();
                })),
                c,
            );
        });
    }
    pub fn show_switcher(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_filter(tr(cx, "Search", "搜索"), cx);
        let f = self.field.as_mut().unwrap();
        f.switcher = Some(Switcher::default());
        cx.observe_in(&f.view, w, |h, v, _, c| {
            let Some(menu) = h
                .field
                .as_mut()
                .filter(|f| f.view == v)
                .and_then(|f| f.switcher.as_mut())
            else {
                return;
            };
            let query = v
                .read(c)
                .document()
                .blocks()
                .first()
                .map(text)
                .unwrap_or_default();
            if menu.query != query {
                menu.query = query.to_owned();
                menu.selected = 0;
                menu.scroll.scroll_to_item(0);
                c.notify();
            }
        })
        .detach();
    }
    pub fn switcher_action(
        &mut self,
        op: Op,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let f = self.field.as_mut().ok_or(Error::Missing)?;
        let menu = f.switcher.as_mut().ok_or(Error::Stale)?;
        if f.view
            .update(cx, |v, c| v.marked_text_range(w, c))
            .is_some()
        {
            return Err(Error::Composing);
        }
        let hits = self.recents.matching(&menu.query);
        let op = match op {
            Op::Apply | Op::Enter => {
                let Some(i) = hits.get(menu.selected) else {
                    return Ok(());
                };
                Op::SelectWorkspace(*i)
            }
            Op::CycleWorkspace(down) => {
                let n = hits.len();
                if n > 0 {
                    menu.selected = (menu.selected + if down { 1 } else { n - 1 }) % n;
                    menu.scroll.scroll_to_item(menu.selected)
                }
                return Ok(());
            }
            other => other,
        };
        match op {
            Op::ClearWorkspace => self.show_switcher(w, cx),
            Op::Cancel | Op::Workspaces => self.field = None,
            Op::SelectWorkspace(i) if hits.contains(&i) => {
                self.field = None;
                if self.recents.entries[i].0 != self.disk.path {
                    self.intent(Intent::Recent(i), false, w, cx)
                }
            }
            Op::OpenWorkspace | Op::CreateWorkspace | Op::Settings => {
                self.field = None;
                return self.run(op, w, cx);
            }
            _ => return Err(Error::Stale),
        }
        Ok(())
    }
}
