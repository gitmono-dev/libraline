//! Search is a transient field. Each changed query scans immutable current drafts.
use super::*;
use libraline_core::graph::{Graph, Hit};
#[derive(Default)]
pub struct Search {
    pub pages: Option<ui::pages::Table>,
    pub query: String,
    pub generation: u64,
    pub hits: Vec<Hit>,
    pub index: usize,
    pub composing: bool,
    pub scroll: gpui_kit::ScrollHandle,
    pub last: std::cell::Cell<Option<usize>>,
}
impl Search {
    pub fn can_create(&self, host: &Desktop) -> bool {
        let title = self.query.trim();
        self.pages.is_none()
            && !self.composing
            && !title.is_empty()
            && !title.chars().any(char::is_control)
            && host.daily.ordinary(title).is_ok()
            && !host.workspace.documents().any(|d| d.title.trim() == title)
    }

    fn refresh(&mut self, graph: Graph<'_>) {
        self.generation += 1;
        self.index = 0;
        self.last.set(None);
        self.hits = if self.composing {
            vec![]
        } else {
            graph.search(&self.query)
        };
        self.hits.sort_by_key(|hit| hit.target.block.is_some());
    }

    pub fn cycle(&mut self, down: bool) {
        let n = self
            .pages
            .as_ref()
            .map_or(self.hits.len(), |t| t.visible.len());
        if n > 0 {
            self.index = (self.index + if down { 1 } else { n - 1 }) % n;
        }
    }
}
impl Desktop {
    pub fn start_search(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        if self.tabs.iter().flatten().any(|p| p.marked) {
            return Err(Error::Composing);
        }
        self.show_field(None, None, String::new(), cx);
        let f = self.field.as_mut().unwrap();
        f.search = Some(Search::default());
        cx.observe_in(&f.view, w, |h, v, w, cx| {
            let Some(f) = h.field.as_mut().filter(|f| f.view == v) else {
                return;
            };
            let Some(search) = &mut f.search else { return };
            let composing = v.update(cx, |v, cx| v.marked_text_range(w, cx)).is_some();
            let query = v
                .read(cx)
                .document()
                .blocks()
                .first()
                .map(text)
                .unwrap_or_default();
            if search.composing == composing && query == search.query {
                return;
            }
            search.composing = composing;
            search.query = query.to_owned();
            search.refresh(Graph::new(h.workspace.documents()));
            cx.notify();
        })
        .detach();
        Ok(())
    }
    pub fn search_op(&mut self, op: Op, cx: &mut Context<Self>) -> Result<()> {
        let search = self
            .field
            .as_mut()
            .and_then(|f| f.search.as_mut())
            .ok_or(Error::Missing)?;
        if search.composing {
            return Err(Error::Composing);
        }
        let target = match op {
            Op::Cancel => {
                self.field = None;
                return Ok(());
            }
            Op::Apply | Op::Enter => {
                let Some(hit) = search.hits.get(search.index) else {
                    return Ok(());
                };
                hit.target
            }
            Op::Found(t) if search.hits.iter().any(|h| h.target == t) => t,
            Op::SearchPage(down) => {
                let pages = search.hits.len().div_ceil(8);
                if pages > 0 {
                    search.index =
                        (search.index / 8 + if down { 1 } else { pages - 1 }) % pages * 8;
                }
                return Ok(());
            }
            _ => return Err(Error::Range),
        };
        if !Graph::new(self.workspace.documents()).exists(target) {
            search.refresh(Graph::new(self.workspace.documents()));
            self.status = "The original target is unavailable. Search results refreshed.".into();
            return Ok(());
        }
        self.jump(target, cx)?;
        self.accept_popover_action();
        self.field = None;
        Ok(())
    }
}

impl Search {
    pub fn snippet(&self, hit: &Hit) -> String {
        use unicode_segmentation::UnicodeSegmentation;
        if hit.target.block.is_none() {
            return hit.title.clone();
        }
        let mut result = hit.clone();
        if let Some(offset) = hit
            .preview
            .to_ascii_lowercase()
            .find(&self.query.to_ascii_lowercase())
        {
            let start = hit
                .preview
                .grapheme_indices(true)
                .filter(|(i, _)| *i <= offset)
                .rev()
                .nth(16)
                .map_or(0, |(i, _)| i);
            let rest = &hit.preview[start..];
            let end = rest
                .grapheme_indices(true)
                .nth(68)
                .map_or(rest.len(), |(i, _)| i);
            result.preview = format!(
                "{}{}{}",
                if start == 0 { "" } else { "…" },
                &rest[..end],
                if end < rest.len() { "…" } else { "" }
            );
        }
        result.preview
    }
}
