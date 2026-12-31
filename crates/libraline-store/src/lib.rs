//! A workspace owns one exclusive redb handle and a bounded, single writer.
pub mod journal;
use anyhow::{Context, Result, bail, ensure};
use libraline_core::revision::Prefix;
use libraline_core::{Block, Document, Entropy, Id, Span, System, Workspace};
use redb::{Database, Durability, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    fs::{self, File},
    path::Path,
    sync::Arc,
};

type Table = TableDefinition<'static, &'static str, &'static [u8]>;
const META: Table = TableDefinition::new("meta");
const DOCS: Table = TableDefinition::new("documents");
const BLOCKS: Table = TableDefinition::new("blocks");
const CHILDREN: Table = TableDefinition::new("children");
const EDGES: Table = TableDefinition::new("references");
const IDS: Table = TableDefinition::new("issued");
const IMAGES: Table = TableDefinition::new("images");
const RECEIPTS: Table = TableDefinition::new("receipts");
const TABLES: [Table; 8] = [META, DOCS, BLOCKS, CHILDREN, EDGES, IDS, IMAGES, RECEIPTS];
pub const FILE: &str = "workspace.redb";
fn fresh() -> Result<Id> {
    Ok(Id::encode(System.bytes()?))
}
fn encode(v: &impl Serialize) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(v)?)
}
fn decode<T: DeserializeOwned>(v: &[u8]) -> Result<T> {
    Ok(serde_json::from_slice(v)?)
}
pub fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub workspace: Id,
    pub generation: Id,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Meta {
    schema: u32,
    rich: u32,
    identity: Identity,
}
impl Meta {
    fn check(self) -> Result<Identity> {
        ensure!(
            matches!(self.schema, 1..=4),
            "不支持的工作区版本 {}",
            self.schema
        );
        ensure!(self.rich == 1, "不支持的富文本版本 {}", self.rich);
        Ok(self.identity)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub docs: Map<Id, Document>,
    /// A document owns itself. Missing rows are tombstones, with immutable ownership.
    pub owners: Map<Id, Id>,
    pub images: Map<String, Vec<u8>>,
}
type Edge = (Id, Id, Option<Id>);
fn edges(d: &Document) -> Vec<Edge> {
    d.blocks
        .iter()
        .flat_map(|b| {
            b.content.body.0.iter().filter_map(move |s| match s {
                Span::Page { document, .. } => Some((b.id, *document, None)),
                Span::Reference {
                    document, block, ..
                } => Some((b.id, *document, Some(*block))),
                _ => None,
            })
        })
        .collect()
}
fn assets(d: &Document) -> impl Iterator<Item = &String> {
    d.blocks
        .iter()
        .flat_map(|b| &b.content.body.0)
        .filter_map(|s| match s {
            Span::Image { asset, .. } if !asset.is_empty() => Some(asset),
            _ => None,
        })
}
pub fn validate_image(bytes: &[u8]) -> libraline_core::Result<(image::ImageFormat, (u32, u32))> {
    use libraline_core::Error;
    if bytes.len() > 16 << 20 {
        return Err(Error::Range);
    }
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| Error::Range)?;
    let Some(format @ (image::ImageFormat::Png | image::ImageFormat::Jpeg)) = reader.format()
    else {
        return Err(Error::Range);
    };
    let size = reader.into_dimensions().map_err(|_| Error::Range)?;
    if size.0 == 0 || size.1 == 0 || u64::from(size.0) * u64::from(size.1) > 16_000_000 {
        return Err(Error::Range);
    }
    image::load_from_memory_with_format(bytes, format).map_err(|_| Error::Range)?;
    Ok((format, size))
}
fn validate_schema(d: &Document, schema: u32) -> Result<()> {
    ensure!(
        schema == 4
            || !d
                .blocks
                .iter()
                .any(|b| matches!(b.content.kind, libraline_core::Kind::ExcerptV1(_))),
        "资料选段需要格式 4"
    );
    Ok(())
}
fn validate_body(d: &Document) -> Result<()> {
    d.validate()?;
    for s in d.blocks.iter().flat_map(|b| &b.content.body.0) {
        if let Span::Text(_, m) = s
            && let Some(link) = &m.href
        {
            let u = url::Url::parse(link)?;
            ensure!(
                u.has_host() && matches!(u.scheme(), "http" | "https"),
                "外链无效"
            );
        }
    }
    Ok(())
}
impl Snapshot {
    pub fn hydrate(&self) -> Result<Workspace> {
        let mut retired: Set<_> = self.owners.keys().copied().collect();
        for (id, owner) in &self.owners {
            ensure!(
                self.docs.contains_key(owner) && (*owner == *id || !self.docs.contains_key(id)),
                "ID 归属错误"
            )
        }
        let mut titles = Set::new();
        for (id, d) in &self.docs {
            ensure!(
                !d.title.trim().is_empty() && titles.insert(d.title.trim()),
                "标题为空或重复"
            );
            validate_body(d)?;
            ensure!(
                *id == d.id && self.owners.get(id) == Some(id),
                "文档身份不匹配"
            );
            retired.remove(id);
            for b in &d.blocks {
                ensure!(self.owners.get(&b.id) == Some(id), "块身份不匹配");
                retired.remove(&b.id);
            }
            for (_, doc, block) in edges(d) {
                ensure!(
                    self.docs.contains_key(&doc)
                        && block.is_none_or(|b| b != doc && self.owners.get(&b) == Some(&doc)),
                    "引用缺少目标或墓碑"
                )
            }
            for key in assets(d) {
                ensure!(self.images.contains_key(key), "缺少图片")
            }
        }
        for (k, v) in &self.images {
            validate_image(v)?;
            ensure!(digest(v) == *k, "图片摘要不符")
        }
        Ok(Workspace::restore(
            System,
            self.docs.values().cloned().collect(),
            retired,
        )?)
    }
}

#[derive(Serialize, Deserialize)]
struct Header {
    title: String,
    revision: u64,
    count: usize,
}
#[derive(Serialize, Deserialize)]
struct Row {
    owner: Id,
    parent: Option<Id>,
    order: usize,
    block: Arc<Block>,
}
fn rows(d: &Document) -> Vec<Row> {
    let mut path = vec![];
    d.blocks
        .iter()
        .enumerate()
        .map(|(order, b)| {
            path.truncate(b.depth);
            let parent = path.last().copied();
            path.push(b.id);
            Row {
                owner: d.id,
                parent,
                order,
                block: b.clone(),
            }
        })
        .collect()
}
fn children(d: &Document) -> Vec<(Option<Id>, Id)> {
    rows(d)
        .into_iter()
        .map(|r| (r.parent, r.block.id))
        .collect()
}

fn read(db: &Database) -> Result<(Identity, Snapshot)> {
    let tx = db.begin_read()?;
    let meta = tx.open_table(META)?;
    let info = decode::<Meta>(meta.get("workspace")?.context("无工作区版本")?.value())?;
    let schema = info.schema;
    let identity = info.check()?;
    let mut snap = Snapshot::default();
    for item in tx.open_table(IDS)?.iter()? {
        let (k, v) = item?;
        snap.owners.insert(k.value().parse()?, decode(v.value())?);
    }
    for item in tx.open_table(IMAGES)?.iter()? {
        let (k, v) = item?;
        snap.images.insert(k.value().to_owned(), v.value().to_vec());
    }
    let mut by_doc = Map::<Id, Map<usize, Row>>::new();
    for item in tx.open_table(BLOCKS)?.iter()? {
        let (k, v) = item?;
        let r: Row = decode(v.value())?;
        ensure!(
            r.block.id.as_str() == k.value()
                && by_doc
                    .entry(r.owner)
                    .or_default()
                    .insert(r.order, r)
                    .is_none(),
            "块重复或顺序无效"
        );
    }
    let index = tx.open_table(CHILDREN)?;
    let links = tx.open_table(EDGES)?;
    for item in tx.open_table(DOCS)?.iter()? {
        let (k, v) = item?;
        let id = k.value().parse()?;
        let h: Header = decode(v.value())?;
        let ordered = by_doc.remove(&id).unwrap_or_default();
        ensure!(ordered.len() == h.count, "缺失块");
        let d = Document {
            id,
            title: h.title,
            revision: h.revision,
            blocks: ordered.values().map(|r| r.block.clone()).collect(),
        };
        d.validate()?;
        for row in rows(&d) {
            ensure!(
                ordered
                    .get(&row.order)
                    .is_some_and(|r| r.parent == row.parent),
                "父级或顺序错误"
            )
        }
        ensure!(
            index.get(k.value())?.context("缺少顺序索引")?.value() == encode(&children(&d))?
                && links.get(k.value())?.context("缺少引用索引")?.value() == encode(&edges(&d))?,
            "索引不一致"
        );
        snap.docs.insert(id, d);
    }
    ensure!(by_doc.is_empty(), "孤立块");
    for item in tx.open_table(RECEIPTS)?.iter()? {
        let (k, v) = item?;
        let r: Receipt = decode(v.value())?;
        ensure!(
            r.id.as_str() == k.value()
                && r.identity == identity
                && snap
                    .docs
                    .get(&r.doc)
                    .is_some_and(|d| d.revision >= r.revision),
            "回执不一致"
        )
    }
    for d in snap.docs.values() {
        validate_schema(d, schema)?;
    }
    snap.hydrate()?;
    Ok((identity, snap))
}
#[derive(Clone, Debug, Serialize)]
pub struct Request {
    #[serde(skip)]
    lineage: Option<std::sync::Weak<()>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    prefix: Option<Prefix>,
    pub identity: Identity,
    pub id: Id,
    base: Option<u64>,
    doc: Document,
    issued: Set<Id>,
    pub images: Map<String, Vec<u8>>,
}
impl Request {
    pub fn from_session(identity: Identity, session: &libraline_core::Session) -> Result<Self> {
        let mut q = Self::new(identity, session.saved_revision(), session.doc().clone())?;
        q.issued.extend(session.allocated());
        q.lineage = Some(session.lineage());
        q.prefix = Some(session.prefix());
        Ok(q)
    }

    pub fn new(identity: Identity, base: Option<u64>, doc: Document) -> Result<Self> {
        let issued = doc.blocks.iter().map(|b| b.id).collect();
        Ok(Self {
            identity,
            lineage: None,
            prefix: None,
            id: fresh()?,
            base,
            doc,
            issued,
            images: Map::new(),
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub identity: Identity,
    pub id: Id,
    pub doc: Id,
    pub revision: u64,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tx_seq: Option<u64>,
}
fn put(tx: &redb::WriteTransaction, table: Table, key: &str, v: &impl Serialize) -> Result<()> {
    let data = encode(v)?;
    let mut t = tx.open_table(table)?;
    if t.get(key)?.is_none_or(|old| old.value() != data) {
        t.insert(key, data.as_slice())?;
    }
    Ok(())
}
fn get<T: DeserializeOwned>(
    tx: &redb::WriteTransaction,
    table: Table,
    key: &str,
) -> Result<Option<T>> {
    tx.open_table(table)?
        .get(key)?
        .map(|g| decode(g.value()))
        .transpose()
}
fn write_doc(tx: &redb::WriteTransaction, d: &Document) -> Result<()> {
    let id = d.id.as_str();
    put(
        tx,
        DOCS,
        id,
        &Header {
            title: d.title.clone(),
            revision: d.revision,
            count: d.blocks.len(),
        },
    )?;
    for row in rows(d) {
        put(tx, BLOCKS, row.block.id.as_str(), &row)?;
    }
    put(tx, CHILDREN, id, &children(d))?;
    put(tx, EDGES, id, &edges(d))
}
fn write_images(tx: &redb::WriteTransaction, images: &Map<String, Vec<u8>>) -> Result<()> {
    let mut table = tx.open_table(IMAGES)?;
    for (key, v) in images {
        if let Some(old) = table.get(key.as_str())? {
            ensure!(old.value() == v, "图片冲突");
            continue;
        }
        table.insert(key.as_str(), v.as_slice())?;
    }
    Ok(())
}
#[derive(Default, Clone)]
struct WriterState {
    revivals: Map<Id, std::sync::Weak<()>>,
    // A commit error can occur after persistence. Keep the exact expected
    // receipt (including request hash) and deferred session permissions.
    committing: Option<Commit>,
}
#[derive(Clone)]
struct Commit {
    expected: Receipt,
    base: Option<u64>,
    live: Set<Id>,
    retired: Set<Id>,
    origin: Option<std::sync::Weak<()>>,
}
impl WriterState {
    fn finish_commit(&mut self) {
        let Some(change) = self.committing.take() else {
            return;
        };
        for b in change.live {
            self.revivals.remove(&b);
        }
        if let Some(origin) = change.origin {
            for b in change.retired {
                self.revivals.insert(b, origin.clone());
            }
        }
    }
}
fn save(
    db: &Database,
    q: &Request,
    state: &mut WriterState,
    before: impl FnOnce() -> Result<()>,
) -> Result<Receipt> {
    let d = &q.doc;
    let hash = digest(&encode(q)?);
    validate_body(d)?;
    for (k, v) in &q.images {
        validate_image(v)?;
        ensure!(
            digest(v) == *k && assets(d).any(|a| a == k),
            "图片摘要或引用错误"
        )
    }
    let mut tx = db.begin_write()?;
    tx.set_durability(Durability::Immediate)?;
    let meta = get::<Meta>(&tx, META, "workspace")?.context("元信息缺失")?;
    let identity = meta.clone().check()?;
    ensure!(
        meta.schema == 4
            || !d
                .blocks
                .iter()
                .any(|b| matches!(b.content.kind, libraline_core::Kind::ExcerptV1(_))),
        "资料选段需要格式 4"
    );
    ensure!(identity == q.identity, "工作区或世代不符");
    if let Some(r) = get::<Receipt>(&tx, RECEIPTS, q.id.as_str())? {
        ensure!(r.hash == hash, "请求 ID 内容不一致");
        return Ok(r);
    }
    let id = d.id.as_str();
    let old = get::<Header>(&tx, DOCS, id)?;
    ensure!(
        old.as_ref().map(|h| h.revision) == q.base && q.base.is_none_or(|v| v < d.revision),
        "修订冲突，请重载或另存"
    );
    ensure!(!d.title.trim().is_empty(), "标题不能为空");
    for item in tx.open_table(DOCS)?.iter()? {
        let (k, v) = item?;
        ensure!(
            k.value() == id || decode::<Header>(v.value())?.title.trim() != d.title.trim(),
            "标题已存在，请先保存原页面的改名或更换标题"
        );
    }
    let live: Set<_> = d.blocks.iter().map(|b| b.id).collect();
    ensure!(
        live.is_subset(&q.issued) && !q.issued.contains(&d.id),
        "块身份无效"
    );
    let mut retired = Set::new();
    for b in q.issued.iter().copied().chain([d.id]) {
        let owner = get::<Id>(&tx, IDS, b.as_str())?;
        ensure!(owner.is_none_or(|o| o == d.id && old.is_some()), "ID 冲突");
        if b != d.id {
            let existed = tx.open_table(BLOCKS)?.get(b.as_str())?.is_some();
            if owner.is_some() && !existed && live.contains(&b) {
                ensure!(
                    q.lineage
                        .as_ref()
                        .zip(state.revivals.get(&b))
                        .is_some_and(|(a, b)| a.ptr_eq(b)),
                    "禁止复用墓碑 ID"
                );
            }
            if owner.is_none() && !live.contains(&b) {
                retired.insert(b);
            }
        }
        put(&tx, IDS, b.as_str(), &d.id)?;
    }
    let mut previous = Map::new();
    for edge in get::<Vec<Edge>>(&tx, EDGES, id)?.unwrap_or_default() {
        *previous.entry(edge).or_insert(0usize) += 1;
    }
    for edge @ (_, target, block) in edges(d) {
        let count = previous.entry(edge).or_default();
        if *count > 0 {
            *count -= 1;
            continue;
        }
        let exists = if target == d.id {
            block.is_none_or(|b| live.contains(&b))
        } else if let Some(b) = block {
            get::<Row>(&tx, BLOCKS, b.as_str())?.is_some_and(|r| r.owner == target)
        } else {
            get::<Header>(&tx, DOCS, target.as_str())?.is_some()
        };
        ensure!(exists, "请先保存来源，或解除并重选失效引用");
    }
    for (_, b) in get::<Vec<(Option<Id>, Id)>>(&tx, CHILDREN, id)?.unwrap_or_default() {
        if !live.contains(&b) {
            retired.insert(b);
            tx.open_table(BLOCKS)?.remove(b.as_str())?;
        }
    }
    write_images(&tx, &q.images)?;
    for k in assets(d) {
        ensure!(
            tx.open_table(IMAGES)?.get(k.as_str())?.is_some(),
            "缺少图片资源"
        )
    }
    write_doc(&tx, d)?;
    let mut r = Receipt {
        tx_seq: None,
        identity,
        id: q.id,
        doc: d.id,
        revision: d.revision,
        hash,
    };
    if meta.schema >= 2 {
        journal::append(db, &tx, q, &mut r)?;
    }
    put(&tx, RECEIPTS, q.id.as_str(), &r)?;
    before()?;
    state.committing = Some(Commit {
        expected: r.clone(),
        base: q.base,
        live,
        retired,
        origin: q.lineage.clone(),
    });
    tx.commit()?;
    state.finish_commit();
    Ok(r)
}
fn init(db: &Database, meta: &Meta, snap: &Snapshot) -> Result<()> {
    for d in snap.docs.values() {
        validate_schema(d, meta.schema)?;
    }
    snap.hydrate()?;
    let mut tx = db.begin_write()?;
    tx.set_durability(Durability::Immediate)?;
    for table in TABLES {
        tx.open_table(table)?;
    }
    put(&tx, META, "workspace", meta)?;
    if meta.schema >= 2 {
        journal::init(&tx, snap)?;
    }
    for (id, owner) in &snap.owners {
        put(&tx, IDS, id.as_str(), owner)?;
    }
    for d in snap.docs.values() {
        write_doc(&tx, d)?;
    }
    write_images(&tx, &snap.images)?;
    tx.commit()?;
    Ok(())
}
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
const LIMIT: Duration = Duration::from_secs(2);
pub struct Permit {
    pub deadline: Instant,
    pub connected: Box<dyn Fn() -> bool + Send>,
}
impl Permit {
    fn valid(&self) -> bool {
        Instant::now() < self.deadline && (self.connected)()
    }
}
enum Work {
    Body(Job),
    Action {
        identity: Identity,
        doc: Id,
        event: Box<libraline_core::access::Event>,
        basis: Vec<journal::evidence::Basis>,
        expected: Option<u64>,
        deadline: Option<Permit>,
        reply: mpsc::Sender<Result<u64>>,
    },
}
struct Job {
    enqueued: Instant,
    started: Arc<OnceLock<Instant>>,
    request: Arc<Request>,
    reply: async_channel::Sender<Result<Receipt>>,
}
pub struct Ticket {
    started: Arc<OnceLock<Instant>>,
    request: Arc<Request>,
    rx: async_channel::Receiver<Result<Receipt>>,
}
impl Ticket {
    pub fn recv_blocking(&self) -> Result<Result<Receipt>> {
        Ok(self.rx.recv_blocking()?)
    }
    pub fn started(&self) -> bool {
        self.started.get().is_some()
    }
    pub fn overdue(&self) -> bool {
        self.started
            .get()
            .is_some_and(|time| time.elapsed() >= LIMIT)
    }
    /// No receipt while the writer is running is inconclusive. Never retry with a fresh ID.
    pub fn poll(&self, store: &Store) -> Option<Result<Receipt>> {
        match self.rx.try_recv() {
            Ok(result) => Some(result),
            Err(async_channel::TryRecvError::Empty) if !self.overdue() => None,
            Err(async_channel::TryRecvError::Closed) => Some(
                store
                    .confirm(&self.request)
                    .and_then(|r| r.context("写入通道已关闭，未提交")),
            ),
            Err(_) => match store.confirm(&self.request) {
                Ok(Some(confirmed)) => Some(Ok(confirmed)),
                // A missing or temporarily unreadable receipt is not a negative
                // acknowledgement while the writer still owns this request.
                _ => None,
            },
        }
    }
}
fn fatal(e: &anyhow::Error) -> bool {
    e.is::<redb::CommitError>()
        || e.is::<redb::StorageError>()
        || e.is::<redb::TransactionError>()
        || e.is::<redb::TableError>()
        || e.is::<std::io::Error>()
}

pub struct Store {
    delivery: Arc<std::sync::Mutex<()>>,
    schema: u32,
    stopped: Arc<AtomicBool>,
    sender: Option<mpsc::SyncSender<Work>>,
    worker: Option<thread::JoinHandle<WriterState>>,
    recovery: WriterState,
    db: Option<Arc<Database>>,
    identity: Identity,
    // Fields drop in declaration order. Close redb before releasing the guard.
    _lock: WorkspaceLock,
}
impl Drop for Store {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(t) = self.worker.take() {
            let _ = t.join();
        }
    }
}
struct WorkspaceLock(File, std::path::PathBuf);
impl Drop for WorkspaceLock {
    fn drop(&mut self) {
        // A duplicate descriptor (e.g. during a concurrent process spawn)
        // can keep the lock alive beyond the owner's close on macOS.
        let _ = self.0.unlock();
    }
}
fn exclusive(dir: &Path) -> Result<WorkspaceLock> {
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join(".libraline.lock"))?;
    lock.try_lock().context("工作区已被占用")?;
    Ok(WorkspaceLock(lock, dir.canonicalize()?))
}
impl Store {
    pub fn create(dir: &Path) -> Result<Self> {
        Self::create_from(dir, fresh()?, &Snapshot::default())
    }
    pub fn create_v2(dir: &Path) -> Result<Self> {
        Self::create_as(dir, fresh()?, &Snapshot::default(), 2)
    }
    pub fn create_v3(dir: &Path) -> Result<Self> {
        Self::create_as(dir, fresh()?, &Snapshot::default(), 3)
    }
    pub fn create_v4(dir: &Path) -> Result<Self> {
        Self::create_as(dir, fresh()?, &Snapshot::default(), 4)
    }
    fn create_from(dir: &Path, workspace: Id, snap: &Snapshot) -> Result<Self> {
        Self::create_as(dir, workspace, snap, 1)
    }
    fn create_as(dir: &Path, workspace: Id, snap: &Snapshot, schema: u32) -> Result<Self> {
        let lock = exclusive(dir)?;
        let path = dir.join(FILE);
        ensure!(!path.try_exists()?, "已有工作区，请打开");
        let tmp = tempfile::NamedTempFile::new_in(dir)?;
        let meta = Meta {
            schema,
            rich: 1,
            identity: Identity {
                workspace,
                generation: fresh()?,
            },
        };
        init(&Database::create(tmp.path())?, &meta, snap)?;
        ensure!(
            read(&Database::open(tmp.path())?)? == (meta.identity, snap.clone()),
            "初始化验证失败"
        );
        tmp.persist_noclobber(&path)?;
        Self::start(Database::open(path)?, lock)
    }
    pub fn open(dir: &Path) -> Result<Self> {
        let lock = exclusive(dir)?;
        Self::start(Self::checked_open(dir, None, 1..=1)?, lock)
    }
    pub fn open_v2(dir: &Path) -> Result<Self> {
        let lock = exclusive(dir)?;
        Self::start(Self::checked_open(dir, None, 2..=2)?, lock)
    }
    pub fn open_v3(dir: &Path) -> Result<Self> {
        let lock = exclusive(dir)?;
        Self::start(Self::checked_open(dir, None, 3..=3)?, lock)
    }
    /// Open a current desktop format under a single workspace lock.
    pub fn open_current(dir: &Path) -> Result<Self> {
        let lock = exclusive(dir)?;
        Self::start(Self::checked_open(dir, None, 3..=4)?, lock)
    }
    pub fn schema(&self) -> u32 {
        self.schema
    }
    fn checked_open(
        dir: &Path,
        expected: Option<Identity>,
        accepted: std::ops::RangeInclusive<u32>,
    ) -> Result<Database> {
        let path = dir.join(FILE);
        ensure!(fs::symlink_metadata(&path)?.is_file(), "工作区文件无效");
        // Integrity checking and crash recovery may write. Preflight an isolated
        // copy under the workspace lock before allowing any writes to the original.
        let tmp = tempfile::NamedTempFile::new_in(dir)?;
        fs::copy(&path, tmp.path())?;
        let check = Database::builder()
            .set_check_integrity_on_open(true)
            .open(tmp.path())
            .context("redb 文件版本不兼容或损坏")?;
        let meta = journal::metadata(&check)?;
        let schema = *accepted.start();
        if meta.schema < schema {
            bail!("旧版工作区，请用 /升级工作区 将副本写入空目录");
        }
        ensure!(accepted.contains(&meta.schema), "工作区版本不符");
        if schema >= 2 {
            journal::rebuild(&check)?;
        }
        let identity = read(&check)?.0;
        ensure!(expected.is_none_or(|id| id == identity), "工作区或世代不符");
        drop(check);
        let db = Database::open(path)?;
        ensure!(journal::metadata(&db)? == meta, "工作区已变更");
        if schema >= 2 {
            journal::rebuild(&db)?;
        }
        Ok(db)
    }
    fn start(db: Database, lock: WorkspaceLock) -> Result<Self> {
        // Drop the local database before the lock parameter even if read fails.
        let db = Arc::new(db);
        let (identity, _) = read(&db)?;
        let mut store = Self {
            delivery: Default::default(),
            schema: journal::metadata(&db)?.schema,
            stopped: Arc::new(AtomicBool::new(true)),
            sender: None,
            worker: None,
            recovery: WriterState::default(),
            db: None,
            identity,
            _lock: lock,
        };
        store.launch(db)?;
        Ok(store)
    }
    fn launch(&mut self, db: Arc<Database>) -> Result<()> {
        let mut state = self.recovery.clone();
        let (sender, rx) = mpsc::sync_channel::<Work>(64);
        let writer = db.clone();
        let delivery = self.delivery.clone();
        let stopped = Arc::new(AtomicBool::new(false));
        let halted = stopped.clone();
        let worker = thread::Builder::new()
            .name("libraline-store".into())
            .spawn(move || {
                for work in rx {
                    let _exclusive = delivery.lock().unwrap_or_else(|e| e.into_inner());
                    let job = match work {
                        Work::Body(job) => job,
                        Work::Action {
                            identity,
                            doc,
                            event,
                            basis,
                            expected,
                            deadline,
                            reply,
                        } => {
                            let result = if halted.load(Ordering::Acquire) {
                                Err(anyhow::anyhow!("写入故障"))
                            } else {
                                journal::record(
                                    &writer, identity, doc, *event, deadline, basis, expected,
                                )
                            };
                            if result.as_ref().is_err_and(fatal) {
                                halted.store(true, Ordering::Release);
                            }
                            let _ = reply.send(result);
                            continue;
                        }
                    };
                    let result = if halted.load(Ordering::Acquire) {
                        Err(anyhow::anyhow!("写入故障，未提交"))
                    } else if job.enqueued.elapsed() > LIMIT {
                        Err(anyhow::anyhow!("排队超时，未提交"))
                    } else {
                        let _ = job.started.set(Instant::now());
                        save(&writer, &job.request, &mut state, || Ok(()))
                    };
                    if result.as_ref().is_err_and(fatal) {
                        halted.store(true, Ordering::Release);
                    }
                    let _ = job.reply.try_send(result);
                }
                state
            })?;
        self.stopped = stopped;
        self.sender = Some(sender);
        self.worker = Some(worker);
        self.db = Some(db);
        self.recovery = WriterState::default();
        Ok(())
    }
    fn database(&self) -> Result<&Database> {
        self.db.as_deref().context("数据库连接待恢复")
    }
    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
    /// Only reconnect after all outstanding tickets have been observed.
    /// The original lock stays held even when preflight or opening fails.
    pub fn recover(&mut self) -> Result<Option<(Option<u64>, Receipt)>> {
        ensure!(self.stopped(), "写入未停止");
        self.sender.take();
        if let Some(t) = self.worker.take() {
            self.recovery = t.join().map_err(|_| anyhow::anyhow!("写线程异常"))?;
        }
        self.db.take();
        let dir = &self._lock.1;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let held = self._lock.0.metadata()?;
            let current = fs::symlink_metadata(dir.join(".libraline.lock"))?;
            ensure!(
                (held.dev(), held.ino()) == (current.dev(), current.ino()),
                "工作区锁已更换"
            );
        }
        let db = Arc::new(Self::checked_open(
            dir,
            Some(self.identity),
            self.schema..=self.schema,
        )?);
        let (identity, snapshot) = read(&db)?;
        ensure!(identity == self.identity, "工作区或世代不符");
        let mut confirmed = None;
        if let Some(c) = &self.recovery.committing {
            let r = &c.expected;
            let actual = Self::lookup(&db, r.id)?;
            if let Some(actual) = actual {
                ensure!(
                    actual == *r
                        && snapshot.docs.get(&r.doc).map(|d| d.revision) == Some(r.revision),
                    "回执或修订不符"
                );
                confirmed = Some((c.base, actual));
            } else {
                ensure!(
                    snapshot.docs.get(&r.doc).map(|d| d.revision) == c.base,
                    "恢复时修订冲突"
                );
            }
        }
        let previous = self.recovery.clone();
        if confirmed.is_some() {
            self.recovery.finish_commit()
        } else {
            self.recovery.committing = None;
        }
        if let Err(e) = self.launch(db) {
            self.recovery = previous;
            return Err(e);
        }
        Ok(confirmed)
    }
    pub fn identity(&self) -> Identity {
        self.identity
    }
    pub fn snapshot(&self) -> Result<Snapshot> {
        Ok(read(self.database()?)?.1)
    }
    pub fn receipt(&self, id: Id) -> Result<Option<Receipt>> {
        Self::lookup(self.database()?, id)
    }
    fn lookup(db: &Database, id: Id) -> Result<Option<Receipt>> {
        db.begin_read()?
            .open_table(RECEIPTS)?
            .get(id.as_str())?
            .map(|g| decode(g.value()))
            .transpose()
    }
    pub fn confirm(&self, q: &Request) -> Result<Option<Receipt>> {
        ensure!(q.identity == self.identity, "工作区或世代不符");
        let receipt = self.receipt(q.id)?;
        if let Some(r) = &receipt {
            ensure!(
                r.identity == self.identity
                    && r.doc == q.doc.id
                    && r.revision == q.doc.revision
                    && r.hash == digest(&encode(q)?),
                "请求 ID 内容不一致"
            )
        }
        Ok(receipt)
    }
    /// Hold the same barrier as the writer while checking and handing off
    /// data. Callbacks must be bounded and cannot enqueue synchronous writes.
    pub fn with_committed<T>(&self, read: impl FnOnce(&journal::History) -> T) -> Result<T> {
        self.with_guarded_history(|| (), |_, h| read(h))
    }
    // Maintain policy -> delivery order, but never pin the outer lock while
    // queued behind a writer. Cancellation must be able to reach its permit.
    fn lock_delivery_with<G>(
        &self,
        acquire: impl Fn() -> G,
    ) -> Result<(G, std::sync::MutexGuard<'_, ()>)> {
        loop {
            let outer = acquire();
            match self.delivery.try_lock() {
                Ok(inner) => return Ok((outer, inner)),
                Err(std::sync::TryLockError::Poisoned(_)) => anyhow::bail!("交付中断"),
                Err(std::sync::TryLockError::WouldBlock) => drop(outer),
            }
            drop(
                self.delivery
                    .lock()
                    .map_err(|_| anyhow::anyhow!("交付中断"))?,
            );
        }
    }
    pub fn with_guarded_history<G, T>(
        &self,
        acquire: impl Fn() -> G,
        read: impl FnOnce(&mut G, &journal::History) -> T,
    ) -> Result<T> {
        let (mut outer, _exclusive) = self.lock_delivery_with(acquire)?;
        Ok(read(&mut outer, &self.history(None)?))
    }
    pub fn record(&self, doc: Id, event: libraline_core::access::Event) -> Result<u64> {
        self.record_until(doc, event, None)
    }
    pub fn record_until(
        &self,
        doc: Id,
        event: libraline_core::access::Event,
        deadline: Option<Permit>,
    ) -> Result<u64> {
        self.record_observed(doc, event, deadline, vec![], None, vec![])
    }
    pub fn record_observed(
        &self,
        doc: Id,
        event: libraline_core::access::Event,
        deadline: Option<Permit>,
        basis: Vec<journal::evidence::Basis>,
        expected: Option<u64>,
        proofs: Vec<libraline_adapter::binding::Observation>,
    ) -> Result<u64> {
        let deadline = if basis.is_empty() {
            ensure!(proofs.is_empty(), "意外观测");
            deadline
        } else {
            let h = self.history(None)?;
            ensure!(h.required(doc, &event)? == basis, "证据已改变");
            let mut proof = proofs.iter();
            for b in &basis {
                for (_, r) in h.evidence.active(b.document, b.task) {
                    ensure!(
                        r.anchor().revision.get() == b.revision
                            && proof
                                .next()
                                .is_some_and(|p| p.matches(r, self.identity.generation)),
                        "来源未经核验"
                    );
                }
            }
            ensure!(proof.next().is_none(), "观测不匹配");
            let permit = deadline.context("核验期限缺失")?;
            Some(Permit {
                deadline: permit.deadline,
                connected: Box::new(move || permit.valid() && proofs.iter().all(|p| p.live())),
            })
        };

        let (reply, rx) = mpsc::channel();
        self.sender
            .as_ref()
            .context("已关闭")?
            .try_send(Work::Action {
                identity: self.identity,
                doc,
                event: Box::new(event),
                basis,
                expected,
                deadline,
                reply,
            })
            .map_err(|_| anyhow::anyhow!("写入不可用"))?;
        rx.recv()?
    }
    pub fn submit(&self, q: Request) -> Result<Ticket> {
        ensure!(
            !self.stopped.load(Ordering::Acquire),
            "写入故障，停止接单，请重开确认"
        );
        let request = Arc::new(q);
        let started = Arc::new(OnceLock::new());
        let (reply, rx) = async_channel::bounded(1);
        match self
            .sender
            .as_ref()
            .context("已关闭")?
            .try_send(Work::Body(Job {
                enqueued: Instant::now(),
                request: request.clone(),
                started: started.clone(),
                reply,
            })) {
            Ok(()) => Ok(Ticket {
                request,
                started,
                rx,
            }),
            Err(mpsc::TrySendError::Full(_)) => bail!("队列忙"),
            Err(_) => bail!("写入已停止"),
        }
    }
}

#[cfg(test)]
mod tests;

/// Staged conversion for the v0 test layout (v1 rows, no generation).
/// Neither a partially converted directory nor its new generation is activated.
pub fn migrate_v0(source: &Path, new_dir: &Path) -> Result<()> {
    migrate(source, new_dir, || Ok(()))
}
fn migrate(source: &Path, new_dir: &Path, checkpoint: impl FnOnce() -> Result<()>) -> Result<()> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Legacy {
        schema: u32,
        rich: u32,
        workspace: Id,
    }
    let _guard = exclusive(source)?;
    ensure!(!new_dir.try_exists()?, "目标已存在");
    let stage = tempfile::tempdir_in(new_dir.parent().context("缺少目标父目录")?)?;
    let path = stage.path().join(FILE);
    fs::copy(source.join(FILE), &path)?;
    let db = Database::builder()
        .set_check_integrity_on_open(true)
        .open(&path)?;
    let tx = db.begin_write()?;
    let legacy = get::<Legacy>(&tx, META, "workspace")?.context("缺少旧版本")?;
    ensure!(legacy.schema == 0 && legacy.rich == 1, "旧版格式不匹配");
    ensure!(
        tx.open_table(RECEIPTS)?.iter()?.next().is_none(),
        "无法迁移旧回执"
    );
    put(
        &tx,
        META,
        "workspace",
        &Meta {
            schema: 1,
            rich: 1,
            identity: Identity {
                workspace: legacy.workspace,
                generation: fresh()?,
            },
        },
    )?;
    tx.commit()?;
    let content = read(&db)?;
    drop(db);
    checkpoint()?;
    ensure!(read(&Database::open(path)?)? == content, "重开核对失败");
    ensure!(!new_dir.try_exists()?, "目标已存在");
    fs::rename(stage.path(), new_dir)?;
    Ok(())
}

#[cfg(feature = "test-support")]
impl Store {
    /// Test-only barrier. The transaction is never exposed and aborts on drop.
    pub fn pause(&self) -> impl Drop + use<> {
        self.database().unwrap().begin_write().unwrap()
    }
}

impl Store {
    /// Live committed IDs only. Do not infer visibility from the issued-ID table.
    pub fn targets(&self) -> Result<Set<libraline_core::graph::Target>> {
        use libraline_core::graph::Target;
        let tx = self.database()?.begin_read()?;
        let mut targets = Set::new();
        for item in tx.open_table(CHILDREN)?.iter()? {
            let (k, v) = item?;
            let doc = k.value().parse()?;
            targets.insert(Target::page(doc));
            for (_, b) in decode::<Vec<(Option<Id>, Id)>>(v.value())? {
                targets.insert(Target::row(doc, b));
            }
        }
        Ok(targets)
    }
}
mod exchange;

#[cfg(all(unix, any(test, feature = "test-support")))]
#[derive(Debug)]
struct Fault(File, Arc<std::sync::atomic::AtomicI32>);
#[cfg(all(unix, any(test, feature = "test-support")))]
impl redb::StorageBackend for Fault {
    fn len(&self) -> Result<u64, redb::BackendError> {
        Ok(self.0.metadata()?.len())
    }
    fn set_len(&self, n: u64) -> Result<(), redb::BackendError> {
        Ok(self.0.set_len(n)?)
    }
    fn sync_data(&self) -> Result<(), redb::BackendError> {
        Ok(self.0.sync_data()?)
    }
    fn read(&self, offset: u64, out: &mut [u8]) -> Result<(), redb::BackendError> {
        use std::os::unix::fs::FileExt;
        Ok(self.0.read_exact_at(out, offset)?)
    }
    fn write(&self, offset: u64, data: &[u8]) -> Result<(), redb::BackendError> {
        use std::os::unix::fs::FileExt;
        let code = self.1.load(std::sync::atomic::Ordering::SeqCst);
        if code != 0 {
            return Err(redb::BackendError::Io(std::io::Error::from_raw_os_error(
                code,
            )));
        }
        Ok(self.0.write_all_at(data, offset)?)
    }
}

#[cfg(all(unix, feature = "test-support"))]
impl Store {
    pub fn open_with_fault(dir: &Path, fault: Arc<std::sync::atomic::AtomicI32>) -> Result<Self> {
        let lock = exclusive(dir)?;
        let file = File::options()
            .read(true)
            .write(true)
            .open(dir.join(FILE))?;
        Self::start(
            Database::builder().create_with_backend(Fault(file, fault))?,
            lock,
        )
    }
}
