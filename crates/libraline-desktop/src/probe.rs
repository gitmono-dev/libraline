//! Explicit debug-only macOS input fixture. Never enabled by a normal launch.
use super::*;

impl Desktop {
    pub fn prepare_probe(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let id = self.active().id;
        let d = self.workspace.session(id)?.doc();
        self.workspace.edit(
            id,
            d.revision,
            vec![
                Edit::Replace(d.blocks[0].id, 0..0, "P".into()),
                Edit::Insert(
                    Slot {
                        parent: None,
                        index: 1,
                    },
                    Content::from("Q"),
                ),
            ],
        )?;
        self.sync(cx);
        self.run(Op::Split, w, cx)?;
        self.side = 0;
        self.probe = true;
        Ok(())
    }
    pub fn inject_probe(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.probe = false;
        let left = self.active();
        let id = left.id;
        let entity = left.view.clone();
        let before = entity
            .update(cx, |v, cx| v.marked_text_range(w, cx))
            .expect("marked");
        let s = self.workspace.session(id).unwrap();
        let rev = s.doc().revision;
        let selection = s.view(id).unwrap().selection;
        let Some(q) = s.view(id).unwrap().composition() else {
            return;
        };
        if rev != 2 || s.doc().blocks.len() != 2 || s.doc().blocks[1].id != q {
            return;
        }
        let peer = self.tabs[0][1].id;
        let p = s.doc().blocks[0].id;
        assert_eq!(
            self.workspace.edit(peer, rev - 1, vec![Edit::Delete(q)]),
            Err(Error::Stale)
        );
        assert_eq!(
            self.workspace.edit(peer, rev, vec![Edit::Delete(q)]),
            Err(Error::Composing)
        );
        self.workspace
            .edit(peer, rev, vec![Edit::Replace(p, 0..1, "P2".into())])
            .unwrap();
        self.sync(cx);
        assert_eq!(
            entity.update(cx, |v, cx| v.marked_text_range(w, cx)),
            Some(before)
        );
        assert!(entity.read(cx).focus_handle(cx).is_focused(w));
        assert_eq!(
            self.workspace
                .session(id)
                .unwrap()
                .view(id)
                .unwrap()
                .selection,
            selection
        );
        eprintln!("LL05 stale=refused conflict=refused peer=P2 range=preserved focus=left");
    }
    pub fn inspect_probe(&self, cx: &App) {
        let s = self.workspace.session(self.active().id).unwrap();
        let d = s.doc();
        let matches = self.tabs[self.tab].iter().all(|p| {
            p.map.revision == d.revision
                && p.map
                    .changes(p.view.read(cx), d, None)
                    .is_ok_and(|e| e.is_empty())
        });
        eprintln!(
            "LL05 side={} revision={} history={:?} marked={} views_match={} rows={:?}",
            self.side,
            d.revision,
            s.history(),
            self.active().marked,
            matches,
            d.blocks
                .iter()
                .map(|b| b.content.body.plain())
                .collect::<Vec<_>>()
        );
    }
}
