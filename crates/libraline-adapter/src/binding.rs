//! File-system identity is local and transient. A durable Binding is never
//! sufficient to recreate an authorization or discover a path after restore.
use crate::{Failure, Result, tool::Verified};
use libraline_core::{
    Id,
    evidence::{Anchor, Binding, Provider},
};
use std::os::unix::fs::MetadataExt;
use std::time::Instant;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone, PartialEq, Eq)]
struct Node(u64, u64);
fn directory(path: &Path) -> Result<Node> {
    let m = path.symlink_metadata().map_err(|_| Failure::Unavailable)?;
    if !m.is_dir() || path.canonicalize().map_err(|_| Failure::Denied)? != path {
        return Err(Failure::Denied);
    }
    Ok(Node(m.dev(), m.ino()))
}

#[derive(Clone, PartialEq, Eq)]
struct Layout {
    root: Node,
    metadata: Node,
    objects: Option<Node>,
}
impl Layout {
    fn inspect(path: &Path, libra: bool) -> Result<Self> {
        let root = directory(path)?;
        let meta = path.join(if libra { ".libra" } else { ".git" });
        let metadata = directory(&meta)?;
        let absent = |p: &Path| match p.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            _ => Err(Failure::Unsupported),
        };
        absent(&path.join(if libra { ".git" } else { ".libra" }))?;
        let objects = if libra {
            None
        } else {
            // External object stores and linked worktrees need separate
            // grants. Never follow links to register a second root.
            absent(&meta.join("commondir"))?;
            absent(&meta.join("config.worktree"))?;
            // Reject includes before invoking Git, including conditional
            // sections and the old dotted syntax. Sandbox remains mandatory.
            let config = meta.join("config");
            match config.symlink_metadata() {
                Ok(m) if m.is_file() && m.len() <= 65536 && m.nlink() == 1 => {
                    use std::io::Read;
                    use std::os::unix::fs::OpenOptionsExt;
                    let mut bytes = Vec::new();
                    std::fs::File::options()
                        .read(true)
                        .custom_flags(libc::O_NOFOLLOW)
                        .open(config)
                        .and_then(|f| f.take(65537).read_to_end(&mut bytes))
                        .map_err(|_| Failure::Denied)?;
                    if bytes.len() > 65536
                        || bytes.windows(7).any(|w| w.eq_ignore_ascii_case(b"include"))
                    {
                        return Err(Failure::Unsupported);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                _ => return Err(Failure::Unsupported),
            }
            let dir = meta.join("objects");
            let node = directory(&dir)?;
            directory(&dir.join("info"))?;
            for name in ["alternates", "http-alternates"] {
                absent(&dir.join("info").join(name))?;
            }
            Some(node)
        };
        Ok(Self {
            root,
            metadata,
            objects,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    pub workspace_generation: Id,
    pub task: Anchor,
    pub request: u64,
    pub evidence_version: u64,
}

/// A single use request. All clones of its cancellation handle refer to
/// the same lifetime. The root and metadata stay out of Debug and serde.
pub struct Selection {
    root: PathBuf,
    layout: Layout,
    pub(crate) deadline: Option<Instant>,
    pub(crate) review: Option<crate::tool::Ticket>,
    libra: bool,
    scope: Scope,
    valid: Arc<AtomicBool>,
    tool: Option<Verified>,
}
#[derive(Clone)]
pub struct Cancel(Arc<AtomicBool>, Option<Verified>);
impl Cancel {
    pub fn live(&self) -> bool {
        self.0.load(Ordering::Acquire) && self.1.as_ref().is_none_or(Verified::active)
    }
    pub fn owns(&self, selection: &Selection) -> bool {
        Arc::ptr_eq(&self.0, &selection.valid)
    }
    pub fn revoke(&self) {
        self.0.store(false, Ordering::Release);
    }
}
impl Selection {
    /// Caller is the local owner UI after a positive directory selection.
    pub fn choose(path: &Path, libra: bool, scope: Scope) -> Result<(Self, Cancel)> {
        Self::select(path, libra, scope, None)
    }
    pub fn choose_git(path: &Path, scope: Scope, tool: Verified) -> Result<(Self, Cancel)> {
        tool.check()?;
        if tool.executable().starts_with(path) {
            return Err(Failure::Denied);
        }
        Self::select(path, false, scope, Some(tool))
    }
    pub fn git_tool(&self) -> Option<&Verified> {
        self.tool.as_ref()
    }
    fn select(
        path: &Path,
        libra: bool,
        scope: Scope,
        tool: Option<Verified>,
    ) -> Result<(Self, Cancel)> {
        if !cfg!(target_os = "macos")
            || !path.is_absolute()
            || path.parent().is_none()
            || path.to_str().is_none()
        {
            return Err(Failure::Unsupported);
        }
        let layout = Layout::inspect(path, libra)?;
        let valid = Arc::new(AtomicBool::new(true));
        Ok((
            Self {
                root: path.to_owned(),
                layout,
                deadline: None,
                review: None,
                libra,
                scope,
                valid: valid.clone(),
                tool: tool.clone(),
            },
            Cancel(valid, tool),
        ))
    }
    pub fn cancellation(&self) -> Cancel {
        Cancel(self.valid.clone(), self.tool.clone())
    }
    pub fn scope(&self) -> Scope {
        self.scope
    }
    pub fn check(&self) -> Result<()> {
        if self.deadline.is_some_and(|end| Instant::now() >= end) {
            return Err(Failure::Expired);
        }
        if let Some(token) = &self.review {
            token.check().map_err(|_| Failure::Cancelled)?;
        }
        if !self.valid.load(Ordering::Acquire) {
            return Err(Failure::Denied);
        }
        if let Some(tool) = &self.tool {
            tool.check()?;
        }
        if Layout::inspect(&self.root, self.libra).map_err(|_| Failure::Changed)? != self.layout {
            return Err(Failure::Changed);
        }
        Ok(())
    }
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }
    pub fn is_libra(&self) -> bool {
        self.libra
    }
    pub fn bind(self) -> Result<Bound> {
        self.bind_until(crate::reader::request_deadline())
    }
    pub fn bind_until(mut self, end: Instant) -> Result<Bound> {
        let end = end.min(crate::reader::request_deadline());
        self.deadline = Some(end);
        use libraline_core::{Entropy, System};
        let id = Id::encode(System.bytes().map_err(|_| Failure::Unavailable)?);
        let generation = std::num::NonZeroU64::MIN;
        let round = crate::reader::Round::start(&self)?;
        let (provider, algorithm) = if self.libra {
            crate::libra::identify(&round)?
        } else {
            (Provider::Git, round.describe()?)
        };
        round.check()?;
        self.deadline = None;
        Ok(Bound {
            registration_deadline: end,
            selection: self,
            binding: Binding {
                id,
                generation,
                provider,
                worktree: None,
                algorithm,
            },
        })
    }
}
/// Scoped registration created only after provider identification. Never
/// match a previously recorded Git binding on a path or commit alone.
pub struct Bound {
    registration_deadline: Instant,
    selection: Selection,
    binding: Binding,
}
impl Bound {
    /// Only the review stops when the panel closes. The owner's registered
    /// binding and all of its peers continue to share the original lifetime.
    pub fn for_review(&self, ticket: crate::tool::Ticket) -> Self {
        let mut view = self.for_request(crate::reader::request_deadline());
        view.selection.review = Some(ticket);
        view
    }
    pub fn registration_deadline(&self) -> Instant {
        self.registration_deadline
    }
    /// A transient read view. Never reset a parent action's clock.
    pub fn for_request(&self, end: Instant) -> Self {
        let s = &self.selection;
        Self {
            registration_deadline: self.registration_deadline,
            binding: self.binding.clone(),
            selection: Selection {
                root: s.root.clone(),
                layout: s.layout.clone(),
                libra: s.libra,
                scope: s.scope,
                tool: s.tool.clone(),
                valid: s.valid.clone(),
                deadline: Some(
                    s.deadline
                        .unwrap_or_else(crate::reader::request_deadline)
                        .min(end),
                ),
                review: s.review.clone(),
            },
        }
    }
    pub fn binding(&self) -> &Binding {
        &self.binding
    }
    pub fn selection(&self) -> &Selection {
        &self.selection
    }
    pub fn check_provider(&self, b: &Binding) -> Result<()> {
        self.selection.check()?;
        if &self.binding != b {
            return Err(Failure::Changed);
        }
        Ok(())
    }
}

/// Single use. Only a complete object resolution can create a proof.
/// Never serialize, clone, or hand an observation to a peer.
pub struct Observation {
    reference: libraline_core::evidence::EvidenceRef,
    generation: Id,
    valid: Arc<AtomicBool>,
    tool: Option<Verified>,
    start: std::time::Instant,
}
impl Observation {
    pub fn matches(&self, r: &libraline_core::evidence::EvidenceRef, generation: Id) -> bool {
        self.live() && self.generation == generation && &self.reference == r
    }
    pub fn live(&self) -> bool {
        self.valid.load(Ordering::Acquire)
            && self.tool.as_ref().is_none_or(Verified::active)
            && self.start.elapsed() < std::time::Duration::from_secs(15)
    }
}
impl Bound {
    pub fn observe(&self, r: &libraline_core::evidence::EvidenceRef) -> Result<Observation> {
        let start = std::time::Instant::now();
        let scope = self.selection.scope();
        if scope.task != r.anchor() {
            return Err(Failure::Changed);
        }
        if self.selection.is_libra() {
            // Partial, mutable session pages cannot authorize a decision.
            self.libra_resolve(r)?;
        } else {
            self.git_resolve(r)?;
        }
        self.selection.check()?;
        Ok(Observation {
            reference: r.clone(),
            generation: scope.workspace_generation,
            valid: self.selection.valid.clone(),
            tool: self.selection.tool.clone(),
            start,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, num::NonZeroU64, os::unix::fs::symlink};
    #[test]
    fn different_inode_linked_root_and_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let root = base.join("repo");
        let scope = Scope {
            workspace_generation: Id::encode([1; 12]),
            task: Anchor {
                document: Id::encode([2; 12]),
                block: Id::encode([3; 12]),
                revision: NonZeroU64::MIN,
            },
            request: 1,
            evidence_version: 0,
        };
        let info = root.join(".git/objects/info");
        fs::create_dir_all(&info).unwrap();
        let (s, _) = Selection::choose(&root, false, scope).unwrap();
        let backup = base.join("saved");
        fs::rename(&root, &backup).unwrap();
        fs::create_dir_all(&info).unwrap();
        assert_eq!(s.check(), Err(Failure::Changed));
        let (s, c) = Selection::choose(&root, false, scope).unwrap();
        c.revoke();
        assert_eq!(s.check(), Err(Failure::Denied));
        symlink(&root, base.join("alias")).unwrap();
        assert!(Selection::choose(&base.join("alias"), false, scope).is_err());
        fs::write(info.join("alternates"), "outside").unwrap();
        assert!(Selection::choose(&root, false, scope).is_err());
        let linked = base.join("linked");
        fs::create_dir(&linked).unwrap();
        fs::write(linked.join(".git"), "gitdir: ../repo/.git").unwrap();
        assert!(Selection::choose(&linked, false, scope).is_err());
    }
}
