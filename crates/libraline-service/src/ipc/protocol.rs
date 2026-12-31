//! Strict newline JSON-RPC profile for the pinned client.
use anyhow::{Result, bail, ensure};
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Value, json};
use std::fmt;
struct Unique(Value);
impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Unique;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("unique JSON keys")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Unique, M::Error> {
                let mut out = serde_json::Map::new();
                while let Some((k, Unique(v))) = map.next_entry::<String, Unique>()? {
                    if out.insert(k, v).is_some() {
                        return Err(M::Error::custom("duplicate key"));
                    }
                }
                Ok(Unique(Value::Object(out)))
            }
            fn visit_seq<S: SeqAccess<'de>>(self, mut s: S) -> Result<Unique, S::Error> {
                let mut out = vec![];
                while let Some(Unique(v)) = s.next_element()? {
                    out.push(v)
                }
                Ok(Unique(Value::Array(out)))
            }
            fn visit_str<E>(self, s: &str) -> Result<Unique, E> {
                Ok(Unique(s.into()))
            }
            fn visit_i64<E>(self, n: i64) -> Result<Unique, E> {
                Ok(Unique(n.into()))
            }
            fn visit_u64<E>(self, n: u64) -> Result<Unique, E> {
                Ok(Unique(n.into()))
            }
            fn visit_bool<E>(self, b: bool) -> Result<Unique, E> {
                Ok(Unique(b.into()))
            }
            fn visit_unit<E>(self) -> Result<Unique, E> {
                Ok(Unique(Value::Null))
            }
        }
        d.deserialize_any(V)
    }
}
fn depth(v: &Value) -> usize {
    match v {
        Value::Array(a) => 1 + a.iter().map(depth).max().unwrap_or(0),
        Value::Object(o) => 1 + o.values().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rpc {
    jsonrpc: String,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}
// These two profiles are the minimal test client and the pinned local
// app-server. Never interpret arbitrary nested host metadata as authority.
fn capabilities() -> Value {
    json!({"elicitation":{"form":{},"url":{}},"experimental":{"codex/auth-change":{}},"extensions":{"codex/connection-lease":{}}})
}
fn client() -> Value {
    json!({"name":"codex-mcp-client","version":"0.180.0","title":"Codex"})
}
// Real model turns include additional host telemetry compared with direct
// app-server tool calls. Validate the pinned shape, then drop it before dispatch.
fn host_id(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        s.len() == 36
            && s.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            })
    })
}
fn turn_metadata(v: &Value) -> bool {
    v.as_object().is_some_and(|m| {
        m.iter().all(|(k, v)| match k.as_str() {
            "session_id" | "thread_id" | "turn_id" => host_id(v),
            "reasoning_effort" | "model" | "thread_source" | "turn_trigger" | "sandbox"
            | "sandbox_mode" | "codex_version" => v.as_str().is_some_and(|s| {
                !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control)
            }),
            "auto_review_enabled" | "node_repl_auto_review_required" | "node_repl_disabled" => {
                v.is_boolean()
            }
            "turn_started_at_unix_ms" => v.is_u64(),
            _ => false,
        })
    })
}
fn allowed_meta(method: &str, meta: &Value) -> bool {
    if method == "server/discover" {
        return *meta
            == json!({"io.modelcontextprotocol/clientCapabilities":capabilities(),"io.modelcontextprotocol/clientInfo":client(),"io.modelcontextprotocol/protocolVersion":"2026-07-28"});
    }
    meta.as_object().is_some_and(|m| {
        m.iter().all(|(k, v)| match k.as_str() {
            "progressToken" => v.is_string() || v.is_i64() || v.is_u64(),
            "threadId" | "sessionId" if method == "tools/call" => host_id(v),
            "itemId" | "windowId" | "callId" if method == "tools/call" => {
                v.as_str().is_some_and(|s| {
                    (1..=128).contains(&s.len())
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
                })
            }
            "x-codex-turn-metadata" if method == "tools/call" => turn_metadata(v),
            _ => false,
        })
    })
}
impl Rpc {
    pub(super) fn parse(bytes: &[u8]) -> Result<Self> {
        let Unique(value) = serde_json::from_slice(bytes)?;
        ensure!(
            value.is_object()
                && value.get("params").is_none_or(Value::is_object)
                && depth(&value) <= 12
                && value.get("id").is_none_or(|id| id.is_i64()
                    || id.is_u64()
                    || id.as_str().is_some_and(|s| serde_json::to_string(s)
                        .is_ok_and(|v| v.len() <= 2048 || value["method"] == "ping"))),
            "frame"
        );
        let mut rpc: Self = serde_json::from_value(value)?;
        ensure!(
            rpc.jsonrpc == "2.0"
                && (rpc.params.is_object() || rpc.params.is_null())
                && rpc
                    .params
                    .get("_meta")
                    .is_none_or(|m| allowed_meta(&rpc.method, m)),
            "protocol"
        );
        if rpc.method == "tools/call"
            && let Some(p) = rpc.params.as_object_mut()
        {
            p.remove("_meta");
        }
        Ok(rpc)
    }
    fn empty_params(&self) -> bool {
        self.params.is_null()
            || self
                .params
                .as_object()
                .is_some_and(|p| p.keys().all(|k| k == "_meta"))
    }
    fn result(&self, result: Value) -> Value {
        json!({"jsonrpc":"2.0","id":self.id,"result":result})
    }
    pub(super) fn discovery(&self) -> Option<Value> {
        (self.method=="server/discover" && self.id.is_some() && self.empty_params()).then(||json!({"jsonrpc":"2.0","id":self.id,"error":{"code":-32601,"message":"unsupported"}}))
    }
    pub(super) fn hello(&self) -> Result<Value> {
        let p = &self.params;
        ensure!(
            self.method == "initialize"
                && self.id.is_some()
                && p["protocolVersion"] == "2025-06-18"
                && (p["clientInfo"] == client()
                    || p["clientInfo"] == json!({"name":"codex-mcp-client","version":"0.180.0"}))
                && (p["capabilities"] == json!({}) || p["capabilities"] == capabilities()),
            "client version"
        );
        ensure!(
            p.as_object().unwrap().keys().all(|k| matches!(
                k.as_str(),
                "protocolVersion" | "clientInfo" | "capabilities" | "_meta"
            )),
            "unknown initialization fields"
        );
        Ok(self.result(json!({"protocolVersion":"2025-06-18","serverInfo":{"name":"libraline","version":"0.1.0"},"capabilities":{"tools":{}}})))
    }
    pub(super) fn submission(
        &self,
    ) -> Option<Result<libraline_core::collaboration::Submission, &'static str>> {
        use libraline_core::collaboration::Submission;
        if self.method != "tools/call"
            || self.id.is_none()
            || !self
                .params
                .as_object()?
                .keys()
                .all(|k| matches!(k.as_str(), "name" | "arguments" | "_meta"))
        {
            return None;
        }
        // Serde can also accept positional structs and externally tagged
        // unit variants. Only the exact published JSON shape is admissible.
        fn strict<T: serde::de::DeserializeOwned + serde::Serialize>(
            args: &Value,
        ) -> Result<T, &'static str> {
            let parsed: T = serde_json::from_value(args.clone()).map_err(|_| "INVALID_INPUT")?;
            if !args.is_object()
                || serde_json::to_value(&parsed).map_err(|_| "INVALID_INPUT")? != *args
            {
                return Err("INVALID_INPUT");
            }
            Ok(parsed)
        }
        let args = &self.params["arguments"];
        let parsed = match self.params["name"].as_str()? {
            "ll_block_append_child" => strict(args).map(Submission::Append),
            "ll_block_propose_patch" => strict(args).map(Submission::Propose),
            _ => return None,
        };
        Some(parsed)
    }
    pub(super) fn receipt(
        &self,
        result: Result<libraline_core::Id, &str>,
        view: &crate::query::View,
    ) -> Value {
        use libraline_core::collaboration::Submission;
        let data = result.and_then(|id| {
            let child = view
                .own
                .iter()
                .find(|c| c.id == id)
                .ok_or("NOT_FOUND_OR_FORBIDDEN")?;
            let (base, status) = match &child.submission {
                Submission::Append(a) => (a.expected_rev, "recorded"),
                Submission::Propose(p) => (
                    p.expected_rev,
                    if child.stale_at_commit {
                        "stale"
                    } else {
                        "pending"
                    },
                ),
            };
            Ok(json!({
                "id":child.id,"revision":child.revision,"task_block_id":child.task,
                "expected_rev":base,"status_at_commit":status,
                "op_id":child.submission.op(),"stale_at_commit":child.stale_at_commit
            }))
        });
        self.result(crate::query::response(data, None, view.stale()))
    }
    pub(super) fn dispatch(
        &self,
        ready: &mut bool,
        queries: &mut crate::query::Queries,
        view: &crate::query::View,
    ) -> Result<Option<Value>> {
        if self.id.is_none() {
            match self.method.as_str() {
                "notifications/initialized" if !*ready && self.empty_params() => *ready = true,
                "notifications/cancelled"
                    if *ready
                        && self.params.as_object().is_some_and(|p| {
                            p.keys()
                                .all(|k| matches!(k.as_str(), "requestId" | "reason" | "_meta"))
                                && p.get("requestId")
                                    .is_some_and(|i| i.is_string() || i.is_i64() || i.is_u64())
                                && p.get("reason").is_none_or(Value::is_string)
                        }) => {}
                _ => bail!("unexpected notification"),
            }
            return Ok(None);
        }
        ensure!(*ready, "not initialized");
        Ok(Some(match self.method.as_str() {
            "ping" if self.empty_params() => self.result(json!({})),
            "tools/list" if self.empty_params() => self.result(view.tools()),
            "tools/call"
                if self.params.as_object().is_some_and(|p| {
                    p.keys()
                        .all(|k| matches!(k.as_str(), "name" | "arguments" | "_meta"))
                        && p.get("name").is_some_and(Value::is_string)
                }) =>
            {
                let name = self.params["name"].as_str().unwrap();
                if !matches!(
                    name,
                    "ll_block_search" | "ll_block_get" | "ll_task_context" | "ll_memory_recall"
                ) {
                    json!({"jsonrpc":"2.0","id":self.id,"error":{"code":-32601,"message":"unsupported"}})
                } else {
                    self.result(queries.call(view, name, self.params["arguments"].clone()))
                }
            }
            _ => {
                json!({"jsonrpc":"2.0","id":self.id,"error":{"code":-32601,"message":"unsupported"}})
            }
        }))
    }
}

#[test]
fn reject_nested_impersonation() {
    let mut hello = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":client(),"capabilities":capabilities()}});
    assert!(
        Rpc::parse(hello.to_string().as_bytes())
            .unwrap()
            .hello()
            .is_ok()
    );
    hello["params"]["capabilities"]["actor"] = "forged".into();
    assert!(
        Rpc::parse(hello.to_string().as_bytes())
            .unwrap()
            .hello()
            .is_err()
    );
    let bad = json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{"_meta":{"actor":"forged"}}});
    assert!(Rpc::parse(bad.to_string().as_bytes()).is_err());
}

#[test]
fn live_turn_metadata_is_checked_and_discarded() {
    let id = "00000000-1111-2222-3333-444444444444";
    let mut call = json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"ll_task_context","arguments":{},"_meta":{
        "sessionId":id,"threadId":id,"callId":format!("call-{id}"),"itemId":"item_1","windowId":format!("{id}:0"),
        "x-codex-turn-metadata":{"session_id":id,"thread_id":id,"turn_id":id,"model":"sample","sandbox":"read-only","node_repl_disabled":true,"turn_started_at_unix_ms":1}
    }}});
    let parse = |v: &Value| Rpc::parse(v.to_string().as_bytes());
    assert!(parse(&call).unwrap().params.get("_meta").is_none());
    for (key, val) in [
        ("actor", json!("a")),
        ("repo", json!("x")),
        ("turn_id", json!("bad")),
        ("model", json!({"actor":"x"})),
        ("sandbox", json!("a".repeat(129))),
    ] {
        let mut bad = call.clone();
        bad["params"]["_meta"]["x-codex-turn-metadata"][key] = val;
        assert!(parse(&bad).is_err());
    }
    call["method"] = "tools/list".into();
    assert!(parse(&call).is_err());
}
