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
    if let Some(mut index) = get::<Index>(tx, INDEX, "index")?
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
        let _exclusive = self
            .delivery
            .lock()
            .map_err(|_| anyhow::anyhow!("交付中断"))?;
        let db = self.database()?;
        let h = History::replay(&db.begin_read()?, None)?;
        let tx = db.begin_write()?;
        tx.delete_table(INDEX)?;
        h.project(&tx)?;
        tx.commit()?;
        Ok(())
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn clear_recall(&self) -> Result<()> {
        let _exclusive = self.delivery.lock().unwrap();
        let tx = self.database()?.begin_write()?;
        tx.delete_table(INDEX)?;
        tx.commit()?;
        Ok(())
    }
}
