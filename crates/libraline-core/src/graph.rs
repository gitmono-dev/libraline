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
