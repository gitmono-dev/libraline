use crate::{Error, Id, Result};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub highlight: bool,
    pub code: bool,
    pub href: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Span {
    Text(String, Marks),
    Break,
    Page {
        document: Id,
        label: String,
    },
    Reference {
        document: Id,
        block: Id,
        label: String,
    },
    Formula(String),
    Image {
        asset: String,
        alt: String,
    },
}

impl Span {
    pub fn width(&self) -> usize {
        match self {
            Self::Text(s, _) => s.graphemes(true).count(),
            _ => 1,
        }
    }
    pub fn label(&self) -> &str {
        match self {
            Self::Text(s, _) | Self::Formula(s) => s,
            Self::Break => "\n",
            Self::Page { label, .. } | Self::Reference { label, .. } => label,
            Self::Image { alt, .. } => alt,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Body(pub Vec<Span>);
impl From<&str> for Body {
    fn from(s: &str) -> Self {
        if s.is_empty() {
            Self::default()
        } else {
            Self(vec![Span::Text(s.into(), Marks::default())])
        }
    }
}
impl Body {
    pub fn len(&self) -> usize {
        self.0.iter().map(Span::width).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn plain(&self) -> String {
        self.0.iter().map(Span::label).collect()
    }
    pub fn slice(&self, range: Range<usize>) -> Result<Self> {
        if range.start > range.end || range.end > self.len() {
            return Err(Error::Range);
        }
        let mut out = vec![];
        let mut offset = 0;
        for span in &self.0 {
            let end = offset + span.width();
            let a = range.start.max(offset);
            let b = range.end.min(end);
            if a < b {
                match span {
                    Span::Text(s, m) => out.push(Span::Text(
                        s.graphemes(true).skip(a - offset).take(b - a).collect(),
                        m.clone(),
                    )),
                    _ => out.push(span.clone()),
                }
            }
            offset = end;
        }
        Ok(Self(out))
    }

    /// Segment adjacent text together so a combining mark or ZWJ cannot create
    /// a second caret stop across a style boundary. First scalar owns the mark.
    pub fn normalize(&mut self) {
        let mut output = Vec::new();
        let mut text = String::new();
        let mut runs = Vec::<(usize, Marks)>::new();
        let mut flush = |text: &mut String, runs: &mut Vec<(usize, Marks)>, atom: Option<Span>| {
            let mut i = 0;
            for (index, g) in text.grapheme_indices(true) {
                while runs[i].0 <= index {
                    i += 1
                }
                let mark = &runs[i].1;
                if let Some(Span::Text(prev, m)) = output.last_mut()
                    && m == mark
                {
                    prev.push_str(g)
                } else {
                    output.push(Span::Text(g.into(), mark.clone()))
                }
            }
            text.clear();
            runs.clear();
            if let Some(a) = atom {
                output.push(a)
            }
        };
        for s in self.0.drain(..) {
            match s {
                Span::Text(t, m) if !t.is_empty() => {
                    text.push_str(&t);
                    runs.push((text.len(), m))
                }
                Span::Text(..) => {}
                a => flush(&mut text, &mut runs, Some(a)),
            }
        }
        flush(&mut text, &mut runs, None);
        self.0 = output;
    }
}
