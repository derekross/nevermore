//! A conversation with the assistant that stays open between questions and
//! streams its answer as it's written.
//!
//! - Claude Code: `claude -p --input-format stream-json --output-format
//!   stream-json`, one JSON message per line each way.
//! - OpenCode: the Agent Client Protocol (`opencode acp`), JSON-RPC over
//!   stdio; Nevermore's tools go in as an MCP server at `session/new`.
//!
//! Either way the model's only tools are Nevermore's (the same locked-down
//! setup as [`Core::ask_assistant`]), it runs in a private empty folder, and
//! the process ends when the conversation is dropped.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout};

use crate::ai::Backend;
use crate::assistant::tools;
use crate::mcp::{ASK_INSTRUCTIONS, Endpoint, OPENCODE_AGENT, SOCKET_ENV, TOKEN_ENV, write_private};
use crate::{Core, CoreError};

/// The longest a turn may go without a word from the model.
const QUIET_LIMIT: Duration = Duration::from_secs(180);

/// What happens during a turn, as it happens.
#[derive(Debug, Clone, PartialEq)]
pub enum AskEvent {
    /// More of the answer (Markdown).
    Text(String),
    /// The model is using one of Nevermore's tools (its name, unprefixed).
    Tool(String),
}

pub struct Conversation {
    backend: Backend,
    _child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    work: PathBuf,
    /// The end of what the program printed to stderr, for error messages.
    stderr: Arc<Mutex<String>>,
    acp: Option<Acp>,
    turns: usize,
    pub last_used: Instant,
}

struct Acp {
    session: String,
    next_id: u64,
}

impl Drop for Conversation {
    fn drop(&mut self) {
        // The process is killed with its handle (kill_on_drop).
        let _ = std::fs::remove_dir_all(&self.work);
    }
}

fn err(text: impl Into<String>) -> CoreError {
    CoreError::Publish(text.into())
}

/// A tool name without the runner's prefix.
fn tool_name(raw: &str) -> String {
    raw.trim_start_matches("mcp__nevermore__").trim_start_matches("nevermore_").to_string()
}

impl Core {
    /// Start a conversation with the assistant chosen in Settings.
    pub async fn open_conversation(&self, endpoint: &Endpoint, bridge: &[String]) -> Result<Conversation, CoreError> {
        let prefs = self.prefs().await;
        let backend = Backend::choose(&prefs.ai_backend, &prefs.ai_model).ok_or_else(|| {
            err("Lenore isn't set up yet. Install Claude Code or OpenCode, or pick one in Settings › Lenore.")
        })?;
        let (cmd, args) = bridge.split_first().ok_or_else(|| err("no bridge"))?;
        let work = endpoint.dir.join(format!("chat-{}", &crate::mcp::random_hex()[..8]));
        std::fs::create_dir_all(&work).map_err(|e| err(e.to_string()))?;
        let mut command = match &backend {
            Backend::Claude { model } => {
                let env = json!({ SOCKET_ENV: endpoint.socket, TOKEN_ENV: endpoint.token });
                let config = json!({ "mcpServers": { "nevermore": { "type": "stdio", "command": cmd, "args": args, "env": env } } });
                let path = work.join("mcp.json");
                write_private(&path, &config.to_string())?;
                let allowed: Vec<String> = tools().iter().map(|t| format!("mcp__nevermore__{}", t.name)).collect();
                let mut c = tokio::process::Command::new("claude");
                c.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"])
                    .args(["--include-partial-messages", "--strict-mcp-config", "--mcp-config"])
                    .arg(&path)
                    .args(["--tools", "", "--allowedTools", &allowed.join(",")])
                    .args(["--setting-sources", "", "--no-session-persistence"])
                    .args(["--append-system-prompt", ASK_INSTRUCTIONS]);
                if let Some(m) = model {
                    c.args(["--model", m]);
                }
                c
            }
            Backend::OpenCode { .. } => {
                // Only Nevermore's tools: no shell, files, web or subagents.
                let config = crate::mcp::opencode_config(true, json!({}));
                write_private(&work.join("opencode.json"), &config.to_string())?;
                let mut c = tokio::process::Command::new("opencode");
                c.arg("acp");
                c
            }
        };
        let mut conv = Conversation::spawn(backend.clone(), &mut command, work)?;
        if let Backend::OpenCode { model } = &backend {
            conv.acp_start(cmd, args, endpoint, model.as_deref()).await?;
        }
        Ok(conv)
    }
}

impl Conversation {
    fn spawn(backend: Backend, command: &mut tokio::process::Command, work: PathBuf) -> Result<Self, CoreError> {
        let mut child = command
            .current_dir(&work)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| err(format!("Couldn't start {}: {e}", backend.name())))?;
        let stdin = child.stdin.take().ok_or_else(|| err("no stdin"))?;
        let lines = BufReader::new(child.stdout.take().ok_or_else(|| err("no stdout"))?).lines();
        let stderr = Arc::new(Mutex::new(String::new()));
        if let Some(mut pipe) = child.stderr.take() {
            let keep = stderr.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                while let Ok(n) = pipe.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    if let Ok(mut s) = keep.lock() {
                        s.push_str(&String::from_utf8_lossy(&buf[..n]));
                        let cut = s.len().saturating_sub(2000);
                        if cut > 0 {
                            let at = (cut..=s.len()).find(|i| s.is_char_boundary(*i)).unwrap_or(s.len());
                            s.drain(..at);
                        }
                    }
                }
            });
        }
        Ok(Conversation {
            backend,
            _child: child,
            stdin,
            lines,
            work,
            stderr,
            acp: None,
            turns: 0,
            last_used: Instant::now(),
        })
    }

    pub fn backend_name(&self) -> &'static str {
        self.backend.name()
    }

    /// Whether this conversation still uses the assistant chosen now.
    pub fn is(&self, backend: &Backend) -> bool {
        std::mem::discriminant(&self.backend) == std::mem::discriminant(backend)
    }

    async fn write(&mut self, value: &Value) -> Result<(), CoreError> {
        let mut line = value.to_string();
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).await.map_err(|_| self.stopped())?;
        self.stdin.flush().await.map_err(|_| self.stopped())
    }

    /// The next line of output, or an error if the program went quiet or quit.
    async fn read(&mut self) -> Result<Value, CoreError> {
        loop {
            let line = tokio::time::timeout(QUIET_LIMIT, self.lines.next_line())
                .await
                .map_err(|_| err(format!("{} stopped responding", self.backend.name())))?
                .ok()
                .flatten()
                .ok_or_else(|| self.stopped())?;
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                return Ok(v);
            }
        }
    }

    fn stopped(&self) -> CoreError {
        let tail = self.stderr.lock().map(|s| s.trim().to_string()).unwrap_or_default();
        tracing::warn!("Lenore stopped: {}", crate::decks::clip(&tail, 400));
        let last = tail.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("");
        if last.is_empty() {
            err(format!("{} stopped", self.backend.name()))
        } else {
            err(format!("{} stopped: {}", self.backend.name(), crate::decks::clip(last, 200)))
        }
    }

    /// Ask one question; `on` sees the answer arrive. Earlier turns are part
    /// of the conversation, so follow-ups make sense.
    pub async fn ask(&mut self, question: &str, mut on: impl FnMut(AskEvent)) -> Result<(), CoreError> {
        let question: String = question.trim().chars().take(8000).collect();
        if question.is_empty() {
            return Err(err("Ask something"));
        }
        self.last_used = Instant::now();
        self.turns += 1;
        let result = if self.acp.is_some() {
            self.acp_ask(&question, &mut on).await
        } else {
            self.claude_ask(&question, &mut on).await
        };
        self.last_used = Instant::now();
        result
    }

    async fn claude_ask(&mut self, question: &str, on: &mut impl FnMut(AskEvent)) -> Result<(), CoreError> {
        self.write(&json!({ "type": "user", "message": { "role": "user", "content": question } })).await?;
        let mut wrote = false;
        loop {
            let v = self.read().await?;
            match v.get("type").and_then(Value::as_str) {
                Some("system") if v.get("subtype").and_then(Value::as_str) == Some("init") => {
                    // The tool bridge has started: its token needn't stay on disk.
                    let _ = std::fs::remove_file(self.work.join("mcp.json"));
                }
                Some("stream_event") => {
                    let e = &v["event"];
                    match e.get("type").and_then(Value::as_str) {
                        Some("content_block_start") => match e.pointer("/content_block/type").and_then(Value::as_str) {
                            Some("tool_use") => {
                                let name = e.pointer("/content_block/name").and_then(Value::as_str).unwrap_or("");
                                on(AskEvent::Tool(tool_name(name)));
                            }
                            Some("text") if wrote => on(AskEvent::Text("\n\n".into())),
                            _ => {}
                        },
                        Some("content_block_delta")
                            if e.pointer("/delta/type").and_then(Value::as_str) == Some("text_delta") =>
                        {
                            if let Some(t) = e.pointer("/delta/text").and_then(Value::as_str) {
                                wrote = true;
                                on(AskEvent::Text(t.to_string()));
                            }
                        }
                        _ => {}
                    }
                }
                Some("result") => {
                    if v.get("is_error").and_then(Value::as_bool) == Some(true) {
                        let why = v.get("result").and_then(Value::as_str).unwrap_or("something went wrong");
                        return Err(err(format!("{}: {}", self.backend.name(), crate::decks::clip(why, 300))));
                    }
                    // Nothing streamed (rare): the whole answer is here.
                    if !wrote && let Some(r) = v.get("result").and_then(Value::as_str) {
                        on(AskEvent::Text(r.to_string()));
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
    }

    // ---- Agent Client Protocol (OpenCode)

    async fn acp_call(
        &mut self,
        method: &str,
        params: Value,
        on: &mut impl FnMut(AskEvent),
    ) -> Result<Value, CoreError> {
        let id = {
            let acp = self.acp.get_or_insert(Acp { session: String::new(), next_id: 1 });
            acp.next_id += 1;
            acp.next_id
        };
        self.write(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).await?;
        loop {
            let v = self.read().await?;
            let method_in = v.get("method").and_then(Value::as_str).map(str::to_string);
            match (method_in, v.get("id")) {
                // Our answer.
                (None, Some(rid)) if rid.as_u64() == Some(id) => {
                    if let Some(e) = v.get("error") {
                        let msg = e.get("message").and_then(Value::as_str).unwrap_or("error");
                        return Err(err(format!("{}: {}", self.backend.name(), crate::decks::clip(msg, 300))));
                    }
                    return Ok(v.get("result").cloned().unwrap_or(Value::Null));
                }
                // The agent asks us something.
                (Some(m), Some(rid)) => {
                    let rid = rid.clone();
                    let reply = self.acp_answer(&m, &v["params"]);
                    let msg = match reply {
                        Ok(r) => json!({ "jsonrpc": "2.0", "id": rid, "result": r }),
                        Err((code, text)) => {
                            json!({ "jsonrpc": "2.0", "id": rid, "error": { "code": code, "message": text } })
                        }
                    };
                    self.write(&msg).await?;
                }
                // Progress.
                (Some(m), None) if m == "session/update" => {
                    let u = &v["params"]["update"];
                    match u.get("sessionUpdate").and_then(Value::as_str) {
                        Some("agent_message_chunk") => {
                            if let Some(t) = u.pointer("/content/text").and_then(Value::as_str) {
                                on(AskEvent::Text(t.to_string()));
                            }
                        }
                        Some("tool_call") => {
                            let title = u.get("title").and_then(Value::as_str).unwrap_or("");
                            on(AskEvent::Tool(tool_name(title)));
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// Requests from the agent: no files, no terminal; permission only for
    /// Nevermore's own tools.
    fn acp_answer(&self, method: &str, params: &Value) -> Result<Value, (i64, &'static str)> {
        match method {
            "session/request_permission" => {
                let call = &params["toolCall"];
                let title = call.get("title").and_then(Value::as_str).unwrap_or("");
                let ours = title.starts_with("nevermore_")
                    && tools().iter().any(|t| t.name == tool_name(title).split_whitespace().next().unwrap_or(""));
                let want = if ours { "allow_once" } else { "reject_once" };
                let option = params["options"]
                    .as_array()
                    .and_then(|o| o.iter().find(|o| o.get("kind").and_then(Value::as_str) == Some(want)))
                    .and_then(|o| o.get("optionId").cloned());
                Ok(match option {
                    Some(id) => json!({ "outcome": { "outcome": "selected", "optionId": id } }),
                    None => json!({ "outcome": { "outcome": "cancelled" } }),
                })
            }
            _ => Err((-32601, "not available")),
        }
    }

    async fn acp_start(
        &mut self,
        cmd: &str,
        args: &[String],
        endpoint: &Endpoint,
        model: Option<&str>,
    ) -> Result<(), CoreError> {
        let mut quiet = |_: AskEvent| {};
        let init = json!({
            "protocolVersion": 1,
            "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
            "clientInfo": { "name": "nevermore", "version": env!("CARGO_PKG_VERSION") }
        });
        self.acp_call("initialize", init, &mut quiet).await?;
        let env = json!([
            { "name": SOCKET_ENV, "value": endpoint.socket.to_string_lossy() },
            { "name": TOKEN_ENV, "value": endpoint.token },
        ]);
        let new = json!({
            "cwd": self.work.to_string_lossy(),
            "mcpServers": [{ "name": "nevermore", "command": cmd, "args": args, "env": env }]
        });
        let session = self.acp_call("session/new", new, &mut quiet).await?;
        let id = session.get("sessionId").and_then(Value::as_str).ok_or_else(|| err("no session"))?.to_string();
        if let Some(acp) = self.acp.as_mut() {
            acp.session = id.clone();
        }
        // The session must run as our own agent (the only one whose rules
        // the user's OpenCode config can't loosen): if it didn't start as
        // it, switch; if that can't be done, don't go on.
        let mode = session
            .get("configOptions")
            .and_then(Value::as_array)
            .and_then(|o| o.iter().find(|c| c.get("id").and_then(Value::as_str) == Some("mode")))
            .and_then(|c| c.get("currentValue"))
            .and_then(Value::as_str);
        if mode != Some(OPENCODE_AGENT) {
            let set = json!({ "sessionId": id, "configId": "mode", "value": OPENCODE_AGENT });
            self.acp_call("session/set_config_option", set, &mut quiet).await.map_err(|e| {
                err(format!("OpenCode didn't start with Nevermore's restricted agent, so Lenore won't use it ({e})"))
            })?;
        }
        if let Some(m) = model {
            let set = json!({ "sessionId": id, "configId": "model", "value": m });
            self.acp_call("session/set_config_option", set, &mut quiet).await?;
        }
        Ok(())
    }

    async fn acp_ask(&mut self, question: &str, on: &mut impl FnMut(AskEvent)) -> Result<(), CoreError> {
        let session = self.acp.as_ref().map(|a| a.session.clone()).unwrap_or_default();
        // ACP has no system prompt: the instructions lead the first turn.
        let text = if self.turns == 1 {
            format!("{ASK_INSTRUCTIONS}\n\nThe user asks:\n{question}")
        } else {
            question.to_string()
        };
        let params = json!({ "sessionId": session, "prompt": [{ "type": "text", "text": text }] });
        self.acp_call("session/prompt", params, on).await.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pretend ACP agent: answers in order, asks permission for one tool
    /// it may use and one it may not, and streams a two-part answer.
    #[cfg(unix)]
    #[tokio::test]
    async fn acp_conversation_streams_and_guards_permissions() {
        let work = std::env::temp_dir().join(format!("nm-acp-test-{}", std::process::id()));
        std::fs::create_dir_all(&work).unwrap();
        let log = work.join("from-client.jsonl");
        let script = format!(
            r#"read -r a; printf "%s\n" "$a" >> {log}
echo '{{"jsonrpc":"2.0","id":2,"result":{{"protocolVersion":1}}}}'
read -r a; printf "%s\n" "$a" >> {log}
echo '{{"jsonrpc":"2.0","id":3,"result":{{"sessionId":"s1","configOptions":[{{"id":"mode","currentValue":"build"}}]}}}}'
read -r a; printf "%s\n" "$a" >> {log}
echo '{{"jsonrpc":"2.0","id":4,"result":{{}}}}'
read -r a; printf "%s\n" "$a" >> {log}
echo '{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"s1","update":{{"sessionUpdate":"tool_call","toolCallId":"t1","title":"nevermore_search_notes","status":"pending"}}}}}}'
echo '{{"jsonrpc":"2.0","id":"p1","method":"session/request_permission","params":{{"sessionId":"s1","toolCall":{{"toolCallId":"t1","title":"nevermore_search_notes"}},"options":[{{"optionId":"yes","name":"Allow","kind":"allow_once"}},{{"optionId":"no","name":"Reject","kind":"reject_once"}}]}}}}'
read -r a; printf "%s\n" "$a" >> {log}
echo '{{"jsonrpc":"2.0","id":"p2","method":"session/request_permission","params":{{"sessionId":"s1","toolCall":{{"toolCallId":"t2","title":"bash"}},"options":[{{"optionId":"yes","name":"Allow","kind":"allow_once"}},{{"optionId":"no","name":"Reject","kind":"reject_once"}}]}}}}'
read -r a; printf "%s\n" "$a" >> {log}
echo '{{"jsonrpc":"2.0","id":"f1","method":"fs/read_text_file","params":{{"sessionId":"s1","path":"/etc/passwd"}}}}'
read -r a; printf "%s\n" "$a" >> {log}
echo '{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"s1","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"Mara posted "}}}}}}}}'
echo '{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"s1","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"about relays."}}}}}}}}'
echo '{{"jsonrpc":"2.0","id":5,"result":{{"stopReason":"end_turn"}}}}'
sleep 5
"#,
            log = log.display()
        );
        let mut cmd = tokio::process::Command::new("sh");
        cmd.arg("-c").arg(script);
        let mut conv = Conversation::spawn(Backend::OpenCode { model: None }, &mut cmd, work.clone()).unwrap();
        let ep = Endpoint { socket: work.join("tools.sock"), token: "secret-token".into(), dir: work.clone() };
        conv.acp_start("/usr/bin/nevermore", &["--mcp-bridge".into()], &ep, None).await.unwrap();
        let mut seen = Vec::new();
        conv.ask("What did Mara post?", |e| seen.push(e)).await.unwrap();
        assert_eq!(
            seen,
            vec![
                AskEvent::Tool("search_notes".into()),
                AskEvent::Text("Mara posted ".into()),
                AskEvent::Text("about relays.".into())
            ]
        );
        let sent: Vec<Value> =
            std::fs::read_to_string(&log).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(sent[0]["method"], "initialize");
        assert_eq!(sent[0]["params"]["clientCapabilities"]["terminal"], false);
        assert_eq!(sent[1]["method"], "session/new");
        let server = &sent[1]["params"]["mcpServers"][0];
        assert_eq!(server["args"], json!(["--mcp-bridge"]));
        assert!(server["env"].as_array().unwrap().iter().any(|e| e["value"] == "secret-token"));
        // The session started as another agent: it's moved to ours first.
        assert_eq!(sent[2]["method"], "session/set_config_option");
        assert_eq!(sent[2]["params"]["configId"], "mode");
        assert_eq!(sent[2]["params"]["value"], OPENCODE_AGENT);
        assert_eq!(sent[3]["method"], "session/prompt");
        let prompt = sent[3]["params"]["prompt"][0]["text"].as_str().unwrap();
        assert!(prompt.starts_with(ASK_INSTRUCTIONS) && prompt.ends_with("What did Mara post?"));
        assert_eq!(sent[4]["result"]["outcome"]["optionId"], "yes", "Nevermore's own tool is allowed");
        assert_eq!(sent[5]["result"]["outcome"]["optionId"], "no", "anything else is refused");
        assert!(sent[6]["error"].is_object(), "no file reading");
        drop(conv);
        assert!(!work.exists(), "the private folder goes with the conversation");
    }

    #[test]
    fn tool_names_lose_their_prefix() {
        assert_eq!(tool_name("mcp__nevermore__search_notes"), "search_notes");
        assert_eq!(tool_name("nevermore_find_people"), "find_people");
    }
}
