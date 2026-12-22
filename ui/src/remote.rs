//! Companion client for the Rune desktop app's phone server. A single worker thread owns all
//! network I/O: pairing, periodic session list and open-task polling, launching tasks, sending
//! follow-ups and stopping the current turn. Events are delivered to the UI through a channel
//! and Rune's waker.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use rune::Waker;
use serde_json::{Value, json};

use crate::http::{self, BaseUrl};

const POLL: Duration = Duration::from_millis(650);
const RETRY: Duration = Duration::from_millis(1600);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionSummary {
    pub id: String,
    pub title: String,
    pub preview: String,
    pub updated_at: String,
    pub created_at: String,
    pub pinned: bool,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub folder: Option<String>,
    pub message_count: usize,
    pub busy: bool,
    pub streaming: bool,
    pub last_role: Option<String>,
    pub error: Option<String>,
    pub agent: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteInfo {
    pub name: String,
    pub version: String,
    pub engine_state: String,
    pub model: Option<String>,
    pub model_label: Option<String>,
    pub busy: bool,
    pub agent: bool,
    pub tuning: bool,
    pub engine_error: Option<String>,
    pub projects: Vec<Project>,
    pub folders: Vec<String>,
    pub revision: i64,
    pub sessions: Vec<SessionSummary>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub phase: Option<String>,
    pub tool_id: Option<String>,
    pub elapsed: Option<f64>,
    pub interrupted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolActivity {
    pub id: String,
    pub server_name: Option<String>,
    pub tool_name: String,
    pub state: String,
    pub arguments: Option<String>,
    pub result: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteMessage {
    pub id: String,
    pub role: String,
    pub content: String,
    pub thinking: String,
    pub streaming: bool,
    pub error: Option<String>,
    pub stats: Option<Value>,
    pub plan: bool,
    pub interrupted: bool,
    pub parts: Vec<Part>,
    pub tool_activities: Vec<ToolActivity>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionDetail {
    pub id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub folder: Option<String>,
    pub updated_at: String,
    pub busy: bool,
    pub streaming_message: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub messages: Vec<RemoteMessage>,
}

fn text_of(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_string()
}

fn opt_text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn parse_project(v: &Value) -> Project {
    Project {
        id: text_of(v.get("id")),
        name: text_of(v.get("name")),
    }
}

fn parse_session(v: &Value) -> SessionSummary {
    SessionSummary {
        id: text_of(v.get("id")),
        title: text_of(v.get("title")),
        preview: text_of(v.get("preview")),
        updated_at: text_of(v.get("updated_at")),
        created_at: text_of(v.get("created_at")),
        pinned: v.get("pinned").and_then(Value::as_bool).unwrap_or(false),
        project_id: opt_text(v.get("project_id")),
        project_name: opt_text(v.get("project_name")),
        folder: opt_text(v.get("folder")),
        message_count: v.get("message_count").and_then(Value::as_u64).unwrap_or(0) as usize,
        busy: v.get("busy").and_then(Value::as_bool).unwrap_or(false),
        streaming: v.get("streaming").and_then(Value::as_bool).unwrap_or(false),
        last_role: opt_text(v.get("last_role")),
        error: opt_text(v.get("error")),
        agent: v.get("agent").and_then(Value::as_bool).unwrap_or(true),
    }
}

pub fn parse_sessions(value: &Value) -> Result<RemoteInfo, String> {
    if let Some(e) = value.get("error").and_then(Value::as_str) {
        return Err(e.to_string());
    }
    let server = value.get("server").cloned().unwrap_or(Value::Null);
    let engine = value.get("engine").cloned().unwrap_or(Value::Null);
    let projects = value
        .get("projects")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(parse_project).collect())
        .unwrap_or_default();
    let folders = value
        .get("folders")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let sessions = value
        .get("sessions")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(parse_session).collect())
        .unwrap_or_default();
    Ok(RemoteInfo {
        name: opt_text(server.get("name")).unwrap_or_else(|| "Rune".into()),
        version: text_of(server.get("version")),
        engine_state: text_of(engine.get("state")),
        model: opt_text(engine.get("model")),
        model_label: opt_text(engine.get("model_label")),
        busy: engine.get("busy").and_then(Value::as_bool).unwrap_or(false),
        agent: engine
            .get("agent")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        tuning: engine
            .get("tuning")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        engine_error: opt_text(engine.get("error")),
        projects,
        folders,
        revision: value.get("revision").and_then(Value::as_i64).unwrap_or(0),
        sessions,
    })
}

fn parse_message(v: &Value) -> RemoteMessage {
    let parts = v
        .get("parts")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|p| Part {
                    id: text_of(p.get("id")),
                    kind: text_of(p.get("kind")),
                    text: text_of(p.get("text")),
                    phase: opt_text(p.get("phase")),
                    tool_id: opt_text(p.get("tool_id")),
                    elapsed: p.get("elapsed").and_then(Value::as_f64),
                    interrupted: p
                        .get("interrupted")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default();
    let tool_activities = v
        .get("tool_activities")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|a| ToolActivity {
                    id: text_of(a.get("id")),
                    server_name: opt_text(a.get("serverName")),
                    tool_name: text_of(a.get("toolName")),
                    state: text_of(a.get("state")),
                    arguments: opt_text(a.get("arguments")),
                    result: opt_text(a.get("result")),
                })
                .collect()
        })
        .unwrap_or_default();
    RemoteMessage {
        id: text_of(v.get("id")),
        role: text_of(v.get("role")),
        content: text_of(v.get("content")),
        thinking: text_of(v.get("thinking")),
        streaming: v.get("streaming").and_then(Value::as_bool).unwrap_or(false),
        error: opt_text(v.get("error")),
        stats: v.get("stats").cloned().filter(|s| !s.is_null()),
        plan: v.get("plan").and_then(Value::as_bool).unwrap_or(false),
        interrupted: v
            .get("interrupted")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        parts,
        tool_activities,
    }
}

pub fn parse_session_detail(value: &Value) -> Result<SessionDetail, String> {
    if let Some(e) = value.get("error").and_then(Value::as_str) {
        return Err(e.to_string());
    }
    let s = value
        .get("session")
        .ok_or_else(|| "Session absente".to_string())?;
    let messages = s
        .get("messages")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(parse_message).collect())
        .unwrap_or_default();
    Ok(SessionDetail {
        id: text_of(s.get("id")),
        title: text_of(s.get("title")),
        project_id: opt_text(s.get("project_id")),
        folder: opt_text(s.get("folder")),
        updated_at: text_of(s.get("updated_at")),
        busy: s.get("busy").and_then(Value::as_bool).unwrap_or(false),
        streaming_message: opt_text(s.get("streaming_message")),
        status: text_of(s.get("status")),
        error: opt_text(s.get("error")),
        messages,
    })
}

pub enum RemoteCommand {
    Connect {
        url: String,
        code: Option<String>,
        token: Option<String>,
    },
    Reconnect,
    Disconnect,
    Refresh,
    Open(String),
    CloseSession,
    Create {
        prompt: String,
        mode: String,
        folder: Option<String>,
        project_id: Option<String>,
    },
    Send {
        session_id: String,
        prompt: String,
        mode: String,
    },
    Stop {
        session_id: String,
    },
    #[allow(dead_code)]
    Shutdown,
}

#[derive(Clone, Debug)]
pub enum RemoteEvent {
    Paired {
        url: String,
        token: String,
    },
    Connection {
        connected: bool,
        error: Option<String>,
        reconnecting: bool,
    },
    Sessions(RemoteInfo),
    Session {
        id: String,
        detail: SessionDetail,
    },
    Created {
        id: String,
    },
    ActionDone(String),
    ActionError(String),
    Disconnected,
}

pub struct RemoteHandle {
    pub tx: Sender<RemoteCommand>,
    pub rx: Receiver<RemoteEvent>,
}

pub fn spawn(waker: Waker) -> RemoteHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("rune-remote".into())
        .spawn(move || worker(cmd_rx, ev_tx, waker))
        .ok();
    RemoteHandle {
        tx: cmd_tx,
        rx: ev_rx,
    }
}

struct Connection {
    base: BaseUrl,
    token: String,
    open: Option<String>,
    last_sessions: Option<String>,
    last_detail: Option<String>,
    failures: u32,
    connected: bool,
    next_poll: Instant,
    force: bool,
}

fn emit(tx: &Sender<RemoteEvent>, waker: &Waker, event: RemoteEvent) {
    if tx.send(event).is_ok() {
        waker();
    }
}

fn poll_connection(
    c: &mut Connection,
    tx: &Sender<RemoteEvent>,
    waker: &Waker,
    now: Instant,
) -> bool {
    if !c.force && now < c.next_poll {
        return false;
    }
    c.force = false;
    let list = http::request(&c.base, "GET", "/api/sessions", Some(&c.token), None);
    let list = match list {
        Ok(r) if r.ok() => r,
        Ok(r) => {
            c.failures += 1;
            c.next_poll = Instant::now() + RETRY;
            let error = r.describe_error();
            if c.connected || c.failures == 1 {
                emit(
                    tx,
                    waker,
                    RemoteEvent::Connection {
                        connected: false,
                        error: Some(error),
                        reconnecting: true,
                    },
                );
            }
            c.connected = false;
            return false;
        }
        Err(e) => {
            c.failures += 1;
            c.next_poll = Instant::now() + RETRY;
            if c.connected || c.failures == 1 {
                emit(
                    tx,
                    waker,
                    RemoteEvent::Connection {
                        connected: false,
                        error: Some(e),
                        reconnecting: true,
                    },
                );
            }
            c.connected = false;
            return false;
        }
    };
    if !c.connected || c.failures > 0 {
        c.connected = true;
        c.failures = 0;
        emit(
            tx,
            waker,
            RemoteEvent::Connection {
                connected: true,
                error: None,
                reconnecting: false,
            },
        );
    }
    let raw = serde_json::to_string(&list.body).unwrap_or_default();
    if c.last_sessions.as_deref() != Some(raw.as_str()) {
        c.last_sessions = Some(raw);
        match parse_sessions(&list.body) {
            Ok(info) => emit(tx, waker, RemoteEvent::Sessions(info)),
            Err(e) => emit(
                tx,
                waker,
                RemoteEvent::ActionError(format!("Liste des tâches illisible : {e}")),
            ),
        }
    }
    if let Some(id) = c.open.clone() {
        let path = format!("/api/session/{}", http::encode_segment(&id));
        match http::request(&c.base, "GET", &path, Some(&c.token), None) {
            Ok(r) if r.ok() => {
                let raw = serde_json::to_string(&r.body).unwrap_or_default();
                if c.last_detail.as_deref() != Some(raw.as_str()) {
                    c.last_detail = Some(raw);
                    match parse_session_detail(&r.body) {
                        Ok(detail) => emit(tx, waker, RemoteEvent::Session { id, detail }),
                        Err(e) => emit(
                            tx,
                            waker,
                            RemoteEvent::ActionError(format!("Tâche illisible : {e}")),
                        ),
                    }
                }
            }
            Ok(r) => {
                let error = r.describe_error();
                c.open = None;
                emit(tx, waker, RemoteEvent::ActionError(error));
            }
            Err(e) => emit(tx, waker, RemoteEvent::ActionError(e)),
        }
    }
    c.next_poll = Instant::now() + POLL;
    true
}

fn worker(commands: Receiver<RemoteCommand>, events: Sender<RemoteEvent>, waker: Waker) {
    let mut connection: Option<Connection> = None;
    loop {
        let wait = Duration::from_millis(120);
        match commands.recv_timeout(wait) {
            Ok(RemoteCommand::Shutdown) => break,
            Ok(command) => match command {
                RemoteCommand::Connect { url, code, token } => {
                    connection = None;
                    let base = match http::parse_base_url(&url) {
                        Ok(b) => b,
                        Err(e) => {
                            emit(&events, &waker, RemoteEvent::ActionError(e));
                            continue;
                        }
                    };
                    let code = code.unwrap_or_default();
                    let token = if !code.trim().is_empty() {
                        let res = http::request(
                            &base,
                            "POST",
                            "/api/pair",
                            None,
                            Some(&json!({"code": code.trim(), "client": "Rune Android"})),
                        );
                        match res {
                            Ok(r) if r.ok() => {
                                let Some(t) = r
                                    .body
                                    .get("token")
                                    .and_then(Value::as_str)
                                    .filter(|t| !t.is_empty())
                                else {
                                    emit(
                                        &events,
                                        &waker,
                                        RemoteEvent::ActionError(
                                            "Réponse d’appairage invalide".into(),
                                        ),
                                    );
                                    continue;
                                };
                                let t = t.to_string();
                                emit(
                                    &events,
                                    &waker,
                                    RemoteEvent::Paired {
                                        url: base.text.clone(),
                                        token: t.clone(),
                                    },
                                );
                                t
                            }
                            Ok(r) => {
                                emit(
                                    &events,
                                    &waker,
                                    RemoteEvent::ActionError(r.describe_error()),
                                );
                                continue;
                            }
                            Err(e) => {
                                emit(&events, &waker, RemoteEvent::ActionError(e));
                                continue;
                            }
                        }
                    } else {
                        match token.filter(|t| !t.is_empty()) {
                            Some(t) => t,
                            None => {
                                emit(
                                    &events,
                                    &waker,
                                    RemoteEvent::ActionError(
                                        "Saisissez le code d’appairage affiché sur le PC".into(),
                                    ),
                                );
                                continue;
                            }
                        }
                    };
                    let verify =
                        match http::request(&base, "GET", "/api/sessions", Some(&token), None) {
                            Ok(r) if r.ok() => r,
                            Ok(r) => {
                                emit(
                                    &events,
                                    &waker,
                                    RemoteEvent::ActionError(r.describe_error()),
                                );
                                continue;
                            }
                            Err(e) => {
                                emit(&events, &waker, RemoteEvent::ActionError(e));
                                continue;
                            }
                        };
                    let mut c = Connection {
                        base,
                        token,
                        open: None,
                        last_sessions: None,
                        last_detail: None,
                        failures: 0,
                        connected: false,
                        next_poll: Instant::now(),
                        force: true,
                    };
                    // Deliver the verified list immediately, then enter polling.
                    let raw = serde_json::to_string(&verify.body).unwrap_or_default();
                    c.last_sessions = Some(raw);
                    c.connected = true;
                    emit(
                        &events,
                        &waker,
                        RemoteEvent::Connection {
                            connected: true,
                            error: None,
                            reconnecting: false,
                        },
                    );
                    match parse_sessions(&verify.body) {
                        Ok(info) => emit(&events, &waker, RemoteEvent::Sessions(info)),
                        Err(e) => emit(
                            &events,
                            &waker,
                            RemoteEvent::ActionError(format!("Liste des tâches illisible : {e}")),
                        ),
                    }
                    c.next_poll = Instant::now() + POLL;
                    connection = Some(c);
                }
                RemoteCommand::Reconnect => {
                    if let Some(c) = connection.as_mut() {
                        c.force = true;
                        c.failures = 0;
                        c.next_poll = Instant::now();
                    } else {
                        emit(
                            &events,
                            &waker,
                            RemoteEvent::ActionError("Aucune connexion enregistrée".into()),
                        );
                    }
                }
                RemoteCommand::Disconnect => {
                    connection = None;
                    emit(&events, &waker, RemoteEvent::Disconnected);
                }
                RemoteCommand::Refresh => {
                    if let Some(c) = connection.as_mut() {
                        c.force = true;
                        c.next_poll = Instant::now();
                    }
                }
                RemoteCommand::Open(id) => {
                    if let Some(c) = connection.as_mut() {
                        if c.open.as_deref() != Some(id.as_str()) {
                            c.open = Some(id);
                            c.last_detail = None;
                            c.force = true;
                            c.next_poll = Instant::now();
                        }
                    } else {
                        emit(
                            &events,
                            &waker,
                            RemoteEvent::ActionError("Connexion au PC requise".into()),
                        );
                    }
                }
                RemoteCommand::CloseSession => {
                    if let Some(c) = connection.as_mut() {
                        c.open = None;
                        c.last_detail = None;
                    }
                }
                RemoteCommand::Create {
                    prompt,
                    mode,
                    folder,
                    project_id,
                } => {
                    let Some(c) = connection.as_mut() else {
                        emit(
                            &events,
                            &waker,
                            RemoteEvent::ActionError("Connexion au PC requise".into()),
                        );
                        continue;
                    };
                    let body = json!({"prompt": prompt, "mode": mode, "folder": folder, "project_id": project_id});
                    match http::request(
                        &c.base,
                        "POST",
                        "/api/sessions",
                        Some(&c.token),
                        Some(&body),
                    ) {
                        Ok(r) if r.ok() => {
                            if let Some(id) = r.body.get("session_id").and_then(Value::as_str) {
                                c.open = Some(id.to_string());
                                c.last_detail = None;
                                c.last_sessions = None;
                                c.force = true;
                                c.next_poll = Instant::now();
                                emit(&events, &waker, RemoteEvent::Created { id: id.to_string() });
                            } else {
                                emit(
                                    &events,
                                    &waker,
                                    RemoteEvent::ActionError("Réponse du PC invalide".into()),
                                );
                            }
                        }
                        Ok(r) => emit(
                            &events,
                            &waker,
                            RemoteEvent::ActionError(r.describe_error()),
                        ),
                        Err(e) => emit(&events, &waker, RemoteEvent::ActionError(e)),
                    }
                }
                RemoteCommand::Send {
                    session_id,
                    prompt,
                    mode,
                } => {
                    let Some(c) = connection.as_mut() else {
                        emit(
                            &events,
                            &waker,
                            RemoteEvent::ActionError("Connexion au PC requise".into()),
                        );
                        continue;
                    };
                    let path =
                        format!("/api/session/{}/message", http::encode_segment(&session_id));
                    let body = json!({"prompt": prompt, "mode": mode});
                    match http::request(&c.base, "POST", &path, Some(&c.token), Some(&body)) {
                        Ok(r) if r.ok() => {
                            c.last_detail = None;
                            c.last_sessions = None;
                            c.force = true;
                            c.next_poll = Instant::now();
                            emit(
                                &events,
                                &waker,
                                RemoteEvent::ActionDone("Message envoyé".into()),
                            );
                        }
                        Ok(r) => emit(
                            &events,
                            &waker,
                            RemoteEvent::ActionError(r.describe_error()),
                        ),
                        Err(e) => emit(&events, &waker, RemoteEvent::ActionError(e)),
                    }
                }
                RemoteCommand::Stop { session_id } => {
                    let Some(c) = connection.as_mut() else {
                        emit(
                            &events,
                            &waker,
                            RemoteEvent::ActionError("Connexion au PC requise".into()),
                        );
                        continue;
                    };
                    let path = format!("/api/session/{}/stop", http::encode_segment(&session_id));
                    match http::request(&c.base, "POST", &path, Some(&c.token), None) {
                        Ok(r) if r.ok() => {
                            c.last_detail = None;
                            c.last_sessions = None;
                            c.force = true;
                            c.next_poll = Instant::now();
                            emit(
                                &events,
                                &waker,
                                RemoteEvent::ActionDone("Arrêt demandé".into()),
                            );
                        }
                        Ok(r) => emit(
                            &events,
                            &waker,
                            RemoteEvent::ActionError(r.describe_error()),
                        ),
                        Err(e) => emit(&events, &waker, RemoteEvent::ActionError(e)),
                    }
                }
                RemoteCommand::Shutdown => break,
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if let Some(c) = connection.as_mut() {
            let _ = poll_connection(c, &events, &waker, Instant::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn response(body: &Value) -> Vec<u8> {
        let body = serde_json::to_vec(body).unwrap();
        let mut out = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        )
        .into_bytes();
        out.extend_from_slice(&body);
        out
    }

    type MockServer = (
        u16,
        Arc<Mutex<Vec<String>>>,
        Arc<std::sync::atomic::AtomicBool>,
        std::thread::JoinHandle<()>,
    );

    fn mock_server() -> MockServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let log = Arc::new(Mutex::new(Vec::new()));
        let log2 = Arc::clone(&log);
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop2 = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let start = Instant::now();
            while !stop2.load(std::sync::atomic::Ordering::Relaxed)
                && start.elapsed() < Duration::from_secs(8)
            {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = vec![0u8; 8192];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]).to_string();
                        let first = req.lines().next().unwrap_or("").to_string();
                        log2.lock().unwrap().push(first.clone());
                        let body = if first.contains("/api/pair") {
                            json!({"ok": true, "token": "tok123", "name": "Rune", "version": "3.0.7"})
                        } else if first.starts_with("GET /api/sessions") {
                            json!({"ok": true, "server": {"name": "Rune", "version": "3.0.7"},
                                "engine": {"state": "ready", "model": "LFM3", "busy": false, "agent": true},
                                "projects": [{"id": "p1", "name": "Projet"}], "folders": ["/work"],
                                "revision": 4, "sessions": [{"id": "s1", "title": "Tâche test", "preview": "Salut",
                                "updated_at": "2026-12-22T10:00:00Z", "created_at": "2026-12-22T09:00:00Z",
                                "message_count": 2, "busy": false, "streaming": false, "agent": true}]})
                        } else if first.starts_with("GET /api/session/s1") {
                            json!({"ok": true, "session": {"id": "s1", "title": "Tâche test", "updated_at": "x",
                            "busy": true, "status": "generating", "messages": [
                                {"id": "u1", "role": "user", "content": "Fais un plan", "plan": true},
                                {"id": "a1", "role": "assistant", "content": "En cours", "streaming": true,
                                 "parts": [{"id": "a1", "kind": "answer", "text": "En cours"}],
                                 "tool_activities": [{"id": "t1", "toolName": "read_file", "state": "running",
                                    "arguments": "{\"path\":\"a.rs\"}"}]}
                            ]}})
                        } else if first.starts_with("POST /api/sessions") {
                            json!({"ok": true, "session_id": "s2"})
                        } else if first.contains("/message") {
                            json!({"ok": true, "session_id": "s1"})
                        } else if first.contains("/stop") {
                            json!({"ok": true, "stopped": true})
                        } else {
                            json!({"error": "not_found"})
                        };
                        let _ = stream.write_all(&response(&body));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(_) => break,
                }
            }
        });
        (port, log, stop, handle)
    }

    fn wait_event(rx: &Receiver<RemoteEvent>, pred: impl Fn(&RemoteEvent) -> bool) -> RemoteEvent {
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left) {
                Ok(e) if pred(&e) => return e,
                Ok(_) => {}
                Err(e) => panic!("timed out waiting for event: {e}"),
            }
        }
    }

    #[test]
    fn parses_session_payloads() {
        let info = parse_sessions(&json!({"server": {"name": "Rune", "version": "3.0.7"},
            "engine": {"state": "ready", "model": "LFM3", "busy": true},
            "projects": [{"id": "p1", "name": "Projet"}], "folders": ["/work"], "revision": 2,
            "sessions": [{"id": "s1", "title": "T", "preview": "P", "updated_at": "u",
                "created_at": "c", "message_count": 3, "busy": true, "streaming": true}]}))
        .unwrap();
        assert_eq!(info.name, "Rune");
        assert!(info.busy);
        assert_eq!(info.projects[0].name, "Projet");
        assert_eq!(info.sessions[0].title, "T");
        assert!(info.sessions[0].busy);
        assert!(parse_sessions(&json!({"error": "unauthorized"})).is_err());
        let d = parse_session_detail(&json!({"session": {"id": "s1", "title": "T", "busy": true,
            "status": "generating", "messages": [{"id": "a", "role": "assistant", "content": "x",
            "parts": [{"id": "p", "kind": "processing", "text": "Lecture", "phase": "tool"}],
            "tool_activities": [{"id": "t", "toolName": "read", "state": "complete", "result": "ok"}]}]}}))
            .unwrap();
        assert_eq!(d.messages[0].parts[0].text, "Lecture");
        assert_eq!(d.messages[0].tool_activities[0].tool_name, "read");
        assert!(parse_session_detail(&json!({"error": "not_found"})).is_err());
    }

    #[test]
    fn worker_pairs_polls_controls_and_stops() {
        let (port, log, stop, server) = mock_server();
        let waker: Waker = Arc::new(|| {});
        let handle = spawn(waker);
        handle
            .tx
            .send(RemoteCommand::Connect {
                url: format!("127.0.0.1:{port}"),
                code: Some("123456".into()),
                token: None,
            })
            .unwrap();
        let paired = wait_event(&handle.rx, |e| matches!(e, RemoteEvent::Paired { .. }));
        let RemoteEvent::Paired { url, token } = paired else {
            unreachable!()
        };
        assert_eq!(url, format!("http://127.0.0.1:{port}"));
        assert_eq!(token, "tok123");
        let sessions = wait_event(&handle.rx, |e| matches!(e, RemoteEvent::Sessions(_)));
        let RemoteEvent::Sessions(info) = sessions else {
            unreachable!()
        };
        assert_eq!(info.sessions[0].id, "s1");
        assert_eq!(info.projects[0].id, "p1");
        handle.tx.send(RemoteCommand::Open("s1".into())).unwrap();
        let session = wait_event(&handle.rx, |e| matches!(e, RemoteEvent::Session { .. }));
        let RemoteEvent::Session { id, detail } = session else {
            unreachable!()
        };
        assert_eq!(id, "s1");
        assert!(detail.busy);
        assert_eq!(detail.messages[1].tool_activities[0].tool_name, "read_file");
        handle
            .tx
            .send(RemoteCommand::Create {
                prompt: "Nouvelle tâche".into(),
                mode: "plan".into(),
                folder: None,
                project_id: Some("p1".into()),
            })
            .unwrap();
        let created = wait_event(&handle.rx, |e| matches!(e, RemoteEvent::Created { .. }));
        let RemoteEvent::Created { id } = created else {
            unreachable!()
        };
        assert_eq!(id, "s2");
        handle
            .tx
            .send(RemoteCommand::Send {
                session_id: "s1".into(),
                prompt: "Suite".into(),
                mode: "agent".into(),
            })
            .unwrap();
        wait_event(&handle.rx, |e| matches!(e, RemoteEvent::ActionDone(_)));
        handle
            .tx
            .send(RemoteCommand::Stop {
                session_id: "s1".into(),
            })
            .unwrap();
        wait_event(&handle.rx, |e| matches!(e, RemoteEvent::ActionDone(_)));
        handle.tx.send(RemoteCommand::Disconnect).unwrap();
        wait_event(&handle.rx, |e| matches!(e, RemoteEvent::Disconnected));
        handle.tx.send(RemoteCommand::Shutdown).unwrap();
        let entries = log.lock().unwrap().clone();
        assert!(entries.iter().any(|e| e.starts_with("POST /api/pair")));
        assert!(entries.iter().any(|e| e.starts_with("GET /api/sessions")));
        assert!(entries.iter().any(|e| e.starts_with("POST /api/sessions")));
        assert!(
            entries
                .iter()
                .any(|e| e.starts_with("POST /api/session/s1/message"))
        );
        assert!(
            entries
                .iter()
                .any(|e| e.starts_with("POST /api/session/s1/stop"))
        );
        assert!(entries.iter().any(|e| e.starts_with("GET /api/session/s1")));
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = server.join();
    }

    #[test]
    fn worker_rejects_bad_url_and_code() {
        let waker: Waker = Arc::new(|| {});
        let handle = spawn(waker);
        handle
            .tx
            .send(RemoteCommand::Connect {
                url: "https://x".into(),
                code: Some("1".into()),
                token: None,
            })
            .unwrap();
        assert!(
            matches!(wait_event(&handle.rx, |e| matches!(e, RemoteEvent::ActionError(_))), RemoteEvent::ActionError(e) if e.contains("HTTPS"))
        );
        handle.tx.send(RemoteCommand::Shutdown).unwrap();
    }
}
