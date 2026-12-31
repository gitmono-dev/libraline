//! A baseline is an observation, not a fabricated edit. The generation
//! boundaries preserve the original identities covered by request hashes.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Origin {
    documents: Vec<Document>,
    issued: Vec<(Id, Id)>,
    images: Vec<String>,
}

impl Origin {
    pub(super) fn new(s: &Snapshot) -> Self {
        Self {
            documents: s.docs.values().cloned().collect(),
            issued: s.owners.iter().map(|(a, b)| (*a, *b)).collect(),
            images: s.images.keys().cloned().collect(),
        }
    }
    pub(super) fn load(self, tx: &ReadTransaction) -> Result<History> {
        let mut h = History::default();
        for doc in self.documents {
            validate_schema(&doc, 1)?;
            h.versions.insert(doc.id, Versions::baseline(&doc)?);
            h.note_revisions.insert(doc.id, 0);
            ensure!(h.snapshot.docs.insert(doc.id, doc).is_none(), "重复文档");
        }
        for (id, owner) in self.issued {
            ensure!(h.snapshot.owners.insert(id, owner).is_none(), "重复归属");
        }
        let images = tx.open_table(IMAGES)?;
        for key in self.images {
            let bytes = images
                .get(key.as_str())?
                .context("基线图片缺失")?
                .value()
                .to_vec();
            ensure!(
                h.snapshot.images.insert(key, bytes).is_none(),
                "重复基线资源"
            );
        }
        h.snapshot.hydrate()?;
        Ok(h)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Backup {
    format: u32,
    schema: u32,
    rich: u32,
    payload: Payload,
    sha256: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload {
    identity: Identity,
    origin: Origin,
    inherited: Vec<(u64, Id)>,
    tail: Tail,
    entries: Vec<Entry>,
    images: Vec<(String, String)>,
    snapshot_sha256: String,
}

fn checksum(format: u32, schema: u32, rich: u32, payload: &Payload) -> Result<String> {
    // v2/v3 retain their original wire digest. Bind the dispatch fields
    // for v4 even if every journal segment was inherited from v3.
    if format == 4 {
        Ok(digest(&encode(&(
            "libraline-backup",
            format,
            schema,
            rich,
            payload,
        ))?))
    } else {
        Ok(digest(&encode(payload)?))
    }
}

impl Backup {
    pub(crate) fn capture(store: &Store) -> Result<Self> {
        Self::capture_db(store.database()?)
    }
    pub(crate) fn capture_db(db: &Database) -> Result<Self> {
        let m = metadata(db)?;
        let tx = db.begin_read()?;
        let h = History::replay(&tx, None)?;
        let meta = tx.open_table(META)?;
        let log = tx.open_table(LOG)?;
        let mut entries = vec![];
        for row in log.iter()? {
            entries.push(decode(row?.1.value())?);
        }
        let payload = Payload {
            identity: m.identity,
            origin: decode(meta.get("origin")?.context("缺基线")?.value())?,
            inherited: decode(meta.get("inherited")?.context("缺世代")?.value())?,
            tail: decode(meta.get(TAIL)?.context("缺日志尾")?.value())?,
            entries,
            snapshot_sha256: digest(&encode(&h.snapshot)?),
            images: h
                .snapshot
                .images
                .into_iter()
                .map(|(k, v)| (k, STANDARD.encode(v)))
                .collect(),
        };
        Ok(Self {
            format: m.schema,
            schema: m.schema,
            rich: 1,
            sha256: checksum(m.schema, m.schema, 1, &payload)?,
            payload,
        })
    }

    pub(crate) fn install(self, db: &Database, target: u32) -> Result<Identity> {
        ensure!(
            matches!(self.schema, 2..=4)
                && self.schema <= target
                && self.format == self.schema
                && self.rich == 1,
            "未知备份版本"
        );
        let mut p = self.payload;
        ensure!(
            checksum(self.format, self.schema, self.rich, &p)? == self.sha256,
            "备份摘要错误"
        );
        ensure!(p.tail.seq == p.entries.len() as u64, "日志数量错误");
        let id = Identity {
            workspace: p.identity.workspace,
            generation: fresh()?,
        };
        super::super::init(
            db,
            &Meta {
                schema: self.schema,
                rich: 1,
                identity: p.identity,
            },
            &Snapshot::default(),
        )?;
        let tx = db.begin_write()?;
        put(&tx, META, "origin", &p.origin)?;
        put(&tx, META, "inherited", &p.inherited)?;
        put(&tx, META, TAIL, &p.tail)?;
        for (index, e) in p.entries.into_iter().enumerate() {
            ensure!(e.seq == index as u64 + 1, "事务顺序错误");
            put(&tx, LOG, &format!("{:020}", e.seq), &e)?;
        }
        for (key, data) in p.images {
            let bytes = STANDARD.decode(data)?;
            ensure!(
                digest(&bytes) == key
                    && tx
                        .open_table(IMAGES)?
                        .insert(key.as_str(), bytes.as_slice())?
                        .is_none(),
                "重复或损坏的资源"
            );
        }
        tx.commit()?;
        let old = History::replay(&db.begin_read()?, None)?;
        ensure!(
            digest(&encode(&old.snapshot)?) == p.snapshot_sha256,
            "恢复内容不符"
        );
        if p.tail.seq > p.inherited.last().map_or(0, |x| x.0) {
            p.inherited.push((p.tail.seq, p.identity.generation));
        }
        let tx = db.begin_write()?;
        put(
            &tx,
            META,
            "workspace",
            &Meta {
                schema: target,
                rich: 1,
                identity: id,
            },
        )?;
        put(&tx, META, "inherited", &p.inherited)?;
        tx.commit()?;
        rebuild(db)?;
        ensure!(read(db)? == (id, old.snapshot), "重建内容不符");
        Ok(id)
    }
}

#[test]
fn valid_digests_do_not_override_title_invariants() -> Result<()> {
    let base = tempfile::tempdir()?;
    let s = Store::create_v2(base.path())?;
    for title in ["  ", " A "] {
        let mut backup = Backup::capture(&s)?;
        let mut snap = Snapshot::default();
        for name in ["A", title] {
            let id = fresh()?;
            snap.owners.insert(id, id);
            snap.docs.insert(
                id,
                Document {
                    id,
                    title: name.into(),
                    revision: 0,
                    blocks: vec![],
                },
            );
        }
        backup.payload.origin = Origin::new(&snap);
        backup.payload.tail.hash = digest(&encode(&backup.payload.origin)?);
        backup.payload.snapshot_sha256 = digest(&encode(&snap)?);
        backup.sha256 = digest(&encode(&backup.payload)?);
        let file = base.path().join("bad.json");
        fs::write(&file, encode(&backup)?)?;
        let dest = tempfile::tempdir()?;
        let error = Store::restore_v2(&file, dest.path()).unwrap_err();
        assert!(error.to_string().contains("标题为空或重复"), "{error}");
        assert!(fs::read_dir(dest.path())?.next().is_none());
    }
    Ok(())
}
