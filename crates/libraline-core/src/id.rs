use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fmt, str::FromStr};

const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Id([u8; 12]);
impl Id {
    pub fn encode(bytes: [u8; 12]) -> Self {
        Self(bytes.map(|b| ABC[(b & 63) as usize]))
    }
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("ID alphabet is ASCII")
    }
}
impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
impl FromStr for Id {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        let raw: [u8; 12] = s.as_bytes().try_into().map_err(|_| Error::InvalidId)?;
        if !raw.iter().all(|b| ABC.contains(b)) {
            return Err(Error::InvalidId);
        }
        Ok(Self(raw))
    }
}
impl TryFrom<String> for Id {
    type Error = Error;
    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}
impl From<Id> for String {
    fn from(i: Id) -> Self {
        i.to_string()
    }
}

pub trait Entropy {
    fn bytes(&mut self) -> Result<[u8; 12]>;
}
#[derive(Default)]
pub struct System;
impl Entropy for System {
    fn bytes(&mut self) -> Result<[u8; 12]> {
        let mut bytes = [0; 12];
        getrandom::fill(&mut bytes).map_err(|_| Error::Entropy)?;
        Ok(bytes)
    }
}

/// Allocations are published only with their transaction, never released on undo.
pub(crate) struct Pool<'a> {
    pub issued: &'a BTreeSet<Id>,
    pub new: BTreeSet<Id>,
    pub rng: &'a mut dyn Entropy,
}
impl Pool<'_> {
    pub fn next(&mut self) -> Result<Id> {
        for _ in 0..32 {
            let id = Id::encode(self.rng.bytes()?);
            if !self.issued.contains(&id) && self.new.insert(id) {
                return Ok(id);
            }
        }
        Err(Error::Exhausted)
    }
}
