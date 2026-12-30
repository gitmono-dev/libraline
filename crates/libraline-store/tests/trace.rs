#[path = "../../libraline-core/tests/support/mod.rs"]
mod support;
use libraline_store::{Request, Store};

#[test]
fn ll01_trace_redb_search() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = support::fixture();
    let store = Store::create(dir.path()).unwrap();
    for d in [a, b] {
        store
            .submit(Request::new(store.identity(), None, d).unwrap())
            .unwrap()
            .recv_blocking()
            .unwrap()
            .unwrap();
    }
    drop(store);
    support::trace(|docs| {
        let s = Store::open(dir.path()).unwrap();
        for d in &docs {
            if d.revision > 1 {
                s.submit(Request::new(s.identity(), Some(1), d.clone()).unwrap())
                    .unwrap()
                    .recv_blocking()
                    .unwrap()
                    .unwrap();
            }
        }
        drop(s);
        let s = Store::open(dir.path()).unwrap();
        let snap = s.snapshot().unwrap();
        assert_eq!(snap.docs.values().cloned().collect::<Vec<_>>(), docs);
        snap.hydrate().unwrap()
    });
}
