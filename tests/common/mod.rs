//! Faux serveur HTTP : renvoie des réponses préparées, dans l'ordre, et garde les requêtes reçues.
#![allow(dead_code)]

use mochi_lib::{
    agent::Agent,
    config::Settings,
    events::{AgentEvent, Envelope, EventSink},
    memory::{RunRow, Store},
    security::{
        approval::{Approvals, Decision, PendingApproval},
        secrets::{MemorySecrets, SecretStore},
    },
};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::mpsc,
};

#[derive(Clone)]
pub struct Reply {
    pub status: u16,
    pub headers: String,
    pub body: String,
    /// Garde la connexion ouverte sans terminer la réponse.
    pub hang: bool,
    /// Attente avant de répondre, en millisecondes.
    pub delay: u64,
}

impl Reply {
    pub fn ok(body: impl Into<String>) -> Self {
        Self { status: 200, headers: String::new(), body: body.into(), hang: false, delay: 0 }
    }
    pub fn error(status: u16, message: &str) -> Self {
        Self { status, headers: String::new(), body: json!({"error": {"message": message}}).to_string(), hang: false, delay: 0 }
    }
}

#[derive(Debug, Clone)]
pub struct Request {
    pub line: String,
    pub headers: String,
    pub body: Value,
}

#[derive(Clone)]
pub struct Mock {
    pub url: String,
    pub requests: Arc<Mutex<Vec<Request>>>,
    /// Plus grand nombre de requêtes traitées en même temps.
    pub peak: Arc<AtomicUsize>,
}

pub type Handler = Arc<dyn Fn(&Request) -> Reply + Send + Sync>;

pub async fn serve(replies: Vec<Reply>) -> Mock {
    let queue = Mutex::new(VecDeque::from(replies));
    serve_with(Arc::new(move |_| queue.lock().unwrap().pop_front().unwrap_or_else(|| Reply::error(400, "plus de réponse préparée")))).await
}

pub async fn serve_with(handler: Handler) -> Mock {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(vec![]));
    let (peak, now) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (log, top) = (requests.clone(), peak.clone());
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let (log, handler, top, now) = (log.clone(), handler.clone(), top.clone(), now.clone());
            tokio::spawn(async move {
                let mut buf = vec![];
                let mut chunk = [0; 16384];
                let (head, body) = loop {
                    let n = sock.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                    let head = String::from_utf8_lossy(&buf[..at]).to_string();
                    let len = head
                        .lines()
                        .find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                        .unwrap_or(0);
                    if buf.len() >= at + 4 + len {
                        break (head, buf[at + 4..at + 4 + len].to_vec());
                    }
                };
                let request = Request {
                    line: head.lines().next().unwrap_or("").into(),
                    headers: head.to_lowercase(),
                    body: serde_json::from_slice(&body).unwrap_or(Value::Null),
                };
                log.lock().unwrap().push(request.clone());
                top.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                let r = handler(&request);
                tokio::time::sleep(Duration::from_millis(r.delay)).await;
                let head = format!("HTTP/1.1 {} X\r\ncontent-type: text/event-stream\r\nconnection: close\r\n{}\r\n", r.status, r.headers);
                let _ = sock.write_all(head.as_bytes()).await;
                // Petits morceaux, pour couper les évènements et les caractères accentués.
                for part in r.body.as_bytes().chunks(37) {
                    let _ = sock.write_all(part).await;
                    let _ = sock.flush().await;
                }
                if r.hang {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                }
                now.fetch_sub(1, Ordering::SeqCst);
                let _ = sock.shutdown().await;
            });
        }
    });
    Mock { url, requests, peak }
}

fn sse(events: &[Value]) -> String {
    events.iter().map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap_or("message"))).collect()
}

/// Réponse au format Anthropic : raisonnement signé, texte, puis appels d'outils.
pub fn claude(text: &str, calls: &[(&str, Value)]) -> Reply {
    let mut ev = vec![
        json!({"type": "message_start", "message": {"usage": {"input_tokens": 10, "cache_read_input_tokens": 5, "output_tokens": 1}}}),
        json!({"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": "", "signature": ""}}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "thinking_delta", "thinking": "réflexion"}}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "signature_delta", "signature": "sig=="}}),
        json!({"type": "content_block_stop", "index": 0}),
        json!({"type": "ping"}),
    ];
    let mut i = 1;
    if !text.is_empty() {
        ev.push(json!({"type": "content_block_start", "index": i, "content_block": {"type": "text", "text": ""}}));
        ev.push(json!({"type": "content_block_delta", "index": i, "delta": {"type": "text_delta", "text": text}}));
        i += 1;
    }
    for (name, input) in calls {
        let id = format!("toolu_{}", mochi_lib::memory::new_id());
        ev.push(json!({"type": "content_block_start", "index": i, "content_block": {"type": "tool_use", "id": id, "name": name, "input": {}}}));
        let raw = input.to_string();
        let mid = raw.char_indices().nth(raw.chars().count() / 2).map_or(0, |c| c.0);
        for part in [&raw[..mid], &raw[mid..]] {
            ev.push(json!({"type": "content_block_delta", "index": i, "delta": {"type": "input_json_delta", "partial_json": part}}));
        }
        i += 1;
    }
    let stop = if calls.is_empty() { "end_turn" } else { "tool_use" };
    ev.push(json!({"type": "message_delta", "delta": {"stop_reason": stop}, "usage": {"output_tokens": 20}}));
    ev.push(json!({"type": "message_stop"}));
    Reply::ok(sse(&ev))
}

pub struct Channel(pub mpsc::UnboundedSender<Envelope>);
impl EventSink for Channel {
    fn emit(&self, e: Envelope) {
        let _ = self.0.send(e);
    }
}

pub struct Rig {
    pub store: Arc<Store>,
    pub secrets: Arc<MemorySecrets>,
    pub approvals: Arc<Approvals>,
    pub agent: Arc<Agent>,
    pub mock: Mock,
    pub conv: String,
    /// Dossier temporaire propre à ce test.
    pub dir: PathBuf,
    events: mpsc::UnboundedReceiver<Envelope>,
}

pub struct Finished {
    pub run: RunRow,
    pub approvals: Vec<PendingApproval>,
    pub events: Vec<AgentEvent>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub async fn rig(replies: Vec<Reply>, tweak: impl FnOnce(&mut Settings)) -> Rig {
    let mock = serve(replies).await;
    let dir = std::env::temp_dir().join(format!("mochi-test-{}", mochi_lib::memory::new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dunce::canonicalize(dir).unwrap();
    let store = Arc::new(Store::in_memory().unwrap());
    let mut settings = Settings::default();
    for p in ["anthropic", "openai", "xai", "openrouter", "groq", "ollama"] {
        settings.base_urls.insert(p.into(), mock.url.clone());
        settings.models.insert(p.into(), "modele-test".into());
    }
    settings.models.insert("anthropic".into(), "claude-opus-5-6".into());
    settings.self_review = false;
    tweak(&mut settings);
    settings.validate().unwrap();
    store.save_settings(&settings).unwrap();
    let secrets = Arc::new(MemorySecrets::default());
    for p in ["anthropic", "openai", "xai", "openrouter", "groq"] {
        secrets.set(&format!("provider:{p}"), "cle-de-test-123456").unwrap();
    }
    let approvals = Arc::new(Approvals::default());
    let (tx, events) = mpsc::unbounded_channel();
    let agent = Agent::new(store.clone(), secrets.clone(), approvals.clone(), Arc::new(Channel(tx)));
    let conv = store.create_conversation("t", Some(&dir.to_string_lossy())).unwrap().id;
    Rig { store, secrets, approvals, agent, mock, conv, dir, events }
}

impl Rig {
    /// Envoie un message et répond aux demandes avec `decide`, jusqu'à la fin de la tâche.
    pub async fn go(&mut self, text: &str, decide: impl FnMut(&PendingApproval) -> Option<Decision>) -> Finished {
        self.agent.start(&self.conv, text).unwrap();
        self.wait(decide).await
    }

    /// Répond aux demandes d'une tâche déjà lancée, jusqu'à sa fin.
    pub async fn wait(&mut self, mut decide: impl FnMut(&PendingApproval) -> Option<Decision>) -> Finished {
        let (mut asked, mut events) = (vec![], vec![]);
        loop {
            let e = tokio::time::timeout(Duration::from_secs(60), self.events.recv()).await.expect("tâche bloquée").unwrap();
            events.push(e.event.clone());
            match e.event {
                AgentEvent::ApprovalRequested { approval } => {
                    match decide(&approval) {
                        Some(d) => assert!(self.approvals.resolve(&approval.id, d)),
                        None => assert!(self.agent.stop(&self.conv)),
                    }
                    asked.push(approval);
                }
                AgentEvent::RunFinished { run } => return Finished { run, approvals: asked, events },
                _ => {}
            }
        }
    }

    pub fn sent(&self, i: usize) -> Value {
        self.mock.requests.lock().unwrap()[i].body.clone()
    }

    pub fn count(&self) -> usize {
        self.mock.requests.lock().unwrap().len()
    }
}

pub fn allow(_: &PendingApproval) -> Option<Decision> {
    Some(Decision::Allow)
}
