//! Outils de l'agent, regroupés en plugins activables.
//!
//! Ajouter un outil : implémenter `Tool`, puis l'inscrire dans `plugins()`.

mod commands;
mod computer;
mod files;
mod memory;
mod plan;
mod project;
mod screen;
mod web;

pub(crate) use web::readable;

use crate::{
    config::Settings,
    memory::Store,
    planner::Plan,
    providers::{Picture, ToolSpec},
    security::{approval::Preview, secrets::SecretStore, Risk},
};
use async_trait::async_trait;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tokio_util::sync::CancellationToken;

pub struct ToolCtx {
    pub store: Arc<Store>,
    pub secrets: Arc<dyn SecretStore>,
    pub settings: Settings,
    pub conversation_id: String,
    pub workspace: Option<PathBuf>,
    pub cancel: CancellationToken,
    /// Sortie en direct vers l'interface.
    pub output: Arc<dyn Fn(String) + Send + Sync>,
    /// Adresses déjà vues : écrites par l'utilisateur ou renvoyées par une recherche.
    pub known_urls: Arc<Mutex<HashSet<String>>>,
}

impl ToolCtx {
    pub fn root(&self) -> Result<&Path, String> {
        self.workspace.as_deref().ok_or_else(|| {
            tr!("Aucun dossier de travail. Propose `set_workspace` si l'utilisateur a donné un chemin, \
             sinon demande-lui de choisir un dossier.", "No working folder. Propose `set_workspace` if the user gave a path, otherwise ask them to choose a folder.")
                .to_string()
        })
    }
}

pub struct Assessment {
    pub risk: Risk,
    pub reason: String,
    pub preview: Preview,
    /// Clé d'une autorisation valable pour toute la tâche. `None` : confirmation à chaque fois.
    pub grant_key: Option<String>,
    /// Empreinte de l'état montré à l'utilisateur, revérifiée juste avant d'agir.
    pub fingerprint: Option<String>,
    /// Demande un premier accord même en mode automatique, tant que `grant_key` n'est pas accordée.
    pub first_time: bool,
}

impl Assessment {
    pub fn safe() -> Self {
        Self { risk: Risk::Safe, reason: String::new(), preview: Preview::None, grant_key: None, fingerprint: None, first_time: false }
    }

    pub fn ask(risk: Risk, reason: impl Into<String>, preview: Preview) -> Self {
        Self { risk, reason: reason.into(), preview, grant_key: None, fingerprint: None, first_time: false }
    }

    pub fn grant(mut self, key: impl Into<String>) -> Self {
        self.grant_key = Some(key.into());
        self
    }
}

/// Conséquence constatée par l'application. Sert au bilan affiché à côté du rapport du modèle.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Effect {
    FileCreated { path: String },
    FileModified { path: String, added: usize, removed: usize },
    FileDeleted { path: String },
    FileMoved { from: String, to: String },
    Command { command: String, exit_code: Option<i32> },
    HttpSent { method: String, url: String, status: u16 },
    /// Site ou application ouvert à l'écran.
    Opened { target: String },
    /// Appel d'un outil d'un serveur MCP.
    Mcp { server: String, tool: String },
    /// Geste ou regard dans une fenêtre de l'utilisateur.
    Screen { app: String, action: String },
}

/// Changement d'état de la conversation demandé par un outil.
#[derive(Debug, Clone)]
pub enum Signal {
    Plan(Plan),
    Workspace(PathBuf),
}

#[derive(Default)]
pub struct ToolOutput {
    pub text: String,
    /// L'outil a fonctionné mais le résultat est un échec, par exemple des tests en erreur.
    pub failed: bool,
    pub effects: Vec<Effect>,
    /// Captures jointes au résultat.
    pub images: Vec<Picture>,
    pub signal: Option<Signal>,
}

impl ToolOutput {
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Default::default() }
    }

    pub fn effect(mut self, e: Effect) -> Self {
        self.effects.push(e);
        self
    }
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn spec(&self) -> ToolSpec;
    /// Intitulé court affiché à l'utilisateur.
    fn label(&self, input: &Value) -> String;
    /// Évalue le risque et prépare l'aperçu, sans rien modifier.
    async fn assess(&self, _ctx: &ToolCtx, _input: &Value) -> Result<Assessment, String> {
        Ok(Assessment::safe())
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, approved: &Assessment) -> Result<ToolOutput, String>;
}

pub struct Plugin {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// Indispensable au fonctionnement de l'agent : ne peut pas être désactivé.
    pub core: bool,
    pub tools: Vec<Arc<dyn Tool>>,
}

pub fn plugins() -> Vec<Plugin> {
    let mut all = vec![
        Plugin {
            id: "core",
            name: tr!("Planification", "Planning"),
            description: tr!("Tient le plan de la tâche et le dossier de travail.", "Keeps the task plan and the working folder."),
            core: true,
            tools: vec![Arc::new(plan::UpdatePlan), Arc::new(plan::SetWorkspace)],
        },
        Plugin {
            id: "files",
            name: tr!("Fichiers", "Files"),
            description: tr!("Lit, cherche, écrit, modifie, déplace et met à la corbeille, dans le dossier de travail uniquement.", "Reads, searches, writes, edits, moves and recycles files, in the working folder only."),
            core: false,
            tools: vec![
                Arc::new(files::ListDir),
                Arc::new(files::ReadFile),
                Arc::new(files::SearchFiles),
                Arc::new(files::WriteFile),
                Arc::new(files::EditFile),
                Arc::new(files::MoveFile),
                Arc::new(files::DeleteFile),
            ],
        },
        Plugin {
            id: "project",
            name: tr!("Projets", "Projects"),
            description: tr!("Analyse la structure d'un projet, crée un squelette et suit une liste de tâches.", "Analyzes a project's structure, creates a skeleton and tracks a task list."),
            core: false,
            tools: vec![Arc::new(project::AnalyzeProject), Arc::new(project::CreateProject), Arc::new(project::ProjectTasks)],
        },
        Plugin {
            id: "commands",
            name: tr!("Commandes et diagnostics", "Commands and diagnostics"),
            description: tr!("Exécute des commandes confirmées et relève les erreurs de compilation, de lint et de test.", "Runs confirmed commands and picks out build, lint and test errors."),
            core: false,
            tools: vec![Arc::new(commands::RunCommand), Arc::new(commands::Diagnose)],
        },
        Plugin {
            id: "web",
            name: "Web",
            description: tr!("Cherche sur le web et lit des pages publiques.", "Searches the web and reads public pages."),
            core: false,
            tools: vec![Arc::new(web::WebSearch), Arc::new(web::FetchUrl)],
        },
        Plugin {
            id: "api",
            name: tr!("API externes", "External APIs"),
            description: tr!("Appelle vos connecteurs et d'autres API HTTP. Les secrets restent invisibles pour le modèle.", "Calls your connectors and other HTTP APIs. Secrets stay invisible to the model."),
            core: false,
            tools: vec![Arc::new(web::HttpRequest)],
        },
        Plugin {
            id: "computer",
            name: tr!("Ordinateur", "Computer"),
            description: tr!("Ouvre des sites dans votre navigateur et des applications installées.", "Opens websites in your browser and installed applications."),
            core: false,
            tools: vec![Arc::new(computer::OpenUrl), Arc::new(computer::OpenApp)],
        },
        // Désactivé tant que l'utilisateur ne l'active pas : voir `Settings::plugin`.
        Plugin {
            id: "screen",
            name: tr!("Contrôle de l'écran", "Screen control"),
            description: tr!("Regarde une fenêtre, y clique et y tape à votre place. Votre accord est demandé pour chaque application, et pour chaque texte tapé, même en mode automatique. Ctrl+Alt+S arrête tout.", "Looks at a window, clicks and types in it for you. Your approval is requested for each application, and for each text typed, even in automatic mode. Ctrl+Alt+S stops everything."),
            core: false,
            tools: screen::all(),
        },
        // Ses outils viennent des serveurs, au début de chaque tâche : voir `mcp`.
        Plugin {
            id: "mcp",
            name: tr!("Serveurs MCP", "MCP servers"),
            description: tr!("Donne accès aux outils de vos serveurs MCP. Tout ce qui peut envoyer ou modifier demande votre accord à chaque fois, même en mode automatique.", "Gives access to the tools of your MCP servers. Anything that may send or change something asks for your approval every time, even in automatic mode."),
            core: false,
            tools: vec![],
        },
        Plugin {
            id: "memory",
            name: tr!("Mémoire", "Memory"),
            description: tr!("Retient vos préférences et vos corrections, étudie des documents et retrouve d'anciens travaux.", "Remembers your preferences and corrections, studies documents and finds past work."),
            core: false,
            tools: vec![Arc::new(memory::Remember), Arc::new(memory::Recall), Arc::new(memory::Forget), Arc::new(memory::StudyDocument), Arc::new(memory::SearchKnowledge), Arc::new(memory::ProposeImprovement)],
        },
    ];
    // Regarder et piloter une fenêtre n'est écrit que pour Windows : ailleurs, le plugin n'est pas proposé.
    all.retain(|p| cfg!(windows) || p.id != "screen");
    all
}

/// Outils actifs selon les réglages, avec l'identifiant de leur plugin.
pub fn active(settings: &Settings) -> Vec<(&'static str, Arc<dyn Tool>)> {
    plugins()
        .into_iter()
        .filter(|p| p.core || settings.plugin(p.id).enabled)
        .filter(|p| p.id != "memory" || settings.memory_enabled)
        .flat_map(|p| p.tools.into_iter().map(move |t| (p.id, t)))
        .collect()
}

/// Outils d'une tâche : ceux des réglages, ou ceux de l'agent d'équipe et ses outils de collaboration.
pub fn available(settings: &Settings, team: Option<&TeamTools>) -> Vec<(&'static str, Arc<dyn Tool>)> {
    let Some(team) = team else { return active(settings) };
    active(settings)
        .into_iter()
        // Le plan, le dossier et la mémoire d'une mission sont gérés par l'équipe.
        .filter(|(p, t)| !matches!(*p, "core" | "memory") && team.allowed.iter().any(|a| a == t.spec().name))
        // Mémoriser suit les confirmations de l'agent, comme le plugin Mémoire ; le reste n'agit que dans la mission.
        .chain(team.tools.iter().map(|t| (if t.spec().name == "team_remember" { "memory" } else { "team" }, t.clone())))
        .collect()
}

/// Outils d'un agent d'équipe, figés au lancement de la mission.
pub struct TeamTools {
    pub allowed: Vec<String>,
    pub tools: Vec<Arc<dyn Tool>>,
}

/// Vérifie les arguments : champs requis, types et valeurs permises.
pub fn validate(schema: &Value, input: &Value) -> Result<(), String> {
    if let Some(raw) = input.get(crate::providers::INVALID_ARGS) {
        let raw: String = raw.as_str().unwrap_or("").chars().take(200).collect();
        return Err(trf!("Arguments illisibles, ce n'est pas un objet JSON complet : {raw}", "Unreadable arguments, this is not a complete JSON object: {raw}"));
    }
    check("arguments", schema, input)
}

fn check(at: &str, schema: &Value, v: &Value) -> Result<(), String> {
    let kind = schema["type"].as_str().unwrap_or("");
    let ok = match kind {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "integer" => v.is_i64() || v.is_u64(),
        "boolean" => v.is_boolean(),
        _ => true,
    };
    if !ok {
        return Err(trf!("`{at}` doit être de type {kind}.", "`{at}` must be of type {kind}."));
    }
    if let Some(allowed) = schema["enum"].as_array() {
        if !allowed.contains(v) {
            return Err(trf!("`{at}` doit valoir l'une de ces valeurs : {}", "`{at}` must be one of these values: {}", Value::Array(allowed.clone())));
        }
    }
    for key in schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        if v.get(key).is_none_or(Value::is_null) {
            return Err(trf!("Il manque `{key}`.", "`{key}` is missing."));
        }
    }
    if let (Some(props), Some(obj)) = (schema["properties"].as_object(), v.as_object()) {
        for (k, val) in obj.iter().filter(|(_, val)| !val.is_null()) {
            if let Some(s) = props.get(k) {
                check(k, s, val)?;
            }
        }
    }
    if let Some(items) = v.as_array().filter(|_| schema["items"].is_object()) {
        for (i, item) in items.iter().enumerate() {
            check(&format!("{at}[{i}]"), &schema["items"], item)?;
        }
    }
    Ok(())
}

pub(crate) fn s<'a>(input: &'a Value, key: &str) -> &'a str {
    input[key].as_str().unwrap_or("")
}

pub(crate) fn short(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or("");
    if line.chars().count() > max || text.lines().count() > 1 {
        format!("{}…", line.chars().take(max).collect::<String>())
    } else {
        line.to_string()
    }
}

/// Garde le début et la fin d'un texte trop long.
pub fn truncate_middle(text: &str, max: usize) -> String {
    let n = text.chars().count();
    if n <= max {
        return text.to_string();
    }
    let (head, tail) = (max * 2 / 3, max / 3);
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(n - tail).collect();
    trf!("{start}\n\n[… {} caractères omis …]\n\n{end}", "{start}\n\n[… {} characters omitted …]\n\n{end}", n - head - tail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn noms_uniques_et_schemas_valides() {
        let mut seen = HashSet::new();
        for (_, t) in active(&Settings::default()) {
            let spec = t.spec();
            assert!(seen.insert(spec.name), "{} en double", spec.name);
            assert_eq!(spec.schema["type"], "object", "{}", spec.name);
        }
        assert_eq!(seen.len(), 25);
    }

    #[test]
    fn valide_les_arguments() {
        let schema = json!({"type": "object", "required": ["a"], "properties": {
            "a": {"type": "string", "enum": ["x", "y"]}, "n": {"type": "integer"},
            "l": {"type": "array", "items": {"type": "object", "required": ["t"]}}
        }});
        assert!(validate(&schema, &json!({"a": "x", "n": 1, "l": [{"t": 1}]})).is_ok());
        assert!(validate(&schema, &json!({"a": "x", "n": null})).is_ok());
        for bad in [json!({}), json!({"a": "z"}), json!({"a": "x", "n": "1"}), json!({"a": "x", "l": [{}]}), json!({"__invalid_json": "{\"a"})] {
            assert!(validate(&schema, &bad).is_err(), "{bad}");
        }
    }
}
