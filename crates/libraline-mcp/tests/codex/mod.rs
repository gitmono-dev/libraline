use super::*;
impl Client {
    fn call(&mut self, id: u32, method: &str, params: Value) -> Value {
        self.send(json!({"id":id,"method":method,"params":params}));
        loop {
            let msg = self.recv();
            if msg["id"] == id {
                assert!(msg.get("result").is_some(), "host error");
                return msg["result"].clone();
            }
        }
    }
}
#[test]
#[ignore = "macOS local Codex 0.180.0 offline acceptance"]
fn pinned_hosts() {
    use std::fs;
    let s = setup();
    let mut hosts = Vec::new();
    for i in 0..2 {
        let home = tempfile::tempdir_in("/private/tmp").unwrap();
        let root = home.path();
        let mut c = Client::new(&s, |pair| {
            let desk = pair.path().canonicalize().unwrap();
            fs::copy(BIN, root.join("bridge")).unwrap();
            fs::create_dir(root.join(".codex")).unwrap();
            fs::write(root.join(".codex/config.toml"),format!("[mcp_servers.ll]\ncommand = \"{}/bridge\"\nargs = [\"serve\", \"{}\"]\nstartup_timeout_sec = 70\n",root.display(),desk.display())).unwrap();
            let policy = format!(
                r#"(version 1)(allow default)(deny network*)
                (allow network-outbound (remote unix-socket (subpath "{}")) (remote unix-socket (subpath "{}")))
                (deny file-read* file-write* (subpath "{}") (subpath "{}"))
                (deny file-write* (subpath "/private/tmp"))
                (allow file-write* (subpath "{}"))"#,
                desk.display(),
                root.display(),
                std::env::var("HOME").unwrap(),
                std::env::current_dir().unwrap().display(),
                root.display()
            );
            let mut cmd = Command::new("/usr/bin/sandbox-exec");
            cmd.args(["-p", &policy, "/opt/homebrew/bin/codex", "app-server"])
                .current_dir(root)
                .env_clear()
                .env("HOME", root)
                .env("CFFIXED_USER_HOME", root)
                .env("TMPDIR", root)
                .env("CODEX_HOME", root.join(".codex"))
                .env("PATH", "/opt/homebrew/bin:/usr/bin:/bin");
            cmd
        });
        let config = fs::read(root.join(".codex/config.toml")).unwrap();
        c.call(1,"initialize",json!({"clientInfo":{"name":"ll16","version":"0"},"capabilities":{"experimentalApi":true}}));
        c.send(json!({"method":"initialized"}));
        let started = c.call(
            2,
            "thread/start",
            json!({"cwd":root,"ephemeral":true,"approvalPolicy":"never","sandbox":"read-only"}),
        );
        let id = started["thread"]["id"].clone();
        if i == 0 {
            let (mut host, proof) = c.check();
            host.write_all(&proof).unwrap();
            wait(|| matches!(c.pair.stage(), Stage::Matched));
            let mut preview = c.pair.preview(s.doc, s.tasks[i]).unwrap();
            preview.toggle_write();
            c.pair.approve(preview).unwrap();
        } else {
            c.approve(&s, i);
        }
        hosts.push((c, id, home, config));
    }
    assert_ne!(hosts[0].1, hosts[1].1);
    for (i, (mut c, id, home, config)) in hosts.into_iter().enumerate() {
        let status = c.call(
            3,
            "mcpServerStatus/list",
            json!({"threadId":id,"serverName":"ll"}),
        );
        assert_eq!(status["data"][0]["name"], "ll");
        let tools = status["data"][0]["tools"].as_object().unwrap();
        assert_eq!(tools.len(), if i == 0 { 6 } else { 4 });
        let value=c.call(4,"mcpServer/tool/call",json!({"threadId":id,"server":"ll","tool":"ll_task_context","arguments":{"task_block_id":s.tasks[i]}}));
        let body: Value =
            serde_json::from_str(value["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(body["data"]["task"]["block_id"], json!(s.tasks[i]));
        assert!(!body.to_string().contains(s.tasks[1 - i].as_str()));
        if i == 0 {
            let data = &body["data"];
            let args = json!({"parent_block_id":s.tasks[i],"expected_rev":data["task"]["revision"],"kind":"question","text":"确认？","dependency_vector":data["dependency_vector"],"op_id":format!("{}test",data["op_prefix"].as_str().unwrap())});
            let r=c.call(5,"mcpServer/tool/call",json!({"threadId":id,"server":"ll","tool":"ll_block_append_child","arguments":args}));
            let receipt: Value =
                serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
            assert_eq!(receipt["ok"], true);
        }
        assert!(matches!(c.pair.stage(), Stage::Active));
        c.stop();
        assert_eq!(
            fs::read(home.path().join(".codex/config.toml")).unwrap(),
            config
        );
    }
    assert_eq!(s.service.history(None).unwrap().access.grants.len(), 2);
}
