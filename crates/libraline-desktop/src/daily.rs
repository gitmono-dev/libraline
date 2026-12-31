//! Date identity is derived from open sessions, never a second source of truth.
use super::*;
use chrono::{Datelike, NaiveDate};

#[derive(Default)]
pub struct Daily {
    pub enabled: bool,
    generation: u64,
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
