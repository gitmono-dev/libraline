use libraline_core::{Content, Edit, Id, Kind, Workspace};
use libraline_service::{
    NoteService,
    ipc::{Pairing, Stage},
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixListener,
    process::{Child, Command, Stdio},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
const BIN: &str = env!("CARGO_BIN_EXE_libraline-mcp");
fn wait(mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(10), "timeout");
        thread::sleep(Duration::from_millis(10));
    }
}
struct Setup {
    service: Arc<NoteService>,
    doc: Id,
    tasks: [Id; 2],
    _dir: tempfile::TempDir,
}
fn setup() -> Setup {
    setup_for(false)
}
fn setup_for(evidence: bool) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let service = Arc::new(NoteService::create_for(dir.path(), evidence).unwrap());
    let mut w = Workspace::default();
    let doc = w.create("CANARY-title-43").unwrap();
    let view = w.open(doc).unwrap();
    w.edit(
        view,
        0,
        ["检查交付", "检查交付"]
            .map(|s| {
                Edit::Insert(
                    Default::default(),
                    Content {
                        kind: Kind::Task { done: false },
                        ..Content::from(s)
                    },
                )
            })
            .to_vec(),
    )
    .unwrap();
    let session = w.session(view).unwrap();
    let tasks = [0, 1].map(|i| session.doc().blocks[i].id);
    service
        .submit(service.prepare(session, Default::default()).unwrap())
        .unwrap()
        .recv_blocking()
        .unwrap()
        .unwrap();
    Setup {
        service,
        doc,
        tasks,
        _dir: dir,
    }
}
fn hello() -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"codex-mcp-client","version":"0.180.0"},"capabilities":{}}})
}
struct Client {
    child: Child,
    reader: BufReader<std::process::ChildStdout>,
    host: UnixListener,
    pair: Pairing,
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Client {
    fn new(s: &Setup, launch: impl FnOnce(&Pairing) -> Command) -> Self {
        let pair = Pairing::start(&s.service).unwrap();
        let host = UnixListener::bind(pair.path().join("host")).unwrap();
        host.set_nonblocking(true).unwrap();
        let mut child = launch(&pair)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let reader = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            reader,
            host,
            pair,
        }
    }
    fn local(s: &Setup) -> Self {
        Self::new(s, |p| {
            let mut c = Command::new(BIN);
            c.arg("serve").arg(p.path());
            c
        })
    }
    fn send(&mut self, v: Value) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{v}").unwrap();
    }
    fn recv(&mut self) -> Value {
        let mut text = String::new();
        assert!(self.reader.read_line(&mut text).unwrap() > 0);
        serde_json::from_str(&text).unwrap()
    }
    fn check(&self) -> (std::os::unix::net::UnixStream, [u8; 8]) {
        let mut socket = None;
        wait(|| {
            assert!(!matches!(self.pair.stage(), Stage::Closed), "desk closed");
            socket = self.host.accept().ok();
            socket.is_some()
        });
        let mut socket = socket.unwrap().0;
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut display = [0; 16];
        socket.read_exact(&mut display).unwrap();
        let Stage::Check { label, proof } = self.pair.stage() else {
            panic!("no challenge")
        };
        assert!(display == label);
        (socket, proof)
    }
    fn approve(&self, s: &Setup, index: usize) -> Id {
        let (mut connection, code) = self.check();
        connection.write_all(&code).unwrap();
        wait(|| matches!(self.pair.stage(), Stage::Matched));
        let preview = self.pair.preview(s.doc, s.tasks[index]).unwrap();
        self.pair.approve(preview).unwrap()
    }
    fn stop(&mut self) {
        drop(self.child.stdin.take());
        wait(|| self.child.try_wait().unwrap().is_some());
        wait(|| matches!(self.pair.stage(), Stage::Closed));
    }
}
#[test]
fn crossed_and_replayed_codes_and_frames() {
    let s = setup();
    let mut a = Client::local(&s);
    let mut b = Client::local(&s);
    a.send(hello());
    b.send(hello());
    let (mut ca, aa) = a.check();
    let (mut cb, bb) = b.check();
    assert!(aa != bb);
    ca.write_all(&bb).unwrap();
    cb.write_all(&aa).unwrap();
    for c in [&mut a, &mut b] {
        wait(|| matches!(c.pair.stage(), Stage::Closed));
        assert!(!c.pair.path().exists());
        assert!(c.reader.fill_buf().unwrap().is_empty());
    }
    let mut replay = Client::local(&s);
    replay.send(hello());
    let (mut host, _) = replay.check();
    host.write_all(&aa).unwrap();
    wait(|| matches!(replay.pair.stage(), Stage::Closed));
    for bad in [
        json!({"actor":"forged"}),
        json!({"jsonrpc":"2.0","method":"initialize","params":{"protocolVersion":"old"},"id":1}),
        json!("x".repeat(65536)),
    ] {
        let mut c = Client::local(&s);
        c.send(bad);
        wait(|| c.child.try_wait().unwrap().is_some());
        assert!(c.reader.fill_buf().unwrap().is_empty());
    }
    assert_eq!(s.service.history(None).unwrap().seq, 1);
}
#[test]
fn two_streams_bind_once_then_revoke_or_disconnect() {
    let s = setup();
    let mut a = Client::local(&s);
    let mut b = Client::local(&s);
    for c in [&mut a, &mut b] {
        c.send(hello());
    }
    let grant = a.approve(&s, 0);
    b.approve(&s, 1);
    for c in [&mut a, &mut b] {
        assert_eq!(c.recv()["result"]["protocolVersion"], "2025-06-18");
        assert!(c.pair.preview(s.doc, s.tasks[0]).is_err());
        c.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        c.send(
            json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}}),
        );
        c.send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
        assert_eq!(c.recv()["result"]["tools"].as_array().unwrap().len(), 4);
        c.send(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"fake","arguments":{"actor":"wrong"}}}));
        assert_eq!(c.recv()["error"]["code"], -32601);
    }
    s.service.revoke(grant).unwrap();
    wait(|| a.child.try_wait().unwrap().is_some());
    b.send(json!({"jsonrpc":"2.0","id":4,"method":"ping"}));
    assert_eq!(b.recv()["result"], json!({}));
    b.stop();
    let path = b.pair.path().to_owned();
    drop(b);
    assert!(!path.exists());
    assert_eq!(s.service.history(None).unwrap().seq, 4);
}

#[cfg(target_os = "macos")]
mod codex;

#[test]
fn abort_while_waiting_for_host_or_owner() {
    let s = setup();
    for matched in [false, true] {
        let mut c = Client::local(&s);
        c.send(hello());
        let (mut host, proof) = c.check();
        if matched {
            host.write_all(&proof).unwrap();
            wait(|| matches!(c.pair.stage(), Stage::Matched));
        }
        c.stop();
        assert_eq!(s.service.history(None).unwrap().seq, 1);
    }
    let mut c = Client::local(&s);
    c.send(hello());
    let (_host, _proof) = c.check();
    let pending = std::mem::replace(&mut c.pair, Pairing::start(&s.service).unwrap());
    drop(pending);
    wait(|| c.child.try_wait().unwrap().is_some());
    assert_eq!(s.service.history(None).unwrap().seq, 1);
}

#[test]
fn cancelled_before_first_or_second_frame() {
    let s = setup();
    for discover in [false, true] {
        let mut c = Client::local(&s);
        if discover {
            c.send(json!({"jsonrpc":"2.0","method":"server/discover","id":0}));
            assert_eq!(c.recv()["error"]["code"], -32601);
        } else {
            thread::sleep(Duration::from_millis(100));
        }
        drop(std::mem::replace(
            &mut c.pair,
            Pairing::start(&s.service).unwrap(),
        ));
        wait(|| c.child.try_wait().unwrap().is_some());
        assert!(c.child.stdin.is_some());
    }
}

#[test]
fn rate_includes_discovery_and_init_and_rejects_actor() {
    let s = setup();
    let mut c = Client::local(&s);
    c.send(json!({"jsonrpc":"2.0","method":"server/discover","id":0}));
    assert_eq!(c.recv()["error"]["code"], -32601);
    c.send(hello());
    c.approve(&s, 0);
    c.recv();
    c.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    c.send(json!({"jsonrpc":"2.0","method":"ping","id":4,"params":{"actor":"x"}}));
    assert!(c.recv().get("error").is_some());
    for n in 5..=60 {
        c.send(json!({"jsonrpc":"2.0","method":"ping","id":n}));
        assert_eq!(c.recv()["id"], n);
    }
    c.send(json!({"jsonrpc":"2.0","method":"ping","id":61}));
    wait(|| c.child.try_wait().unwrap().is_some());
    assert!(c.reader.fill_buf().unwrap().is_empty());
    let mut bad = Client::local(&s);
    bad.send(hello());
    bad.approve(&s, 1);
    bad.recv();
    bad.send(json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{"actor":"x"}}));
    wait(|| bad.child.try_wait().unwrap().is_some());
    assert!(bad.reader.fill_buf().unwrap().is_empty());
    assert_eq!(s.service.history(None).unwrap().seq, 3);
}

#[test]
fn stopped_reader_cannot_pin_bridge_after_lock() {
    let s = setup();
    let mut c = Client::local(&s);
    c.send(hello());
    c.approve(&s, 0);
    c.recv();
    c.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let mut stdin = c.child.stdin.take().unwrap();
    let input = thread::spawn(move || {
        for _ in 0..10 {
            if writeln!(
                stdin,
                "{}",
                json!({"jsonrpc":"2.0","id":"x".repeat(49152),"method":"ping"})
            )
            .is_err()
            {
                break;
            }
        }
        stdin
    });
    thread::sleep(Duration::from_millis(150));
    s.service.lock_access();
    wait(|| c.child.try_wait().unwrap().is_some());
    drop(input.join().unwrap());
}

impl Client {
    fn read_tool(&mut self, name: &str, args: Value) -> Value {
        self.send(json!({"jsonrpc":"2.0","method":"tools/call","id":5,"params":{"name":name,"arguments":args}}));
        let wire = self.recv();
        let raw = wire.to_string();
        for forbidden in [
            "CANARY",
            "tx_seq",
            "generation",
            "file:",
            "asset:",
            "actor",
            "workspace",
        ] {
            assert!(!raw.contains(forbidden));
        }
        serde_json::from_str(wire["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    }
}
#[test]
fn approved_pages_are_scoped_and_revocable() {
    use libraline_core::{Marks, Span};
    let s = setup();
    let mut w = s.service.snapshot().unwrap().hydrate().unwrap();
    let v = w.open(s.doc).unwrap();
    let mut c = Content::from("检查规定");
    c.body.0.extend([
        Span::Reference {
            document: s.doc,
            block: s.tasks[1],
            label: "CANARY-alias-44".into(),
        },
        Span::Text(
            "CANARY-path".into(),
            Marks {
                href: Some("https://example.org/CANARY".into()),
                ..Default::default()
            },
        ),
    ]);
    w.edit(
        v,
        1,
        vec![
            Edit::Insert(Default::default(), c),
            Edit::Insert(Default::default(), Content::from("CANARY-foreign-42")),
            Edit::Insert(Default::default(), Content::from("file:///private/CANARY")),
        ],
    )
    .unwrap();
    let doc = w.session(v).unwrap().doc();
    let k = doc.blocks[2].id;
    let hidden = doc.blocks[1].id;
    s.service
        .submit(
            s.service
                .prepare(w.session(v).unwrap(), Default::default())
                .unwrap(),
        )
        .unwrap()
        .recv_blocking()
        .unwrap()
        .unwrap();
    let mut a = Client::local(&s);
    let mut b = Client::local(&s);
    a.send(hello());
    b.send(hello());
    let (mut host, code) = a.check();
    host.write_all(&code).unwrap();
    wait(|| matches!(a.pair.stage(), Stage::Matched));
    let mut preview = a.pair.preview(s.doc, s.tasks[0]).unwrap();
    let i = preview.options().iter().position(|c| c.block == k).unwrap();
    preview.toggle(i).unwrap();
    let clips = preview.grant().clips.clone();
    let grant = a.pair.approve(preview).unwrap();
    b.approve(&s, 1);
    for c in [&mut a, &mut b] {
        c.recv();
        c.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    }
    for (i, c) in [&mut a, &mut b].into_iter().enumerate() {
        let body = c.read_tool("ll_task_context", json!({"task_block_id":s.tasks[i]}));
        assert_eq!(body["data"]["task"]["block_id"], json!(s.tasks[i]));
        assert_eq!(body["data"]["task"]["text"], "检查交付");
        assert!(!body.to_string().contains(s.tasks[1 - i].as_str()));
        let denied = c.read_tool("ll_block_get", json!({"block_id":hidden}));
        assert_eq!(denied["error"]["code"], "NOT_FOUND_OR_FORBIDDEN");
        for id in [s.tasks[1 - i], s.doc, "NoSuchId0000".parse().unwrap()] {
            assert_eq!(denied, c.read_tool("ll_block_get", json!({"block_id":id})));
        }
        assert_eq!(
            denied,
            c.read_tool("ll_block_get", json!({"block_id":s.tasks[i],"revision":2}))
        );
        assert_eq!(
            denied,
            c.read_tool("ll_task_context", json!({"task_block_id":s.tasks[1-i]}))
        );
        assert_eq!(
            c.read_tool("ll_block_search", json!({"query":"  "}))["error"]["code"],
            "INVALID_INPUT"
        );
        assert_eq!(
            c.read_tool("ll_block_search", json!({"query":"CANARY"}))["data"]["hits"],
            json!([])
        );
    }
    let search = "ll_block_search";
    let first = a.read_tool(search, json!({"query":"检查","limit":1}));
    assert_eq!(first["data"]["hits"][0]["text"], clips[0].text);
    let cursor = &first["meta"]["cursor"];
    assert!(cursor.is_string());
    for (c, query) in [(&mut b, "检查"), (&mut a, "规定")] {
        assert_eq!(
            c.read_tool(search, json!({"query":query,"limit":1,"cursor":cursor}))["error"]["code"],
            "NOT_FOUND_OR_FORBIDDEN"
        );
    }
    let second = a.read_tool(search, json!({"query":"检查","limit":1,"cursor":cursor}));
    assert_eq!(second["data"]["hits"][0]["text"], clips[1].text);
    assert_eq!(second["data"]["hits"][0]["text"], "检查规定");
    assert!(second["meta"]["cursor"].is_null());
    let more = a.read_tool(search, json!({"query":"检查","limit":1}));
    assert!(more["meta"]["cursor"].is_string());
    s.service.revoke(grant).unwrap();
    wait(|| a.child.try_wait().unwrap().is_some());
    assert!(a.reader.fill_buf().unwrap().is_empty());
    b.stop();
}

impl Client {
    fn writer(s: &Setup, index: usize, extra: Option<Id>) -> (Self, Value) {
        let mut c = Self::local(s);
        c.send(hello());
        let (mut host, proof) = c.check();
        host.write_all(&proof).unwrap();
        wait(|| matches!(c.pair.stage(), Stage::Matched));
        let mut preview = c.pair.preview(s.doc, s.tasks[index]).unwrap();
        if let Some(k) = extra {
            let key = preview.options().iter().position(|o| o.block == k).unwrap();
            preview.toggle(key).unwrap();
        }
        preview.toggle_write();
        c.pair.approve(preview).unwrap();
        c.recv();
        c.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        c.send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
        assert_eq!(c.recv()["result"]["tools"].as_array().unwrap().len(), 6);
        let context = c.read_tool("ll_task_context", json!({"task_block_id":s.tasks[index]}));
        let context = &context["data"];
        let base = json!({"parent_block_id":s.tasks[index],"expected_rev":context["task"]["revision"],"kind":"progress","text":"处理中","dependency_vector":context["dependency_vector"],"op_id":context["op_prefix"]});
        (c, base)
    }
}
const APPEND: &str = "ll_block_append_child";
const PROPOSE: &str = "ll_block_propose_patch";
fn with_op(input: &Value, key: &str) -> Value {
    let mut out = input.clone();
    out["op_id"] = format!("{}{key}", input["op_id"].as_str().unwrap()).into();
    out
}
fn proposal(base: &Value, key: &str) -> Value {
    let x = with_op(base, key);
    json!({"block_id":x["parent_block_id"],"expected_rev":x["expected_rev"],"suggestion":"测试建议","next_step":"请复核","dependency_vector":x["dependency_vector"],"read_set":x["dependency_vector"],"op_id":x["op_id"]})
}

#[test]
fn parallel_writers_one_hundred_durable_receipts() {
    let s = setup();
    let before = s.service.snapshot().unwrap();
    let clients = [0, 1].map(|i| Client::writer(&s, i, None));
    let barrier = Arc::new(std::sync::Barrier::new(2));
    let workers = clients.map(|(mut c, base)| {
        let barrier = barrier.clone();
        thread::spawn(move || {
            let mut ids = vec![];
            barrier.wait();
            for n in 0..50 {
                let result = match n {
                    0 => c.read_tool(PROPOSE, proposal(&base, "0")),
                    _ => {
                        let mut a = with_op(&base, &n.to_string());
                        if n == 1 {
                            a["kind"] = "question".into();
                        }
                        c.read_tool(APPEND, a)
                    }
                };
                assert_eq!(result["ok"], true, "{result}");
                ids.push(result["data"]["id"].as_str().unwrap().to_owned());
            }
            let context = c.read_tool(
                "ll_task_context",
                json!({"task_block_id":base["parent_block_id"]}),
            );
            assert_eq!(context["data"]["questions"].as_array().unwrap().len(), 1);
            assert_eq!(context["data"]["proposals"].as_array().unwrap().len(), 1);
            c.stop();
            ids
        })
    });
    let ids = workers
        .into_iter()
        .flat_map(|w| w.join().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(ids.len(), 100);
    let h = s.service.history(None).unwrap();
    assert_eq!(h.snapshot.docs, before.docs);
    assert_eq!(h.seq, 103);
    assert_eq!(h.access.operations.len(), 100);
    for id in &h.access.order {
        let c = &h.access.children[id];
        assert!(ids.contains(id.as_str()));
        assert_eq!(c.task, h.access.grants[&c.grant].task);
        assert_eq!(h.snapshot.owners[id], s.doc);
    }
    let out = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    NoteService::restore_backup(&s.service.backup(out.path()).unwrap(), dest.path()).unwrap();
    let copy = NoteService::open(dest.path()).unwrap();
    let after = copy.history(None).unwrap();
    assert_eq!(after.access.children, h.access.children);
    assert_eq!(after.access.operations, h.access.operations);
    assert_eq!(after.snapshot, h.snapshot);
}

#[test]
fn retries_and_only_dependent_proposals_go_stale() {
    let s = setup();
    let mut w = s.service.snapshot().unwrap().hydrate().unwrap();
    let v = w.open(s.doc).unwrap();
    let other = w.open(s.doc).unwrap();
    w.edit(
        v,
        1,
        vec![
            Edit::Replace(s.tasks[0], 0..0, "更新".into()),
            Edit::Insert(Default::default(), Content::from("旧规则")),
        ],
    )
    .unwrap();
    let k = w.session(v).unwrap().doc().blocks[0].id;
    s.service
        .submit(
            s.service
                .prepare(w.session(v).unwrap(), Default::default())
                .unwrap(),
        )
        .unwrap()
        .recv_blocking()
        .unwrap()
        .unwrap();
    w.acknowledge(s.doc, Some(1), 2).unwrap();
    let (mut a, x) = Client::writer(&s, 0, Some(k));
    let (mut b, y) = Client::writer(&s, 1, None);
    let pa = proposal(&x, "pa");
    let pb = proposal(&y, "pb");
    let result = a.read_tool(PROPOSE, pa.clone());
    assert_eq!(result["ok"], true);
    assert_eq!(result["data"]["expected_rev"], 2);
    assert_eq!(result["data"]["revision"], 1);
    assert_eq!(result["data"]["status_at_commit"], "pending");
    assert_eq!(a.read_tool(PROPOSE, pa.clone()), result);
    let mut collision = pa.clone();
    collision["suggestion"] = "changed".into();
    assert_eq!(
        a.read_tool(PROPOSE, collision)["error"]["code"],
        "OP_ID_CONFLICT"
    );
    assert_eq!(
        b.read_tool(PROPOSE, pa.clone())["error"]["code"],
        "NOT_FOUND_OR_FORBIDDEN"
    );
    let mut wrong = with_op(&x, "other");
    wrong["parent_block_id"] = json!(s.tasks[1]);
    assert_eq!(
        a.read_tool(APPEND, wrong)["error"]["code"],
        "NOT_FOUND_OR_FORBIDDEN"
    );
    let mut bad = with_op(&x, "done");
    bad["kind"] = "complete".into();
    assert_eq!(
        a.read_tool(APPEND, bad.clone())["error"]["code"],
        "INVALID_INPUT"
    );
    bad["kind"] = json!({"progress":null});
    assert_eq!(
        a.read_tool(APPEND, bad.clone())["error"]["code"],
        "INVALID_INPUT"
    );
    let tuple = json!([
        bad["parent_block_id"],
        bad["expected_rev"],
        "progress",
        bad["text"],
        bad["op_id"],
        bad["dependency_vector"]
    ]);
    assert_eq!(a.read_tool(APPEND, tuple)["error"]["code"], "INVALID_INPUT");
    let mut missing = proposal(&x, "miss");
    missing["read_set"] = json!([]);
    assert_eq!(
        a.read_tool(PROPOSE, missing)["error"]["code"],
        "STALE_DEPENDENCY"
    );
    assert_eq!(s.service.history(None).unwrap().seq, 5);
    w.edit(other, 2, vec![Edit::Replace(k, 0..0, "新".into())])
        .unwrap();
    let frozen = s
        .service
        .prepare(w.session(v).unwrap(), Default::default())
        .unwrap();
    let ticket = s.service.submit(frozen).unwrap();
    w.edit(v, 3, vec![Edit::Rename("草稿".into())]).unwrap();
    let independent = b.read_tool(PROPOSE, pb);
    assert_eq!(independent["meta"]["stale"], false);
    ticket.recv_blocking().unwrap().unwrap();
    w.acknowledge(s.doc, Some(2), 3).unwrap();
    assert!(w.session(other).unwrap().dirty());
    let retry = a.read_tool(PROPOSE, pa);
    assert_eq!(retry["data"], result["data"]);
    assert_eq!(retry["meta"]["stale"], true);
    assert_eq!(
        a.read_tool(APPEND, with_op(&x, "late"))["error"]["code"],
        "STALE_DEPENDENCY"
    );
    let stale = a.read_tool(PROPOSE, proposal(&x, "stale"));
    assert_eq!(stale["data"]["stale_at_commit"], true);
    let h = s.service.history(None).unwrap();
    assert_eq!(h.seq, 8);
    assert_eq!(h.snapshot.docs[&s.doc].revision, 3);
    assert_eq!(h.access.children.len(), 3);
    a.stop();
    b.stop();
}

#[test]
fn positional_rpc_envelope_cannot_append() {
    let s = setup();
    let (mut c, args) = Client::writer(&s, 0, None);
    let before = s.service.history(None).unwrap();
    c.send(json!(["2.0",7,"tools/call",{"name":APPEND,"arguments":with_op(&args,"array")}]));
    assert!(c.reader.fill_buf().unwrap().is_empty());
    wait(|| c.child.try_wait().unwrap().is_some());
    let after = s.service.history(None).unwrap();
    assert_eq!(after.seq, before.seq);
    assert_eq!(after.access.children, before.access.children);
    assert_eq!(after.snapshot, before.snapshot);
}

#[test]
fn recall_is_an_explicit_same_task_wire_projection() {
    use libraline_core::{
        collaboration::{Propose, Submission},
        review::Action,
    };
    let s = setup();
    let owner = &s.service;
    let [a, b] = s.tasks;
    let p = owner.register_peer().unwrap();
    let mut preview = owner.preview(&p, s.doc, a).unwrap();
    preview.toggle_write();
    let g = preview.grant().clone();
    owner.approve(preview).unwrap();
    let id = owner
        .contribute(
            &p,
            Submission::Propose(Propose {
                evidence_handle: None,
                block_id: a,
                expected_rev: 1,
                suggestion: "CANARY-SOURCE".into(),
                next_step: "检查".into(),
                op_id: format!("{}.draft", g.id),
                read_set: g.vector(),
                dependency_vector: g.vector(),
            }),
        )
        .unwrap();
    let card = || {
        let h = owner.history(None).unwrap();
        h.access.card(id, &h.versions[&s.doc]).unwrap()
    };
    owner
        .review(s.doc, &card(), 1, Action::Accept, "CANARY-private".into())
        .unwrap();
    let summary = owner
        .share(s.doc, &card(), b, 1, "采用绿色".into())
        .unwrap();
    let mut client = Client::local(&s);
    client.send(hello());
    let (mut host, code) = client.check();
    host.write_all(&code).unwrap();
    wait(|| matches!(client.pair.stage(), Stage::Matched));
    let mut preview = client.pair.preview(s.doc, b).unwrap();
    preview
        .toggle(
            preview
                .options()
                .iter()
                .position(|c| c.block == summary)
                .unwrap(),
        )
        .unwrap();
    client.pair.approve(preview).unwrap();
    client.recv();
    client.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let recall = "ll_memory_recall";
    let data = client.read_tool(recall, json!({"task_block_id":b,"query":"绿色"}));
    assert_eq!(data["data"]["hits"][0]["text"], "采用绿色");
    for secret in [a, id, s.doc] {
        assert!(!data.to_string().contains(secret.as_str()))
    }
    assert_eq!(
        client.read_tool(recall, json!({"task_block_id":a,"query":"绿色"}))["error"]["code"],
        "NOT_FOUND_OR_FORBIDDEN"
    );
    assert_eq!(
        client.read_tool(
            recall,
            json!({"task_block_id":b,"query":"绿色","write":true})
        )["error"]["code"],
        "INVALID_INPUT"
    );
    let mut other = Client::local(&s);
    other.send(hello());
    other.approve(&s, 0);
    other.recv();
    other.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    owner.unshare(s.doc, summary).unwrap();
    wait(|| matches!(client.pair.stage(), Stage::Closed));
    assert_eq!(
        other.read_tool(recall, json!({"task_block_id":a,"query":"绿色"}))["data"]["hits"],
        json!([])
    );
    other.stop();
    client.stop();
}

#[test]
fn handoff_is_the_same_literal_markdown_for_new_peer_and_no_clobber_file() {
    let s = setup();
    let owner = &s.service;
    let [a, b] = s.tasks;
    let (mut prior, base) = Client::writer(&s, 0, Some(b));
    let search = prior.read_tool("ll_block_search", json!({"query":"检查","limit":1}));
    let cursor = &search["meta"]["cursor"];
    assert!(cursor.is_string());
    let mut question = with_op(&base, "q");
    question["kind"] = "question".into();
    question["text"] = "缓存如何处理？".into();
    assert_eq!(prior.read_tool(APPEND, question)["ok"], true);
    assert_eq!(prior.read_tool(PROPOSE, proposal(&base, "p"))["ok"], true);
    let h = owner.history(None).unwrap();
    let old = h.access.children[&h.access.order[0]].grant;
    assert!(
        !owner
            .handoff(s.doc, a)
            .unwrap()
            .options()
            .iter()
            .any(|c| c.text.contains("缓存"))
    );
    owner.revoke(old).unwrap();
    wait(|| matches!(prior.pair.stage(), Stage::Closed));
    let changed = owner.handoff(s.doc, a).unwrap();
    let mut w = h.snapshot.hydrate().unwrap();
    let v = w.open(s.doc).unwrap();
    w.edit(v, 1, vec![Edit::Replace(a, 0..0, "新要求 ".into())])
        .unwrap();
    owner
        .submit(
            owner
                .prepare(w.session(v).unwrap(), Default::default())
                .unwrap(),
        )
        .unwrap()
        .recv_blocking()
        .unwrap()
        .unwrap();
    let out = tempfile::tempdir().unwrap();
    assert!(owner.export_handoff(&changed, out.path()).is_err());
    let mut draft = owner.handoff(s.doc, a).unwrap();
    assert_eq!(draft.clips().len(), 1);
    assert!(!draft.markdown().contains("缓存"));
    for id in &h.access.order {
        let idx = draft.options().iter().position(|c| c.block == *id).unwrap();
        draft.toggle(idx).unwrap()
    }
    let expected = draft.markdown();
    for text in [
        "过期",
        "未决问题",
        "缓存如何处理",
        "问题仍然开放",
        "本人尚未批准，不能直接采用或执行",
        "新要求",
        "测试建议",
        "下一步",
        "请复核",
        "r1",
        "r2",
    ] {
        assert!(expected.contains(text), "missing {text}")
    }
    for text in ["CANARY", b.as_str(), s.doc.as_str(), old.as_str()] {
        assert!(!expected.contains(text))
    }
    let file = owner.export_handoff(&draft, out.path()).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), expected.as_bytes());
    std::fs::write(&file, "保护文件").unwrap();
    assert!(owner.export_handoff(&draft, out.path()).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "保护文件");
    let mut next = Client::local(&s);
    next.send(hello());
    let (mut host, code) = next.check();
    host.write_all(&code).unwrap();
    wait(|| matches!(next.pair.stage(), Stage::Matched));
    assert!(draft.bind(next.pair.preview(s.doc, b).unwrap()).is_err());
    let mut preview = draft.bind(next.pair.preview(s.doc, a).unwrap()).unwrap();
    preview.toggle_write();
    let id = next.pair.approve(preview).unwrap();
    assert_ne!(id, old);
    next.recv();
    next.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let data = next.read_tool("ll_task_context", json!({"task_block_id":a}));
    assert_eq!(data["data"]["handoff_markdown"], expected);
    assert_eq!(data["meta"]["stale"], false);
    assert!(!data.to_string().contains(b.as_str()));
    assert_eq!(
        next.read_tool(
            "ll_block_search",
            json!({"query":"检查","limit":1,"cursor":cursor})
        )["error"]["code"],
        "NOT_FOUND_OR_FORBIDDEN"
    );
    assert_eq!(
        next.read_tool(APPEND, with_op(&base, "old"))["error"]["code"],
        "NOT_FOUND_OR_FORBIDDEN"
    );
    let data = &data["data"];
    let report = json!({"parent_block_id":a,"expected_rev":2,"kind":"progress","text":"接手","op_id":format!("{}next",data["op_prefix"].as_str().unwrap()),"dependency_vector":data["dependency_vector"]});
    assert_eq!(next.read_tool(APPEND, report)["ok"], true);
    owner.revoke(id).unwrap();
    let empty = tempfile::tempdir().unwrap();
    assert!(owner.export_handoff(&draft, empty.path()).is_err());
    assert_eq!(empty.path().read_dir().unwrap().count(), 0);
}

mod scenarios;

#[test]
fn cross_delivery_is_selected_twice_and_rechecked_on_the_wire() {
    cross_delivery(false);
}
#[test]
fn ll43_scoped_evidence_handles() {
    cross_delivery(true);
}
fn cross_delivery(evidence: bool) {
    use libraline_core::memory::{DecisionChange, OwnerDecision};
    let s = setup_for(evidence);
    let owner = &s.service;
    let [b, b2] = s.tasks;
    let mut w = Workspace::default();
    let source = w.create("CANARY-source").unwrap();
    let view = w.open(source).unwrap();
    w.edit(
        view,
        0,
        vec![Edit::Insert(
            Default::default(),
            Content {
                kind: Kind::Decision,
                ..Content::from("CANARY-original")
            },
        )],
    )
    .unwrap();
    let session = w.session(view).unwrap();
    let a = session.doc().blocks[0].id;
    owner
        .submit(owner.prepare(session, Default::default()).unwrap())
        .unwrap()
        .recv_blocking()
        .unwrap()
        .unwrap();
    if evidence {
        w.acknowledge(source, None, 1).unwrap();
        let f = s
            ._dir
            .path()
            .canonicalize()
            .unwrap()
            .join("private-source.md");
        std::fs::write(&f, "PRIVATE_EXCERPT").unwrap();
        let preview = libraline_core::source::Preview::read(&f).unwrap();
        let lines = preview.lines(1, 1).unwrap();
        let staged = w
            .stage_excerpt(view, 1, a, preview.confirm(lines).unwrap())
            .unwrap();
        owner
            .submit(owner.prepare(staged.session(), Default::default()).unwrap())
            .unwrap()
            .recv_blocking()
            .unwrap()
            .unwrap();
    }
    let id = "Decision0001".parse().unwrap();
    owner
        .decide_at(
            source,
            OwnerDecision {
                id,
                previous: None,
                generation: owner.identity().generation,
                change: DecisionChange::Confirm {
                    source: a,
                    revision: 1,
                    dependencies: Default::default(),
                    summary: "CANARY-summary".into(),
                    scope: "CANARY-scope".into(),
                },
            },
            Some(owner.history(None).unwrap().seq),
        )
        .unwrap();
    let text = "检查客户端时采用绿色";
    let x = owner
        .preview_cross(id, s.doc, b, text.into(), None)
        .unwrap();
    let key = x.record().id;
    owner.approve_cross(&x).unwrap();
    // Stop the actual bridge after the owner has reserved its write grant.
    let mut dying = Client::local(&s);
    dying.send(hello());
    let (mut endpoint, proof) = dying.check();
    endpoint.write_all(&proof).unwrap();
    wait(|| matches!(dying.pair.stage(), Stage::Matched));
    let mut queued = dying.pair.preview(s.doc, b).unwrap();
    queued
        .toggle(
            queued
                .options()
                .iter()
                .position(|c| c.block == key)
                .unwrap(),
        )
        .unwrap();
    queued.toggle_write();
    let grant = queued.grant().id;
    let hold = owner.pause();
    thread::scope(|scope| {
        let pair = &dying.pair;
        let worker = scope.spawn(move || pair.approve(queued));
        wait(|| owner.approval_pending(grant));
        dying.child.kill().unwrap();
        dying.child.wait().unwrap();
        wait(|| matches!(pair.stage(), Stage::Closed));
        drop(hold);
        assert!(worker.join().unwrap().is_err());
    });
    assert!(
        !owner
            .history(None)
            .unwrap()
            .access
            .grants
            .contains_key(&grant)
    );
    let recall = "ll_memory_recall";
    let search = "ll_block_search";
    let args = |task: Id| json!({"task_block_id":task,"query":"绿色"});
    let mut omitted = Client::local(&s);
    omitted.send(hello());
    omitted.approve(&s, 0);
    omitted.recv();
    omitted.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    assert_eq!(
        omitted.read_tool(recall, args(b))["data"]["hits"],
        json!([])
    );
    let mut other = Client::local(&s);
    other.send(hello());
    other.approve(&s, 1);
    other.recv();
    other.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let before = other.read_tool(recall, args(b2));
    assert_eq!(before["data"]["hits"], json!([]));
    let mut draft = owner.handoff(s.doc, b).unwrap();
    draft
        .toggle(draft.options().iter().position(|c| c.block == key).unwrap())
        .unwrap();
    let expected = draft.markdown();
    let out = tempfile::tempdir().unwrap();
    let path = owner.export_handoff(&draft, out.path()).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), expected.as_bytes());
    let mut c = Client::local(&s);
    c.send(hello());
    let (mut host, proof) = c.check();
    host.write_all(&proof).unwrap();
    wait(|| matches!(c.pair.stage(), Stage::Matched));
    let mut preview = draft.bind(c.pair.preview(s.doc, b).unwrap()).unwrap();
    preview.lifetime(28800).unwrap();
    assert_eq!(preview.grant().expires, x.record().expires);
    preview.toggle_write();
    c.pair.approve(preview).unwrap();
    c.recv();
    c.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let data = c.read_tool("ll_task_context", json!({"task_block_id":b}));
    assert_eq!(data["data"]["handoff_markdown"], expected);
    let hits = c.read_tool(recall, args(b));
    assert_eq!(
        hits["data"]["hits"],
        json!([{"block_id":key,"revision":1,"text":text,"untrusted":true,"kind":"text"}])
    );
    let denied = c.read_tool("ll_block_get", json!({"block_id":"NoSuchId0000"}));
    assert_eq!(denied["error"]["code"], "NOT_FOUND_OR_FORBIDDEN");
    for hidden in [a, id, source, s.doc, b2] {
        assert!(!data.to_string().contains(hidden.as_str()));
        assert_eq!(
            c.read_tool("ll_block_get", json!({"block_id":hidden})),
            denied
        );
    }
    assert_eq!(
        omitted.read_tool("ll_block_get", json!({"block_id":key})),
        denied
    );
    assert_eq!(
        other.read_tool("ll_block_get", json!({"block_id":key})),
        denied
    );
    assert_eq!(
        c.read_tool(recall, json!({"task_block_id":b,"query":"x".repeat(8193)}))["error"]["code"],
        "LIMIT_EXCEEDED"
    );
    let vector = &data["data"]["dependency_vector"];
    assert_eq!(*vector, json!([[b, 1], [key, 1]]));
    let base = json!({"parent_block_id":b,"expected_rev":1,"dependency_vector":vector,"op_id":data["data"]["op_prefix"]});
    let mut wrong = proposal(&base, "wrong");
    wrong["block_id"] = json!(a);
    let prior = owner.history(None).unwrap().seq;
    assert_eq!(c.read_tool(PROPOSE, wrong)["ok"], false);
    assert_eq!(owner.history(None).unwrap().seq, prior);
    let mut submit = proposal(&base, "proposal");
    if evidence {
        assert!(!data.to_string().contains("PRIVATE_EXCERPT"));
        assert!(!expected.contains("PRIVATE_EXCERPT"));
        let handle = data["data"]["evidence_handle"].clone();
        assert!(handle.is_string());
        let no_handle = submit.clone();
        submit["evidence_handle"] = handle.clone();
        assert_eq!(c.read_tool(PROPOSE, submit.clone())["ok"], true);
        assert_eq!(
            c.read_tool(PROPOSE, no_handle)["error"]["code"],
            "OP_ID_CONFLICT"
        );
        owner
            .revoke(serde_json::from_value(handle.clone()).unwrap())
            .unwrap();
        wait(|| matches!(c.pair.stage(), Stage::Closed));
        let (mut second, basis) = Client::writer(&s, 0, Some(key));
        let local=second.read_tool("ll_task_context",json!({"task_block_id":b}))["data"]["evidence_handle"].clone();
        assert_ne!(local, handle);
        let mut other_input = proposal(&basis, "evidence");
        other_input["evidence_handle"] = handle.clone();
        assert_eq!(second.read_tool(PROPOSE, other_input.clone()), denied);
        other_input["evidence_handle"] = local;
        assert_eq!(second.read_tool(PROPOSE, other_input)["ok"], true);
        c = second;
    } else {
        assert!(data["data"].get("evidence_handle").is_none());
        let mut bogus = submit.clone();
        bogus["evidence_handle"] = json!(
            data["data"]["op_prefix"]
                .as_str()
                .unwrap()
                .trim_end_matches('.')
        );
        assert_eq!(c.read_tool(PROPOSE, bogus), denied);
        assert_eq!(c.read_tool(PROPOSE, submit.clone())["ok"], true);
    }
    let page = c.read_tool(search, json!({"query":"检查","limit":1}));
    let cursor = &page["meta"]["cursor"];
    assert!(cursor.is_string());
    owner.stop_cross(key).unwrap();
    wait(|| matches!(c.pair.stage(), Stage::Closed));
    wait(|| c.child.try_wait().unwrap().is_some());
    assert!(c.reader.fill_buf().unwrap().is_empty());
    let after = owner.history(None).unwrap();
    assert_eq!(after.access.children.len(), if evidence { 2 } else { 1 });
    assert_eq!(after.snapshot.docs[&s.doc].blocks.len(), 2);
    assert_eq!(other.read_tool(recall, args(b2)), before);
    assert_eq!(
        omitted.read_tool(search, json!({"query":"检查","limit":1,"cursor":cursor})),
        denied
    );
    let (mut fresh, _) = Client::writer(&s, 0, None);
    assert_eq!(fresh.read_tool(PROPOSE, submit), denied);
    assert_eq!(fresh.read_tool(recall, args(b))["data"]["hits"], json!([]));
    let late = tempfile::tempdir().unwrap();
    assert!(owner.export_handoff(&draft, late.path()).is_err());
    assert_eq!(std::fs::read_dir(late.path()).unwrap().count(), 0);
    assert_eq!(std::fs::read(path).unwrap(), expected.as_bytes());
}

#[test]
#[ignore = "explicit physical bridge boundary matrix"]
fn cross_recall_limit_is_applied_after_selection() {
    use libraline_core::memory::{DecisionChange, OwnerDecision};
    let s = setup();
    let owner = &s.service;
    let b = s.tasks[0];
    let mut w = Workspace::default();
    let doc = w.create("CANARY-source").unwrap();
    let view = w.open(doc).unwrap();
    w.edit(
        view,
        0,
        (0..21)
            .map(|_| {
                Edit::Insert(
                    Default::default(),
                    Content {
                        kind: Kind::Decision,
                        ..Content::from("CANARY-record")
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let session = w.session(view).unwrap();
    owner
        .submit(owner.prepare(session, Default::default()).unwrap())
        .unwrap()
        .recv_blocking()
        .unwrap()
        .unwrap();
    let mut ids = Vec::new();
    for (i, block) in session.doc().blocks.iter().enumerate() {
        let id = format!("Decide{i:06}").parse().unwrap();
        owner
            .decide(
                doc,
                OwnerDecision {
                    id,
                    previous: None,
                    generation: owner.identity().generation,
                    change: DecisionChange::Confirm {
                        source: block.id,
                        revision: 1,
                        dependencies: Default::default(),
                        summary: "CANARY-rule".into(),
                        scope: "客户端".into(),
                    },
                },
            )
            .unwrap();
        let x = owner
            .preview_cross(id, s.doc, b, format!("范围 {i}"), None)
            .unwrap();
        owner.approve_cross(&x).unwrap();
        ids.push(x.record().id);
    }
    for n in [20, 21] {
        let mut c = Client::local(&s);
        c.send(hello());
        let (mut host, code) = c.check();
        host.write_all(&code).unwrap();
        wait(|| matches!(c.pair.stage(), Stage::Matched));
        let mut p = c.pair.preview(s.doc, b).unwrap();
        for id in &ids[..n] {
            p.toggle(p.options().iter().position(|x| x.block == *id).unwrap())
                .unwrap();
        }
        c.pair.approve(p).unwrap();
        c.recv();
        c.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        let result = c.read_tool(
            "ll_memory_recall",
            json!({"task_block_id":b,"query":"范围"}),
        );
        if n == 20 {
            assert_eq!(result["data"]["hits"].as_array().unwrap().len(), 20);
            assert!(!result.to_string().contains(ids[20].as_str()));
        } else {
            assert_eq!(result["error"]["code"], "LIMIT_EXCEEDED");
            assert!(result["data"].is_null());
        }
        c.stop();
    }
}

#[test]
#[cfg(target_os = "macos")]
fn ll43_git_grant_ends_with_source() {
    use libraline_core::{
        Entropy, System,
        access::{EvidenceChange, EvidenceEdit},
        evidence::{Algorithm, Anchor, EvidenceRef, Oid, Origin, Target},
    };
    use std::num::NonZeroU64 as N;
    let repo = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let root = repo.path().canonicalize().unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("/Applications/Xcode.app/Contents/Developer/usr/bin/git")
            .env_clear()
            .env("HOME", home.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("PATH", "/usr/bin:/bin")
            .current_dir(&root)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    git(&["init", "-q"]);
    git(&["commit", "--allow-empty", "-m", "PRIVATE_COMMIT"]);
    let hex = git(&["rev-parse", "HEAD"]);
    let s = setup_for(true);
    let owner = &s.service;
    let task = s.tasks[0];
    let anchor = Anchor {
        document: s.doc,
        block: task,
        revision: N::MIN,
    };
    let bound = owner
        .register_repository(
            owner
                .choose_repository(&root, false, anchor, 1)
                .unwrap()
                .bind()
                .unwrap(),
        )
        .unwrap();
    let fresh = || Id::encode(System.bytes().unwrap());
    let item = EvidenceRef::V1 {
        id: fresh(),
        anchor,
        observed_utc_ms: N::MIN,
        origin: Origin::Observed {
            binding: bound.binding().clone(),
            target: Box::new(Target::Commit {
                oid: Oid::new(Algorithm::Sha1, hex.clone()).unwrap(),
            }),
        },
    };
    owner
        .edit_evidence(EvidenceEdit {
            generation: owner.identity().generation,
            anchor,
            request: fresh(),
            expected: 0,
            change: EvidenceChange::Attach {
                project: s.doc,
                reference: Box::new(item),
            },
        })
        .unwrap();
    let (mut client, basis) = Client::writer(&s, 0, None);
    let data = client.read_tool("ll_task_context", json!({"task_block_id":task}));
    let mut input = proposal(&basis, "repo");
    input["evidence_handle"] = data["data"]["evidence_handle"].clone();
    assert!(input["evidence_handle"].is_string());
    for private in [
        hex.as_str(),
        root.to_str().unwrap(),
        bound.binding().id.as_str(),
        "PRIVATE_COMMIT",
    ] {
        assert!(!data.to_string().contains(private));
    }
    assert_eq!(client.read_tool(PROPOSE, input)["ok"], true);
    let draft = owner.handoff(s.doc, task).unwrap();
    owner.cancel_repository();
    wait(|| matches!(client.pair.stage(), Stage::Closed));
    wait(|| client.child.try_wait().unwrap().is_some());
    assert!(client.reader.fill_buf().unwrap().is_empty());
    let out = tempfile::tempdir().unwrap();
    assert!(owner.export_handoff(&draft, out.path()).is_err());
    assert_eq!(out.path().read_dir().unwrap().count(), 0);
}
