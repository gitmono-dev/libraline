//! Versioned logical interchange. No writer state is portable.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use libraline_core::graph::Target;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::{io::Write, path::PathBuf};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    format: u32,
    schema: u32,
    rich: u32,
    workspace: Id,
    documents: Vec<Document>,
    issued: Vec<(Id, Id)>,
    images: Vec<(String, String)>,
}
impl Archive {
    fn unpack(self) -> Result<Snapshot> {
        ensure!(
            (self.format, self.schema, self.rich) == (1, 1, 1),
            "未知备份版本"
        );
        let mut snap = Snapshot::default();
        let mut titles = Set::new();
        for d in self.documents {
            ensure!(
                !d.title.trim().is_empty() && titles.insert(d.title.trim().to_owned()),
                "标题为空或重复"
            );
            // Use the same full u64 domain as redb. A newly created document
            // starts at zero. At MAX the core refuses further revision increments.
            ensure!(snap.docs.insert(d.id, d).is_none(), "重复文档");
        }
        for (id, owner) in self.issued {
            ensure!(snap.owners.insert(id, owner).is_none(), "重复 ID");
        }
        for (key, data) in self.images {
            ensure!(
                snap.images.insert(key, STANDARD.decode(data)?).is_none(),
                "重复资源"
            );
        }
        snap.hydrate()?;
        Ok(snap)
    }
}

fn directory(p: &Path) -> Result<()> {
    ensure!(fs::symlink_metadata(p)?.is_dir(), "请选择本地目录");
    Ok(())
}
fn empty(p: &Path) -> Result<()> {
    directory(p)?;
    ensure!(fs::read_dir(p)?.next().is_none(), "恢复目录必须为空");
    Ok(())
}
impl Store {
    pub fn backup(&self, dir: &Path) -> Result<PathBuf> {
        directory(dir)?;
        ensure!(self.schema == 1, "请使用 v2 完整备份");
        let snap = self.snapshot()?;
        let archive = Archive {
            format: 1,
            schema: 1,
            rich: 1,
            workspace: self.identity().workspace,
            documents: snap.docs.into_values().collect(),
            issued: snap.owners.into_iter().collect(),
            images: snap
                .images
                .into_iter()
                .map(|(k, v)| (k, STANDARD.encode(v)))
                .collect(),
        };
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, &archive)?;
        file.flush()?;
        file.as_file().sync_all()?;
        let dest = dir.join("workspace.json");
        file.persist_noclobber(&dest)?;
        Ok(dest)
    }
    pub fn restore_backup(file: &Path, dir: &Path) -> Result<PathBuf> {
        empty(dir)?;
        ensure!(fs::symlink_metadata(file)?.is_file(), "请选择 JSON 文件");
        let archive: Archive = decode(&fs::read(file)?)?;
        let workspace = archive.workspace;
        let snap = archive.unpack()?;
        let stage = tempfile::tempdir_in(dir.parent().context("需要上级目录")?)?;
        let identity = Self::create_from(stage.path(), workspace, &snap)?.identity();
        {
            let check = Self::open(stage.path())?;
            ensure!(
                check.identity() == identity && check.snapshot()? == snap,
                "恢复验证失败"
            );
        }
        empty(dir)?;
        let path = dir.join(FILE);
        renameat_with(
            CWD,
            stage.path().join(FILE),
            CWD,
            &path,
            RenameFlags::NOREPLACE,
        )?;
        Ok(path)
    }
    pub fn export_markdown(&self, id: Id, dir: &Path) -> Result<PathBuf> {
        directory(dir)?;
        // Read only the selected rows. For links, look up presence and ownership
        // in the same transaction without decoding another page's content.
        let tx = self.database()?.begin_read()?;
        let docs = tx.open_table(DOCS)?;
        let rows = tx.open_table(BLOCKS)?;
        let owners = tx.open_table(IDS)?;
        let images = tx.open_table(IMAGES)?;
        let header: Header = decode(docs.get(id.as_str())?.context("文档未保存")?.value())?;
        let order: Vec<(Option<Id>, Id)> = decode(
            tx.open_table(CHILDREN)?
                .get(id.as_str())?
                .context("缺少索引")?
                .value(),
        )?;
        ensure!(order.len() == header.count, "块数量不匹配");
        let mut doc = Document {
            id,
            title: header.title,
            revision: header.revision,
            blocks: vec![],
        };
        for (parent, key) in &order {
            let row: Row = decode(rows.get(key.as_str())?.context("缺少块")?.value())?;
            ensure!(
                row.owner == id
                    && row.block.id == *key
                    && row.order == doc.blocks.len()
                    && row.parent == *parent,
                "块归属或顺序错误"
            );
            doc.blocks.push(row.block);
        }
        validate_body(&doc)?;
        ensure!(children(&doc) == order, "层级错误");
        let mut live = Set::new();
        for (_, document, block) in edges(&doc) {
            if docs.get(document.as_str())?.is_some()
                && match block {
                    Some(b) => {
                        rows.get(b.as_str())?.is_some()
                            && decode::<Id>(
                                owners.get(b.as_str())?.context("引用归属缺失")?.value(),
                            )? == document
                    }
                    None => true,
                }
            {
                live.insert(Target { document, block });
            }
        }
        let stage = tempfile::tempdir_in(dir)?;
        let mut paths = Map::new();
        for key in assets(&doc) {
            if paths.contains_key(key) {
                continue;
            }
            let value = images.get(key.as_str())?.context("缺少图片")?;
            let bytes = value.value();
            ensure!(digest(bytes) == *key, "图片摘要错误");
            let ext = match validate_image(bytes)?.0 {
                image::ImageFormat::Png => "png",
                image::ImageFormat::Jpeg => "jpg",
                _ => bail!("图片格式"),
            };
            let relative = format!("images/{key}.{ext}");
            fs::create_dir_all(stage.path().join("images"))?;
            fs::write(stage.path().join(&relative), bytes)?;
            paths.insert(key.clone(), relative);
        }
        let md = libraline_core::markdown::render(
            &doc,
            |target| live.contains(&target),
            |key| paths[key].clone(),
        );
        fs::write(stage.path().join("note.md"), md)?;
        let dest = dir.join(format!("LibraLine-{id}"));
        renameat_with(CWD, stage.path(), CWD, &dest, RenameFlags::NOREPLACE)?;
        Ok(dest.join("note.md"))
    }
}
