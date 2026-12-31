// Isolated stdio client for the timing target. No fallback to a debug binary.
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
            let mut c = Command::new("/usr/bin/sandbox-exec");
            c.args([
                "-p",
                r#"(version 1)(allow default)(deny network* (remote ip "*:*"))"#,
            ])
            .arg(std::env::var_os("LL47_BRIDGE").unwrap());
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
