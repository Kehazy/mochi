//! Exécute un appel d'outil : contrôle, confirmation, exécution, journal.

use crate::{
    config::{PluginPolicy, Settings},
    events::{AgentEvent, Envelope, EventSink},
    memory::{new_id, now, ActionRow, Store},
    planner::Plan,
    providers::{Block, Picture, Usage},
    security::{
        approval::{Approvals, Decision, PendingApproval},
        needs_approval,
        secrets::{redact, SecretStore},
        Risk,
    },
    tools::{self, Effect, Signal, TeamTools, Tool, ToolCtx},
};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::OwnedMutexGuard;
use tokio_util::sync::CancellationToken;

/// Protège les fichiers communs d'une équipe : conflits et versions.
#[async_trait::async_trait]
pub trait FileGuard: Send + Sync {
    /// Refuse d'écraser une version que l'agent n'a pas lue.
    fn check(&self, root: &Path, tool: &str, input: &Value) -> Result<(), String>;
    /// Une seule modification à la fois.
    async fn lock(&self) -> OwnedMutexGuard<()>;
    fn before(&self, root: &Path, tool: &str, input: &Value);
    fn after(&self, root: &Path, tool: &str, input: &Value, effects: &[Effect]);
}

/// Ce que l'équipe ajoute à la boucle d'un agent.
pub trait Hooks: Send + Sync {
    /// Messages arrivés pendant que l'agent travaille.
    fn incoming(&self) -> Option<String>;
    /// Compte la consommation. `Err` arrête l'agent : la limite de la mission est atteinte.
    fn spend(&self, usage: Usage) -> Result<(), String>;
    /// La mission est terminée : inutile de rappeler le modèle.
    fn finished(&self) -> bool;
}

pub struct TeamContext {
    pub tools: TeamTools,
    pub guard: Arc<dyn FileGuard>,
    pub hooks: Arc<dyn Hooks>,
}

/// État d'une tâche en cours.
pub struct RunState {
    pub conversation_id: String,
    pub run_id: String,
    pub cancel: CancellationToken,
    pub workspace: Mutex<Option<PathBuf>>,
    pub plan: Mutex<Option<Plan>>,
    pub grants: Mutex<HashSet<String>>,
    pub known_urls: Arc<Mutex<HashSet<String>>>,
    pub system: String,
    /// Présent pour un agent d'équipe, absent pour la conversation simple.
    pub team: Option<TeamContext>,
    /// Outils des serveurs MCP, chargés au début de la tâche puis figés.
    pub mcp: tokio::sync::OnceCell<Vec<Arc<dyn Tool>>>,
}

impl RunState {
    pub fn tools(&self, settings: &Settings) -> Vec<(&'static str, Arc<dyn Tool>)> {
        let mut list = tools::available(settings, self.team.as_ref().map(|t| &t.tools));
        list.extend(self.mcp.get().into_iter().flatten().map(|t| ("mcp", t.clone())));
        list
    }
}

pub struct Executor {
    pub store: Arc<Store>,
    pub secrets: Arc<dyn SecretStore>,
    pub approvals: Arc<Approvals>,
    pub sink: Arc<dyn EventSink>,
}

enum Outcome {
    Ok(String),
    /// L'outil a tourné, mais le résultat est un échec.
    Failed(String),
    Error(String),
    Denied(String),
    Cancelled,
}

impl Executor {
    pub fn emit(&self, conversation_id: &str, event: AgentEvent) {
        self.sink.emit(Envelope { conversation_id: conversation_id.into(), event });
    }

    /// Valeurs à masquer partout où elles pourraient apparaître.
    pub fn known_secrets(&self, settings: &Settings) -> Vec<String> {
        crate::config::providers()
            .iter()
            .map(|p| format!("provider:{}", p.id))
            .chain(["search:brave".into(), "search:tavily".into()])
            .chain(settings.connectors.iter().map(|c| format!("connector:{}", c.id)))
            .chain(settings.mcp_servers.iter().map(|m| format!("mcp:{}", m.id)))
            .filter_map(|n| self.secrets.get(&n).ok().flatten())
            .collect()
    }

    /// Renvoie toujours un résultat pour le modèle, y compris en cas de refus ou d'arrêt.
    pub async fn execute(&self, run: &RunState, settings: &Settings, id: &str, name: &str, input: &Value) -> Block {
        let secrets = self.known_secrets(settings);
        let tool = run.tools(settings).into_iter().find(|(_, t)| t.spec().name == name);
        let label = tool.as_ref().map_or_else(|| trf!("Outil inconnu : {name}", "Unknown tool: {name}"), |(_, t)| t.label(input));
        let mut action = ActionRow {
            id: new_id(),
            conversation_id: run.conversation_id.clone(),
            run_id: run.run_id.clone(),
            tool_use_id: id.into(),
            tool: name.into(),
            label: redact(&label, &secrets),
            input: serde_json::from_str(&redact(&input.to_string(), &secrets)).unwrap_or(Value::Null),
            risk: "safe".into(),
            decision: "auto".into(),
            status: "running".into(),
            output: String::new(),
            effects: json!([]),
            duration_ms: 0,
            created_at: now(),
        };
        self.record(run, &action);

        let mut images = vec![];
        let start = Instant::now();
        let outcome = match tool {
            Some((plugin, tool)) => self.perform(run, settings, plugin, tool.as_ref(), input, &mut action, &mut images).await,
            None => Outcome::Error(tr!("Cet outil n'existe pas ou son plugin est désactivé.", "This tool does not exist or its plugin is disabled.").into()),
        };
        action.duration_ms = start.elapsed().as_millis() as i64;

        let (status, text, is_error) = match outcome {
            Outcome::Ok(t) => ("ok", t, false),
            Outcome::Failed(t) => ("error", t, true),
            Outcome::Error(t) => ("error", t, true),
            Outcome::Denied(t) => ("denied", t, true),
            Outcome::Cancelled => ("cancelled", tr!("Action arrêtée par l'utilisateur.", "Action stopped by the user.").into(), true),
        };
        // Le contexte d'un petit modèle local serait saturé par une seule grosse sortie.
        let max = (settings.context_budget() * 3 / 5).min(30_000);
        let text = tools::truncate_middle(&redact(&text, &secrets), max);
        action.status = status.into();
        action.output = tools::truncate_middle(&text, 12_000);
        action.effects = serde_json::from_str(&redact(&action.effects.to_string(), &secrets)).unwrap_or(json!([]));
        self.record(run, &action);
        Block::ToolResult { tool_use_id: id.into(), name: name.into(), content: text, is_error, images }
    }

    fn record(&self, run: &RunState, action: &ActionRow) {
        if let Err(e) = self.store.save_action(action) {
            self.emit(&run.conversation_id, AgentEvent::Notice { text: trf!("Journal non enregistré. {e}", "Log not saved. {e}") });
        }
        self.emit(&run.conversation_id, AgentEvent::Action { action: action.clone() });
    }

    #[allow(clippy::too_many_arguments)]
    async fn perform(
        &self,
        run: &RunState,
        settings: &Settings,
        plugin: &str,
        tool: &dyn Tool,
        input: &Value,
        action: &mut ActionRow,
        images: &mut Vec<Picture>,
    ) -> Outcome {
        if let Err(e) = tools::validate(&tool.spec().schema, input) {
            return Outcome::Error(e);
        }
        let (sink, conv, action_id) = (self.sink.clone(), run.conversation_id.clone(), action.id.clone());
        let ctx = ToolCtx {
            store: self.store.clone(),
            secrets: self.secrets.clone(),
            settings: settings.clone(),
            conversation_id: run.conversation_id.clone(),
            workspace: run.workspace.lock().unwrap().clone(),
            cancel: run.cancel.clone(),
            output: Arc::new(move |chunk| {
                sink.emit(Envelope {
                    conversation_id: conv.clone(),
                    event: AgentEvent::ActionOutput { action_id: action_id.clone(), chunk },
                })
            }),
            known_urls: run.known_urls.clone(),
        };
        let shared = run.team.as_ref().zip(ctx.workspace.as_deref()).filter(|_| plugin == "files" || plugin == "project");
        if let Some((team, root)) = shared {
            if let Err(e) = team.guard.check(root, &action.tool, input) {
                return Outcome::Error(e);
            }
        }
        let assessment = match tool.assess(&ctx, input).await {
            Ok(a) => a,
            Err(e) => {
                if e.starts_with(tr!("Commande bloquée", "Command blocked")) {
                    action.decision = "blocked".into();
                }
                return Outcome::Error(e);
            }
        };
        action.risk = json!(assessment.risk).as_str().unwrap_or("").into();

        // Le plan ne touche que l'affichage : le confirmer n'aurait pas de sens.
        let policy = if plugin == "core" || plugin == "team" { PluginPolicy::Standard } else { settings.plugin(plugin).policy };
        let granted = assessment.grant_key.as_ref().is_some_and(|k| run.grants.lock().unwrap().contains(k));
        if granted {
            action.decision = "approved_task".into();
        }
        if needs_approval(assessment.risk, policy, granted) || (assessment.first_time && !granted) {
            let approval = PendingApproval {
                id: new_id(),
                conversation_id: run.conversation_id.clone(),
                tool: action.tool.clone(),
                label: action.label.clone(),
                risk: assessment.risk,
                reason: assessment.reason.clone(),
                preview: assessment.preview.clone(),
                grantable: assessment.grant_key.is_some(),
            };
            let approval_id = approval.id.clone();
            let answer = self.approvals.register(approval.clone());
            self.emit(&run.conversation_id, AgentEvent::Phase { phase: "approval", detail: action.label.clone() });
            self.emit(&run.conversation_id, AgentEvent::ApprovalRequested { approval });
            let decision = tokio::select! {
                biased;
                _ = run.cancel.cancelled() => None,
                d = answer => d.ok(),
            };
            self.approvals.discard(&approval_id);
            self.emit(&run.conversation_id, AgentEvent::ApprovalResolved { approval_id });
            match decision {
                None => return Outcome::Cancelled,
                Some(Decision::Deny { feedback }) => {
                    action.decision = "denied".into();
                    let feedback = feedback.trim();
                    return Outcome::Denied(if feedback.is_empty() {
                        tr!("L'utilisateur a refusé cette action. Elle n'a pas été exécutée.", "The user refused this action. It was not executed.").into()
                    } else {
                        trf!("L'utilisateur a refusé cette action, qui n'a pas été exécutée. Son commentaire : {feedback}", "The user refused this action, which was not executed. Their comment: {feedback}")
                    });
                }
                Some(Decision::Allow) => action.decision = "approved".into(),
                Some(Decision::AllowForTask) => {
                    action.decision = "approved_task".into();
                    if let Some(k) = &assessment.grant_key {
                        run.grants.lock().unwrap().insert(k.clone());
                    }
                }
            }
        }
        if run.cancel.is_cancelled() {
            return Outcome::Cancelled;
        }
        self.emit(&run.conversation_id, AgentEvent::Phase { phase: "tool", detail: action.label.clone() });
        self.record(run, action);

        // Revérifié après la confirmation : un collègue a pu écrire pendant l'attente.
        let _lock = match shared.filter(|_| assessment.risk != Risk::Safe) {
            Some((team, root)) => {
                let lock = team.guard.lock().await;
                if let Err(e) = team.guard.check(root, &action.tool, input) {
                    return Outcome::Error(e);
                }
                team.guard.before(root, &action.tool, input);
                Some(lock)
            }
            None => None,
        };

        // `run_command` gère lui-même l'arrêt, pour tuer ses processus et rendre la sortie partielle.
        let work = tool.run(&ctx, input, &assessment);
        let result = if plugin == "commands" {
            work.await
        } else {
            tokio::select! {
                biased;
                _ = run.cancel.cancelled() => return Outcome::Cancelled,
                r = work => r,
            }
        };
        match result {
            Err(e) => Outcome::Error(e),
            Ok(out) => {
                action.effects = json!(out.effects);
                *images = out.images;
                if let Some((team, root)) = shared {
                    team.guard.after(root, &action.tool, input, &out.effects);
                }
                match out.signal {
                    Some(Signal::Plan(plan)) => {
                        *run.plan.lock().unwrap() = Some(plan.clone());
                        self.emit(&run.conversation_id, AgentEvent::Plan { plan });
                    }
                    Some(Signal::Workspace(path)) => {
                        let shown = path.to_string_lossy().into_owned();
                        *run.workspace.lock().unwrap() = Some(path);
                        // Les autorisations données valaient pour l'ancien dossier.
                        run.grants.lock().unwrap().clear();
                        self.emit(&run.conversation_id, AgentEvent::Workspace { path: shown });
                    }
                    None => {}
                }
                if out.failed { Outcome::Failed(out.text) } else { Outcome::Ok(out.text) }
            }
        }
    }
}
