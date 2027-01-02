//! Context actions are bound to the painted view, revision and stable block ID.
use super::*;
use gpui_kit::{EntityId, Pixels, point};
use gpui_rich::gpui::view::{BlockBounds, ViewState, ViewportBounds};
type Position = gpui_kit::Point<Pixels>;

pub(super) fn center(
    block: &gpui_rich::model::block::BlockNode,
    rect: Bounds<Pixels>,
    z: f32,
) -> Position {
    point(
        rect.origin.x + px((block.style().indent_start_pt * 4. / 3. - 13.) * z),
        rect.origin.y + px(10.5 * z),
    )
}

#[derive(Clone, Copy)]
pub(crate) struct Menu {
    entity: EntityId,
    revision: u64,
    block: Id,
    position: Position,
    viewport: gpui_kit::Size<Pixels>,
    daily: Option<daily::Key>,
    index: usize,
    children: bool,
    folded: bool,
    removable: bool,
}

impl Menu {
    fn rows(self) -> Vec<(&'static str, Option<Op>)> {
        let mut rows = vec![
            ("Focus", Some(Op::Zoom)),
            (
                if !self.children {
                    "Collapse · No children"
                } else if self.folded {
                    "Expand"
                } else {
                    "Collapse"
                },
                self.children.then_some(Op::Fold),
            ),
            ("Copy block reference", Some(Op::CopyRef)),
            ("Toggle task", Some(Op::Toggle)),
            ("ChatGPT", Some(Op::ChatGPT)),
            ("Heading 1", Some(Op::Style(Format::H1))),
            ("Heading 2", Some(Op::Style(Format::H2))),
            ("Heading 3", Some(Op::Style(Format::H3))),
        ];
        if self.removable {
            rows.push(("Delete empty block", Some(Op::Delete)));
        }
        rows
    }
}

impl Desktop {
    fn allow_bullet(&self) -> bool {
        !self.chat.showing()
            && self.field.is_none()
            && self.menu.is_none()
            && self.nav.is_none()
            && self.daily.more.is_none()
            && self.daily.confirm.is_none()
            && !self.daily.composing
            && !self.daily.retained
            && !self.calendar.visible
            && self.disk.confirm.is_none()
            && !self.disk.publishing
            && !self.disk.choosing
            && self.repository.is_none()
            && self.delegation.is_none()
            && !self.tabs.iter().flatten().any(|p| p.marked)
    }

    fn bullet_visible(&self, entity: EntityId, block: Id, w: &Window, cx: &Context<Self>) -> bool {
        if self.daily.current.is_some() {
            let flow = self.daily.flow.borrow();
            let Some((_, clip)) = flow.editor_clips.iter().find(|(id, _)| *id == entity) else {
                return false;
            };
            let Some(pane) = self
                .tabs
                .iter()
                .flatten()
                .find(|p| p.view.entity_id() == entity)
            else {
                return false;
            };
            let Some(row) = pane.map.target(block) else {
                return false;
            };
            let view = pane.view.read(cx);
            let Some(bounds) = view.query(BlockBounds(row)) else {
                return false;
            };
            let Some(node) = view.document().blocks().iter().find(|b| b.id() == row) else {
                return false;
            };
            return clip.contains(&center(node, bounds, view.query(ViewState).zoom));
        }
        if self.active().view.entity_id() == entity {
            return true;
        }
        let width = f32::from(w.viewport_size().width);
        let rail = if self.sidebar_visible(width) {
            appearance::RAIL
        } else {
            0.
        };
        self.repository.is_none()
            && appearance::fits_pair(width - rail)
            && self
                .columns()
                .iter()
                .any(|&(tab, side)| self.tabs[tab][side].view.entity_id() == entity)
    }

    pub(super) fn dismiss_hidden_bullet(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.bullet_menu.is_some_and(|m| {
            m.viewport != w.viewport_size() || !self.bullet_visible(m.entity, m.block, w, cx)
        }) {
            self.dismiss_bullet(w, cx);
        }
    }

    fn bullet_target(&self, entity: EntityId, rev: u64, block: Id) -> Option<(usize, usize)> {
        if !self.allow_bullet() {
            return None;
        }
        for (tab, panes) in self.tabs.iter().enumerate() {
            for (side, p) in panes.iter().enumerate() {
                if p.view.entity_id() != entity {
                    continue;
                }
                let doc = self.workspace.session(p.id).ok()?.doc();
                if p.map.revision != rev || doc.revision != rev || !p.map.rows.contains(&block) {
                    return None;
                }
                if self.daily.current.is_some() {
                    let key = self.daily.key(daily::parse(&doc.title)?);
                    if side != 0
                        || !matches!(self.resolve_day(key),Ok(daily::Page::One(id)) if id==doc.id)
                    {
                        return None;
                    }
                } else if self.shown(p.id, entity).is_none() {
                    return None;
                }
                return Some((tab, side));
            }
        }
        None
    }

    pub(super) fn bullet_mouse(
        &mut self,
        entity: EntityId,
        rev: u64,
        at: Position,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self
            .bullet_menu
            .is_some_and(|m| self.menu_geometry(m, w).4.contains(&at))
        {
            return true;
        }
        if !self.allow_bullet() {
            return false;
        }
        let Some(p) = self
            .tabs
            .iter()
            .flatten()
            .find(|p| p.view.entity_id() == entity)
        else {
            return false;
        };
        let view = p.view.read(cx);
        let z = view.query(ViewState).zoom;
        for (index, row) in view.document().blocks().iter().enumerate() {
            if row.kind().list_item_data().is_none() {
                continue;
            }
            let Some(rect) = view.query(BlockBounds(row.id())) else {
                continue;
            };
            let pos = center(row, rect, z);
            if (pos.y - at.y).abs() > px(6.5) || (pos.x - at.x).abs() > px(6.5) {
                continue;
            }
            let Some(&block) = p.map.rows.get(index) else {
                return false;
            };
            if p.map.target(block) != Some(row.id()) {
                return false;
            }
            return self.open_bullet(entity, rev, block, pos, w, cx);
        }
        false
    }

    pub(super) fn bullet_keyboard(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.allow_bullet() || self.daily.unbound() {
            return false;
        }
        let p = self.active();
        let Some(selection) = self
            .workspace
            .session(p.id)
            .ok()
            .and_then(|s| s.view(p.id).ok())
            .and_then(|v| v.selection)
        else {
            return false;
        };
        let view = p.view.read(cx);
        let block = selection.focus.block;
        let Some(port) = view.query(ViewportBounds) else {
            return false;
        };
        let pos = p
            .map
            .target(block)
            .and_then(|b| view.query(BlockBounds(b)))
            .map_or(port.origin, |r| r.origin);
        self.open_bullet(p.view.entity_id(), p.map.revision, block, pos, w, cx)
    }

    fn open_bullet(
        &mut self,
        entity: EntityId,
        revision: u64,
        block: Id,
        position: Position,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.bullet_visible(entity, block, w, cx) {
            return false;
        }
        let Some((t, i)) = self.bullet_target(entity, revision, block) else {
            return false;
        };
        let p = &self.tabs[t][i];
        let Ok(s) = self.workspace.session(p.id) else {
            return false;
        };
        let children = s.doc().subtree(block).is_ok_and(|r| r.len() > 1);
        let folded = s.view(p.id).is_ok_and(|v| v.folded.contains(&block));
        self.bullet_scroll = Default::default();
        self.bullet_menu = Some(Menu {
            entity,
            revision,
            block,
            position,
            viewport: w.viewport_size(),
            daily: self.daily.current,
            index: 0,
            children,
            folded,
            removable: empty_leaf(s.doc(), block).unwrap_or(false),
        });
        w.focus(&self.nav_focus, cx);
        cx.notify();
        true
    }

    pub(super) fn dismiss_bullet(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.bullet_menu = None;
        self.focus(w, cx);
        cx.notify();
    }
    pub(crate) fn bullet_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = &mut self.bullet_menu else {
            return;
        };
        match key {
            "escape" => self.dismiss_bullet(w, cx),
            "enter" => {
                let menu = *m;
                self.bullet_choose(menu, menu.index, w, cx)
            }
            "up" | "down" | "tab" => {
                let rows = m.rows();
                loop {
                    m.index = (m.index + if key == "up" { rows.len() - 1 } else { 1 }) % rows.len();
                    if rows[m.index].1.is_some() {
                        self.bullet_scroll.scroll_to_item(m.index);
                        break;
                    }
                }
                cx.notify();
            }
            _ => {}
        }
    }

    fn bullet_choose(&mut self, menu: Menu, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some((_, Some(action))) = menu.rows().get(i).copied() else {
            return;
        };
        if !self.bullet_menu.is_some_and(|m| {
            m.entity == menu.entity && m.revision == menu.revision && m.block == menu.block
        }) {
            return;
        }
        self.dismiss_bullet(w, cx);
        if menu.daily != self.daily.current
            || menu.viewport != w.viewport_size()
            || !self.bullet_visible(menu.entity, menu.block, w, cx)
        {
            return;
        }
        let Some((tab, side)) = self.bullet_target(menu.entity, menu.revision, menu.block) else {
            return;
        };
        let p = &self.tabs[tab][side];
        let id = p.id;
        let Ok(session) = self.workspace.session(id) else {
            return;
        };
        let Ok(v) = session.view(id) else {
            return;
        };
        // Only convert non-tasks. Cycling a completed task to a paragraph
        // would also drop its schedule on save.
        let action = if matches!(action, Op::Toggle) {
            let Ok(block) = session.doc().block(menu.block) else {
                return;
            };
            match block.content.kind {
                Kind::Task { .. } => Op::Toggle,
                _ => Op::Task,
            }
        } else {
            action
        };
        let (scroll, folded, day) = (
            v.scroll,
            v.folded.clone(),
            daily::parse(&session.doc().title),
        );
        if matches!(action, Op::CopyRef) {
            // The existing reference copier reads the active view. Scope its target to
            // this synchronous call, without syncing or moving either editor.
            let old = v.selection;
            let previous = (self.tab, self.side);
            if self
                .workspace
                .update_view(
                    id,
                    menu.revision,
                    Some(Selection::caret(Point::new(menu.block, 0))),
                    scroll,
                    folded.clone(),
                )
                .is_err()
            {
                return;
            }
            (self.tab, self.side) = (tab, side);
            let result = self.links(Op::CopyRef, cx);
            (self.tab, self.side) = previous;
            if self
                .workspace
                .update_view(id, menu.revision, old, scroll, folded)
                .is_err()
                || result.is_err()
            {
                self.status = "Could not copy the block reference".into();
            }
            self.prune = true;
            cx.notify();
            return;
        }
        if self.daily.current.is_some() {
            let Some(day) = day else {
                return;
            };
            let flow = std::mem::take(self.daily.flow.get_mut());
            let result = self.open_day(self.daily.key(day), w, cx);
            *self.daily.flow.get_mut() = flow;
            if result.is_err() || self.tab != tab || self.side != side {
                return;
            }
            self.daily.engaged = true;
        }
        (self.tab, self.side) = (tab, side);
        if self
            .workspace
            .update_view(
                id,
                menu.revision,
                Some(Selection::caret(Point::new(menu.block, 0))),
                scroll,
                folded,
            )
            .is_err()
        {
            return;
        }
        if self.daily.current.is_some() {
            // The validated, visible bullet is now the caret target.
            let flow = self.daily.flow.get_mut();
            flow.reading = false;
            flow.hidden = false;
        }
        self.sync(cx);
        self.act(action, w, cx);
    }

    fn menu_geometry(&self, menu: Menu, w: &Window) -> (f32, f32, f32, f32, Bounds<Pixels>) {
        let viewport = w.viewport_size();
        let rail = if self.sidebar_visible(viewport.width.into()) {
            appearance::RAIL
        } else {
            0.
        };
        let available = f32::from(viewport.width) - rail;
        let paired =
            self.daily.current.is_none() && self.paired() && appearance::fits_pair(available);
        let col = if paired {
            (available - 8.) / 2.
        } else {
            available
        };
        // Shift-click can pair views from different tabs. A context click
        // does not necessarily activate the pane that owns the menu.
        let left = if paired
            && self
                .columns()
                .get(1)
                .is_some_and(|&(tab, side)| self.tabs[tab][side].view.entity_id() == menu.entity)
        {
            col + 8.
        } else {
            0.
        };
        let width = (col - 8.).clamp(1., 224.);
        let height =
            (f32::from(viewport.height) - 8.).clamp(1., 10. + 32. * menu.rows().len() as f32);
        let x = (f32::from(menu.position.x) - rail + 8.).clamp(left, left + (col - width).max(0.));
        let y = (f32::from(menu.position.y) - 8.)
            .clamp(0., (f32::from(viewport.height) - height).max(0.));
        (
            x,
            y,
            width,
            height,
            Bounds::new(
                point(px(x + rail), px(y)),
                gpui_kit::size(px(width), px(height)),
            ),
        )
    }
    pub(super) fn bullet_popup(
        &self,
        root: gpui_kit::Div,
        w: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let Some(menu) = self.bullet_menu else {
            return root;
        };
        let (x, y, width, height, _) = self.menu_geometry(menu, w);
        let list = div()
            .id("block-menu")
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(width))
            .h(px(height))
            .occlude()
            .overflow_y_scroll()
            .track_scroll(&self.bullet_scroll)
            .p(px(4.))
            .rounded_md()
            .shadow_lg()
            .border_1()
            .border_color(rgb(0xd6dadd))
            .bg(rgb(0xffffff))
            .text_sm();
        #[cfg(test)]
        let list = list.debug_selector(|| "bullet-popup".into());
        let mut list = list;
        let live = menu.daily == self.daily.current
            && self
                .bullet_target(menu.entity, menu.revision, menu.block)
                .is_some();
        if !live {
            let message = div()
                .p_2()
                .text_color(rgb(0x657a88))
                .child("Block changed. Press Esc and reopen its menu.");
            #[cfg(test)]
            let message = message.debug_selector(|| "stale-block-menu".into());
            list = list.child(message);
        }
        for (i, (name, action)) in menu.rows().into_iter().enumerate().filter(|_| live) {
            let row = div().id(("bullet-action", i));
            #[cfg(test)]
            let row = row.debug_selector(move || format!("bullet-action-{i}"));
            list = list.child(
                row.flex()
                    .items_center()
                    .px_2()
                    .h(px(32.))
                    .rounded_sm()
                    .when(action.is_none(), |r| r.text_color(rgb(0x8496a3)))
                    .when(action.is_some(), |r| {
                        r.cursor_pointer()
                            .hover(|s| s.bg(rgb(0xeaf2f8)))
                            .on_click(cx.listener(move |h, _, w, c| h.bullet_choose(menu, i, w, c)))
                    })
                    .when(i == menu.index, |r| r.bg(rgb(0xd5dade)))
                    .child(name),
            );
        }
        root.child(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .track_focus(&self.nav_focus)
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    cx.listener(|h, _, w, c| {
                        w.prevent_default();
                        c.stop_propagation();
                        h.dismiss_bullet(w, c)
                    }),
                )
                .on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    cx.listener(|h, _, w, c| {
                        w.prevent_default();
                        c.stop_propagation();
                        h.dismiss_bullet(w, c)
                    }),
                ),
        )
        .child(list)
    }
}
