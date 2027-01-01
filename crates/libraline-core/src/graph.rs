//! A borrowed view of the current drafts. Labels and reverse edges are derived,
//! never written into another document when the target changes.
use crate::{Body, Document, Id, Span};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Target {
    pub document: Id,
    pub block: Option<Id>,
}
impl Target {
    pub fn page(document: Id) -> Self {
        Self {
            document,
            block: None,
        }
    }
    pub fn row(document: Id, block: Id) -> Self {
        Self {
            document,
            block: Some(block),
        }
    }
    pub fn of(s: &Span) -> Option<Self> {
        match s {
            Span::Page { document, .. } => Some(Self::page(*document)),
            Span::Reference {
                document, block, ..
            } => Some(Self::row(*document, *block)),
            _ => None,
        }
    }
    pub fn span(self, label: String) -> Span {
        match self.block {
            Some(block) => Span::Reference {
                document: self.document,
                block,
                label,
            },
            None => Span::Page {
                document: self.document,
                label,
            },
        }
    }
}
#[derive(Clone, Debug)]
pub struct Hit {
    pub target: Target,
    pub title: String,
    pub path: Vec<String>,
    pub preview: String,
}
impl Hit {
    pub fn description(&self) -> String {
        let mut parts = vec![self.title.clone()];
        parts.extend(self.path.iter().cloned());
        if let Some(id) = self.target.block {
            parts.push(self.preview.clone());
            parts.push(id.to_string());
        } else {
            parts.push(self.target.document.to_string());
        }
        parts.join(" › ")
    }
}
pub struct Graph<'a> {
    docs: BTreeMap<Id, &'a Document>,
    rows: BTreeMap<Target, &'a Body>,
}
impl<'a> Graph<'a> {
    pub fn new(docs: impl Iterator<Item = &'a Document>) -> Self {
        let mut g = Self {
            docs: BTreeMap::new(),
            rows: BTreeMap::new(),
        };
        for d in docs {
            g.docs.insert(d.id, d);
            for b in &d.blocks {
                g.rows.insert(Target::row(d.id, b.id), &b.content.body);
            }
        }
        g
    }
    pub fn exists(&self, t: Target) -> bool {
        if t.block.is_some() {
            self.rows.contains_key(&t)
        } else {
            self.docs.contains_key(&t.document)
        }
    }
    pub fn label(&self, t: Target, alias: &str) -> String {
        if !self.exists(t) {
            return format!(
                "Broken reference · {} {}",
                alias,
                t.block.unwrap_or(t.document)
            );
        }
        if !alias.is_empty() {
            return alias.to_owned();
        }
        if t.block.is_none() {
            return self.docs[&t.document].title.clone();
        }
        // Expand only the requested row. Nested references are terminal.
        let content: String = self.rows[&t]
            .0
            .iter()
            .map(|s| match Target::of(s) {
                Some(n) if !self.exists(n) => "Broken reference".to_owned(),
                Some(n) if s.label().is_empty() => self.docs[&n.document].title.clone(),
                _ => s.label().to_owned(),
            })
            .collect();
        if content.is_empty() {
            "Empty block".into()
        } else {
            content
        }
    }
    pub fn visible(&self, body: &Body) -> String {
        body.0
            .iter()
            .map(|s| match Target::of(s) {
                Some(t) => self.label(t, s.label()),
                None => s.label().to_owned(),
            })
            .collect()
    }
    pub fn backlinks(&self, target: Target) -> BTreeSet<Target> {
        self.rows
            .iter()
            .filter_map(|(src, b)| {
                b.0.iter()
                    .any(|s| Target::of(s) == Some(target))
                    .then_some(*src)
            })
            .collect()
    }
    pub fn search(&self, query: &str) -> Vec<Hit> {
        if query.trim().is_empty() {
            return vec![];
        }
        self.hits(true, true, query)
    }
    pub fn hits(&self, pages: bool, blocks: bool, query: &str) -> Vec<Hit> {
        let q = query.to_ascii_lowercase();
        let mut result = vec![];
        for d in self.docs.values() {
            let matches = |s: &str| s.to_ascii_lowercase().contains(&q);
            if pages && matches(&d.title) {
                result.push(Hit {
                    target: Target::page(d.id),
                    title: d.title.clone(),
                    path: vec![],
                    preview: String::new(),
                });
            }
            if !blocks {
                continue;
            }
            let mut path = Vec::new();
            for b in &d.blocks {
                path.truncate(b.depth);
                let preview = self.visible(&b.content.body);
                if matches(&preview) {
                    result.push(Hit {
                        target: Target::row(d.id, b.id),
                        title: d.title.clone(),
                        path: path.clone(),
                        preview: preview.clone(),
                    });
                }
                path.push(preview.chars().take(48).collect());
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Block, Content};
    #[test]
    fn direct_edges_only() {
        let a = Id::encode([1; 12]);
        let b = Id::encode([2; 12]);
        let p = Id::encode([3; 12]);
        let q = Id::encode([4; 12]);
        let source = Id::encode([5; 12]);
        let row = |id, body| {
            std::sync::Arc::new(Block {
                id,
                depth: 0,
                content: Content {
                    body,
                    ..Default::default()
                },
            })
        };
        let mut left = Document {
            id: a,
            revision: 1,
            title: "A".into(),
            blocks: vec![row(p, Body::from("提案")), row(q, Body::from("提案"))],
        };
        let target = Target::row(a, q);
        let right = Document {
            id: b,
            revision: 1,
            title: "B".into(),
            blocks: vec![row(
                source,
                Body(vec![target.span(String::new()), target.span("别名".into())]),
            )],
        };
        let graph = Graph::new([&left, &right].into_iter());
        assert_eq!(graph.visible(&right.blocks[0].content.body), "提案别名");
        assert_eq!(
            graph.backlinks(target),
            BTreeSet::from([Target::row(b, source)])
        );
        assert!(graph.backlinks(Target::row(a, p)).is_empty());
        assert!(graph.backlinks(Target::page(a)).is_empty());
        left.blocks.pop();
        let graph = Graph::new([&left, &right].into_iter());
        assert!(!graph.exists(target));
        assert!(graph.label(target, "别名").contains("Broken reference"));
    }
}

#[test]
fn search_rich_text_and_unicode() {
    use crate::{Block, Content, Marks};
    let id = Id::encode([1; 12]);
    let row = Id::encode([2; 12]);
    let body = Body(vec![
        Span::Text(
            "中".into(),
            Marks {
                bold: true,
                ..Default::default()
            },
        ),
        Span::Text(
            "文AbC".into(),
            Marks {
                href: Some("https://hidden.invalid/".into()),
                ..Default::default()
            },
        ),
        Span::Break,
        Span::Formula("x^2".into()),
        Span::Image {
            asset: "asset-hidden".into(),
            alt: "示意图".into(),
        },
        Span::Text("e\u{301} É".into(), Default::default()),
    ]);
    let d = Document {
        id,
        title: "Search".into(),
        revision: 7,
        blocks: vec![std::sync::Arc::new(Block {
            id: row,
            depth: 0,
            content: Content {
                body,
                ..Default::default()
            },
        })],
    };
    let graph = Graph::new(std::iter::once(&d));
    for q in ["中文aBc", "示意", "x^2", "e\u{301}", "É"] {
        assert_eq!(
            graph.search(q).iter().map(|h| h.target).collect::<Vec<_>>(),
            [Target::row(id, row)]
        );
    }
    for q in [
        "",
        " ",
        "hidden",
        "é",
        "bold",
        "asset-hidden",
        "**中",
        "abcx",
    ] {
        assert!(graph.search(q).is_empty());
    }
    assert_eq!(graph.search("searCH")[0].target, Target::page(id));
}

impl Graph<'_> {
    /// Resolved page links only. Plain tags and block references aren't page edges.
    pub fn page_links<'a>(&'a self, body: &'a Body) -> impl Iterator<Item = Id> + 'a {
        body.0
            .iter()
            .filter_map(Target::of)
            .filter(|t| t.block.is_none() && self.exists(*t))
            .map(|t| t.document)
    }
    /// Run a predicate on each row's path. Counts preserve links shared
    /// with an ancestor when leaving a subtree.
    pub fn match_paths(
        &self,
        id: Id,
        mut predicate: impl FnMut(&BTreeMap<Id, usize>) -> bool,
    ) -> Vec<usize> {
        let Some(d) = self.docs.get(&id) else {
            return vec![];
        };
        let mut counts = BTreeMap::new();
        let mut path: Vec<&Body> = vec![];
        let mut rows = vec![];
        for (i, b) in d.blocks.iter().enumerate() {
            while path.len() > b.depth {
                for link in self.page_links(path.pop().unwrap()) {
                    let count = counts.get_mut(&link).unwrap();
                    *count -= 1;
                    if *count == 0 {
                        counts.remove(&link);
                    }
                }
            }
            path.push(&b.content.body);
            for link in self.page_links(&b.content.body) {
                *counts.entry(link).or_insert(0) += 1;
            }
            if predicate(&counts) {
                rows.push(i);
            }
        }
        rows
    }
    /// Matched rows are true, ancestors shown solely as context are false.
    pub fn filter_paths(
        &self,
        id: Id,
        include: &BTreeSet<Id>,
        exclude: &BTreeSet<Id>,
    ) -> Option<BTreeMap<usize, bool>> {
        let d = self.docs.get(&id)?;
        if include
            .iter()
            .chain(exclude)
            .any(|p| !self.docs.contains_key(p))
        {
            return None;
        }
        let mut hits = self
            .match_paths(id, |links| {
                include.iter().all(|k| links.contains_key(k))
                    && !exclude.iter().any(|k| links.contains_key(k))
            })
            .into_iter()
            .peekable();
        let mut path = vec![];
        let mut result = BTreeMap::new();
        for (i, b) in d.blocks.iter().enumerate() {
            path.truncate(b.depth);
            if hits.next_if_eq(&i).is_some() {
                for ancestor in path.iter().rev() {
                    if result.contains_key(ancestor) {
                        break;
                    }
                    result.insert(*ancestor, false);
                }
                result.insert(i, true);
            }
            path.push(i);
        }
        Some(result)
    }
}

#[cfg(test)]
fn path_sample() -> Vec<Document> {
    let id = |i| Id::encode([i; 12]);
    let mut pages = (1..=4)
        .map(|i| Document {
            id: id(i),
            revision: 1,
            title: format!("Page {i}"),
            blocks: vec![],
        })
        .collect::<Vec<_>>();
    for (i, (depth, links)) in [
        (0, vec![1, 2]),
        (0, vec![1]),
        (1, vec![2]),
        (0, vec![3]),
        (0, vec![]),
    ]
    .into_iter()
    .enumerate()
    {
        let mut body = Body::from("#P");
        body.0.extend(
            links
                .into_iter()
                .map(|n| Target::page(id(n)).span(String::new())),
        );
        pages[3].blocks.push(std::sync::Arc::new(crate::Block {
            id: id(5 + i as u8),
            depth,
            content: crate::Content {
                body,
                ..Default::default()
            },
        }));
    }
    pages
}
#[test]
fn filter_paths_v3() {
    let docs = path_sample();
    let g = Graph::new(docs.iter());
    let [p, q, r, d] = std::array::from_fn(|i| docs[i].id);
    let filter = |a: &[Id], b: &[Id]| {
        g.filter_paths(
            d,
            &a.iter().copied().collect(),
            &b.iter().copied().collect(),
        )
        .map(|rows| rows.into_iter().collect::<Vec<_>>())
    };
    assert_eq!(
        filter(&[p, q], &[]).unwrap(),
        [(0, true), (1, false), (2, true)]
    );
    assert_eq!(filter(&[], &[p]).unwrap(), [(3, true), (4, true)]);
    assert!(filter(&[p, r], &[]).unwrap().is_empty());
    assert!(filter(&[p], &[p]).unwrap().is_empty());
    assert_eq!(filter(&[], &[]).unwrap().len(), 5);
    assert_eq!(filter(&[Id::encode([99; 12])], &[]), None);
}

/// A conjunction of nonempty OR groups and exclusions.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct PageQuery {
    pub groups: Vec<Vec<Id>>,
    pub none: Vec<Id>,
}
impl PageQuery {
    pub fn terms(&self) -> impl Iterator<Item = Id> + '_ {
        self.groups.iter().flatten().chain(&self.none).copied()
    }
}
impl Graph<'_> {
    pub fn query_pages(&self, q: &PageQuery) -> crate::Result<(Vec<Hit>, bool)> {
        if q.groups.is_empty() || q.groups.iter().any(Vec::is_empty) {
            return Err(crate::Error::Structure);
        }
        if q.terms().count() > 8 {
            return Err(crate::Error::Range);
        }
        if q.terms().any(|id| !self.docs.contains_key(&id)) {
            return Err(crate::Error::Stale);
        }
        let mut hits = vec![];
        for d in self.docs.values() {
            let matched = self.match_paths(d.id, |path| {
                q.groups
                    .iter()
                    .all(|group| group.iter().any(|id| path.contains_key(id)))
                    && !q.none.iter().any(|k| path.contains_key(k))
            });
            for i in matched {
                if hits.len() == 200 {
                    return Ok((hits, true));
                }
                let b = &d.blocks[i];
                hits.push(Hit {
                    target: Target::row(d.id, b.id),
                    title: d.title.clone(),
                    path: vec![],
                    preview: self.visible(&b.content.body),
                });
            }
        }
        Ok((hits, false))
    }
}
#[test]
fn query_pages_v3() {
    let mut docs = path_sample();
    let [p, q, r, d] = std::array::from_fn(|i| docs[i].id);
    let run = |docs: &[Document], all: Vec<_>, any: Vec<_>, none: Vec<_>| {
        Graph::new(docs.iter())
            .query_pages(&PageQuery {
                groups: all
                    .into_iter()
                    .map(|id| vec![id])
                    .chain((!any.is_empty()).then_some(any))
                    .collect(),
                none,
            })
            .map(|(hits, more)| (hits.into_iter().map(|h| h.target).collect::<Vec<_>>(), more))
    };
    let [a, b, c, dd] = std::array::from_fn(|i| Target::row(d, docs[3].blocks[i].id));
    assert_eq!(
        run(&docs, vec![p, q], vec![], vec![]),
        Ok((vec![a, c], false))
    );
    assert_eq!(
        run(&docs, vec![], vec![q, r], vec![]),
        Ok((vec![a, c, dd], false))
    );
    assert_eq!(run(&docs, vec![p], vec![], vec![q]), Ok((vec![b], false)));
    assert_eq!(
        run(&docs, vec![p], vec![q, r], vec![]),
        Ok((vec![a, c], false))
    );
    assert_eq!(run(&docs, vec![p, r], vec![], vec![]), Ok((vec![], false)));
    assert_eq!(
        run(&docs, vec![], vec![], vec![q]),
        Err(crate::Error::Structure)
    );
    assert_eq!(
        run(&docs, vec![q; 9], vec![], vec![]),
        Err(crate::Error::Range)
    );
    assert_eq!(
        run(&docs, vec![Id::encode([200; 12])], vec![], vec![]),
        Err(crate::Error::Stale)
    );
    let groups = PageQuery {
        groups: vec![vec![p, r], vec![q, d]],
        none: vec![],
    };
    let result = Graph::new(docs.iter()).query_pages(&groups).unwrap().0;
    assert_eq!(
        result.into_iter().map(|h| h.target).collect::<Vec<_>>(),
        [a, c]
    );
    let f = Target::row(d, Id::encode([10; 12]));
    let mut block = (*docs[3].blocks[0]).clone();
    block.id = f.block.unwrap();
    block.content.body = Body(vec![
        Target::page(p).span(String::new()),
        Target::page(r).span(String::new()),
    ]);
    docs[3].blocks.push(std::sync::Arc::new(block.clone()));
    assert_eq!(
        run(&docs, vec![p], vec![q, r], vec![]),
        Ok((vec![a, c, f], false))
    );
    assert_eq!(
        run(&docs, vec![p, q], vec![], vec![]),
        Ok((vec![a, c], false))
    );
    for n in 11..211 {
        let mut key = [40; 12];
        key[0] = n % 64;
        key[1] = n / 64;
        block.id = Id::encode(key);
        docs[3].blocks.push(std::sync::Arc::new(block.clone()));
    }
    let (rows, more) = run(&docs, vec![p], vec![], vec![]).unwrap();
    assert!(more);
    assert_eq!(rows.len(), 200);
    assert_eq!(rows[..4], [a, b, c, f]);
    assert_eq!(rows.into_iter().collect::<BTreeSet<_>>().len(), 200);
}
