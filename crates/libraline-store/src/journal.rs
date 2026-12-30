//! Schema 2. Immutable body transactions are authoritative; document,
//! version, order, reference, ownership and receipt tables are caches.
use super::*;
use libraline_core::access::{Access, Event};
use libraline_core::collaboration::{Child, Submission};
use libraline_core::revision::Versions;
use redb::ReadTransaction;

pub(crate) mod archive;
const LOG: Table = TableDefinition::new("ll_journal");
const HEADS: Table = TableDefinition::new("ll_heads");
const TAIL: &str = "journal_tail";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
struct Tail {
    seq: u64,
    hash: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Head {
    doc: Document,
    versions: Versions,
    seq: u64,
}

#[derive(Clone, Serialize, Deserialize)]
struct BodySave {
    receipt: Receipt,
    doc: Document,
    issued: Set<Id>,
    images: Set<String>,
    prefix: Prefix,
}

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    schema: u32,
    seq: u64,
    previous: String,
    millis: u64,
    actor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    save: Option<BodySave>,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<(Identity, Id, Event)>,
}

#[derive(Default)]
pub struct History {
    pub access: Access,
    pub seq: u64,
    pub snapshot: Snapshot,
    pub versions: Map<Id, Versions>,
    pub note_revisions: Map<Id, u64>,
    receipts: Map<Id, Receipt>,
}

pub(super) fn metadata(db: &Database) -> Result<Meta> {
    let tx = db.begin_read()?;
    let m: Meta = decode(
        tx.open_table(META)?
            .get("workspace")?
            .context("元信息缺失")?
            .value(),
    )?;
    m.clone().check()?;
    Ok(m)
}

pub(super) fn init(tx: &redb::WriteTransaction, snap: &Snapshot) -> Result<()> {
    let origin = archive::Origin::new(snap);
    put(tx, META, "origin", &origin)?;
    put(tx, META, "inherited", &Vec::<(u64, Id)>::new())?;
    for doc in snap.docs.values() {
        put(
            tx,
            HEADS,
            doc.id.as_str(),
            &Head {
                doc: doc.clone(),
                versions: Versions::baseline(doc)?,
                seq: 0,
            },
        )?;
    }
    tx.open_table(LOG)?;
    tx.open_table(HEADS)?;
    put(
        tx,
        META,
        TAIL,
        &Tail {
            seq: 0,
            hash: digest(&encode(&origin)?),
        },
    )
}

pub(super) fn append(tx: &redb::WriteTransaction, q: &Request, r: &mut Receipt) -> Result<()> {
    let id = q.doc.id;
    let prefix = q.prefix.as_ref().context("缺少结构前缀")?;
    let old = get::<Head>(tx, HEADS, id.as_str())?;
    ensure!(
        old.as_ref().map(|v| v.doc.revision) == q.base,
        "版本头不一致"
    );
    let current = old
        .as_ref()
        .map(|v| v.versions.clone())
        .unwrap_or_else(|| Versions::empty(id));
    let versions = current.next(old.as_ref().map(|h| &h.doc), &q.doc, prefix)?;
    let prior = get::<Tail>(tx, META, TAIL)?.context("缺少日志尾")?;
    let seq = prior.seq.checked_add(1).context("事务序号溢出")?;
    r.tx_seq = Some(seq);
    let entry = Entry {
        schema: 2,
        seq,
        previous: prior.hash,
        millis: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis()
            .try_into()?,
        actor: "local-owner".into(),
        action: None,
        save: Some(BodySave {
            receipt: r.clone(),
            doc: q.doc.clone(),
            issued: q.issued.clone(),
            images: q.images.keys().cloned().collect(),
            prefix: prefix.clone(),
        }),
    };
    write_entry(tx, &entry)?;
    put(
        tx,
        HEADS,
        id.as_str(),
        &Head {
            doc: q.doc.clone(),
            versions,
            seq,
        },
    )
}

fn write_entry(tx: &redb::WriteTransaction, entry: &Entry) -> Result<()> {
    let seq = entry.seq;
    let key = format!("{seq:020}");
    let data = encode(entry)?;
    ensure!(
        tx.open_table(LOG)?
            .insert(key.as_str(), data.as_slice())?
            .is_none(),
        "事务已存在"
    );
    put(
        tx,
        META,
        TAIL,
        &Tail {
            seq,
            hash: digest(&data),
        },
    )
}

fn fingerprint(identity: Identity, c: &Child) -> Result<String> {
    Ok(digest(&encode(&(
        identity,
        c.actor,
        c.grant,
        c.task,
        &c.submission,
    ))?))
}
fn author(event: &Event) -> String {
    if let Event::Submit(c) = event {
        c.actor.to_string()
    } else {
        "local-owner".into()
    }
}
pub(super) fn record(
    db: &Database,
    identity: Identity,
    doc: Id,
    mut event: Event,
    deadline: Option<Permit>,
) -> Result<u64> {
    let tx = db.begin_write()?;
    let m = get::<Meta>(&tx, META, "workspace")?.context("缺少工作区")?;
    ensure!(m.schema == 2 && m.identity == identity, "世代错误");
    let prior = get::<Tail>(&tx, META, TAIL)?.context("日志缺失")?;
    let mut h = History::replay(&db.begin_read()?, None)?;
    if let Event::Submit(c) = &mut event {
        let g = h
            .access
            .grants
            .get(&c.grant)
            .context("NOT_FOUND_OR_FORBIDDEN")?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        ensure!(
            deadline.as_ref().is_some_and(Permit::valid)
                && now >= c.at
                && now >= g.issued
                && now < g.expires
                && g.write
                && !h.access.ended.contains(&g.id)
                && g.document == doc
                && g.actor == c.actor
                && g.generation == identity.generation
                && c.submission.valid_namespace(g.id),
            "NOT_FOUND_OR_FORBIDDEN"
        );
        c.at = now;
        c.hash = fingerprint(identity, c)?;
        if let Some(id) =
            h.access
                .operations
                .get(&(identity.generation, c.actor, c.submission.op().to_owned()))
        {
            ensure!(h.access.children[id].hash == c.hash, "OP_ID_CONFLICT");
            return Ok(h.seq);
        }
        c.submission.validate(g).map_err(anyhow::Error::msg)?;
        c.stale_at_commit = g.stale(&h.versions[&doc]);
        ensure!(
            !c.stale_at_commit || matches!(c.submission, Submission::Propose(_)),
            "STALE_DEPENDENCY"
        );
        put(&tx, IDS, c.id.as_str(), &doc)?;
    }
    if let Event::Review(r) = &event
        && r.action == libraline_core::review::Action::Accept
    {
        put(&tx, IDS, r.decision.context("缺少决定身份")?.as_str(), &doc)?;
    }
    h.action(identity, doc, event.clone())?;
    let entry = Entry {
        schema: 2,
        seq: h.seq,
        previous: prior.hash,
        millis: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis()
            .try_into()?,
        actor: author(&event),
        save: None,
        action: Some((identity, doc, event)),
    };
    write_entry(&tx, &entry)?;
    if let Some((_, _, Event::Submit(c))) = &entry.action {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        ensure!(
            deadline.as_ref().is_some_and(Permit::valid)
                && now >= c.at
                && now < h.access.grants[&c.grant].expires,
            "NOT_FOUND_OR_FORBIDDEN"
        );
    }
    tx.commit()?;
    Ok(h.seq)
}

impl History {
    fn action(&mut self, identity: Identity, doc: Id, event: Event) -> Result<()> {
        let d = self.snapshot.docs.get(&doc).context("文档不存在")?;
        if let Event::Review(r) = &event
            && r.action == libraline_core::review::Action::Accept
        {
            ensure!(
                self.snapshot
                    .owners
                    .insert(r.decision.context("缺少决定身份")?, doc)
                    .is_none(),
                "决定身份冲突"
            );
        }
        if let Event::Submit(c) = &event {
            ensure!(
                fingerprint(identity, c)? == c.hash
                    && self.snapshot.owners.insert(c.id, doc).is_none(),
                "协作身份或摘要冲突"
            );
        }
        ensure!(
            self.access
                .apply(event, d, &self.versions[&doc], identity.generation),
            "权限事件与当前版本冲突"
        );
        self.seq = self.seq.checked_add(1).context("事务溢出")?;
        self.note_revisions.insert(doc, self.seq);
        Ok(())
    }

    fn apply(&mut self, info: BodySave, identity: Identity, tx: &ReadTransaction) -> Result<()> {
        let BodySave {
            receipt,
            doc,
            issued,
            images,
            prefix,
        } = info;
        let id = doc.id;
        let seq = self.seq.checked_add(1).context("序号溢出")?;
        ensure!(
            receipt.identity == identity
                && receipt.tx_seq == Some(seq)
                && receipt.doc == id
                && receipt.revision == doc.revision,
            "回执与日志不一致"
        );
        let old = self.snapshot.docs.get(&id);
        let versions = self
            .versions
            .entry(id)
            .or_insert_with(|| Versions::empty(id));
        *versions = versions.next(old, &doc, &prefix)?;
        validate_body(&doc)?;
        ensure!(
            issued
                .iter()
                .all(|id| !self.access.children.contains_key(id)
                    && !self
                        .access
                        .reviews
                        .values()
                        .any(|items| items.first().is_some_and(|r| r.decision == Some(*id)))),
            "协作身份冲突"
        );
        ensure!(
            !doc.title.trim().is_empty()
                && self
                    .snapshot
                    .docs
                    .values()
                    .all(|v| v.id == id || v.title.trim() != doc.title.trim()),
            "标题冲突"
        );
        ensure!(
            !issued.contains(&id) && doc.blocks.iter().all(|b| issued.contains(&b.id)),
            "块归属无效"
        );
        for key in issued.iter().copied().chain([id]) {
            if let Some(owner) = self.snapshot.owners.insert(key, id) {
                ensure!(owner == id, "ID 归属冲突");
            }
        }
        for (_, target, block) in edges(&doc) {
            ensure!(
                (target == id || self.snapshot.docs.contains_key(&target))
                    && block.is_none_or(
                        |b| b != target && self.snapshot.owners.get(&b) == Some(&target)
                    ),
                "历史引用缺少目标或墓碑"
            );
        }
        let mut q = Request {
            identity,
            base: old.map(|v| v.revision),
            doc: doc.clone(),
            id: receipt.id,
            issued,
            prefix: Some(prefix),
            lineage: None,
            images: Map::new(),
        };
        for key in images {
            let bytes = tx
                .open_table(IMAGES)?
                .get(key.as_str())?
                .context("历史图片缺失")?
                .value()
                .to_vec();
            ensure!(
                digest(&bytes) == key && assets(&doc).any(|a| a == &key),
                "历史图片摘要错误"
            );
            self.snapshot
                .images
                .entry(key.clone())
                .or_insert_with(|| bytes.clone());
            q.images.insert(key, bytes);
        }
        ensure!(
            assets(&doc).all(|key| self.snapshot.images.contains_key(key)),
            "图片晚于正文"
        );
        ensure!(digest(&encode(&q)?) == receipt.hash, "保存内容与回执不一致");
        ensure!(
            self.receipts.insert(receipt.id, receipt).is_none(),
            "重复保存回执"
        );
        self.access.observe(&doc, versions);
        self.snapshot.docs.insert(id, doc);
        self.note_revisions.insert(id, seq);
        self.seq = seq;
        Ok(())
    }

    fn replay(tx: &ReadTransaction, at: Option<u64>) -> Result<Self> {
        let meta = tx.open_table(META)?;
        let m: Meta = decode(meta.get("workspace")?.context("缺元信息")?.value())?;
        ensure!(m.schema == 2, "需要 v2");
        let tail: Tail = decode(meta.get(TAIL)?.context("缺日志尾")?.value())?;
        let limit = at.unwrap_or(tail.seq);
        ensure!(limit <= tail.seq, "尚无此事务");
        let origin = meta.get("origin")?.context("缺基线")?;
        let mut hash = digest(origin.value());
        let mut state = decode::<archive::Origin>(origin.value())?.load(tx)?;
        for d in state.snapshot.docs.values() {
            state.access.observe(d, &state.versions[&d.id]);
        }
        let inherited: Vec<(u64, Id)> = decode(meta.get("inherited")?.context("缺世代")?.value())?;
        let mut seen = Set::from([m.identity.generation]);
        let mut end = 0;
        for &(last, generation) in &inherited {
            ensure!(
                last > end && last <= tail.seq && seen.insert(generation),
                "世代顺序错误"
            );
            end = last;
        }
        let mut ranges = inherited.into_iter().peekable();
        let log = tx.open_table(LOG)?;
        ensure!(
            redb::ReadableTableMetadata::len(&log)? == tail.seq,
            "日志长度不符"
        );
        for seq in 1..=limit {
            let bytes = log
                .get(format!("{seq:020}").as_str())?
                .context("日志中断")?;
            let entry: Entry = decode(bytes.value())?;
            ensure!(
                entry.schema == 2
                    && entry.seq == seq
                    && entry.previous == hash
                    && entry.actor
                        == entry
                            .action
                            .as_ref()
                            .map(|(_, _, event)| author(event))
                            .unwrap_or_else(|| "local-owner".into()),
                "日志顺序不符"
            );
            hash = digest(bytes.value());
            let mut identity = m.identity;
            if let Some(&(_, generation)) = ranges.peek() {
                identity.generation = generation;
            }
            match (entry.save, entry.action) {
                (Some(save), None) => state.apply(save, identity, tx)?,
                (None, Some((binding, doc, event))) if binding == identity => {
                    state.action(identity, doc, event)?
                }
                _ => bail!("事务类型或世代无效"),
            }
            if ranges.next_if(|(last, _)| *last == seq).is_some() {
                state.receipts.clear();
            }
        }
        if limit == tail.seq {
            ensure!(hash == tail.hash, "日志尾不符");
            ensure!(
                redb::ReadableTableMetadata::len(&tx.open_table(IMAGES)?)?
                    == state.snapshot.images.len() as u64,
                "历史资源集合不一致"
            );
        }
        state.snapshot.hydrate()?;
        Ok(state)
    }
}

pub(super) fn rebuild(db: &Database) -> Result<()> {
    let state = History::replay(&db.begin_read()?, None)?;
    let mut tx = db.begin_write()?;
    tx.set_durability(Durability::Immediate)?;
    for table in [DOCS, BLOCKS, CHILDREN, EDGES, IDS, HEADS, RECEIPTS] {
        tx.delete_table(table)?;
        tx.open_table(table)?;
    }
    for (id, owner) in &state.snapshot.owners {
        put(&tx, IDS, id.as_str(), owner)?;
    }
    for (id, doc) in state.snapshot.docs {
        write_doc(&tx, &doc)?;
        put(
            &tx,
            HEADS,
            id.as_str(),
            &Head {
                doc,
                versions: state.versions[&id].clone(),
                seq: state.note_revisions[&id],
            },
        )?;
    }
    for (id, r) in state.receipts {
        put(&tx, RECEIPTS, id.as_str(), &r)?;
    }
    tx.commit()?;
    Ok(())
}

impl Store {
    /// Owner-only. A single redb read transaction pins history and blobs.
    pub fn history(&self, seq: Option<u64>) -> Result<History> {
        History::replay(&self.database()?.begin_read()?, seq)
    }
}

#[cfg(test)]
mod tests;
