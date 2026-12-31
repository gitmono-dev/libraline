//! A local civil day over the open drafts. Never a second copy of the tasks.
use super::*;
use chrono::{Datelike, Local, NaiveDate, TimeZone, Utc};
use gpui_kit::{
    FocusHandle, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, rgb,
};
use libraline_core::{access::Schedule, graph::Target, workflow::State};
use ui::{bar, button};

pub struct Calendar {
    pub focus: FocusHandle,
    enabled: bool,
    pub visible: bool,
    pub today: NaiveDate,
    epoch: u64,
}
impl Calendar {
    pub fn new(cx: &mut Context<Desktop>) -> Self {
        Self {
            focus: cx.focus_handle(),
            enabled: false,
            visible: false,
            today: Local::now().date_naive(),
            epoch: 0,
        }
    }
    pub fn refresh(&mut self, now: chrono::DateTime<Utc>, zone: &impl TimeZone) -> bool {
        let date = now.with_timezone(zone).date_naive();
        std::mem::replace(&mut self.today, date) != date
    }
    pub fn switched(&mut self) {
        self.epoch += 1;
        self.visible = self.enabled;
        self.refresh(Utc::now(), &Local);
    }
}
pub struct Item {
    pub op: Op,
    pub title: String,
    pub context: String,
}
impl Desktop {
    pub fn start_calendar(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.calendar.enabled = true;
        self.calendar.switched();
        self.focus(w, cx);
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(5))
                    .await;
                if weak
                    .update(cx, |h, cx| {
                        if h.calendar.refresh(Utc::now(), &Local) && h.calendar.visible {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach()
    }
    pub fn today(&mut self) -> Result<()> {
        if self.tabs.iter().flatten().any(|p| p.marked) {
            return Err(Error::Composing);
        }
        if self.disk.choosing {
            return Err(Error::Dirty);
        }
        self.refresh_agenda()?;
        self.calendar.visible = true;
        self.calendar.refresh(Utc::now(), &Local);
        self.board.task = None;
        self.board.memory = None;
        Ok(())
    }
    // Body saves also invalidate dates and proposals. They do not emit
    // collaboration events, so refresh on entry and after pending receipts.
    pub fn refresh_agenda(&mut self) -> Result<()> {
        if let Some(owner) = &self.disk.store {
            self.board.current = Some(owner.history(None).map_err(|_| Error::Stale)?);
        }
        Ok(())
    }
    pub fn visit(&mut self, doc: Id, task: Id, epoch: u64, cx: &mut Context<Self>) -> Result<()> {
        if self.calendar.epoch != epoch
            || !self.workspace.documents().any(|d| {
                d.id == doc
                    && d.block(task)
                        .is_ok_and(|b| matches!(b.content.kind, Kind::Task { .. }))
            })
        {
            return Err(Error::Stale);
        }
        self.jump(Target::row(doc, task), cx)?;
        self.calendar.visible = false;
        Ok(())
    }
    pub fn start_date(&mut self, doc: Id, task: Id, cx: &mut Context<Self>) -> Result<()> {
        let s = self.workspace.session(self.active().id)?;
        if !matches!(s.doc().block(task)?.content.kind, Kind::Task { .. }) {
            return Err(Error::Structure);
        }
        if s.dirty() || self.disk.pending.contains_key(&doc) || self.disk.uncertain.contains(&doc) {
            return Err(Error::Dirty);
        }
        let h = self
            .disk
            .store
            .as_ref()
            .ok_or(Error::Dirty)?
            .history(None)
            .map_err(|_| Error::Stale)?;
        let previous = h.access.dates.get(&(doc, task)).copied();
        let revision = h
            .versions
            .get(&doc)
            .and_then(|v| v.block(task))
            .ok_or(Error::Stale)?;
        self.show_field(
            None,
            None,
            previous
                .unwrap_or_else(|| Local::now().date_naive())
                .to_string(),
            cx,
        );
        self.field.as_mut().unwrap().date = Some((
            doc,
            Schedule {
                task,
                revision,
                previous,
                day: None,
            },
        ));
        Ok(())
    }
    pub fn set_date(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let f = self.field.as_ref().ok_or(Error::Missing)?;
        let (doc, mut change) = f.date.clone().ok_or(Error::Missing)?;
        let s = self.workspace.session(self.active().id)?;
        if s.dirty() || s.doc().id != doc || f.revision != s.doc().revision {
            return Err(Error::Stale);
        }
        let view = f.view.read(cx);
        let [line] = view.document().blocks() else {
            return Err(Error::Range);
        };
        let value = text(line);
        let value = value.trim();
        if !value.is_empty() {
            let date = value.parse::<NaiveDate>().map_err(|_| Error::Range)?;
            if date.year() < 1 || date.to_string() != value {
                return Err(Error::Range);
            }
            change.day = Some(date);
        }
        if change.day != change.previous {
            let owner = self.disk.store.as_ref().ok_or(Error::Dirty)?;
            owner.schedule(doc, change).map_err(|_| Error::Stale)?;
            self.field = None;
            self.board.current = Some(owner.history(None).map_err(|_| Error::Stale)?);
            self.status = "已更新任务日期".into();
        }
        self.field = None;
        Ok(())
    }
    pub fn agenda(&self) -> [Vec<Item>; 3] {
        let mut groups = [vec![], vec![], vec![]];
        let history = self.board.current.as_ref();
        for tab in &self.tabs {
            let s = self.workspace.session(tab[0].id).unwrap();
            let d = s.doc();
            for b in &d.blocks {
                let Kind::Task { done } = b.content.kind else {
                    continue;
                };
                let day = history.and_then(|h| h.access.dates.get(&(d.id, b.id)));
                let today = day == Some(&self.calendar.today);
                if done && !today {
                    continue;
                }
                let state = if done {
                    State::Done
                } else {
                    history
                        .and_then(|h| h.versions.get(&d.id).map(|v| h.access.state(b.id, v)))
                        .unwrap_or(State::Pending)
                };
                let (group, label) = match state {
                    State::Pending => (1, "待办"),
                    State::Running => (2, "进行中"),
                    State::Question => (2, "待答复"),
                    State::Review => (2, "待审阅"),
                    State::Paused => (1, "已暂停"),
                    State::Failed => (1, "失败"),
                    State::Done => (0, "已完成"),
                };
                let title = b.content.body.plain();
                groups[if today { 0 } else { group }].push(Item {
                    op: Op::Visit(d.id, b.id, self.calendar.epoch),
                    title: if title.trim().is_empty() {
                        "未命名任务".into()
                    } else {
                        title
                    },
                    context: format!(
                        "{}{}  ·  {label}  ·  {}",
                        d.title,
                        if s.dirty() { " • 未保存" } else { "" },
                        day.map_or("未安排".into(), ToString::to_string)
                    ),
                });
            }
        }
        groups
    }
    pub fn daily_view(&self, width: f32, cx: &Context<Self>) -> gpui_kit::Div {
        use Op::*;
        let day = self.calendar.today;
        let weekday = ["一", "二", "三", "四", "五", "六", "日"]
            [day.weekday().num_days_from_monday() as usize];
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0xffffff))
            .font_family("PingFang SC")
            .text_color(rgb(appearance::INK))
            .track_focus(&self.calendar.focus)
            .capture_key_down(cx.listener(Self::key))
            .child(
                appearance::header()
                    .id("today-top")
                    .overflow_x_scroll()
                    .child(self.nav_button(cx))
                    .child(button("打开工作区", OpenWorkspace, true, cx))
                    .child(button("新建工作区", CreateWorkspace, false, cx))
                    .child(button("新建文档", New, false, cx))
                    .child(button("回到编辑器 Esc", Resume, false, cx)),
            );
        if self.disk.confirm.is_some() {
            root = root.child(
                bar()
                    .child("有未保存文档")
                    .child(button("保存一份并留在此处", SaveDirty, true, cx))
                    .child(button("放弃全部并继续", DiscardAll, false, cx))
                    .child(button("取消 Esc", CancelExit, false, cx)),
            );
        }
        let mut list = div()
            .id(("calendar", self.calendar.epoch as usize))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .w_full()
            .max_w(px(appearance::WIDTH))
            .mx_auto()
            .px(px(appearance::inset(width)))
            .pt(px(36.))
            .pb_6()
            .child(appearance::title().child(format!("{day}   星期{weekday}")))
            .child(
                div()
                    .mt(px(32.))
                    .text_sm()
                    .text_color(rgb(0x526575))
                    .child("今天"),
            );
        if self.disk.store.is_none() {
            list = list.child(
                div()
                    .py_2()
                    .child("尚未选择工作区。打开已有工作区，或在空文件夹中开始。"),
            );
        }
        for (i, (name, items)) in ["今日安排", "待办", "进行中"]
            .into_iter()
            .zip(self.agenda())
            .enumerate()
        {
            list = list.child(
                div()
                    .pt_5()
                    .pb_2()
                    .text_color(rgb(0x486278))
                    .child(format!("{name}   {}", items.len())),
            );
            if items.is_empty() {
                list = list.child(
                    div()
                        .py_1()
                        .text_sm()
                        .text_color(rgb(0x718396))
                        .child("暂无任务"),
                )
            }
            for (n, item) in items.into_iter().enumerate() {
                list = list.child(
                    div()
                        .id((name, n))
                        .py_2()
                        .px_3()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(rgb(if i == 0 { 0xf2f8f6 } else { 0xffffff }))
                        .hover(|s| s.bg(rgb(0xe6f0f3)))
                        .on_click(cx.listener(move |h, _, w, cx| h.act(item.op, w, cx)))
                        .child(div().truncate().child(item.title))
                        .child(
                            div()
                                .text_sm()
                                .truncate()
                                .text_color(rgb(0x607588))
                                .child(item.context),
                        ),
                );
            }
        }
        root.child(list)
            .child(bar().text_sm().child(self.status.clone()))
    }
}
