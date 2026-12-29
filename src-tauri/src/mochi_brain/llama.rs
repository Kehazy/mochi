//! Moteur llama.cpp : lance `llama-server`, joignable depuis ce PC seulement, et lui parle en Chat Completions.
//!
//! Le programme vient de MOCHI, jamais du dossier du modèle. Il s'arrête avec MOCHI, même en cas de plantage.

use super::{check_local_url, memory::BrainMemory, package::Package, Backend, Engine};
use crate::{
    providers::{self, chat_completions::ChatCompletions, ChatRequest, Completion, DeltaSink, Message, Provider, ProviderError, Role},
    security::process::{self, Server},
};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

/// Charger plusieurs gigaoctets depuis un disque lent prend du temps.
const MAX_START: Duration = Duration::from_secs(300);
/// Un petit modèle peut se répéter sans fin : la réponse est alors coupée, puis reprise par l'agent.
const MAX_ANSWER: u32 = 4096;

/// Champ `options` du manifeste. Seuls ces réglages sont acceptés : aucun argument libre n'arrive au programme.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Options {
    /// Fichier `.gguf` à charger. Par défaut, le seul du paquet.
    model: String,
    /// Compression du cache d'attention : `f16`, `q8_0` ou `q4_0`.
    cache_type: String,
    /// Mémoire vive, en Mo, pour garder les consignes déjà lues de plusieurs agents.
    cache_ram: u32,
    temperature: f32,
    top_p: f32,
    top_k: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self { model: String::new(), cache_type: "q8_0".into(), cache_ram: 2048, temperature: 0.3, top_p: 0.8, top_k: 20 }
    }
}

pub struct LlamaCpp {
    /// Chemin de `llama-server`, livré avec MOCHI.
    pub server: PathBuf,
}

/// Dernières lignes du programme, pour expliquer un échec.
type Log = Arc<Mutex<VecDeque<String>>>;

fn follow(pipe: impl AsyncRead + Unpin + Send + 'static, log: Log) {
    tokio::spawn(async move {
        let mut lines = BufReader::new(pipe).lines();
        // Lire jusqu'au bout : un tuyau plein bloquerait le programme.
        while let Ok(Some(line)) = lines.next_line().await {
            let mut log = log.lock().unwrap();
            log.push_back(line.chars().take(400).collect());
            if log.len() > 40 {
                log.pop_front();
            }
        }
    });
}

fn reason(log: &Log) -> String {
    let log = log.lock().unwrap();
    let bad = log.iter().rev().find(|l| ["error", "failed", "unable"].iter().any(|w| l.to_lowercase().contains(w)));
    bad.or(log.back()).map(|l| l.trim().to_string()).unwrap_or_default()
}

struct Running {
    client: ChatCompletions,
    server: Mutex<Option<Server>>,
    log: Log,
}

impl Running {
    fn stopped(&self) -> ProviderError {
        ProviderError::NotConfigured(trf!("Le moteur de Mochi Brain s'est arrêté. Rechargez le modèle. {}", "The Mochi Brain engine stopped. Load the model again. {}", reason(&self.log)))
    }
}

/// Un port libre. Il pourrait être pris entre-temps : le programme échouerait alors à démarrer, sans risque.
fn free_port() -> Result<u16, String> {
    std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map(|a| a.port()).map_err(|e| e.to_string())
}

fn local_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        // Un proxy enverrait les conversations hors de ce PC.
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        // Lire une longue conversation peut prendre plusieurs minutes avant le premier mot.
        .read_timeout(Duration::from_secs(900))
        .build()
        .map_err(|e| e.to_string())
}

#[async_trait]
impl Backend for LlamaCpp {
    fn runtime(&self) -> &'static str {
        "llama.cpp"
    }

    async fn load(&self, package: &Package, _: Arc<dyn BrainMemory>) -> Result<Arc<dyn Engine>, String> {
        let manifest = package.manifest.as_ref().ok_or("manifest")?;
        let options: Options = if manifest.options.is_null() { Options::default() } else { serde_json::from_value(manifest.options.clone()).map_err(|e| trf!("Réglages du modèle illisibles : {e}", "Unreadable model options: {e}"))? };
        if !["f16", "q8_0", "q4_0"].contains(&options.cache_type.as_str()) {
            return Err(trf!("Réglage inconnu : {}", "Unknown option: {}", options.cache_type));
        }
        let models: Vec<&str> = manifest.files.iter().map(|f| f.path.as_str()).filter(|p| p.to_lowercase().ends_with(".gguf") && (options.model.is_empty() || *p == options.model)).collect();
        let [model] = models[..] else { return Err(tr!("Le paquet doit désigner un seul fichier .gguf.", "The package must designate a single .gguf file.").into()) };
        let model = package.file(model)?;

        let port = free_port()?;
        let base = check_local_url(&format!("http://127.0.0.1:{port}"))?;
        // Sans ce mot de passe, tout programme de ce PC, ou une page web, pourrait interroger le modèle.
        let key = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        let text = |s: &str| s.to_string();
        let args = [
            text("--model"), model.to_string_lossy().into_owned(),
            text("--host"), text("127.0.0.1"), text("--port"), port.to_string(),
            text("--ctx-size"), manifest.context_length.to_string(),
            text("--parallel"), text("1"),
            text("--flash-attn"), text("on"),
            text("--cache-type-k"), options.cache_type.clone(), text("--cache-type-v"), options.cache_type.clone(),
            text("--cache-ram"), options.cache_ram.min(16_384).to_string(),
            text("--jinja"), text("--no-ui"), text("--no-slots"), text("--offline"),
        ];
        // La clé passe par l'environnement : une ligne de commande se lit depuis le Gestionnaire des tâches.
        let (server, stdout, stderr) = process::launch(&self.server, &args, &[("LLAMA_API_KEY", &key)])?;
        let log = Log::default();
        follow(stdout, log.clone());
        follow(stderr, log.clone());

        let http = local_client()?;
        let extra = json!({
            "max_tokens": MAX_ANSWER, "temperature": options.temperature, "top_p": options.top_p, "top_k": options.top_k, "cache_prompt": true,
        });
        let base = base.as_str().trim_end_matches('/').to_string();
        let running = Running { client: ChatCompletions { http: http.clone(), base: format!("{base}/v1"), key, id: super::ID.into(), extra }, server: Mutex::new(Some(server)), log };
        let start = Instant::now();
        loop {
            if !running.alive() {
                // Ses derniers messages peuvent rester à lire.
                tokio::time::sleep(Duration::from_millis(200)).await;
                return Err(trf!("llama.cpp n'a pas pu charger le modèle. {}", "llama.cpp could not load the model. {}", reason(&running.log)));
            }
            // 503 tant que le modèle se charge.
            if http.get(format!("{base}/health")).send().await.is_ok_and(|r| r.status().is_success()) {
                return Ok(Arc::new(running));
            }
            if start.elapsed() > MAX_START {
                return Err(tr!("Le chargement a duré trop longtemps.", "Loading took too long.").into());
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
}

#[async_trait]
impl Engine for Running {
    async fn generate(&self, req: &ChatRequest, on_delta: DeltaSink<'_>) -> Result<Completion, ProviderError> {
        let result = self.client.stream(req, on_delta).await;
        if result.is_err() {
            // Laisse au système le temps de constater la fin du programme.
            tokio::time::sleep(Duration::from_millis(200)).await;
            if !self.alive() {
                return Err(self.stopped());
            }
        }
        result
    }

    async fn prepare(&self, req: &ChatRequest) -> Result<(), ProviderError> {
        // Un seul mot suffit : la lecture des consignes reste en mémoire pour la vraie demande.
        let mut body = providers::chat_completions::body(&ChatRequest { messages: vec![Message { role: Role::User, blocks: vec![providers::Block::Text { text: ".".into() }] }], ..req.clone() }, super::ID);
        body["max_tokens"] = json!(1);
        body["stream"] = json!(false);
        body.as_object_mut().map(|b| b.remove("stream_options"));
        let sent = self.client.http.post(format!("{}/chat/completions", self.client.base)).bearer_auth(&self.client.key).json(&body).send();
        providers::check(sent.await.map_err(providers::network)?).await.map(|_| ())
    }

    fn alive(&self) -> bool {
        self.server.lock().unwrap().as_mut().is_some_and(|s| !s.has_exited())
    }

    async fn unload(&self) {
        let server = self.server.lock().unwrap().take();
        if let Some(s) = server {
            s.stop().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aucun_argument_libre() {
        let ok: Options = serde_json::from_value(json!({"cache_ram": 512})).unwrap();
        assert_eq!((ok.cache_ram, ok.cache_type.as_str()), (512, "q8_0"));
        assert!(serde_json::from_value::<Options>(json!({"args": "--host 0.0.0.0"})).is_err());
    }

    #[test]
    fn explique_un_echec() {
        let log = Log::default();
        log.lock().unwrap().extend(["chargement".to_string(), "error: failed to load model".into(), "au revoir".into()]);
        assert_eq!(reason(&log), "error: failed to load model");
    }
}
