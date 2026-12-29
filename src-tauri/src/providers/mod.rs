//! Connexion aux modèles. Les messages sont stockés dans un format neutre (`Block`) ;
//! chaque fournisseur le traduit vers son propre protocole.

pub mod anthropic;
pub mod chat_completions;
pub mod choice;
pub mod ollama;
pub mod openai;
pub mod sse;

use crate::config::Settings;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    pub media_type: String,
    pub data: String,
}

impl Picture {
    const MAX_BYTES: usize = 4_000_000;

    /// Vérifie le contenu réel : une image refusée par le fournisseur bloquerait la conversation.
    pub fn validate(&self) -> Result<(), String> {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD.decode(&self.data).unwrap_or_default();
        let ok = match self.media_type.as_str() {
            "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "image/jpeg" => bytes.starts_with(b"\xff\xd8\xff"),
            _ => false,
        };
        if !ok {
            return Err(tr!("Image illisible : seuls les formats PNG et JPEG sont acceptés.", "Unreadable image: only PNG and JPEG are accepted.").into());
        }
        if bytes.len() > Self::MAX_BYTES {
            return Err(tr!("Image trop lourde : 4 Mo au plus.", "Image too large: 4 MB at most.").into());
        }
        Ok(())
    }

    pub(crate) fn url(&self) -> String {
        format!("data:{};base64,{}", self.media_type, self.data)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Text { text: String },
    /// Texte ajouté par l'application (dossier, date, souvenirs). Envoyé au modèle, masqué dans l'interface.
    Context { text: String },
    /// Image envoyée par l'utilisateur, en base64.
    Image(Picture),
    /// Bloc propre à un fournisseur (raisonnement signé ou chiffré), renvoyé tel quel à ce seul fournisseur.
    Opaque { provider: String, raw: Value, #[serde(default)] summary: String },
    ToolUse { id: String, name: String, input: Value },
    ToolResult {
        tool_use_id: String,
        name: String,
        content: String,
        is_error: bool,
        /// Captures de fenêtres.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        images: Vec<Picture>,
    },
}

impl Block {
    pub(crate) fn has_image(&self) -> bool {
        matches!(self, Self::Image(_)) || matches!(self, Self::ToolResult { images, .. } if !images.is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub blocks: Vec<Block>,
}

impl Message {
    pub(crate) fn pictures(&self) -> impl Iterator<Item = &Picture> {
        self.blocks.iter().flat_map(|b| match b {
            Block::Image(p) => std::slice::from_ref(p),
            Block::ToolResult { images, .. } => images,
            _ => &[],
        })
    }

    /// Texte adressé au modèle, contexte inclus.
    pub fn joined_text(&self) -> String {
        self.blocks
            .iter()
            .filter_map(|b| match b {
                Block::Text { text } | Block::Context { text } if !text.is_empty() => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: Value,
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub model: String,
    pub system: String,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolSpec>,
    /// `None` laisse le réglage du fournisseur.
    pub effort: Option<String>,
    pub num_ctx: u32,
}

#[derive(Debug, Clone)]
pub enum Delta {
    Text(String),
    Thinking(String),
    Tool(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum StopReason {
    EndTurn,
    ToolUse,
    MaxTokens,
    Refusal(String),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Clone)]
pub struct Completion {
    pub blocks: Vec<Block>,
    pub stop: StopReason,
    pub usage: Usage,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum ProviderError {
    #[error("{0}")]
    NotConfigured(String),
    #[error("{p}{0}", p = tr!("Clé API refusée par le fournisseur : ", "API key refused by the provider: "))]
    Auth(String),
    #[error("{p}{message}", p = tr!("Limite d'utilisation atteinte : ", "Usage limit reached: "))]
    RateLimited { message: String, retry_after: Option<Duration> },
    #[error("{p}{0}", p = tr!("Connexion impossible : ", "Could not connect: "))]
    Network(String),
    #[error("{p}{0}", p = tr!("Réponse interrompue : ", "Response interrupted: "))]
    Stream(String),
    /// Le raisonnement signé ne correspond plus à l'historique : il faut le retirer puis réessayer.
    #[error("{p}{0}", p = tr!("Historique de raisonnement refusé : ", "Reasoning history refused: "))]
    StaleReasoning(String),
    #[error("{p}{0}", p = tr!("Conversation trop longue pour ce modèle : ", "Conversation too long for this model: "))]
    ContextTooLong(String),
    #[error("{p} {status}{s}: {message}", p = tr!("Erreur", "Provider error"), s = tr!(" du fournisseur", ""))]
    Api { status: u16, message: String },
}

impl ProviderError {
    /// Le modèle, ou son hébergeur, n'accepte pas les images.
    pub fn refuses_images(&self) -> bool {
        let Self::Api { status: 400 | 404 | 415 | 422, message } = self else { return false };
        let low = message.to_lowercase();
        // Groq : « messages[1].content must be a string » pour un modèle sans vision.
        ["image", "vision", "multimodal", "content must be a string"].iter().any(|w| low.contains(w))
    }

    pub fn is_transient(&self) -> bool {
        match self {
            Self::RateLimited { .. } | Self::Network(_) | Self::Stream(_) => true,
            Self::Api { status, .. } => matches!(status, 408 | 409 | 500..=599),
            _ => false,
        }
    }
}

pub type DeltaSink<'a> = &'a mut (dyn FnMut(Delta) + Send);

#[async_trait]
pub trait Provider: Send + Sync {
    /// Envoie la requête et diffuse la réponse. Annulable en abandonnant le futur.
    async fn stream(&self, req: &ChatRequest, on_delta: DeltaSink<'_>) -> Result<Completion, ProviderError>;
    /// Liste les modèles disponibles ; sert aussi de test de connexion.
    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError>;
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        // Délai entre deux fragments : un modèle peut réfléchir longtemps, mais pas rester muet indéfiniment.
        .read_timeout(Duration::from_secs(300))
        // Une redirection enverrait la clé et la conversation ailleurs que prévu.
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("MOCHI/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("client HTTP")
}

pub fn build(
    settings: &Settings,
    provider: &str,
    key: Option<String>,
    http: reqwest::Client,
) -> Result<Box<dyn Provider>, ProviderError> {
    let info = crate::config::providers()
        .into_iter()
        .find(|p| p.id == provider)
        .ok_or_else(|| ProviderError::NotConfigured(trf!("Fournisseur inconnu : {provider}", "Unknown provider: {provider}")))?;
    let base = settings.base_url(provider);
    let key = key.filter(|k| !k.trim().is_empty());
    if info.needs_key && key.is_none() {
        return Err(ProviderError::NotConfigured(trf!(
            "Aucune clé API pour {}. Ajoutez-la dans Paramètres > Modèles IA.", "No API key for {}. Add one in Settings > AI models.",
            info.name
        )));
    }
    let key = key.unwrap_or_default();
    Ok(match provider {
        "anthropic" => Box::new(anthropic::Anthropic { http, base, key }),
        "openai" => Box::new(openai::OpenAi { http, base, key }),
        "ollama" => Box::new(ollama::Ollama { http, base }),
        // Son modèle chargé vit plus longtemps qu'une requête : voir `Agent::provider`.
        crate::mochi_brain::ID => return Err(ProviderError::NotConfigured(tr!("Mochi Brain n'est pas chargé.", "Mochi Brain is not loaded.").into())),
        id => Box::new(chat_completions::ChatCompletions { http, base, key, id: id.to_string(), extra: Value::Null }),
    })
}

/// Marque un appel d'outil dont les arguments ne sont pas du JSON valide.
pub const INVALID_ARGS: &str = "__invalid_json";

pub(crate) fn parse_args(raw: &str) -> Value {
    if raw.trim().is_empty() {
        return json!({});
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(v) if v.is_object() => v,
        _ => json!({ INVALID_ARGS: raw }),
    }
}

pub(crate) fn network(e: reqwest::Error) -> ProviderError {
    // `without_url` : certaines URL peuvent contenir des informations sensibles.
    let e = e.without_url();
    if e.is_timeout() {
        return ProviderError::Network(tr!("délai dépassé", "timed out").into());
    }
    let mut msg = e.to_string();
    let mut src = std::error::Error::source(&e);
    while let Some(s) = src {
        msg = s.to_string();
        src = s.source();
    }
    ProviderError::Network(msg)
}

/// Transforme une réponse HTTP d'erreur en erreur typée.
pub(crate) async fn check(resp: reqwest::Response) -> Result<reqwest::Response, ProviderError> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let retry_after = resp
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .map(Duration::from_secs);
    let body = resp.text().await.unwrap_or_default();
    let message = error_message(&body);
    Err(classify(status.as_u16(), message, retry_after))
}

pub(crate) fn error_message(body: &str) -> String {
    let parsed: Option<String> = serde_json::from_str::<Value>(body).ok().and_then(|v| {
        let e = v.get("error").unwrap_or(&v);
        e.as_str().or_else(|| e.get("message").and_then(Value::as_str)).map(str::to_string)
    });
    let msg = parsed.unwrap_or_else(|| body.trim().to_string());
    if msg.is_empty() { tr!("aucun détail", "no details").into() } else { msg.chars().take(600).collect() }
}

pub(crate) fn classify(status: u16, message: String, retry_after: Option<Duration>) -> ProviderError {
    let low = message.to_lowercase();
    match status {
        401 | 403 => ProviderError::Auth(message),
        // xAI répond 400 pour une clé invalide.
        400 if low.contains("api key") => ProviderError::Auth(message),
        // Groq : le modèle a mal écrit un appel d'outil. Un nouvel essai suffit souvent.
        400 if low.contains("failed to call a function") => ProviderError::Stream(message),
        429 => ProviderError::RateLimited { message, retry_after },
        400 if low.contains("signature") || low.contains("encrypted_content") || low.contains("encrypted content") => {
            ProviderError::StaleReasoning(message)
        }
        400 | 413
            if low.contains("prompt is too long")
                || low.contains("context length")
                || low.contains("context window")
                || low.contains("context size")
                || low.contains("context_length")
                || low.contains("reduce the length")
                || low.contains("request too large") =>
        {
            ProviderError::ContextTooLong(message)
        }
        _ => ProviderError::Api { status, message },
    }
}

/// Lit une liste de modèles au format `{ "data": [{ "id", ... }] }`.
pub(crate) async fn models_from(resp: reqwest::Response, name_key: &str) -> Result<Vec<ModelInfo>, ProviderError> {
    let v: Value = check(resp).await?.json().await.map_err(network)?;
    let list = v["data"].as_array().ok_or_else(|| ProviderError::Stream(tr!("liste de modèles illisible", "unreadable model list").into()))?;
    Ok(list
        .iter()
        .filter_map(|m| {
            let id = m["id"].as_str()?.to_string();
            let name = m[name_key].as_str().unwrap_or(&id).to_string();
            Some(ModelInfo { id, name })
        })
        .collect())
}
