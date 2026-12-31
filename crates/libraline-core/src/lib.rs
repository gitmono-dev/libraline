//! Work Note model. Only Document is content. Sessions, history and views are transient.
pub mod access;
pub mod candidate;
pub mod collaboration;
mod edit;
pub mod evidence;
mod format;
pub mod graph;
pub mod handoff;
pub use format::Format;
mod id;
pub mod memory;
pub mod review;
pub mod revision;
mod session;
pub mod source;
mod text;
pub mod workflow;
pub use id::{Entropy, Id, System};
use serde::{Deserialize, Serialize};
pub use session::{Close, Point, Selection, Session, Staged, View, ViewId, Workspace};
use std::{collections::BTreeSet, ops::Range, sync::Arc};
pub use text::{Body, Marks, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidId,
    Duplicate,
    Entropy,
    Exhausted,
    Missing,
    Range,
    Structure,
    Stale,
    Composing,
    EmptyHistory,
    Dirty,
    NoChange,
    Overflow,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Paragraph,
    Task {
        done: bool,
    },
    Proposal,
    Decision,
    ExcerptV1(source::SelectionV1),
    Source {
        category: String,
        label: String,
        locator: String,
    },
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Body,
    H1,
    H2,
    H3,
    Code {
        language: String,
    },
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Content {
    pub kind: Kind,
    pub style: Style,
    pub body: Body,
}
impl From<&str> for Content {
    fn from(s: &str) -> Self {
        Self {
            body: s.into(),
            ..Default::default()
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub id: Id,
    pub depth: usize,
    pub content: Content,
}
/// Preorder, with zero-based indentation. Each row owns the following deeper rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub id: Id,
    pub title: String,
    pub revision: u64,
    pub blocks: Vec<Arc<Block>>,
}
impl Document {
    pub fn index(&self, id: Id) -> Result<usize> {
        self.blocks
            .iter()
            .position(|b| b.id == id)
            .ok_or(Error::Missing)
    }
    pub fn block(&self, id: Id) -> Result<&Block> {
        Ok(&self.blocks[self.index(id)?])
    }
    pub fn subtree(&self, id: Id) -> Result<Range<usize>> {
        let start = self.index(id)?;
        let depth = self.blocks[start].depth;
        let end = start
            + 1
            + self.blocks[start + 1..]
                .iter()
                .take_while(|b| b.depth > depth)
                .count();
        Ok(start..end)
    }
    pub fn parent(&self, id: Id) -> Result<Option<Id>> {
        let i = self.index(id)?;
        Ok(self.blocks[..i]
            .iter()
            .rev()
            .find(|b| b.depth < self.blocks[i].depth)
            .map(|b| b.id))
    }
    pub fn validate(&self) -> Result<()> {
        let mut ids = BTreeSet::from([self.id]);
        let mut max = 0;
        for row in &self.blocks {
            if !ids.insert(row.id) {
                return Err(Error::Duplicate);
            }
            if row.depth > max {
                return Err(Error::Structure);
            }
            max = row.depth + 1;
            if let Kind::ExcerptV1(meta) = &row.content.kind {
                meta.validate(&row.content.body)?;
            }
            let mut body = row.content.body.clone();
            body.normalize();
            if body != row.content.body {
                return Err(Error::Structure);
            }
            if matches!(row.content.style, Style::Code { .. })
                && body.0.iter().any(|s| match s {
                    Span::Break => false,
                    Span::Text(_, m) => m != &Marks::default(),
                    _ => true,
                })
            {
                return Err(Error::Structure);
            }
        }
        Ok(())
    }
}
/// Sibling slot under parent. Index counts immediate children after removal.
#[derive(Clone, Copy, Debug, Default)]
pub struct Slot {
    pub parent: Option<Id>,
    pub index: usize,
}

#[derive(Clone, Debug)]
pub enum Edit {
    UpdateExcerpt(Id, Content),
    Rename(String),
    Insert(Slot, Content),
    /// Preorder forest, depth relative to the insertion slot.
    Paste(Slot, Option<Id>, Vec<(Option<Id>, usize, Content)>),
    Delete(Id),
    /// Inclusive preorder endpoints. Only entire sibling trees may be removed.
    DeleteForest(Id, Id),
    Move(Id, Slot),
    Copy(Id, Slot),
    Indent(Id),
    Outdent(Id),
    Split(Point),
    Merge(Id),
    Replace(Id, Range<usize>, Body),
    SetKind(Id, Kind),
    SetStyle(Id, Style),
    Format(Selection, Format),
    Toggle(Id),
}
pub mod markdown;
