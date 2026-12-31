//! Date identity is derived from open sessions, never a second source of truth.
use super::*;
use chrono::{Datelike, NaiveDate};

#[derive(Default)]
pub struct Daily {
    pub enabled: bool,
    generation: u64,
    pub current: Option<Key>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Key(u64, pub NaiveDate);

#[derive(Debug, PartialEq, Eq)]
pub enum Page {
    Empty,
    One(Id),
    Conflict(Vec<Id>),
}

pub fn title(day: NaiveDate) -> String {
    format!("Daily · {day}")
}

pub fn parse(name: &str) -> Option<NaiveDate> {
    let iso = name.strip_prefix("Daily · ")?;
    let day = NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok()?;
    ((1..=9999).contains(&day.year()) && name == title(day)).then_some(day)
}

impl Daily {
    pub fn switched(&mut self) {
        self.generation += 1;
        self.current = None;
    }
    pub fn key(&self, day: NaiveDate) -> Key {
        Key(self.generation, day)
    }
    pub fn ordinary(&self, name: &str) -> Result<()> {
        if self.enabled && parse(name.trim()).is_some() {
            return Err(Error::Duplicate);
        }
        Ok(())
    }
}

impl Desktop {
    // Rebuild the requested bucket on demand. A session cannot leave the
    // namespace during a write, so a pending title always has a live owner.
    pub fn resolve_day(&self, key: Key) -> Result<Page> {
        if !self.daily.enabled || key != self.daily.key(key.1) {
            return Err(Error::Stale);
        }
        if !(1..=9999).contains(&key.1.year()) {
            return Err(Error::Range);
        }
        let name = title(key.1);
        let docs: Vec<_> = self
            .workspace
            .documents()
            .filter(|d| d.title.trim() == name)
            .collect();
        Ok(match docs.as_slice() {
            [] => Page::Empty,
            [d] if d.title == name
                && !self.disk.pending.contains_key(&d.id)
                && !self.disk.uncertain.contains(&d.id) =>
            {
                Page::One(d.id)
            }
            _ => Page::Conflict(docs.iter().map(|d| d.id).collect()),
        })
    }

    pub fn check_day_link(&self, id: Id) -> Result<()> {
        if !self.daily.enabled {
            return Ok(());
        }
        let doc = self
            .workspace
            .documents()
            .find(|d| d.id == id)
            .ok_or(Error::Missing)?;
        if let Some(day) = parse(doc.title.trim())
            && self.resolve_day(self.daily.key(day))? != Page::One(id)
        {
            return Err(Error::Duplicate);
        }
        Ok(())
    }
}

impl Desktop {
    pub fn diary_available(&self) -> bool {
        self.daily.enabled && self.disk.store.is_some()
    }

    pub fn open_diary(&mut self) -> Result<()> {
        if !self.diary_available() || self.disk.choosing || self.repository.is_some() {
            return Err(Error::Dirty);
        }
        if self.tabs.iter().flatten().any(|p| p.marked) {
            return Err(Error::Composing);
        }
        self.calendar.refresh(chrono::Utc::now(), &chrono::Local);
        let key = self.daily.key(self.calendar.today);
        self.resolve_day(key)?;
        self.calendar.visible = false;
        self.board.task = None;
        self.board.memory = None;
        self.daily.current = Some(key);
        Ok(())
    }

    pub fn diary_preview(&self, width: f32, cx: &Context<Self>) -> gpui_kit::Div {
        use gpui_kit::{
            InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, rgb,
        };
        use ui::button;
        let key = self.daily.current.unwrap();
        let top = appearance::header()
            .id("diary-actions")
            .overflow_x_scroll()
            .child(self.nav_button(cx))
            .child(button("今天 · 任务", Op::Daily, false, cx))
            .child(button("回到编辑器 Esc", Op::Resume, false, cx))
            .child(button("打开工作区", Op::OpenWorkspace, false, cx))
            .child(button("新建工作区", Op::CreateWorkspace, false, cx))
            .child(button("保存", Op::Save, false, cx));
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0xffffff))
            .font_family(self.family)
            .text_color(rgb(appearance::INK))
            .track_focus(&self.calendar.focus)
            .capture_key_down(cx.listener(Self::key))
            .child(top);
        let mut body = div()
            .id("diary-preview")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .w_full()
            .max_w(px(appearance::WIDTH))
            .mx_auto()
            .px(px(appearance::inset(width)))
            .pt(px(36.))
            .child(appearance::title().child(format!(
                "{}  星期{}",
                key.1,
                ["一", "二", "三", "四", "五", "六", "日"]
                    [key.1.weekday().num_days_from_monday() as usize]
            )))
            .child("每日日记 · 仅供预览，尚未开放编辑和保存");
        match self.resolve_day(key) {
            Ok(Page::Empty) => body = body.child(div().mt_6().child("•   今日还没有记录")),
            result => {
                let ids = match result {
                    Ok(Page::One(id)) => {
                        body = body.child("按规范标题识别，原文保留");
                        vec![id]
                    }
                    Ok(Page::Conflict(ids)) => {
                        body = body.child("标题冲突或保存待确认，暂停创建。可打开原件核对。");
                        ids
                    }
                    _ => return root.child("日期已失效"),
                };
                for id in ids {
                    if let Some(i) = self.tabs.iter().position(|t| {
                        self.workspace
                            .session(t[0].id)
                            .is_ok_and(|s| s.doc().id == id)
                    }) {
                        let doc = self.workspace.session(self.tabs[i][0].id).unwrap().doc();
                        body = body.child(button(
                            format!("打开原件 · {} · {}", doc.title, id),
                            Op::Show(i),
                            false,
                            cx,
                        ));
                        for b in &doc.blocks {
                            body = body.child(
                                div()
                                    .pl(px(b.depth.min(12) as f32 * 16.))
                                    .child(format!("•   {}", b.content.body.plain())),
                            );
                        }
                    }
                }
            }
        }
        self.safety_bars(root, cx)
            .child(body)
            .child(ui::bar().child(self.status.clone()))
    }
}
