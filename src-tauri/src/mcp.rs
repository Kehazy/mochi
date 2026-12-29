//! Serveurs MCP ajoutés par l'utilisateur : leurs outils s'ajoutent à ceux de MOCHI.
//!
//! Le protocole est géré par `rmcp`, le kit officiel. Ici : connexions, noms, confirmations et limites.
//! Un appel n'est jamais relancé automatiquement : un message pourrait partir deux fois.

use crate::{
    config::{McpServer, Settings},
    providers::ToolSpec,
    security::{approval::Preview, process, Risk},
    tools::{Assessment, Effect, Tool, ToolCtx, ToolOutput},
};
use async_trait::async_trait;
use rmcp::{
    model::{CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ProtocolVersion, ResourceContents},
    service::{ClientLifecycleMode, ClientServiceExt, RoleClient, RunningService},
    transport::{streamable_http_client::StreamableHttpClientTransportConfig, StreamableHttpClientTransport},
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};
use tokio::{io::AsyncReadExt, sync::OnceCell};

/// Un premier lancement par `npx` télécharge le serveur.
const CONNECT: Duration = Duration::from_secs(120);
const MAX_TOOLS: usize = 100;
const MAX_SCHEMA: usize = 20_000;

/// Outil annoncé par un serveur.
#[derive(Debug, Clone, Serialize)]
pub struct RemoteTool {
    pub name: String,
    pub description: String,
    /// Annoncé en lecture seule par le serveur. Les autres demandent un accord à chaque appel.
    pub read_only: bool,
    #[serde(skip)]
    schema: Value,
}

struct Client {
    /// Avant le processus : la connexion se ferme d'abord.
    service: RunningService<RoleClient, ()>,
    tools: Vec<RemoteTool>,
    _process: Option<process::Server>,
}

struct Slot {
    config: McpServer,
    client: OnceCell<Arc<Client>>,
}

/// Connexions ouvertes, partagées par toutes les conversations et toutes les missions.
#[derive(Default)]
pub struct Hub {
    slots: Mutex<HashMap<String, Arc<Slot>>>,
}

impl Hub {
    /// Ferme les serveurs supprimés, désactivés ou modifiés.
    pub fn retain(&self, settings: &Settings) {
        self.slots.lock().unwrap().retain(|_, slot| settings.mcp_servers.iter().any(|s| *s == slot.config && s.enabled));
    }

    pub fn close(&self, id: &str) {
        self.slots.lock().unwrap().remove(id);
    }

    async fn client(&self, server: &McpServer, secret: Option<String>) -> Result<Arc<Client>, String> {
        let slot = {
            let mut slots = self.slots.lock().unwrap();
            let live = slots.get(&server.id).filter(|s| s.config == *server && s.client.get().is_none_or(|c| !c.service.is_transport_closed())).cloned();
            live.unwrap_or_else(|| {
                let slot = Arc::new(Slot { config: server.clone(), client: OnceCell::new() });
                slots.insert(server.id.clone(), slot.clone());
                slot
            })
        };
        slot.client.get_or_try_init(|| connect(server, secret)).await.cloned()
    }

    /// Outils annoncés, pour le bouton « Tester ».
    pub async fn list(&self, server: &McpServer, secret: Option<String>) -> Result<Vec<RemoteTool>, String> {
        Ok(self.client(server, secret).await?.tools.clone())
    }

    /// Les mêmes, prêts à être donnés à un modèle.
    pub async fn tools(&self, server: &McpServer, secret: Option<String>) -> Result<Vec<Arc<dyn Tool>>, String> {
        let client = self.client(server, secret).await?;
        let mut used = HashSet::new();
        Ok(client
            .tools
            .iter()
            .map(|t| {
                let description = trf!("[Serveur MCP « {} »] {}", "[MCP server \"{}\"] {}", server.name, t.description);
                Arc::new(McpTool {
                    client: client.clone(),
                    server: server.name.clone(),
                    remote: t.clone(),
                    name: intern(unique_name(&server.name, &t.name, &mut used)),
                    description: intern(description),
                }) as Arc<dyn Tool>
            })
            .collect())
    }
}

async fn connect(server: &McpServer, secret: Option<String>) -> Result<Arc<Client>, String> {
    let lifecycle = || ClientLifecycleMode::Auto { preferred_versions: vec![ProtocolVersion::LATEST], legacy_version: None };
    let log = Arc::new(Mutex::new(String::new()));
    let mut reader = None;
    let open = async {
        let (service, process) = if server.url.trim().is_empty() {
            let env = secret.as_deref().filter(|_| !server.secret_env.is_empty()).map(|v| (server.secret_env.as_str(), v));
            let (process, stdin, stdout, stderr) = process::serve(&server.command, env)?;
            reader = Some(keep_end(stderr, log.clone()));
            let service = ().serve_with_lifecycle((stdout, stdin), lifecycle()).await.map_err(|e| e.to_string())?;
            (service, Some(process))
        } else {
            let mut config = StreamableHttpClientTransportConfig::with_uri(server.url.trim());
            config.auth_header = secret.clone();
            // Seules les redirections vers la même origine sont suivies : le secret ne part pas ailleurs.
            let service = ().serve_with_lifecycle(StreamableHttpClientTransport::from_config(config), lifecycle()).await.map_err(|e| e.to_string())?;
            (service, None)
        };
        let listed = service.list_all_tools_with_max_pages(20).await.map_err(|e| e.to_string())?;
        let tools = listed.items.into_iter().take(MAX_TOOLS).map(remote_tool).collect();
        Ok::<_, String>(Arc::new(Client { service, tools, _process: process }))
    };
    let result = tokio::time::timeout(CONNECT, open).await.unwrap_or_else(|_| Err(tr!("délai dépassé", "timed out").into()));
    if let (Err(_), Some(reader)) = (&result, reader) {
        // Le programme est arrêté : ses derniers messages expliquent la panne, mais peuvent rester à lire.
        let _ = tokio::time::timeout(Duration::from_secs(1), reader).await;
    }
    result.map_err(|e| {
        let log = log.lock().unwrap().trim().to_string();
        let text = if log.is_empty() { e } else { format!("{e}\n{log}") };
        crate::security::secrets::redact(&text, secret.as_slice())
    })
}

/// Garde la fin des messages d'erreur du serveur, pour expliquer un démarrage raté.
fn keep_end(mut stderr: tokio::process::ChildStderr, log: Arc<Mutex<String>>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut buf = [0; 4096];
        while let Ok(n @ 1..) = stderr.read(&mut buf).await {
            let mut log = log.lock().unwrap();
            log.push_str(&String::from_utf8_lossy(&buf[..n]));
            let extra = log.chars().count().saturating_sub(800);
            *log = log.chars().skip(extra).collect();
        }
    })
}

fn remote_tool(t: rmcp::model::Tool) -> RemoteTool {
    let mut schema = Value::Object((*t.input_schema).clone());
    if schema["type"] != "object" || schema.to_string().len() > MAX_SCHEMA {
        schema = json!({"type": "object"});
    }
    // Un seul schéma refusé par le fournisseur ferait échouer toute la demande.
    for key in ["oneOf", "anyOf", "allOf"] {
        schema.as_object_mut().map(|o| o.remove(key));
    }
    RemoteTool {
        description: t.description.as_deref().unwrap_or("").chars().take(1500).collect(),
        read_only: t.annotations.as_ref().and_then(|a| a.read_only_hint).unwrap_or(false),
        name: t.name.into_owned(),
        schema,
    }
}

fn clean(text: &str, max: usize) -> String {
    text.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).take(max).collect()
}

/// Début commun aux outils d'un serveur. Deux serveurs ne peuvent pas avoir le même.
pub fn slug(server: &str) -> String {
    clean(&server.trim().to_lowercase(), 20)
}

/// Nom accepté par tous les fournisseurs : 64 caractères au plus, sans espace ni accent.
fn unique_name(server: &str, tool: &str, used: &mut HashSet<String>) -> String {
    let base = format!("mcp__{}__{}", slug(server), clean(tool, 33));
    let name = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}_{n}") }).find(|n| !used.contains(n)).expect("suite infinie");
    used.insert(name.clone());
    name
}

/// `ToolSpec` veut des textes permanents. Chaque texte différent n'est gardé qu'une fois.
fn intern(text: String) -> &'static str {
    static TEXTS: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(Mutex::default);
    let mut texts = TEXTS.lock().unwrap();
    if let Some(t) = texts.get(text.as_str()) {
        return t;
    }
    let kept: &'static str = Box::leak(text.into_boxed_str());
    texts.insert(kept);
    kept
}

fn result_text(r: CallToolResult) -> String {
    let mut out: Vec<String> = r
        .content
        .into_iter()
        .map(|c| match c {
            ContentBlock::Text(t) => t.text,
            ContentBlock::Resource(e) => match e.resource {
                ResourceContents::TextResourceContents { text, .. } => text,
                _ => tr!("[contenu binaire non affiché]", "[binary content not shown]").into(),
            },
            ContentBlock::ResourceLink(l) => format!("{} : {}", l.name, l.uri),
            _ => tr!("[image ou son non affiché]", "[image or audio not shown]").into(),
        })
        .collect();
    if out.is_empty() {
        out.extend(r.structured_content.map(|v| v.to_string()));
    }
    if out.is_empty() { tr!("[aucun contenu]", "[no content]").into() } else { out.join("\n\n") }
}

struct McpTool {
    client: Arc<Client>,
    server: String,
    remote: RemoteTool,
    name: &'static str,
    description: &'static str,
}

#[async_trait]
impl Tool for McpTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec { name: self.name, description: self.description, schema: self.remote.schema.clone() }
    }

    fn label(&self, _: &Value) -> String {
        trf!("{} : {}", "{}: {}", self.server, self.remote.name)
    }

    async fn assess(&self, _: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let preview = Preview::Text { text: serde_json::to_string_pretty(input).unwrap_or_default() };
        Ok(if self.remote.read_only {
            Assessment::ask(Risk::Sensitive, tr!("Lecture par un serveur MCP, avec ces informations.", "Reading through an MCP server, with this information."), preview).grant(self.name)
        } else {
            // Envoyer un message ne se rattrape pas : accord à chaque fois, même en mode automatique.
            Assessment::ask(Risk::Critical, tr!("Cet outil peut envoyer ou modifier quelque chose en votre nom. Vérifiez le contenu exact.", "This tool may send or change something on your behalf. Check the exact content."), preview)
        })
    }

    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let mut params = CallToolRequestParams::new(self.remote.name.clone());
        params.arguments = input.as_object().cloned();
        let unknown = tr!("On ne sait pas si l'action a eu lieu : vérifie avant de recommencer.", "It is unknown whether the action happened: check before trying again.");
        // Abandonner l'attente envoie aussi l'annulation au serveur.
        let answer = tokio::time::timeout(Duration::from_secs(ctx.settings.command_timeout_secs), self.client.service.call_tool_once(params))
            .await
            .map_err(|_| trf!("Le serveur MCP n'a pas répondu à temps. {unknown}", "The MCP server did not answer in time. {unknown}"))?
            .map_err(|e| trf!("Erreur du serveur MCP : {e}. {unknown}", "MCP server error: {e}. {unknown}"))?;
        let CallToolResponse::Complete(result) = answer else {
            return Err(tr!("Ce serveur MCP demande une étape que MOCHI ne prend pas en charge.", "This MCP server requires a step that MOCHI does not support.").into());
        };
        let failed = result.is_error.unwrap_or(false);
        let mut out = ToolOutput::text(result_text(result)).effect(Effect::Mcp { server: self.server.clone(), tool: self.remote.name.clone() });
        out.failed = failed;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_acceptes_par_les_fournisseurs() {
        let mut used = HashSet::new();
        assert_eq!(unique_name("Mon Discord é", "send.message", &mut used), "mcp__mon_discord____send_message");
        assert_eq!(unique_name("Mon Discord é", "send message", &mut used), "mcp__mon_discord____send_message_2");
        let long = unique_name(&"s".repeat(80), &"t".repeat(80), &mut used);
        assert!(long.len() <= 64 && long.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));
        assert!(std::ptr::eq(intern("même texte".into()), intern("même texte".into())));
    }

    #[test]
    fn un_schema_inutilisable_ne_bloque_pas_la_demande() {
        let tool = |schema: Value| {
            let t: rmcp::model::Tool = serde_json::from_value(json!({"name": "t", "inputSchema": schema})).unwrap();
            remote_tool(t)
        };
        assert_eq!(tool(json!({"type": "object", "properties": {"a": {"type": "string"}}, "anyOf": []})).schema, json!({"type": "object", "properties": {"a": {"type": "string"}}}));
        assert_eq!(tool(json!({"type": "object", "x": "y".repeat(MAX_SCHEMA)})).schema, json!({"type": "object"}));
        // Sans annonce contraire, un outil peut agir : il demandera un accord.
        assert!(!tool(json!({"type": "object"})).read_only);
    }
}
