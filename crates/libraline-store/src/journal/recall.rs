//! Disposable cache. Never a source of authorization or replay input.
use super::*;
use libraline_core::access::Clip;
const INDEX: Table = TableDefinition::new("ll_recall");
#[derive(Default, PartialEq, Serialize, Deserialize)]
struct Index {
    seq: u64,
    rows: Map<Id, Clip>,
}
impl History {
    fn expected(&self) -> Index {
        let rows = self
            .access
            .shares
            .values()
            .filter(|s| {
                self.access
                    .active_share(s.id, &self.versions[&s.document])
                    .is_some()
            })
            .map(|s| (s.id, s.clip()))
            .collect();
        Index {
            seq: self.seq,
            rows,
        }
    }
    pub(super) fn project(&self, tx: &redb::WriteTransaction) -> Result<()> {
        let m = get::<Meta>(tx, META, "workspace")?.context("缺少工作区")?;
        if m.schema == 3 {
            write_owner(tx, &cache(self, m.identity.generation)?)?;
        }
        put(tx, INDEX, "index", &self.expected())
    }
    pub(super) fn load_projection(&mut self, tx: &ReadTransaction) {
        let read = || -> Result<Index> {
            decode(
                tx.open_table(INDEX)?
                    .get("index")?
                    .context("索引未建立")?
                    .value(),
            )
        };
        if let Ok(index) = read()
            && index == self.expected()
        {
            self.recall = Some(index.rows)
        }
    }
}
pub(super) fn advance(tx: &redb::WriteTransaction, seq: u64, v: &Versions) -> Result<()> {
    pending(tx, seq)?;
    let Ok(previous) = get::<Index>(tx, INDEX, "index") else {
        // A damaged disposable cache must not abort an otherwise valid edit.
        return Ok(());
    };
    if let Some(mut index) = previous
        && index.seq.checked_add(1) == Some(seq)
    {
        index
            .rows
            .retain(|id, _| v.block(*id).is_none_or(|version| version == 1));
        index.seq = seq;
        put(tx, INDEX, "index", &index)?;
    }
    Ok(())
}
impl Store {
    pub fn rebuild_recall(&self) -> Result<()> {
        self.rebuild_checked(|| Ok(()))
    }
    pub(super) fn rebuild_checked(&self, before_commit: impl FnOnce() -> Result<()>) -> Result<()> {
        let _exclusive = self
            .delivery
            .lock()
            .map_err(|_| anyhow::anyhow!("交付中断"))?;
        let db = self.database()?;
        let h = History::replay(&db.begin_read()?, None)?;
        let tx = db.begin_write()?;
        tx.delete_table(INDEX)?;
        tx.delete_table(OWNER)?;
        h.project(&tx)?;
        before_commit()?;
        tx.commit()?;
        Ok(())
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn remove_projection_row(&self) -> Result<()> {
        let _exclusive = self.delivery.lock().unwrap();
        let tx = self.database()?.begin_write()?;
        tx.open_table(INDEX)?.remove("index")?;
        tx.commit()?;
        Ok(())
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn clear_recall(&self) -> Result<()> {
        let _exclusive = self.delivery.lock().unwrap();
        let tx = self.database()?.begin_write()?;
        tx.delete_table(INDEX)?;
        tx.delete_table(OWNER)?;
        tx.commit()?;
        Ok(())
    }
}

use libraline_core::memory::{MemoryKind, MemoryRow};
const OWNER: Table = TableDefinition::new("ll_owner_memory");
const RULE: u16 = 1;

#[derive(PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MemoryBuilder {
    generation: Id,
    seq: u64,
    rule: u16,
    rows: Vec<MemoryRow>,
    reverse: Map<Id, Set<Id>>,
    approved: Map<Id, Clip>,
}
impl MemoryBuilder {
    fn build(h: &History, generation: Id) -> Self {
        let mut rows = Vec::new();
        let mut reverse = Map::<Id, Set<Id>>::new();
        for (&doc, d) in &h.snapshot.docs {
            let v = &h.versions[&doc];
            for b in &d.blocks {
                if matches!(
                    b.content.kind,
                    libraline_core::Kind::Task { .. } | libraline_core::Kind::Decision
                ) && let (Some(text), Some(revision)) =
                    (libraline_core::access::excerpt(b), v.block(b.id))
                {
                    rows.push(MemoryRow {
                        kind: MemoryKind::Original,
                        document: doc,
                        source: b.id,
                        revision,
                        decision: None,
                        version: revision,
                        candidate: None,
                        text,
                        scope: String::new(),
                    });
                }
            }
            for c in h.access.candidate_sources(doc, v) {
                if h.access.candidates.frozen.contains(&c.identity.source) {
                    continue;
                }
                rows.push(MemoryRow {
                    kind: MemoryKind::Candidate,
                    document: doc,
                    source: c.identity.source,
                    revision: c.identity.revision,
                    decision: None,
                    version: c.identity.revision,
                    candidate: Some(c.identity),
                    text: c.text.clone(),
                    scope: String::new(),
                });
            }
        }
        for (&id, chain) in &h.access.decisions {
            for d in chain {
                let current = h
                    .access
                    .current_decision(id, generation, &h.versions[&d.document])
                    == Some(d);
                if current {
                    for dep in d.dependencies.keys().chain([&d.source]) {
                        reverse.entry(*dep).or_default().insert(id);
                    }
                }
                rows.push(MemoryRow {
                    kind: if current {
                        MemoryKind::Current
                    } else {
                        MemoryKind::History
                    },
                    document: d.document,
                    source: d.source,
                    revision: d.revision,
                    decision: Some(id),
                    version: d.version,
                    candidate: None,
                    text: d.summary.clone(),
                    scope: d.scope.clone(),
                });
            }
        }
        let mut approved = Map::new();
        for &id in h.access.cross.keys() {
            if let Some(x) = h.cross_current(id, generation) {
                approved.insert(id, x.clip());
                for &key in x.dependencies.keys().chain([&x.task, &x.decision]) {
                    reverse.entry(key).or_default().insert(id);
                }
            }
        }
        rows.sort_by_key(MemoryRow::order);
        Self {
            generation,
            seq: h.seq,
            rule: RULE,
            rows,
            reverse,
            approved,
        }
    }
}

// Body edits only mark the committed sequence. Materialize the complete
// projection on first owner lookup, outside the per-keystroke write path.
#[derive(PartialEq, Serialize, Deserialize)]
enum Cache {
    Pending(Id, u64),
    Ready(MemoryBuilder, String),
}
fn cache(h: &History, generation: Id) -> Result<Cache> {
    let data = MemoryBuilder::build(h, generation);
    let hash = digest(&encode(&data)?);
    Ok(Cache::Ready(data, hash))
}
// A separate stamp stops an ordinary save from disguising a missing,
// truncated or replaced owner table as a valid pending projection.
const STAMP: &str = "owner_stamp";
fn write_owner(tx: &redb::WriteTransaction, value: &Cache) -> Result<()> {
    let (generation, seq) = match value {
        Cache::Pending(g, s) => (*g, *s),
        Cache::Ready(m, _) => (m.generation, m.seq),
    };
    let bytes = encode(value)?;
    tx.open_table(OWNER)?.insert("index", bytes.as_slice())?;
    put(tx, INDEX, STAMP, &(generation, seq, RULE, digest(&bytes)))
}
fn intact(tx: &redb::WriteTransaction, generation: Id, seq: u64) -> Result<bool> {
    let table = tx.open_table(OWNER)?;
    if redb::ReadableTableMetadata::len(&table)? != 1 {
        return Ok(false);
    }
    let Some(row) = table.get("index")? else {
        return Ok(false);
    };
    Ok(get::<(Id, u64, u16, String)>(tx, INDEX, STAMP)?
        == Some((generation, seq, RULE, digest(row.value()))))
}
pub(super) fn pending(tx: &redb::WriteTransaction, seq: u64) -> Result<()> {
    let m = get::<Meta>(tx, META, "workspace")?.context("缺少工作区")?;
    if m.schema == 3 && intact(tx, m.identity.generation, seq - 1).unwrap_or(false) {
        write_owner(tx, &Cache::Pending(m.identity.generation, seq))?;
    }
    Ok(())
}
impl History {
    pub(super) fn check_index(&mut self, tx: &ReadTransaction, generation: Id) -> Result<bool> {
        self.load_projection(tx);
        ensure!(self.recall.is_some(), "INDEX_STALE");
        let expected = cache(self, generation)?;
        let table = tx.open_table(OWNER).context("INDEX_STALE")?;
        let stored = table.get("index")?.context("INDEX_STALE")?;
        ensure!(
            redb::ReadableTableMetadata::len(&table)? == 1,
            "INDEX_STALE"
        );
        let index = tx.open_table(INDEX)?;
        let stamp = index.get(STAMP)?.context("INDEX_STALE")?;
        ensure!(
            stamp.value() == encode(&(generation, self.seq, RULE, digest(stored.value())))?,
            "INDEX_STALE"
        );
        if stored.value() == encode(&Cache::Pending(generation, self.seq))? {
            return Ok(true);
        }
        ensure!(stored.value() == encode(&expected)?, "INDEX_STALE");
        Ok(false)
    }
}

impl Store {
    /// The callback only overlays process-local restrictions, never persisted.
    pub fn owner_memory(
        &self,
        freeze: impl FnOnce(&mut History),
        query: &str,
    ) -> Result<Vec<MemoryRow>> {
        self.guarded_memory(|| (), |_, h| freeze(h), query)
    }
    pub fn guarded_memory<G>(
        &self,
        acquire: impl Fn() -> G,
        freeze: impl FnOnce(&G, &mut History),
        query: &str,
    ) -> Result<Vec<MemoryRow>> {
        ensure!(self.schema() == 3 && query.len() <= 8192, "检索条件无效");
        let (outer, _guard) = self.lock_delivery_with(acquire)?;
        let db = self.database()?;
        let tx = db.begin_read()?;
        let mut h = History::replay(&tx, None)?;
        let generation = self.identity().generation;
        if h.check_index(&tx, generation)? {
            let expected = cache(&h, generation)?;
            let w = db.begin_write()?;
            write_owner(&w, &expected)?;
            w.commit()?;
        }
        h.cross_ready = true;
        freeze(&outer, &mut h);
        let mut ranked = MemoryBuilder::build(&h, generation)
            .rows
            .into_iter()
            .filter_map(|row| {
                let (partial, _) =
                    row.match_reason(&h.snapshot.docs[&row.document].title, query)?;
                Some(((row.kind, partial, row.order()), row))
            })
            .collect::<Vec<_>>();
        ranked.sort_by_key(|item| item.0);
        Ok(ranked.into_iter().map(|(_, row)| row).collect())
    }
}

#[test]
fn owner_projection_rebuild_checks_complete_rows_and_sequence() -> Result<()> {
    use libraline_core::{
        Content, Edit, Kind, Workspace,
        memory::{DecisionChange, OwnerDecision},
    };
    let dir = tempfile::tempdir()?;
    let s = Store::create_v3(dir.path())?;
    let mut w = Workspace::default();
    let doc = w.create("一")?;
    let view = w.open(doc)?;
    let decision = || Content {
        kind: Kind::Decision,
        ..Content::from("同名选择")
    };
    w.edit(
        view,
        0,
        vec![
            Edit::Insert(Default::default(), decision()),
            Edit::Insert(Default::default(), decision()),
        ],
    )?;
    let source = w.session(view)?.doc().blocks[0].id;
    s.submit(Request::from_session(s.identity(), w.session(view)?)?)?
        .recv_blocking()??;
    w.acknowledge(doc, None, 1)?;
    let search = || s.owner_memory(|_| {}, "同名");
    let initial = search()?;
    assert_eq!(
        initial
            .iter()
            .filter(|r| r.kind == MemoryKind::Candidate)
            .count(),
        2
    );
    s.rebuild_recall()?;
    assert_eq!(initial, search()?);
    let h = s.history(None)?;
    let old = h.access.candidates.legacy_key(source).unwrap();
    s.record(doc, Event::Suppress(old))?;
    let id = fresh()?;
    s.record(
        doc,
        Event::Decide(Box::new(OwnerDecision {
            id,
            generation: s.identity().generation,
            previous: None,
            change: DecisionChange::Confirm {
                source,
                revision: 1,
                dependencies: Map::new(),
                summary: "同名选择".into(),
                scope: "全部".into(),
            },
        })),
    )?;
    let expected = search()?;
    assert_eq!(expected[0].kind, MemoryKind::Current);
    assert_eq!(expected.len(), 3);
    let before = s.history(None)?;
    let db = s.database()?;
    for fault in 0..6 {
        let mut data = MemoryBuilder::build(&before, s.identity().generation);
        assert!(data.reverse[&source].contains(&id));
        match fault {
            0 => data.seq -= 1,
            1 => data.rows[0].text = "错误指导".into(),
            2 => data.rule += 1,
            3 => data.generation = fresh()?,
            4 => data.reverse.clear(),
            _ => {}
        }
        let tx = db.begin_write()?;
        if fault == 5 {
            tx.delete_table(OWNER)?;
        } else {
            let hash = digest(&encode(&data)?);
            put(&tx, OWNER, "index", &Cache::Ready(data, hash))?;
        }
        tx.commit()?;
        assert!(search().is_err());
        let tx = db.begin_write()?;
        before.project(&tx)?;
        tx.abort()?;
        assert!(search().is_err());
        s.rebuild_recall()?;
        assert_eq!(search()?, expected);
        let after = s.history(None)?;
        assert_eq!(after.seq, before.seq);
        assert_eq!(after.snapshot, before.snapshot);
    }
    s.clear_recall()?;
    w.edit(view, 1, vec![Edit::Replace(source, 0..0, "新版".into())])?;
    s.submit(Request::from_session(s.identity(), w.session(view)?)?)?
        .recv_blocking()??;
    assert!(search().is_err());
    s.rebuild_recall()?;
    let updated = search()?;
    assert!(
        !updated
            .iter()
            .any(|row| matches!(row.kind, MemoryKind::Candidate | MemoryKind::Current))
    );
    assert!(updated.iter().any(|r| r.kind == MemoryKind::History));
    Ok(())
}

#[test]
fn owner_order_uses_match_then_approval_before_source_id() -> Result<()> {
    use libraline_core::{
        Content, Edit, Kind, Workspace,
        memory::{DecisionChange, OwnerDecision},
    };
    let dir = tempfile::tempdir()?;
    let s = Store::create_v3(dir.path())?;
    let mut w = Workspace::default();
    let doc = w.create("界面")?;
    let view = w.open(doc)?;
    w.edit(
        view,
        0,
        (0..3)
            .map(|_| {
                Edit::Insert(
                    Default::default(),
                    Content {
                        kind: Kind::Decision,
                        ..Content::from("规则")
                    },
                )
            })
            .collect(),
    )?;
    let mut sources = w
        .session(view)?
        .doc()
        .blocks
        .iter()
        .map(|b| b.id)
        .collect::<Vec<_>>();
    sources.sort();
    s.submit(Request::from_session(s.identity(), w.session(view)?)?)?
        .recv_blocking()??;
    for (&source, text) in sources.iter().zip(["计数", "计数", "仅显示计数"]) {
        s.record(
            doc,
            Event::Decide(Box::new(OwnerDecision {
                id: fresh()?,
                generation: s.identity().generation,
                previous: None,
                change: DecisionChange::Confirm {
                    source,
                    revision: 1,
                    dependencies: Map::new(),
                    summary: text.into(),
                    scope: "桌面".into(),
                },
            })),
        )?;
    }
    for _ in 0..2 {
        let hits = s.owner_memory(|_| {}, "计数")?;
        assert_eq!(
            hits.iter().map(|h| h.source).collect::<Vec<_>>(),
            [sources[1], sources[0], sources[2]]
        );
        assert_eq!(
            hits[2].match_reason("界面", "计数"),
            Some((true, "内容包含"))
        );
        s.rebuild_recall()?;
    }
    Ok(())
}

#[test]
fn owner_damage_survives_ordinary_saves_until_rebuild() -> Result<()> {
    use libraline_core::{Content, Edit, Kind, Workspace};
    let dir = tempfile::tempdir()?;
    let s = Store::create_v3(dir.path())?;
    let mut w = Workspace::default();
    let doc = w.create("记录")?;
    let view = w.open(doc)?;
    w.edit(
        view,
        0,
        vec![Edit::Insert(
            Default::default(),
            Content {
                kind: Kind::Decision,
                ..Content::from("规则")
            },
        )],
    )?;
    s.submit(Request::from_session(s.identity(), w.session(view)?)?)?
        .recv_blocking()??;
    w.acknowledge(doc, None, 1)?;
    for rev in 1..=3 {
        let expected = s.owner_memory(|_| {}, "")?;
        let tx = s.database()?.begin_write()?;
        match rev {
            1 => {
                tx.delete_table(OWNER)?;
            }
            2 => put(
                &tx,
                OWNER,
                "index",
                &Cache::Pending(s.identity().generation, rev + 1),
            )?,
            _ => put(&tx, OWNER, "index", &"broken")?,
        }
        tx.commit()?;
        w.edit(view, rev, vec![Edit::Rename(format!("新版{rev}"))])?;
        s.submit(Request::from_session(s.identity(), w.session(view)?)?)?
            .recv_blocking()??;
        w.acknowledge(doc, Some(rev), rev + 1)?;
        assert!(s.history(None)?.recall.is_some());
        assert!(s.owner_memory(|_| {}, "").is_err());
        s.rebuild_recall()?;
        assert_eq!(expected, s.owner_memory(|_| {}, "")?);
    }
    Ok(())
}
