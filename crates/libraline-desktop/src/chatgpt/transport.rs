//! One private, ephemeral Codex App Server thread. No shell interpolation,
//! note files, project directory, API key handling or network listener.
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

type Outcome<T> = std::result::Result<T, &'static str>;
const OFFLINE: &str = "ChatGPT stopped responding. Check your connection.";
const UNSAFE: &str = "Could not start an isolated ChatGPT session.";
const FAILED: &str = "ChatGPT could not finish. Check your sign-in, model and usage limits.";
const BLOCK_INSTRUCTIONS: &str = concat!(
    "Answer the request in this outline block in the user's language unless asked otherwise. ",
    "Use only the supplied text. Do not use tools, access files, or claim actions outside this conversation. ",
    "Write directly as a Markdown outline without a preface. A simple answer can be one short paragraph. ",
    "For multiple points use one concise idea per bullet, starting with a dash and a space. ",
    "Indent supporting points by two spaces per level under their parent. ",
    "Use short Markdown headings only for distinct sections. Use inline Markdown for emphasis, code and links. ",
    "Put multi-line code in its own fenced block with a language. Prefer nested lists to tables. ",
    "Never wrap the whole answer in a Markdown fence, repeat the question, or add a ChatGPT tag."
);
const LIMIT: usize = 64 * 1024;
const FLAGS: &[&str] = &[
    "shell_tool",
    "unified_exec",
    "hooks",
    "apps",
    "plugins",
    "memories",
    "multi_agent",
    "multi_agent_v2",
    "shell_snapshot",
    "remote_plugin",
];

pub enum Event {
    Reset,
    Delta(String),
    Done(Outcome<String>),
}

type Request = (String, Sender<Event>);
pub struct Chat {
    requests: Sender<Request>,
    stop: Arc<AtomicBool>,
}
impl Drop for Chat {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
impl Chat {
    #[cfg(test)]
    pub fn fixture() -> Self {
        let (requests, inbox) = mpsc::channel::<Request>();
        let stop = Arc::new(AtomicBool::new(false));
        std::thread::spawn(move || {
            for (i, (msg, tx)) in inbox.into_iter().enumerate() {
                let _ = tx.send(Event::Delta("Partial".into()));
                let _ = tx.send(Event::Done(
                    if msg.starts_with("#chatgpt") || msg.contains("test-fail") {
                        Err(FAILED)
                    } else {
                        Ok(format!("Response {}\nSecond line", i + 1))
                    },
                ));
            }
        });
        Self { requests, stop }
    }

    pub fn start() -> Outcome<Self> {
        let (requests, inbox) = mpsc::channel::<Request>();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::Builder::new()
            .name("block-codex".into())
            .spawn(move || {
                let mut session = None;
                while let Ok((message, reply)) = inbox.recv_timeout(Duration::from_secs(600)) {
                    if flag.load(Ordering::Acquire) {
                        break;
                    }
                    let result = (|| {
                        if session.is_none() {
                            session = Some(Session::start(flag.clone())?);
                        }
                        session.as_mut().unwrap().ask(&message, &reply)
                    })();
                    let failed = result.is_err();
                    if reply.send(Event::Done(result)).is_err() || failed {
                        break;
                    }
                }
            })
            .map_err(|_| OFFLINE)?;
        Ok(Self { requests, stop })
    }
    pub fn send(&self, text: String) -> Outcome<Receiver<Event>> {
        let (tx, rx) = mpsc::channel();
        self.requests
            .send((text, tx))
            .map_err(|_| "Conversation expired. Start a new task.")?;
        Ok(rx)
    }
}

struct Server {
    child: Child,
    lines: Receiver<Value>,
    stop: Arc<AtomicBool>,
    deadline: Instant,
    serial: u64,
}
impl Drop for Server {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Server {
    fn launch(cwd: &Path, disabled: &[String], stop: Arc<AtomicBool>) -> Outcome<Self> {
        let exe = [
            "/opt/homebrew/bin/codex",
            "/usr/local/bin/codex",
            "/Applications/Codex.app/Contents/Resources/codex",
        ]
        .into_iter()
        .find(|s| Path::new(s).is_file())
        .ok_or("The local ChatGPT connection is unavailable.")?;
        let mut cmd = Command::new(exe);
        cmd.current_dir(cwd)
            .args([
                "app-server",
                "--stdio",
                "--forced-login-method",
                "chatgpt",
                "-c",
                "web_search=\"disabled\"",
                "-c",
                "project_doc_max_bytes=0",
                "-c",
                "notify=[]",
            ])
            .env_remove("OPENAI_API_KEY")
            .env_remove("CODEX_API_KEY")
            .env_remove("OPENAI_BASE_URL")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for name in FLAGS {
            cmd.arg("-c").arg(format!("features.{name}=false"));
        }
        for key in disabled {
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return Err(UNSAFE);
            }
            cmd.arg("-c")
                .arg(format!("mcp_servers.{key}.enabled=false"));
        }
        let mut child = cmd
            .spawn()
            .map_err(|_| "Unable to start the local ChatGPT connection.")?;
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let (tx, lines) = mpsc::sync_channel(32);
        let mut server = Self {
            child,
            lines,
            stop,
            deadline: Instant::now() + Duration::from_secs(40),
            serial: 0,
        };
        std::thread::Builder::new()
            .name("codex-events".into())
            .spawn(move || {
                let mut line = String::new();
                loop {
                    line.clear();
                    if stdout
                        .by_ref()
                        .take(4 * 1024 * 1024)
                        .read_line(&mut line)
                        .is_err()
                        || !line.ends_with('\n')
                    {
                        break;
                    }
                    let Ok(value) = serde_json::from_str(&line) else {
                        break;
                    };
                    if tx.send(value).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| OFFLINE)?;
        server.call(
            "initialize",
            json!({"clientInfo":{"name":"libraline","version":env!("CARGO_PKG_VERSION")}}),
        )?;
        server.send(json!({"method":"initialized"}))?;
        Ok(server)
    }
    fn send(&mut self, v: Value) -> Outcome<()> {
        if self.stop.load(Ordering::Acquire) {
            return Err(OFFLINE);
        }
        writeln!(self.child.stdin.as_mut().ok_or(OFFLINE)?, "{v}").map_err(|_| OFFLINE)
    }
    fn next(&self) -> Outcome<Value> {
        while Instant::now() < self.deadline && !self.stop.load(Ordering::Acquire) {
            match self.lines.recv_timeout(Duration::from_millis(100)) {
                Ok(v) if v.get("method").is_some() && v.get("id").is_some() => return Err(UNSAFE),
                Ok(v) => return Ok(v),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                _ => return Err(OFFLINE),
            }
        }
        Err(OFFLINE)
    }
    fn call(&mut self, method: &str, params: Value) -> Outcome<Value> {
        self.serial += 1;
        self.send(json!({"id":self.serial,"method":method,"params":params}))?;
        loop {
            let mut msg = self.next()?;
            if msg["id"] == self.serial {
                return msg.get_mut("result").map(Value::take).ok_or(FAILED);
            }
        }
    }
    // CLI config tables merge. An empty table does not disable configured servers.
    fn enabled_servers(&mut self) -> Outcome<Vec<String>> {
        let response = self.call("config/read", json!({"includeLayers":false}))?;
        let config = &response["config"];
        if !config.is_object()
            || FLAGS.iter().any(|name| {
                let flag = &config["features"][name];
                flag != false && flag["enabled"] != false
            })
        {
            return Err(UNSAFE);
        }
        let servers = &config["mcp_servers"];
        if servers.is_null() {
            return Ok(vec![]);
        }
        Ok(servers
            .as_object()
            .ok_or(UNSAFE)?
            .iter()
            .filter(|(_, v)| v["enabled"] != false)
            .map(|(k, _)| k.clone())
            .collect())
    }
}

struct Session {
    server: Server,
    id: String,
    _dir: tempfile::TempDir,
}
impl Session {
    fn start(stop: Arc<AtomicBool>) -> Outcome<Self> {
        let dir = tempfile::Builder::new()
            .prefix("libraline-codex-")
            .tempdir()
            .map_err(|_| OFFLINE)?;
        let cwd = dir.path().canonicalize().map_err(|_| OFFLINE)?;
        let mut server = Server::launch(&cwd, &[], stop.clone())?;
        let enabled = server.enabled_servers()?;
        if !enabled.is_empty() {
            drop(server);
            server = Server::launch(&cwd, &enabled, stop)?;
            if !server.enabled_servers()?.is_empty() {
                return Err(UNSAFE);
            }
        }
        if server.call("account/read", json!({"refreshToken":false}))?["account"]["type"]
            != "chatgpt"
        {
            return Err("Sign in with ChatGPT and try again.");
        }
        let started=server.call("thread/start",json!({
            "cwd":cwd,"ephemeral":true,"approvalPolicy":"never","sandbox":"read-only","modelProvider":"openai",
            "baseInstructions":BLOCK_INSTRUCTIONS
        }))?;
        if started["sandbox"]["type"] != "readOnly"
            || started["sandbox"]["networkAccess"] != false
            || started["approvalPolicy"] != "never"
            || started["modelProvider"] != "openai"
            || started["thread"]["ephemeral"] != true
            || started["instructionSources"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
        {
            return Err(UNSAFE);
        }
        let id = started["thread"]["id"].as_str().ok_or(OFFLINE)?.to_owned();
        let tools = server.call("mcpServerStatus/list", json!({"threadId":id}))?;
        if !tools["nextCursor"].is_null()
            || tools["data"]
                .as_array()
                .ok_or(UNSAFE)?
                .iter()
                .any(|s| !s["tools"].as_object().is_some_and(|t| t.is_empty()))
        {
            return Err(UNSAFE);
        }
        Ok(Self {
            server,
            id,
            _dir: dir,
        })
    }
    fn ask(&mut self, prompt: &str, reply: &Sender<Event>) -> Outcome<String> {
        self.server.deadline = Instant::now() + Duration::from_secs(300);
        let msg = self.server.call(
            "turn/start",
            json!({"threadId":self.id,"input":[{"type":"text","text":prompt,"text_elements":[]}]}),
        )?;
        let turn = msg["turn"]["id"].as_str().ok_or(FAILED)?;
        let mut output = Output::default();
        loop {
            let msg = self.server.next()?;
            if let Some(result) = output.accept(&msg, &self.id, turn, reply)? {
                return Ok(result);
            }
        }
    }
}

#[derive(Default)]
struct Output {
    bytes: usize,
    answer: Option<String>,
    commentary: bool,
}
impl Output {
    fn accept(
        &mut self,
        msg: &Value,
        thread: &str,
        turn: &str,
        reply: &Sender<Event>,
    ) -> Outcome<Option<String>> {
        let p = &msg["params"];
        if p["threadId"] != thread {
            return Ok(None);
        }
        match msg["method"].as_str() {
            Some("item/started") if p["turnId"] == turn && p["item"]["type"] == "agentMessage" => {
                let phase = &p["item"]["phase"];
                self.commentary = !phase.is_null() && phase != "final_answer";
                reply.send(Event::Reset).map_err(|_| OFFLINE)?;
            }
            Some("item/agentMessage/delta") if p["turnId"] == turn && !self.commentary => {
                let delta = p["delta"].as_str().ok_or(FAILED)?;
                self.bytes += delta.len();
                if self.bytes > LIMIT {
                    return Err("Answer too long. Ask for a shorter result.");
                }
                reply
                    .send(Event::Delta(delta.into()))
                    .map_err(|_| OFFLINE)?;
            }
            Some("item/completed") if p["turnId"] == turn => {
                let item = &p["item"];
                if item["type"] == "agentMessage"
                    && (item["phase"].is_null() || item["phase"] == "final_answer")
                {
                    let text = item["text"].as_str().ok_or(FAILED)?;
                    if text.len() > LIMIT {
                        return Err("Answer too long. Ask for a shorter result.");
                    }
                    self.answer = Some(text.replace("\r\n", "\n").replace('\r', "\n"));
                }
            }
            Some("turn/completed") if p["turn"]["id"] == turn => {
                if p["turn"]["status"] != "completed" {
                    return Err(FAILED);
                }
                return self
                    .answer
                    .take()
                    .filter(|s| !s.trim().is_empty())
                    .map(Some)
                    .ok_or("ChatGPT returned no answer.");
            }
            _ => (),
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn progress_is_replaced_by_answer_instead_of_prefixed() {
        let (tx, rx) = mpsc::channel();
        let mut output = Output::default();
        for (phase, value) in [("commentary", "Working"), ("final_answer", "Result")] {
            let start = json!({"method":"item/started","params":{"threadId":"a","turnId":"b","item":{"type":"agentMessage","phase":phase}}});
            output.accept(&start, "a", "b", &tx).unwrap();
            assert!(matches!(rx.try_recv(), Ok(Event::Reset)));
            let delta = json!({"method":"item/agentMessage/delta","params":{"threadId":"a","turnId":"b","delta":value}});
            output.accept(&delta, "a", "b", &tx).unwrap();
        }
        assert!(matches!(rx.try_recv(),Ok(Event::Delta(s)) if s=="Result"));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn only_the_matching_completed_answer_is_accepted() {
        let (tx, rx) = mpsc::channel();
        let mut out = Output::default();
        let delta = |thread: &str, turn: &str, text: &str| json!({"method":"item/agentMessage/delta","params":{"threadId":thread,"turnId":turn,"delta":text}});
        let answer = |phase: &str| json!({"method":"item/completed","params":{"threadId":"a","turnId":"b","item":{"type":"agentMessage","phase":phase,"text":"done"}}});
        let finish = |status: &str| json!({"method":"turn/completed","params":{"threadId":"a","turn":{"id":"b","status":status}}});
        for event in [
            delta("other", "b", "wrong"),
            delta("a", "old", "wrong"),
            delta("a", "b", "preview"),
            answer("commentary"),
        ] {
            assert_eq!(out.accept(&event, "a", "b", &tx), Ok(None));
        }
        assert!(matches!(rx.try_recv(),Ok(Event::Delta(s)) if s=="preview"));
        assert!(rx.try_recv().is_err());
        assert!(out.accept(&finish("completed"), "a", "b", &tx).is_err());
        for status in ["failed", "interrupted", "completed"] {
            let mut out = Output::default();
            assert_eq!(out.accept(&answer("final_answer"), "a", "b", &tx), Ok(None));
            let result = out.accept(&finish(status), "a", "b", &tx);
            if status == "completed" {
                assert_eq!(result, Ok(Some("done".to_string())))
            } else {
                assert!(result.is_err())
            }
        }
        assert!(
            out.accept(&delta("a", "b", &"x".repeat(LIMIT)), "a", "b", &tx)
                .is_err()
        );
    }

    #[test]
    #[ignore = "requires explicit approval for two synthetic Codex turns"]
    fn online_pair() {
        let chat = Chat::start().unwrap();
        for (i, request) in [
            "The fictional label is BLUEBIRD-72. Reply with the label only.",
            "Repeat the fictional label from my previous turn, nothing else.",
        ]
        .iter()
        .enumerate()
        {
            let rx = chat.send(request.to_string()).unwrap();
            let mut streamed = false;
            loop {
                match rx.recv_timeout(Duration::from_secs(320)).unwrap() {
                    Event::Reset => (),
                    Event::Delta(s) => streamed |= !s.is_empty(),
                    Event::Done(r) => {
                        let value = r.unwrap();
                        assert!(value.contains("BLUEBIRD-72"));
                        eprintln!("synthetic turn {} matched, stream={streamed}", i + 1);
                        break;
                    }
                }
            }
        }
    }
}
