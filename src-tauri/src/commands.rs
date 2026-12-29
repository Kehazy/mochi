//! Points d'entrée appelés par l'interface. Aucun ne renvoie de clé.

use crate::{
    agent::Agent,
    config::{self, PluginSettings, ProviderInfo, Settings, TeamLimits},
    error::{AppError, Result},
    learn::{documents, Document, Proposal, Review},
    mcp::RemoteTool,
    memory::{ActionRow, Conversation, Memory, MessageRow, ProjectTask, RunRow, Store},
    mochi_brain,
    providers::{ModelInfo, Picture},
    security::{
        approval::{Approvals, Decision, PendingApproval},
        paths,
        secrets::SecretStore,
    },
    team::{self, Artifact, ArtifactInfo, FileVersion, MemberStatus, Mission, Profile, Task, Team, TeamMemory, TeamMessage},
    tools,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

pub struct AppState {
    pub store: Arc<Store>,
    pub secrets: Arc<dyn SecretStore>,
    pub approvals: Arc<Approvals>,
    pub agent: Arc<Agent>,
    pub team: Arc<Team>,
    pub update: crate::update::Found,
}

type App<'a> = State<'a, AppState>;

#[derive(Serialize)]
pub struct PluginView {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    core: bool,
    tools: Vec<&'static str>,
    settings: PluginSettings,
}

#[derive(Serialize)]
pub struct Bootstrap {
    version: &'static str,
    /// `Windows`, `macOS` ou `Linux`.
    os: &'static str,
    /// Langue affichée, une fois `auto` résolu.
    language: &'static str,
    settings: Settings,
    providers: Vec<ProviderInfo>,
    plugins: Vec<PluginView>,
    /// Cette version peut se mettre à jour toute seule.
    updates: bool,
    /// Secrets présents dans le coffre : noms uniquement.
    secrets: BTreeMap<String, bool>,
}

fn secret_names(settings: &Settings) -> Vec<String> {
    config::providers()
        .into_iter()
        .filter(|p| p.needs_key)
        .map(|p| format!("provider:{}", p.id))
        .chain(["search:brave".into(), "search:tavily".into()])
        .chain(settings.connectors.iter().map(|c| format!("connector:{}", c.id)))
        .chain(settings.mcp_servers.iter().map(|m| format!("mcp:{}", m.id)))
        .collect()
}

fn snapshot(app: &AppHandle, state: &AppState) -> Result<Bootstrap> {
    let settings = state.store.settings()?;
    let mut secrets = BTreeMap::new();
    for name in secret_names(&settings) {
        let present = state.secrets.get(&name).map_err(AppError::Msg)?.is_some();
        secrets.insert(name, present);
    }
    Ok(Bootstrap {
        version: env!("CARGO_PKG_VERSION"),
        os: crate::os::NAME,
        language: crate::i18n::code(),
        updates: crate::update::supported(app),
        providers: config::providers(),
        plugins: tools::plugins()
            .into_iter()
            .map(|p| PluginView {
                id: p.id,
                name: p.name,
                description: p.description,
                core: p.core,
                tools: p.tools.iter().map(|t| t.spec().name).collect(),
                settings: settings.plugin(p.id),
            })
            .collect(),
        secrets,
        settings,
    })
}

#[tauri::command]
pub async fn bootstrap(app: AppHandle, state: App<'_>) -> Result<Bootstrap> {
    state.agent.adapt_to_keys(None).await?;
    snapshot(&app, &state)
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, state: App<'_>, settings: Settings) -> Result<Bootstrap> {
    settings.validate().map_err(AppError::Msg)?;
    // Le secret d'un connecteur supprimé, ou dont l'adresse change, ne doit pas rester utilisable.
    let before = state.store.settings()?;
    let brain = |s: &Settings| (s.provider == mochi_brain::ID).then(|| s.model());
    let brain_changed = brain(&before) != brain(&settings);
    for old in before.mcp_servers.iter().filter(|old| !settings.mcp_servers.iter().any(|m| m.same_target(old))) {
        state.secrets.delete(&format!("mcp:{}", old.id)).map_err(AppError::Msg)?;
    }
    state.agent.mcp.retain(&settings);
    for old in before.connectors {
        let same = settings.connectors.iter().any(|c| c.id == old.id && c.base_url == old.base_url);
        if !same {
            state.secrets.delete(&format!("connector:{}", old.id)).map_err(AppError::Msg)?;
        }
    }
    state.store.save_settings(&settings)?;
    if brain_changed {
        follow_brain(&state);
    }
    let before = crate::i18n::code();
    crate::i18n::set(&settings.language);
    if crate::i18n::code() != before {
        state.store.localize_agents(state.store.agents()?)?;
    }
    snapshot(&app, &state)
}

#[tauri::command]
pub async fn set_secret(app: AppHandle, state: App<'_>, name: String, value: String) -> Result<Bootstrap> {
    if !secret_names(&state.store.settings()?).contains(&name) {
        return Err(AppError::msg(tr!("Secret inconnu", "Unknown secret")));
    }
    if let Some(id) = name.strip_prefix("mcp:") {
        // Le serveur a lu l'ancien secret à son démarrage.
        state.agent.mcp.close(id);
    }
    let value = value.trim();
    let provider = name.strip_prefix("provider:");
    if let (Some(p), Some(real)) = (provider, crate::providers::choice::provider_of(value)) {
        // Une adresse personnalisée peut avoir ses propres clés.
        let custom = state.store.settings()?.base_urls.get(p).is_some_and(|u| !u.trim().is_empty());
        if p != real && !custom {
            let name = |id: &str| config::providers().into_iter().find(|p| p.id == id).map(|p| p.name).unwrap_or_default();
            return Err(AppError::msg(trf!("Cette clé vient de {}, pas de {}.", "This key is from {}, not {}.", name(real), name(p))));
        }
    }
    let new = provider.filter(|_| !value.is_empty() && !state.secrets.get(&name).ok().flatten().is_some_and(|k| !k.is_empty()));
    if value.is_empty() {
        state.secrets.delete(&name).map_err(AppError::Msg)?;
    } else if value.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(AppError::msg(tr!("La clé contient des espaces ou des caractères invalides.", "The key contains spaces or invalid characters.")));
    } else {
        state.secrets.set(&name, value).map_err(AppError::Msg)?;
    }
    if provider.is_some() {
        state.agent.adapt_to_keys(new).await?;
        // Une nouvelle clé peut changer de fournisseur.
        follow_brain(&state);
    }
    snapshot(&app, &state)
}

/// Clé collée sans préciser le fournisseur.
#[tauri::command]
pub async fn add_key(app: AppHandle, state: App<'_>, value: String) -> Result<Bootstrap> {
    if value.trim().chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(AppError::msg(tr!("La clé contient des espaces ou des caractères invalides.", "The key contains spaces or invalid characters.")));
    }
    state.agent.add_key(&value).await?;
    follow_brain(&state);
    snapshot(&app, &state)
}

#[tauri::command]
pub async fn list_models(state: App<'_>, provider: String) -> Result<Vec<ModelInfo>> {
    if provider == mochi_brain::ID {
        // La liste vient du disque : elle existe même quand rien n'est chargé.
        return state.agent.brain.list();
    }
    let settings = state.store.settings()?;
    let p = state.agent.provider(&settings, &provider).map_err(|e| AppError::msg(e.to_string()))?;
    p.list_models().await.map_err(|e| AppError::msg(e.to_string()))
}

/// Se connecte à un serveur MCP et renvoie ses outils.
#[tauri::command]
pub async fn test_mcp(state: App<'_>, id: String) -> Result<Vec<RemoteTool>> {
    let settings = state.store.settings()?;
    let server = settings.mcp_servers.iter().find(|m| m.id == id).ok_or_else(|| AppError::msg(tr!("Serveur MCP introuvable", "MCP server not found")))?;
    let secret = state.secrets.get(&format!("mcp:{id}")).map_err(AppError::Msg)?;
    state.agent.mcp.list(server, secret).await.map_err(AppError::Msg)
}

#[derive(Serialize)]
pub struct ConversationView {
    conversation: Conversation,
    messages: Vec<MessageRow>,
    runs: Vec<RunRow>,
    actions: Vec<ActionRow>,
    approvals: Vec<PendingApproval>,
    running: bool,
    tasks: Vec<ProjectTask>,
}

#[tauri::command]
pub async fn list_conversations(state: App<'_>, query: String) -> Result<Vec<Conversation>> {
    state.store.conversations(&query)
}

#[tauri::command]
pub async fn open_conversation(state: App<'_>, id: String) -> Result<ConversationView> {
    let conversation = state.store.conversation(&id)?;
    let tasks = match &conversation.workspace {
        Some(w) => state.store.project_tasks(w)?,
        None => vec![],
    };
    Ok(ConversationView {
        messages: state.store.messages(&id)?,
        runs: state.store.runs(&id)?,
        actions: state.store.actions(&id)?,
        approvals: state.approvals.for_conversation(&id),
        running: state.agent.is_running(&id),
        conversation,
        tasks,
    })
}

#[tauri::command]
pub async fn create_conversation(state: App<'_>, workspace: Option<String>) -> Result<Conversation> {
    let ws = workspace.map(|w| paths::check_workspace(&w)).transpose().map_err(AppError::Msg)?;
    state.store.create_conversation(tr!("Nouvelle conversation", "New conversation"), ws.map(|w| w.to_string_lossy().into_owned()).as_deref())
}

#[tauri::command]
pub async fn rename_conversation(state: App<'_>, id: String, title: String) -> Result<()> {
    let title = title.trim();
    if title.is_empty() {
        return Err(AppError::msg(tr!("Le titre est vide.", "The title is empty.")));
    }
    state.store.rename_conversation(&id, title)
}

#[tauri::command]
pub async fn delete_conversation(state: App<'_>, id: String) -> Result<()> {
    if state.agent.is_running(&id) {
        return Err(AppError::msg(tr!("Arrêtez d'abord la tâche en cours.", "Stop the running task first.")));
    }
    state.store.delete_conversation(&id)
}

/// Ouvre le sélecteur de dossier de Windows. `None` si l'utilisateur annule.
#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Result<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title(tr!("Choisir le dossier de travail", "Choose the working folder")).pick_folder(move |p| {
        let _ = tx.send(p);
    });
    let Some(picked) = rx.await.ok().flatten() else { return Ok(None) };
    let path = picked.into_path().map_err(|e| AppError::msg(e.to_string()))?;
    let path = paths::check_workspace(&path.to_string_lossy()).map_err(AppError::Msg)?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
pub async fn set_workspace(state: App<'_>, id: String, path: Option<String>) -> Result<Option<String>> {
    if state.agent.is_running(&id) {
        return Err(AppError::msg(tr!("Le dossier ne peut pas changer pendant une tâche.", "The folder cannot change during a task.")));
    }
    let path = path.map(|p| paths::check_workspace(&p)).transpose().map_err(AppError::Msg)?;
    let path = path.map(|p| p.to_string_lossy().into_owned());
    state.store.set_workspace(&id, path.as_deref())?;
    Ok(path)
}

#[tauri::command]
pub async fn send_message(state: App<'_>, id: String, text: String, images: Vec<Picture>) -> Result<RunRow> {
    state.agent.start_with(&id, &text, images)
}

#[tauri::command]
pub async fn stop_run(state: App<'_>, id: String) -> Result<bool> {
    Ok(state.agent.stop(&id))
}

#[tauri::command]
pub async fn resolve_approval(state: App<'_>, id: String, decision: Decision) -> Result<bool> {
    Ok(state.approvals.resolve(&id, decision))
}

#[tauri::command]
pub async fn list_memories(state: App<'_>, query: String) -> Result<Vec<Memory>> {
    state.store.memories(&query)
}

#[tauri::command]
pub async fn add_memory(state: App<'_>, kind: String, content: String) -> Result<Memory> {
    state.store.add_memory(&kind, &content, None)
}

#[tauri::command]
pub async fn update_memory(state: App<'_>, id: String, content: String) -> Result<()> {
    state.store.update_memory(&id, &content)
}

#[tauri::command]
pub async fn delete_memory(state: App<'_>, id: String) -> Result<bool> {
    state.store.delete_memory(&id)
}

#[derive(Serialize)]
pub struct Learning {
    proposals: Vec<Proposal>,
    reviews: Vec<Review>,
    documents: Vec<Document>,
}

#[tauri::command]
pub async fn learning(state: App<'_>) -> Result<Learning> {
    Ok(Learning { proposals: state.store.proposals()?, reviews: state.store.reviews()?, documents: state.store.documents()? })
}

/// `content` : texte accepté, que l'utilisateur a pu corriger.
#[tauri::command]
pub async fn decide_proposal(state: App<'_>, id: String, accept: bool, content: String) -> Result<()> {
    state.store.decide(&id, accept, Some(&content)).map(|_| ())
}

#[tauri::command]
pub async fn delete_review(state: App<'_>, id: String) -> Result<()> {
    state.store.delete_review(&id)
}

/// Fait choisir des documents et les étudie. Renvoie ceux qui n'ont pas pu l'être, avec la raison.
#[tauri::command]
pub async fn pick_documents(app: AppHandle, state: App<'_>) -> Result<Vec<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title(tr!("Choisir des documents à étudier", "Choose documents to study")).add_filter("Documents", documents::EXTENSIONS).pick_files(move |p| {
        let _ = tx.send(p);
    });
    let store = state.store.clone();
    let files = rx.await.ok().flatten().unwrap_or_default();
    // La lecture d'un gros PDF ne doit pas bloquer le moteur.
    let study = move || {
        let mut failed = vec![];
        for file in files {
            let Ok(path) = file.into_path() else { continue };
            let title = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let done = documents::extract(&path).and_then(|text| store.add_document(&title, &path.to_string_lossy(), &text).map_err(|e| e.to_string()));
            if let Err(e) = done {
                failed.push(trf!("{title} : {e}", "{title}: {e}"));
            }
        }
        failed
    };
    tokio::task::spawn_blocking(study).await.map_err(|e| AppError::msg(e.to_string()))
}

#[tauri::command]
pub async fn delete_document(state: App<'_>, id: String) -> Result<()> {
    state.store.delete_document(&id)
}

// --- Mochi Brain

#[tauri::command]
pub async fn brain_status(state: App<'_>) -> Result<mochi_brain::Status> {
    state.agent.brain.status()
}

/// En arrière-plan : on peut déjà écrire, la demande attendra son tour.
fn follow_brain(state: &AppState) {
    let agent = state.agent.clone();
    tokio::spawn(async move { agent.follow_brain().await });
}

/// Fait choisir un dossier de modèle. Rien n'est téléchargé ni copié. Rien si l'utilisateur annule.
#[tauri::command]
pub async fn brain_add(app: AppHandle, state: App<'_>) -> Result<Option<mochi_brain::package::Package>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = app.dialog().file().set_title(tr!("Choisir le dossier d'un modèle Mochi Brain", "Choose the folder of a Mochi Brain model"));
    if let Some(dir) = mochi_brain::start_folder(&state.store.brain_library()?) {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_folder(move |p| {
        let _ = tx.send(p);
    });
    let Some(picked) = rx.await.ok().flatten() else { return Ok(None) };
    let path = picked.into_path().map_err(|e| AppError::msg(e.to_string()))?;
    state.agent.brain.add_folder(&path.to_string_lossy()).map(Some)
}

/// Retire un modèle de la liste. Ses fichiers restent sur le disque.
#[tauri::command]
pub async fn brain_forget(state: App<'_>, path: String) -> Result<()> {
    if state.store.brain_library()?.active == path {
        state.agent.brain.unload().await?;
    }
    state.agent.brain.forget(&path)
}

#[tauri::command]
pub async fn list_actions(state: App<'_>) -> Result<Vec<ActionRow>> {
    state.store.recent_actions(500)
}

/// Ouvre un lien dans le navigateur par défaut.
#[tauri::command]
pub async fn open_link(app: AppHandle, url: String) -> Result<()> {
    let parsed = url::Url::parse(&url).map_err(|_| AppError::msg(tr!("Lien invalide", "Invalid link")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::msg(tr!("Seuls les liens web peuvent être ouverts.", "Only web links can be opened.")));
    }
    app.opener().open_url(parsed.as_str(), None::<&str>).map_err(|e| AppError::msg(e.to_string()))
}

// --- Équipe

#[derive(Serialize)]
pub struct TeamOverview {
    agents: Vec<Profile>,
    missions: Vec<Mission>,
    running: Vec<String>,
    avatars: &'static [&'static str],
    tools: Vec<&'static str>,
}

#[tauri::command]
pub async fn team_overview(state: App<'_>) -> Result<TeamOverview> {
    let mut tools: Vec<_> = team::profile::assignable_tools().into_iter().collect();
    tools.sort_unstable();
    Ok(TeamOverview {
        agents: state.store.agents()?,
        missions: state.store.missions()?,
        running: state.team.running(),
        avatars: team::profile::AVATARS,
        tools,
    })
}

#[tauri::command]
pub async fn save_agent(state: App<'_>, profile: Profile) -> Result<Profile> {
    state.team.save_agent(profile)
}

#[tauri::command]
pub async fn duplicate_agent(state: App<'_>, id: String) -> Result<Profile> {
    state.team.duplicate_agent(&id)
}

#[tauri::command]
pub async fn delete_agent(state: App<'_>, id: String) -> Result<()> {
    state.team.delete_agent(&id)
}

#[derive(Serialize)]
pub struct AgentHistory {
    memories: Vec<TeamMemory>,
    tasks: Vec<Task>,
}

/// Mémoire et missions d'un agent, ou mémoire partagée si `id` est vide.
#[tauri::command]
pub async fn agent_history(state: App<'_>, id: Option<String>) -> Result<AgentHistory> {
    Ok(AgentHistory {
        memories: state.store.team_memories(id.as_deref())?,
        tasks: id.map(|id| state.store.agent_tasks(&id, 50)).transpose()?.unwrap_or_default(),
    })
}

#[tauri::command]
pub async fn add_team_memory(state: App<'_>, agent_id: Option<String>, content: String) -> Result<TeamMemory> {
    state.store.add_team_memory(agent_id.as_deref(), tr!("l'utilisateur", "the user"), None, &content)
}

#[tauri::command]
pub async fn delete_team_memory(state: App<'_>, id: String) -> Result<()> {
    state.store.delete_team_memory(&id)
}

#[derive(Serialize)]
pub struct MissionView {
    mission: Mission,
    running: bool,
    tasks: Vec<Task>,
    messages: Vec<TeamMessage>,
    artifacts: Vec<ArtifactInfo>,
    files: Vec<FileVersion>,
    actions: Vec<ActionRow>,
    approvals: Vec<PendingApproval>,
    statuses: HashMap<String, (MemberStatus, String)>,
}

#[tauri::command]
pub async fn open_mission(state: App<'_>, id: String) -> Result<MissionView> {
    let mission = state.store.mission(&id)?;
    let approvals =
        mission.members.iter().flat_map(|m| state.approvals.for_conversation(&team::session_id(&id, &m.id))).collect();
    Ok(MissionView {
        running: state.team.is_running(&id),
        tasks: state.store.mission_tasks(&id)?,
        messages: state.store.team_messages(&id)?,
        artifacts: state.store.artifacts(&id)?,
        files: state.store.file_versions(&id)?,
        actions: state.store.mission_actions(&id)?,
        statuses: state.team.statuses(&id),
        approvals,
        mission,
    })
}

#[tauri::command]
pub async fn start_mission(state: App<'_>, objective: String, workspace: Option<String>, limits: TeamLimits) -> Result<Mission> {
    state.team.start(&objective, workspace.as_deref(), limits)
}

#[tauri::command]
pub async fn resume_mission(state: App<'_>, id: String) -> Result<Mission> {
    state.team.resume(&id)
}

#[tauri::command]
pub async fn stop_mission(state: App<'_>, id: String) -> Result<bool> {
    Ok(state.team.stop(&id))
}

/// Arrêt d'urgence : toutes les missions et toutes les conversations.
#[tauri::command]
pub async fn stop_everything(state: App<'_>) -> Result<usize> {
    let missions = state.team.running();
    for id in &missions {
        state.team.stop(id);
    }
    Ok(missions.len() + state.agent.stop_all())
}

#[tauri::command]
pub async fn delete_mission(state: App<'_>, id: String) -> Result<()> {
    if state.team.is_running(&id) {
        return Err(AppError::msg(tr!("Arrêtez d'abord la mission.", "Stop the mission first.")));
    }
    state.store.delete_mission(&id)
}

#[tauri::command]
pub async fn say_to_agent(state: App<'_>, mission_id: String, agent_id: String, text: String) -> Result<()> {
    state.team.say(&mission_id, &agent_id, &text)
}

#[tauri::command]
pub async fn read_artifact(state: App<'_>, mission_id: String, name: String, version: Option<i64>) -> Result<Artifact> {
    state.store.artifact(&mission_id, &name, version)
}

#[tauri::command]
pub async fn read_file_version(state: App<'_>, mission_id: String, path: String, version: i64) -> Result<Option<String>> {
    state.store.file_content(&mission_id, &path, version)
}

#[tauri::command]
pub async fn restore_file_version(state: App<'_>, mission_id: String, path: String, version: i64) -> Result<FileVersion> {
    state.team.restore_file(&mission_id, &path, version)
}
