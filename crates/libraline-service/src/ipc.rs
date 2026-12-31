//! One short-lived endpoint for one user-initiated connection.
mod protocol;
use super::{
    NoteService,
    policy::{Peer, Preview},
};
use anyhow::{Context, Result, bail, ensure};
use libraline_core::Id;
use protocol::Rpc;
use serde_json::Value;
use std::{
    io::{self, BufRead, BufReader, Write},
    net::Shutdown,
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::{Arc, Mutex, Weak},
    thread,
    time::{Duration, Instant},
};

const TTL: Duration = Duration::from_secs(60);
const MAX: usize = 65536;
#[derive(Clone, Copy)]
pub enum Stage {
    Listening,
    Check { label: [u8; 16], proof: [u8; 8] },
    Matched,
    Active,
    Closed,
}
struct State {
    dir: Option<tempfile::TempDir>,
    stage: Stage,
    started: Instant,
    wall: std::time::SystemTime,
    connection: Option<UnixStream>,
    peer: Option<Peer>,
}
impl State {
    fn valid(&self) -> bool {
        !matches!(self.stage, Stage::Closed)
            && (matches!(self.stage, Stage::Active)
                || self
                    .started
                    .elapsed()
                    .max(self.wall.elapsed().unwrap_or(Duration::MAX))
                    < if matches!(self.stage, Stage::Listening) {
                        Duration::from_secs(120)
                    } else {
                        TTL
                    })
    }
    fn close(&mut self) {
        if let Some(c) = self.connection.take() {
            let _ = c.shutdown(Shutdown::Both);
        }
        self.dir.take();
        self.stage = Stage::Closed;
    }
}
pub struct Pairing {
    path: std::path::PathBuf,
    state: Arc<Mutex<State>>,
    service: Weak<NoteService>,
}
impl Drop for Pairing {
    fn drop(&mut self) {
        let mut s = self.state.lock().unwrap();
        if !matches!(s.stage, Stage::Active) {
            s.close()
        }
    }
}
impl Pairing {
    pub fn start(service: &Arc<NoteService>) -> Result<Self> {
        let dir = tempfile::Builder::new()
            .prefix("libraline-")
            .tempdir_in("/tmp")?;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))?;
        let listener = UnixListener::bind(dir.path().join("desk"))?;
        listener.set_nonblocking(true)?;
        let path = dir.path().to_owned();
        let state = Arc::new(Mutex::new(State {
            dir: Some(dir),
            stage: Stage::Listening,
            started: Instant::now(),
            wall: std::time::SystemTime::now(),
            connection: None,
            peer: None,
        }));
        let pair = Self {
            path,
            state: state.clone(),
            service: Arc::downgrade(service),
        };
        let service = pair.service.clone();
        thread::Builder::new()
            .name("ll-pair".into())
            .spawn(move || {
                let _ = session(listener, &state, &service);
                let mut s = state.lock().unwrap();
                s.close();
                if let (Some(p), Some(owner)) = (s.peer.take(), service.upgrade()) {
                    owner.disconnect(&p)
                }
            })?;
        Ok(pair)
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn stage(&self) -> Stage {
        let s = self.state.lock().unwrap();
        if s.valid() { s.stage } else { Stage::Closed }
    }
    pub fn preview(&self, doc: Id, task: Id) -> Result<Preview> {
        let s = self.state.lock().unwrap();
        ensure!(
            s.valid() && matches!(s.stage, Stage::Matched),
            "请先完成终端核对"
        );
        self.service.upgrade().context("工作区已关闭")?.preview(
            s.peer.as_ref().context("连接已断开")?,
            doc,
            task,
        )
    }
    pub fn approve(&self, preview: Preview) -> Result<Id> {
        let s = self.state.lock().unwrap();
        ensure!(
            s.valid()
                && matches!(s.stage, Stage::Matched)
                && s.peer
                    .as_ref()
                    .is_some_and(|p| p.actor() == preview.grant().actor),
            "核对失效"
        );
        let owner = self.service.upgrade().context("工作区已关闭")?;
        drop(s);
        let id = owner.approve(preview)?;
        let mut s = self.state.lock().unwrap();
        if !s.valid() {
            s.close();
            owner.revoke(id)?;
            bail!("核对超时")
        }
        s.dir.take();
        s.stage = Stage::Active;
        Ok(id)
    }
}

fn frame(r: &mut BufReader<UnixStream>, valid: impl Fn() -> bool) -> Result<Rpc> {
    let mut data = vec![];
    let mut first = None;
    loop {
        ensure!(valid(), "closed");
        if let Some(t) = first {
            ensure!(
                Instant::now().duration_since(t) < Duration::from_secs(5),
                "partial frame"
            )
        }
        let buf = match r.fill_buf() {
            Ok(buf) => buf,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        ensure!(!buf.is_empty(), "EOF");
        first.get_or_insert_with(Instant::now);
        let n = buf
            .iter()
            .position(|b| *b == b'\n')
            .map_or(buf.len(), |i| i + 1);
        ensure!(data.len() + n <= MAX, "frame limit");
        data.extend_from_slice(&buf[..n]);
        r.consume(n);
        if data.ends_with(b"\n") {
            return Rpc::parse(&data);
        }
    }
}
fn reply(mut s: &UnixStream, v: Value, allowed: &dyn Fn() -> bool) -> Result<()> {
    let mut bytes = serde_json::to_vec(&v)?;
    bytes.push(b'\n');
    ensure!(bytes.len() <= MAX, "frame limit");
    ensure!(allowed(), "revoked");
    s.write_all(&bytes)?;
    Ok(())
}
fn session(
    listener: UnixListener,
    state: &Mutex<State>,
    service: &Weak<NoteService>,
) -> Result<()> {
    let valid = || state.lock().unwrap().valid() && service.strong_count() > 0;
    let mut socket = loop {
        ensure!(valid(), "cancel");
        match listener.accept() {
            Ok((s, _)) => break s,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25))
            }
            Err(e) => return Err(e.into()),
        }
    };
    drop(listener);
    socket.set_nonblocking(false)?;
    socket.set_write_timeout(Some(Duration::from_secs(1)))?;
    socket.set_read_timeout(Some(Duration::from_millis(200)))?;
    state.lock().unwrap().connection = Some(socket.try_clone()?);
    let mut input = BufReader::new(socket.try_clone()?);
    let first = frame(&mut input, valid)?;
    let mut requests = std::collections::VecDeque::from([Instant::now()]);
    let hello = if let Some(response) = first.discovery() {
        reply(&socket, response, &|| true)?;
        let init = frame(&mut input, valid)?;
        requests.push_back(Instant::now());
        init.hello()?
    } else {
        first.hello()?
    };
    ensure!(input.buffer().is_empty(), "early proof");
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut nonce).map_err(|_| anyhow::anyhow!("entropy"))?;
    let hex = nonce.map(|b| format!("{b:02x}")).concat();
    let label = hex.as_bytes()[..16].try_into()?;
    let proof = hex.as_bytes()[16..].try_into()?;
    {
        let mut s = state.lock().unwrap();
        ensure!(s.valid(), "closed");
        s.started = Instant::now();
        s.wall = std::time::SystemTime::now();
        s.stage = Stage::Check { label, proof };
    }
    socket.write_all(&label)?;
    let mut answer = vec![];
    while answer.len() < 8 {
        ensure!(valid(), "timeout");
        match input.fill_buf() {
            Ok(buf) => {
                ensure!(
                    !buf.is_empty() && buf.len() + answer.len() <= 8,
                    "bad proof"
                );
                let n = buf.len();
                answer.extend_from_slice(buf);
                input.consume(n);
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) => {}
            Err(e) => return Err(e.into()),
        }
    }
    ensure!(answer == proof, "wrong code");
    let peer = {
        let mut s = state.lock().unwrap();
        ensure!(
            s.valid() && matches!(s.stage, Stage::Check { .. }),
            "cancel"
        );
        let p = service
            .upgrade()
            .context("closed")?
            .transport_peer(&socket)?;
        s.peer = Some(p.clone());
        s.stage = Stage::Matched;
        p
    };
    loop {
        ensure!(valid(), "expired");
        if matches!(state.lock().unwrap().stage, Stage::Active) {
            break;
        }
        match input.fill_buf() {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) => {}
            _ => bail!("disconnected or premature message"),
        }
    }
    service
        .upgrade()
        .context("closed")?
        .project(&peer, |view| reply(&socket, hello, view.allowed))
        .context("denied")??;
    let mut ready = false;
    let mut queries = crate::query::Queries::default();

    loop {
        let rpc = frame(&mut input, || {
            service.upgrade().is_some_and(|s| s.connected(&peer))
        })?;
        while requests
            .front()
            .is_some_and(|t| t.elapsed() >= Duration::from_secs(60))
        {
            requests.pop_front();
        }
        ensure!(requests.len() < 60, "rate");
        requests.push_back(Instant::now());
        let owner = service.upgrade().context("closed")?;
        dispatch(
            &owner,
            &peer,
            &rpc,
            &mut ready,
            &mut queries,
            &socket,
            || {},
        )?;
    }
}

// Do not retain a permission lock across lookup and transport scheduling.
// The last check and the actual bounded write share the writer barrier.
fn dispatch(
    owner: &NoteService,
    p: &Peer,
    rpc: &Rpc,
    ready: &mut bool,
    queries: &mut crate::query::Queries,
    socket: &UnixStream,
    before_delivery: impl FnOnce(),
) -> Result<()> {
    if *ready && let Some(input) = rpc.submission() {
        let result = if owner.project(p, |v| v.write) != Some(true) {
            Err("NOT_FOUND_OR_FORBIDDEN")
        } else {
            input.and_then(|submission| {
                owner.contribute(p, submission).map_err(|e| {
                    [
                        "INVALID_INPUT",
                        "OP_ID_CONFLICT",
                        "LIMIT_EXCEEDED",
                        "STALE_DEPENDENCY",
                        "REV_CONFLICT",
                        "NOT_FOUND_OR_FORBIDDEN",
                    ]
                    .into_iter()
                    .find(|name| *name == e.to_string())
                    .unwrap_or("STORE_UNAVAILABLE")
                })
            })
        };
        before_delivery();
        return owner
            .project(p, |view| {
                reply(socket, rpc.receipt(result, &view), view.allowed)
            })
            .context("revoked")?;
    }
    queries.begin_request();
    let (response, stamp) = owner
        .project(p, |view| (rpc.dispatch(ready, queries, &view), view.stamp))
        .context("revoked")?;
    if let Some(response) = response? {
        before_delivery();
        owner
            .project(p, |view| {
                ensure!(stamp == view.stamp, "projection changed");
                reply(socket, response, &|| {
                    (view.allowed)() && queries.deliverable()
                })
            })
            .context("revoked")??;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundary_and_nested_duplicate_keys() {
        let mut s = State {
            dir: None,
            stage: Stage::Matched,
            wall: std::time::SystemTime::now(),
            started: Instant::now(),
            peer: None,
            connection: None,
        };
        assert!(s.valid());
        s.started -= TTL;
        assert!(!s.valid());
        s.started = Instant::now();
        s.wall -= TTL;
        assert!(!s.valid());
        for bad in [
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"arguments":{"id":1,"id":2}}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","actor":7}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"ping","params":{"x":[[[[[[[[[[[0]]]]]]]]]]]}}"#,
        ] {
            assert!(Rpc::parse(bad.as_bytes()).is_err());
        }
    }
}

#[test]
fn expired_listener_removes_directory_without_ui_drop() {
    let dir = tempfile::tempdir().unwrap();
    let service = Arc::new(NoteService::create(dir.path()).unwrap());
    let pair = Pairing::start(&service).unwrap();
    pair.state.lock().unwrap().started -= Duration::from_secs(120);
    for _ in 0..100 {
        if !pair.path().exists() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("expired directory still present")
}

#[test]
fn revoke_after_search_before_delivery_writes_nothing() -> Result<()> {
    use libraline_core::{Content, Edit, Kind, Workspace};
    use std::io::Read;
    let dir = tempfile::tempdir()?;
    let owner = NoteService::create(dir.path())?;
    let mut w = Workspace::default();
    let d = w.create("private")?;
    let v = w.open(d)?;
    let task = Content {
        kind: Kind::Task { done: false },
        ..Content::from("needle")
    };
    w.edit(v, 0, vec![Edit::Insert(Default::default(), task)])?;
    let session = w.session(v)?;
    owner
        .submit(owner.prepare(session, Default::default())?)?
        .recv_blocking()??;
    let p = owner.register_peer()?;
    let grant = owner.approve(owner.preview(&p, d, session.doc().blocks[0].id)?)?;
    let request=Rpc::parse(br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"ll_block_search","arguments":{"query":"needle"}}}"#)?;
    let (socket, mut reader) = UnixStream::pair()?;
    let mut ready = true;
    let mut query = Default::default();
    assert!(
        dispatch(
            &owner,
            &p,
            &request,
            &mut ready,
            &mut query,
            &socket,
            || {
                owner.revoke(grant).unwrap();
            }
        )
        .is_err()
    );
    assert!(dispatch(&owner, &p, &request, &mut ready, &mut query, &socket, || {}).is_err());
    drop(socket);
    assert_eq!(reader.read(&mut [0; 1])?, 0);
    Ok(())
}

#[cfg(test)]
pub(crate) fn assert_blocked_delivery(
    owner: &NoteService,
    p: &Peer,
    name: &str,
    args: Value,
    interrupt: impl FnOnce(),
) -> Result<()> {
    use std::io::Read;
    let frame = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}});
    let request = Rpc::parse(&serde_json::to_vec(&frame)?)?;
    let (socket, mut reader) = UnixStream::pair()?;
    let mut queries = Default::default();
    let mut ran = false;
    let mut ready = true;
    assert!(
        dispatch(
            owner,
            p,
            &request,
            &mut ready,
            &mut queries,
            &socket,
            || {
                ran = true;
                interrupt()
            }
        )
        .is_err()
    );
    assert!(ran);
    drop(socket);
    assert_eq!(reader.read(&mut [0; 1])?, 0);
    Ok(())
}
