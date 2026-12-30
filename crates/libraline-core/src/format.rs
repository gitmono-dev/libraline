//! Format edits never replace text or transform either pane's endpoints.
use crate::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Bold,
    Italic,
    Strike,
    Highlight,
    Code,
    Clear,
    H1,
    H2,
    H3,
    Body,
}
impl Format {
    pub fn heading(self) -> Option<Style> {
        match self {
            Self::H1 => Some(Style::H1),
            Self::H2 => Some(Style::H2),
            Self::H3 => Some(Style::H3),
            Self::Body => Some(Style::Body),
            _ => None,
        }
    }
    pub fn active(self, m: &Marks) -> bool {
        match self {
            Self::Bold => m.bold,
            Self::Italic => m.italic,
            Self::Strike => m.strike,
            Self::Highlight => m.highlight,
            Self::Code => m.code,
            _ => false,
        }
    }
    pub fn set(self, m: &mut Marks, enable: bool) {
        match self {
            Self::Bold => m.bold = enable,
            Self::Italic => m.italic = enable,
            Self::Strike => m.strike = enable,
            Self::Highlight => m.highlight = enable,
            Self::Code => m.code = enable,
            Self::Clear => *m = Marks::default(),
            _ => {}
        }
    }
}
impl Body {
    /// Prefer the preceding run, or the following run at the start of a line.
    pub fn marks_at(&self, gap: usize) -> Marks {
        let mut n = 0;
        for span in &self.0 {
            let end = n + span.width();
            if n <= gap
                && gap <= end
                && let Span::Text(_, m) = span
            {
                return m.clone();
            }
            n = end;
        }
        Marks::default()
    }
    pub fn apply_marks(&mut self, marks: &Marks) {
        for span in &mut self.0 {
            if let Span::Text(_, m) = span {
                *m = marks.clone()
            }
        }
    }
}
impl Document {
    fn bounds(&self, s: Selection) -> Result<(Point, Point, Range<usize>)> {
        let (mut a, mut b) = (s.anchor, s.focus);
        let (mut i, mut j) = (self.index(a.block)?, self.index(b.block)?);
        if (i, a.gap) > (j, b.gap) {
            std::mem::swap(&mut i, &mut j);
            std::mem::swap(&mut a, &mut b)
        }
        if a.gap > self.blocks[i].content.body.len() || b.gap > self.blocks[j].content.body.len() {
            return Err(Error::Range);
        }
        let last = if j > i && b.gap == 0 { j - 1 } else { j };
        Ok((a, b, i..last + 1))
    }
    /// Intersection across every selected run, independent of selection direction.
    pub fn common_styles(&self, s: Selection) -> Result<(Marks, Option<Style>)> {
        let (a, b, range) = self.bounds(s)?;
        let mut style = Some(self.blocks[range.start].content.style.clone());
        let mut common: Option<Marks> = None;
        for row in &self.blocks[range] {
            if style.as_ref() != Some(&row.content.style) {
                style = None
            }
            let body = &row.content.body;
            if a == b {
                return Ok((body.marks_at(a.gap), style));
            }
            let from = if row.id == a.block { a.gap } else { 0 };
            let to = if row.id == b.block { b.gap } else { body.len() };
            let mut n = 0;
            for span in &body.0 {
                let end = n + span.width();
                if from < end
                    && n < to
                    && let Span::Text(_, m) = span
                {
                    let result = common.get_or_insert_with(|| m.clone());
                    result.bold &= m.bold;
                    result.italic &= m.italic;
                    result.highlight &= m.highlight;
                    result.strike &= m.strike;
                    result.code &= m.code;
                    if result.href != m.href {
                        result.href = None
                    }
                }
                n = end;
            }
        }
        Ok((common.unwrap_or_default(), style))
    }
    pub(crate) fn format(&mut self, s: Selection, f: Format) -> Result<()> {
        let (a, b, range) = self.bounds(s)?;
        let rows = &mut self.blocks[range];
        if rows
            .iter()
            .any(|r| matches!(r.content.style, Style::Code { .. }))
        {
            return Err(Error::Structure);
        }
        if let Some(style) = f.heading() {
            let reset = rows.iter().all(|r| r.content.style == style);
            for row in rows {
                Arc::make_mut(row).content.style = if reset { Style::Body } else { style.clone() }
            }
            return Ok(());
        }
        let mut selected = Vec::with_capacity(rows.len());
        let mut enable = false;
        for row in rows.iter() {
            let body = &row.content.body;
            let from = if row.id == a.block { a.gap } else { 0 };
            let to = if row.id == b.block { b.gap } else { body.len() };
            let part = body.slice(from..to)?;
            enable |= part
                .0
                .iter()
                .any(|s| matches!(s,Span::Text(_,m) if !f.active(m)));
            selected.push((from, to, part));
        }
        for (row, (from, to, mut part)) in rows.iter_mut().zip(selected) {
            if from == to {
                continue;
            }
            for span in &mut part.0 {
                if let Span::Text(_, m) = span {
                    f.set(m, enable)
                }
            }
            let body = &mut Arc::make_mut(row).content.body;
            let mut next = body.slice(0..from)?;
            next.0.extend(part.0);
            next.0.extend(body.slice(to..body.len())?.0);
            next.normalize();
            *body = next;
        }
        Ok(())
    }
}
