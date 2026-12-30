//! Isolated LL-02 experiment. Never persist a renderer ID as a Work Note ID.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";

pub fn encode_id(bytes: [u8; 12]) -> String {
    bytes
        .into_iter()
        .map(|byte| char::from(ALPHABET[(byte & 63) as usize]))
        .collect()
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|b| ALPHABET.contains(&b))
}

pub fn generate_id() -> Result<String, getrandom::Error> {
    let mut bytes = [0; 12];
    getrandom::fill(&mut bytes)?;
    Ok(encode_id(bytes))
}

use gpui_rich::model::{
    block::Document,
    selection::DocumentSelection,
    transaction::{History, Transaction},
};
use unicode_segmentation::UnicodeSegmentation;

/// Offsets in the Work Note fixtures are grapheme gaps. gpui-rich uses UTF-8 bytes.
pub fn byte_gap(text: &str, gap: usize) -> Option<usize> {
    text.grapheme_indices(true)
        .map(|(i, _)| i)
        .chain([text.len()])
        .nth(gap)
}

/// Host-side precondition. Do not even construct steps against a stale projection.
pub struct Editor {
    pub document: Document,
    pub selection: Option<DocumentSelection>,
    pub revision: u64,
    history: History,
}

#[derive(Debug, PartialEq)]
pub enum Reject {
    Stale,
    NoChange,
}

pub fn check_revision(current: u64, expected: u64) -> Result<(), Reject> {
    if current == expected {
        Ok(())
    } else {
        Err(Reject::Stale)
    }
}

impl Editor {
    pub fn new(document: Document, revision: u64, selection: Option<DocumentSelection>) -> Self {
        Self {
            document,
            revision,
            selection,
            history: History::default(),
        }
    }

    pub fn edit(
        &mut self,
        expected: u64,
        build: impl FnOnce(&Document) -> Transaction,
    ) -> Result<(), Reject> {
        check_revision(self.revision, expected)?;
        let tx = build(&self.document);
        let after = tx.selection_after.clone();
        let applied = self.document.apply(tx);
        if !applied.change_set.document_changed() {
            return Err(Reject::NoChange);
        }
        self.history.push_inverse(applied.inverse);
        self.selection = after;
        self.revision += 1;
        Ok(())
    }

    pub fn history_step(&mut self, redo: bool) -> Result<(), Reject> {
        let result = if redo {
            self.history.redo(&mut self.document)
        } else {
            self.history.undo(&mut self.document)
        };
        self.selection = result.ok_or(Reject::NoChange)?.1;
        self.revision += 1;
        Ok(())
    }
}
