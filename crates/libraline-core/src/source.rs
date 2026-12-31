//! Explicit local text selection. Neither Preview nor its path is serializable.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const LIMIT: usize = 1024 * 1024;
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionV1 {
    pub file_digest: [u8; 32],
    pub start: u32,
    pub end: u32,
    pub selected_digest: [u8; 32],
}
impl SelectionV1 {
    pub(crate) fn validate(&self, body: &Body) -> Result<()> {
        let [Span::Text(text, marks)] = body.0.as_slice() else {
            return Err(Error::Structure);
        };
        if *marks != Marks::default()
            || self.start >= self.end
            || self.end as usize > LIMIT
            || (self.end - self.start) as usize != text.len()
            || digest(text) != self.selected_digest
            || text.contains('\0')
        {
            return Err(Error::Structure);
        }
        Ok(())
    }
}
fn digest(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}
pub struct Preview {
    path: PathBuf,
    node: (u64, u64, i64, i64),
    text: String,
    pub digest: [u8; 32],
}
impl Preview {
    pub fn read(path: &Path) -> Result<Self> {
        if !path.is_absolute() || path.canonicalize().as_deref().ok() != Some(path) {
            return Err(Error::Range);
        }
        let mut opts = std::fs::File::options();
        #[cfg(target_os = "macos")]
        opts.custom_flags(libc::O_NOFOLLOW_ANY | libc::O_NONBLOCK);
        #[cfg(not(target_os = "macos"))]
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        let f = opts.read(true).open(path).map_err(|_| Error::Missing)?;
        #[cfg(target_os = "macos")]
        if rustix::fs::fstatfs(&f).map_err(|_| Error::Missing)?.f_flags & libc::MNT_LOCAL as u32
            == 0
        {
            return Err(Error::Range);
        }
        if !cfg!(target_os = "macos") {
            return Err(Error::Range);
        }
        let m = f.metadata().map_err(|_| Error::Missing)?;
        if !m.is_file() || m.nlink() != 1 || m.len() > LIMIT as u64 {
            return Err(Error::Range);
        }
        let mut text = String::new();
        f.take(LIMIT as u64 + 1)
            .read_to_string(&mut text)
            .map_err(|_| Error::Range)?;
        if text.len() != m.len() as usize || text.is_empty() || text.contains('\0') {
            return Err(Error::Range);
        }
        Ok(Self {
            node: (m.dev(), m.ino(), m.ctime(), m.ctime_nsec()),
            digest: digest(&text),
            text,
            path: path.into(),
        })
    }
    /// Inclusive, one-based line range, converted to half-open UTF-8 byte offsets.
    pub fn lines(&self, first: usize, last: usize) -> Result<Range<usize>> {
        if first == 0 || last < first || last > LIMIT {
            return Err(Error::Range);
        }
        let mut rows = self.text.split_inclusive('\n');
        let start = rows.by_ref().take(first - 1).map(str::len).sum::<usize>();
        let mut end = start;
        for _ in first..=last {
            end += rows.next().ok_or(Error::Range)?.len()
        }
        Ok(start..end)
    }
    pub fn selected(&self, range: Range<usize>) -> Result<&str> {
        self.text
            .get(range)
            .filter(|s| !s.is_empty())
            .ok_or(Error::Range)
    }
    pub fn confirm(self, range: Range<usize>) -> Result<Content> {
        let other = Self::read(&self.path)?;
        if other.node != self.node || other.digest != self.digest {
            return Err(Error::Stale);
        }
        let text = self.selected(range.clone())?;
        Ok(Content {
            kind: Kind::ExcerptV1(SelectionV1 {
                file_digest: self.digest,
                start: range.start as u32,
                end: range.end as u32,
                selected_digest: digest(text),
            }),
            style: Style::Body,
            body: Body::from(text),
        })
    }
}
