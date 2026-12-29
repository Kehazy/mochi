//! Boucle de l'agent : interroge le modèle, exécute ses outils, recommence jusqu'au résultat.

use crate::{
    brain,
    config::Settings,
    error::{AppError, Result},
    events::{AgentEvent, EventSink},
    executor::{Executor, RunState},
    learn::Work,
    mcp::Hub,
    mochi_brain::{self, Brain, MochiBrainProvider},
    memory::{now, MessageRow, RunRow, Store},
    providers::{self, Block, ChatRequest, Completion, Delta, Picture, ProviderError, Role, StopReason, ToolSpec, Usage},
    security::{
        approval::Approvals,
        secrets::{redact, SecretStore},
    },
    tools,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};
use tokio_util::sync::CancellationToken;

const MAX_ATTEMPTS: u32 = 5;
const MAX_IMAGES: usize = 5;
/// Nombre d'échecs identiques avant de refuser de relancer le même appel.
const MAX_SAME_FAILURE: u32 = 2;

pub struct Agent {
    pub(crate) exec: Executor,
    pub(crate) mcp: Hub,
    /// Modèle local, partagé par la conversation et tous les agents.
    pub brain: Arc<Brain>,
    http: reqwest::Client,
    active: Mutex<HashMap<String, CancellationToken>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum End {
    Completed,
    Cancelled,
    Limit,
    Failed(String),
}

impl From<AppError> for End {
    fn from(e: AppError) -> Self {
        End::Failed(e.to_string())
    }
}

pub(crate) fn urls_in(text: &str) -> Vec<String> {
    static URL: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r#"https?://[^\s<>"'\)\]]+"#).unwrap());
    URL.find_iter(text)
        .filter_map(|m| url::Url::parse(m.as_str().trim_end_matches(['.', ',', ';', ':', '!', '?'])).ok())
        .map(Into::into)
        .collect()
}

impl Agent {
    pub fn new(store: Arc<Store>, secrets: Arc<dyn SecretStore>, approvals: Arc<Approvals>, sink: Arc<dyn EventSink>) -> Arc<Self> {
        Arc::new(Self {
            brain: Brain::new(store.clone()),
            exec: Executor { store, secrets, approvals, sink },
            mcp: Hub::default(),
            http: providers::http_client(),
            active: Mutex::default(),
        })
    }

    pub fn is_running(&self, conversation_id: &str) -> bool {
        self.active.lock().unwrap().contains_key(conversation_id)
    }

    pub fn busy(&self) -> bool {
        !self.active.lock().unwrap().is_empty()
    }

    /// Arrête la tâche : la requête réseau est abandonnée et les processus sont tués.
    pub fn stop(&self, conversation_id: &str) -> bool {
        let token = self.active.lock().unwrap().get(conversation_id).cloned();
        token.inspect(CancellationToken::cancel).is_some()
    }

    /// Arrêt d'urgence. Renvoie le nombre de tâches arrêtées.
    pub fn stop_all(&self) -> usize {
        let active = self.active.lock().unwrap();
        for token in active.values() {
            token.cancel();
        }
        active.len()
    }

    /// Fournisseur configuré, pour l'agent ou pour un test de connexion.
    pub fn provider(&self, settings: &Settings, id: &str) -> std::result::Result<Box<dyn providers::Provider>, ProviderError> {
        if id == mochi_brain::ID {
            self.brain.ready(settings.models.get(id).map_or("", String::as_str))?;
            return Ok(Box::new(MochiBrainProvider { brain: self.brain.clone() }));
        }
        let key = self.exec.secrets.get(&format!("provider:{id}")).map_err(ProviderError::NotConfigured)?;
        providers::build(settings, id, key, self.http.clone())
    }

    /// Fait lire d'avance à Mochi Brain la consigne et les outils d'une conversation.
    pub async fn prepare_brain(&self) -> Result<()> {
        let settings = self.exec.store.settings()?;
        let tools = if self.brain.supports_tools(&settings.model()) { tools::active(&settings).iter().map(|(_, t)| t.spec()).collect() } else { vec![] };
        let req = ChatRequest {
            model: String::new(),
            system: brain::system_prompt().into(),
            messages: vec![],
            tools,
            effort: (settings.effort != "auto").then(|| settings.effort.clone()),
            num_ctx: 0,
        };
        self.brain.prepare(&req).await;
        Ok(())
    }

    /// Suit le réglage général : charge Mochi Brain s'il est choisi, pour qu'il soit prêt au premier message,
    /// et libère la mémoire sinon. Un échec sera expliqué à la première demande.
    pub async fn follow_brain(&self) {
        let chosen = || self.exec.store.settings().ok().filter(|s| s.provider == mochi_brain::ID).map(|s| s.model());
        if let Some(model) = chosen() {
            if matches!(self.brain.wake(&model).await, Ok(true)) && chosen().as_ref() == Some(&model) {
                let _ = self.prepare_brain().await;
            }
        }
        // Peut avoir changé pendant le chargement. Une réponse en cours se termine d'abord.
        while chosen().is_none() && self.brain.unload().await.is_err() {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// Place disponible pour une conversation. Celle d'un modèle Mochi Brain vient du modèle lui-même.
    fn context_budget(&self, settings: &Settings) -> usize {
        let own = (settings.provider == mochi_brain::ID).then(|| self.brain.context_length(&settings.model())).flatten();
        own.unwrap_or_else(|| settings.context_budget())
    }

    fn has_key(&self, provider: &str) -> bool {
        self.exec.secrets.get(&format!("provider:{provider}")).ok().flatten().is_some_and(|k| !k.trim().is_empty())
    }

    /// Règle MOCHI sur une clé que l'utilisateur possède : `wanted`, sinon la première trouvée si le fournisseur
    /// actuel n'en a pas. Choisit aussi un modèle s'il en manque un. Les réglages qui marchent ne changent pas.
    pub async fn adapt_to_keys(&self, wanted: Option<&str>) -> Result<()> {
        let mut s = self.exec.store.settings()?;
        let all = crate::config::providers();
        let usable = |id: &str| all.iter().any(|p| p.id == id && !p.needs_key) || self.has_key(id);
        let target = match wanted.filter(|w| self.has_key(w)) {
            Some(w) => w.to_string(),
            None if usable(&s.provider) => s.provider.clone(),
            None => match all.iter().find(|p| self.has_key(&p.id)) {
                Some(p) => p.id.clone(),
                None => return Ok(()),
            },
        };
        let mut changed = target != s.provider;
        s.provider = target;
        if s.model().is_empty() {
            let provider = self.provider(&s, &s.provider).map_err(|e| AppError::msg(e.to_string()))?;
            // Hors ligne, le fournisseur est quand même choisi : le modèle se choisira plus tard.
            let models = tokio::time::timeout(Duration::from_secs(10), provider.list_models()).await.ok().and_then(|r| r.ok()).unwrap_or_default();
            if let Some(m) = providers::choice::first_model(&s.provider, &models) {
                s.models.insert(s.provider.clone(), m);
                changed = true;
            }
        }
        if changed {
            self.exec.store.save_settings(&s)?;
        }
        Ok(())
    }

    /// Ajoute une clé de n'importe quel fournisseur pris en charge, et s'en sert. Une clé refusée n'est pas gardée.
    pub async fn add_key(&self, key: &str) -> Result<()> {
        let id = providers::choice::provider_of(key).ok_or_else(|| {
            AppError::msg(tr!("Clé non reconnue. MOCHI accepte les clés Anthropic (sk-ant-…), OpenAI (sk-…), xAI (xai-…), OpenRouter (sk-or-…) et Groq (gsk_…).", "Key not recognized. MOCHI accepts keys from Anthropic (sk-ant-…), OpenAI (sk-…), xAI (xai-…), OpenRouter (sk-or-…) and Groq (gsk_…)."))
        })?;
        let name = format!("provider:{id}");
        let provider = providers::build(&self.exec.store.settings()?, id, Some(key.trim().into()), self.http.clone()).map_err(|e| AppError::msg(e.to_string()))?;
        if let Err(e @ ProviderError::Auth(_)) = provider.list_models().await {
            return Err(AppError::msg(redact(&e.to_string(), &[key.trim().to_string()])));
        }
        self.exec.secrets.set(&name, key.trim()).map_err(AppError::Msg)?;
        self.adapt_to_keys(Some(id)).await
    }

    /// Enregistre le message et lance la tâche en arrière-plan.
    pub fn start(self: &Arc<Self>, conversation_id: &str, text: &str) -> Result<RunRow> {
        self.start_with(conversation_id, text, vec![])
    }

    pub fn start_with(self: &Arc<Self>, conversation_id: &str, text: &str, images: Vec<Picture>) -> Result<RunRow> {
        let text = text.trim();
        if text.is_empty() && images.is_empty() {
            return Err(AppError::msg(tr!("Le message est vide.", "The message is empty.")));
        }
        if images.len() > MAX_IMAGES {
            return Err(AppError::msg(trf!("{MAX_IMAGES} images au plus par message.", "{MAX_IMAGES} images at most per message.")));
        }
        images.iter().try_for_each(Picture::validate).map_err(AppError::Msg)?;
        let store = self.exec.store.clone();
        let settings = store.settings()?;
        // Échoue tout de suite, avec un message clair, si rien n'est configuré.
        self.provider(&settings, &settings.provider).map_err(|e| AppError::msg(e.to_string()))?;
        if settings.model().is_empty() {
            return Err(AppError::msg(tr!("Aucun modèle choisi. Sélectionnez-en un dans Paramètres > Modèles IA.", "No model selected. Choose one in Settings > AI models.")));
        }
        let conv = store.conversation(conversation_id)?;
        let cancel = CancellationToken::new();
        {
            let mut active = self.active.lock().unwrap();
            if active.contains_key(conversation_id) {
                return Err(AppError::msg(tr!("Une tâche est déjà en cours dans cette conversation.", "A task is already running in this conversation.")));
            }
            active.insert(conversation_id.into(), cancel.clone());
        }
        let prepared = (|| -> Result<(RunRow, MessageRow, RunState)> {
            let history = store.messages(conversation_id)?;
            let run = store.start_run(conversation_id)?;
            if history.is_empty() {
                store.rename_conversation(conversation_id, &if text.is_empty() { "Image".into() } else { tools::short(text, 60) })?;
            }
            // Un dossier supprimé depuis n'est plus utilisable.
            let workspace = conv.workspace.clone().filter(|w| PathBuf::from(w).is_dir());
            let mut blocks: Vec<Block> = images.into_iter().map(Block::Image).collect();
            if !text.is_empty() {
                blocks.push(Block::Text { text: text.into() });
            }
            if let Some(c) = brain::context(&store, &settings, workspace.as_deref(), &history)? {
                blocks.insert(0, Block::Context { text: c });
            }
            if let Some(c) = brain::lessons(&store, &settings, workspace.as_deref(), text, &history)? {
                blocks.insert(0, Block::Context { text: c });
            }
            let known: HashSet<String> = history
                .iter()
                .filter(|m| m.role == Role::User)
                .flat_map(|m| m.blocks.iter())
                .filter_map(|b| if let Block::Text { text } = b { Some(urls_in(text)) } else { None })
                .flatten()
                .chain(urls_in(text))
                .collect();
            let plan = conv.plan.filter(|p| !p.open_steps().is_empty());
            if plan.is_none() {
                store.set_plan(conversation_id, None)?;
            }
            let message = store.add_message(conversation_id, &run.id, Role::User, blocks)?;
            let state = RunState {
                conversation_id: conversation_id.into(),
                run_id: run.id.clone(),
                cancel,
                workspace: Mutex::new(workspace.map(PathBuf::from)),
                plan: Mutex::new(plan),
                grants: Mutex::default(),
                known_urls: Arc::new(Mutex::new(known)),
                system: brain::system_prompt().into(),
                team: None,
                mcp: Default::default(),
            };
            Ok((run, message, state))
        })();
        let (run, message, state) = match prepared {
            Ok(p) => p,
            Err(e) => {
                self.active.lock().unwrap().remove(conversation_id);
                return Err(e);
            }
        };
        self.exec.emit(conversation_id, AgentEvent::RunStarted { run: run.clone() });
        self.exec.emit(conversation_id, AgentEvent::Message { message });

        let (agent, mut row) = (self.clone(), run.clone());
        let (request, chosen) = (text.to_string(), settings.clone());
        tokio::spawn(async move {
            let conv = state.conversation_id.clone();
            let (a, mut r) = (agent.clone(), row.clone());
            // Tâche séparée : une panique est signalée au lieu de bloquer la conversation.
            let joined = tokio::spawn(async move {
                let end = a.drive(&state, &settings, &mut r.usage).await;
                (end, r.usage)
            })
            .await;
            let end = match joined {
                Ok((end, usage)) => {
                    row.usage = usage;
                    end
                }
                Err(_) => End::Failed(tr!("Erreur interne inattendue. Rien d'autre ne sera exécuté.", "Unexpected internal error. Nothing else will be executed.").into()),
            };
            (row.status, row.error) = match end {
                End::Completed => ("completed".into(), None),
                End::Cancelled => ("cancelled".into(), None),
                End::Limit => ("limit".into(), Some(trf!("Limite de {} étapes atteinte.", "Limit of {} steps reached.", agent.max_steps()))),
                End::Failed(e) => ("failed".into(), Some(e)),
            };
            row.finished_at = Some(now());
            if let Err(e) = agent.exec.store.finish_run(&row) {
                agent.exec.emit(&conv, AgentEvent::Notice { text: trf!("Fin de tâche non enregistrée. {e}", "The end of the task was not saved. {e}") });
            }
            agent.active.lock().unwrap().remove(&conv);
            agent.exec.emit(&conv, AgentEvent::RunFinished { run: row.clone() });
            if let Ok(work) = agent.work_of(&row, request) {
                agent.review(chosen, work);
            }
        });
        Ok(run)
    }

    /// Ce que l'application a enregistré d'une tâche terminée, pour en faire le bilan.
    fn work_of(&self, run: &RunRow, request: String) -> Result<Work> {
        let store = &self.exec.store;
        let conv = store.conversation(&run.conversation_id)?;
        let messages = store.messages(&run.conversation_id)?;
        let last = messages.iter().rev().find(|m| m.role == Role::Assistant && m.run_id.as_deref() == Some(run.id.as_str()));
        let said: String = last.into_iter().flat_map(|m| m.blocks.iter()).filter_map(|b| if let Block::Text { text } = b { Some(text.as_str()) } else { None }).collect();
        Ok(Work {
            source: "run",
            source_id: conv.id,
            title: conv.title,
            request,
            outcome: run.status.clone(),
            report: run.error.clone().unwrap_or(said),
            workspace: conv.workspace,
            actions: store.run_actions(&run.id)?,
        })
    }

    fn max_steps(&self) -> u32 {
        self.exec.store.settings().unwrap_or_default().max_steps
    }

    pub(crate) fn save(&self, run: &RunState, role: Role, blocks: Vec<Block>) -> Result<()> {
        let message = self.exec.store.add_message(&run.conversation_id, &run.run_id, role, blocks)?;
        self.exec.emit(&run.conversation_id, AgentEvent::Message { message });
        Ok(())
    }

    /// Outils des serveurs MCP auxquels cette tâche a droit. Un serveur en panne est signalé, sans arrêter la tâche.
    async fn mcp_tools(&self, run: &RunState, settings: &Settings) -> Vec<Arc<dyn tools::Tool>> {
        if !settings.plugin("mcp").enabled {
            return vec![];
        }
        let allowed = |id: &str| run.team.as_ref().is_none_or(|t| t.tools.allowed.iter().any(|a| a.strip_prefix("mcp:") == Some(id)));
        let servers = settings.mcp_servers.iter().filter(|s| s.enabled && allowed(&s.id));
        let connecting = servers.map(|s| async move {
            let found = match self.exec.secrets.get(&format!("mcp:{}", s.id)) {
                Ok(secret) => self.mcp.tools(s, secret).await,
                Err(e) => Err(e),
            };
            found.unwrap_or_else(|e| {
                self.exec.emit(&run.conversation_id, AgentEvent::Notice { text: trf!("Serveur MCP « {} » indisponible : {e}", "MCP server \"{}\" unavailable: {e}", s.name) });
                vec![]
            })
        });
        futures_util::future::join_all(connecting).await.into_iter().flatten().collect()
    }

    pub(crate) async fn drive(&self, run: &RunState, settings: &Settings, usage: &mut Usage) -> End {
        if run.mcp.get().is_none() {
            let found = tokio::select! {
                biased;
                _ = run.cancel.cancelled() => return End::Cancelled,
                t = self.mcp_tools(run, settings) => t,
            };
            let _ = run.mcp.set(found);
        }
        match self.steps(run, settings, usage).await {
            Ok(end) | Err(end) => end,
        }
    }

    async fn steps(&self, run: &RunState, settings: &Settings, usage: &mut Usage) -> std::result::Result<End, End> {
        let specs: Vec<ToolSpec> = run.tools(settings).iter().map(|(_, t)| t.spec()).collect();
        let secrets = self.exec.known_secrets(settings);
        let mut failures: HashMap<String, u32> = HashMap::new();
        let (mut used_tools, mut nudged, mut truncated) = (false, false, 0);

        let hooks = run.team.as_ref().map(|t| t.hooks.clone());
        for _ in 0..settings.max_steps {
            if let Some(h) = &hooks {
                if h.finished() {
                    return Ok(End::Completed);
                }
                if let Some(text) = h.incoming() {
                    self.save(run, Role::User, vec![Block::Context { text }])?;
                }
            }
            let done = self.ask(run, settings, &specs).await?;
            usage.input_tokens += done.usage.input_tokens;
            usage.output_tokens += done.usage.output_tokens;
            if let Some(h) = &hooks {
                h.spend(done.usage).map_err(End::Failed)?;
            }

            let calls: Vec<(String, String, serde_json::Value)> = done
                .blocks
                .iter()
                .filter_map(|b| match b {
                    Block::ToolUse { id, name, input } => Some((id.clone(), name.clone(), input.clone())),
                    _ => None,
                })
                .collect();
            let text = done
                .blocks
                .iter()
                .filter_map(|b| if let Block::Text { text } = b { Some(text.as_str()) } else { None })
                .collect::<String>();
            // Un agent d'équipe peut finir son tour sans rien ajouter après un appel d'outil.
            let silent_ok = run.team.is_some() && used_tools;
            if calls.is_empty() && text.trim().is_empty() && !silent_ok && !matches!(done.stop, StopReason::Refusal(_) | StopReason::MaxTokens) {
                return Err(End::Failed(tr!("Le modèle a renvoyé une réponse vide. Réessayez ou changez de modèle.", "The model returned an empty response. Try again or change model.").into()));
            }
            // Une réponse refusée peut contenir des appels incomplets : elle n'est ni gardée ni exécutée.
            if let StopReason::Refusal(why) = &done.stop {
                let why = if why.is_empty() { String::new() } else { trf!(" Motif : {why}", " Reason: {why}") };
                return Err(End::Failed(trf!("Le modèle a refusé de poursuivre cette demande.{why}", "The model declined to continue with this request.{why}")));
            }
            if !done.blocks.is_empty() {
                self.save(run, Role::Assistant, done.blocks)?;
            }

            if !calls.is_empty() {
                used_tools = true;
                let mut results = vec![];
                for (id, name, input) in &calls {
                    let key = format!("{name}:{input}");
                    let refuse = |content: &str| Block::ToolResult {
                        tool_use_id: id.clone(),
                        name: name.clone(),
                        content: content.into(),
                        is_error: true,
                        images: vec![],
                    };
                    let result = if run.cancel.is_cancelled() {
                        refuse(tr!("Action non exécutée : l'utilisateur a arrêté la tâche.", "Action not executed: the user stopped the task."))
                    } else if done.stop == StopReason::MaxTokens {
                        refuse(tr!("Action non exécutée : la réponse a été coupée avant la fin. Recommence en plusieurs appels plus courts.", "Action not executed: the response was cut off before the end. Start again with several shorter calls."))
                    } else if failures.get(&key).is_some_and(|n| *n >= MAX_SAME_FAILURE) {
                        refuse(tr!("Action non exécutée : ce même appel a déjà échoué plusieurs fois. Change d'approche ou explique le blocage.", "Action not executed: this same call has already failed several times. Change your approach or explain what is blocking you."))
                    } else {
                        self.exec.execute(run, settings, id, name, input).await
                    };
                    match &result {
                        Block::ToolResult { is_error: true, .. } => *failures.entry(key).or_default() += 1,
                        // Une action réussie a pu lever la cause des échecs précédents (tests relancés après correction).
                        _ if !matches!(name.as_str(), "update_plan" | "read_file" | "list_dir" | "search_files") => failures.clear(),
                        _ => {}
                    }
                    results.push(result);
                }
                self.save(run, Role::User, results)?;
                if run.cancel.is_cancelled() {
                    return Err(End::Cancelled);
                }
                continue;
            }

            if done.stop == StopReason::MaxTokens {
                truncated += 1;
                if truncated > 3 {
                    return Err(End::Failed(tr!("La réponse du modèle a été coupée plusieurs fois de suite.", "The model's response was cut off several times in a row.").into()));
                }
                let text = tr!("[Message de l'application] Ta réponse a été coupée. Reprends exactement où tu t'es arrêté.", "[Message from the application] Your response was cut off. Resume exactly where you stopped.");
                self.save(run, Role::User, vec![Block::Context { text: text.into() }])?;
                continue;
            }

            let open: Vec<String> = {
                let plan = run.plan.lock().unwrap();
                plan.as_ref().map(|p| p.open_steps().iter().map(|s| s.to_string()).collect()).unwrap_or_default()
            };
            // Un plan laissé ouvert signifie souvent un arrêt trop tôt. Pas de relance si l'agent pose une question.
            if used_tools && !nudged && !open.is_empty() && !redact(&text, &secrets).trim_end().ends_with('?') {
                nudged = true;
                let text = trf!(
                    "[Message de l'application] Le plan contient encore des étapes ouvertes : {}. Poursuis-les si elles restent à faire. \
                     Sinon, mets le plan à jour avec leur état réel, puis conclus en une phrase.",
                    "[Message from the application] The plan still contains open steps: {}. Carry on with them if they remain to be done. \
                     Otherwise, update the plan with their actual state, then conclude in one sentence.",
                    open.join(" ; ")
                );
                self.save(run, Role::User, vec![Block::Context { text }])?;
                continue;
            }
            return Ok(End::Completed);
        }
        Ok(End::Limit)
    }

    /// Une réponse du modèle, avec compactage et reprises si nécessaire.
    async fn ask(&self, run: &RunState, settings: &Settings, specs: &[ToolSpec]) -> std::result::Result<Completion, End> {
        let conv = run.conversation_id.as_str();
        let store = &self.exec.store;
        let provider = self.provider(settings, &settings.provider).map_err(|e| End::Failed(e.to_string()))?;
        let rows = store.messages(conv)?;
        let mut marks = store.conversation(conv)?.compaction;
        // Réserve de quoi répondre en plus de la consigne et des outils.
        let room = self.context_budget(settings);
        let reserve = brain::overhead(&run.system, specs) + room / 8;
        let budget = room.saturating_sub(reserve).max(2_000);
        if let Some(c) = brain::compact(&rows, marks, budget, false) {
            marks = c;
            store.set_compaction(conv, c)?;
            self.exec.emit(conv, AgentEvent::Notice { text: tr!("Conversation longue : les anciens résultats ont été allégés.", "Long conversation: old results have been trimmed.").into() });
        }

        let (mut attempt, mut stripped, mut forced, mut blind) = (0, false, false, false);
        loop {
            let asleep = settings.provider == mochi_brain::ID && !self.brain.awake(&settings.model());
            let detail = if asleep { tr!("Mochi Brain démarre, la première réponse prend une à deux minutes", "Mochi Brain is starting, the first answer takes one to two minutes").into() } else { String::new() };
            self.exec.emit(conv, AgentEvent::Phase { phase: "thinking", detail });
            let mut messages = brain::prepare(&rows, marks);
            if blind {
                brain::without_images(&mut messages);
            }
            let req = ChatRequest {
                model: settings.model(),
                system: run.system.clone(),
                messages,
                tools: specs.to_vec(),
                effort: (settings.effort != "auto").then(|| settings.effort.clone()),
                num_ctx: settings.ollama_num_ctx,
            };
            let mut writing = false;
            let mut on_delta = |d: Delta| match d {
                Delta::Text(text) => {
                    if !writing {
                        writing = true;
                        self.exec.emit(conv, AgentEvent::Phase { phase: "writing", detail: String::new() });
                    }
                    self.exec.emit(conv, AgentEvent::TextDelta { text });
                }
                Delta::Thinking(text) => self.exec.emit(conv, AgentEvent::ThinkingDelta { text }),
                Delta::Tool(name) => self.exec.emit(conv, AgentEvent::Phase { phase: "tool", detail: trf!("Prépare {name}", "Preparing {name}") }),
            };
            let result = tokio::select! {
                biased;
                _ = run.cancel.cancelled() => return Err(End::Cancelled),
                r = provider.stream(&req, &mut on_delta) => r,
            };
            let error = match result {
                Ok(c) => return Ok(c),
                Err(e) => e,
            };
            self.exec.emit(conv, AgentEvent::StreamReset);
            let last = rows.last().map_or(0, |r| r.seq);
            match &error {
                ProviderError::StaleReasoning(_) if !stripped => {
                    stripped = true;
                    marks.strip_upto = last + 1;
                    store.set_compaction(conv, marks)?;
                    continue;
                }
                ProviderError::ContextTooLong(_) if !forced => {
                    forced = true;
                    if let Some(c) = brain::compact(&rows, marks, budget, true) {
                        marks = c;
                        store.set_compaction(conv, c)?;
                        continue;
                    }
                }
                e if !blind && e.refuses_images() && rows.iter().any(|r| r.blocks.iter().any(Block::has_image)) => {
                    blind = true;
                    self.exec.emit(conv, AgentEvent::Notice { text: trf!("Images non transmises, ce modèle les refuse. {e}", "Images not sent, this model refuses them. {e}") });
                    continue;
                }
                e if e.is_transient() && attempt + 1 < MAX_ATTEMPTS => {
                    attempt += 1;
                    let wait = match e {
                        ProviderError::RateLimited { retry_after: Some(d), .. } => (*d).min(Duration::from_secs(90)),
                        _ => Duration::from_secs(1 << attempt),
                    };
                    let text = trf!("{e} Nouvel essai dans {} s ({attempt}/{}).", "{e} Retrying in {} s ({attempt}/{}).", wait.as_secs(), MAX_ATTEMPTS - 1);
                    self.exec.emit(conv, AgentEvent::Notice { text });
                    tokio::select! {
                        _ = run.cancel.cancelled() => return Err(End::Cancelled),
                        _ = tokio::time::sleep(wait) => {}
                    }
                    continue;
                }
                _ => {}
            }
            return Err(End::Failed(redact(&error.to_string(), &self.exec.known_secrets(settings))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trouve_les_adresses() {
        assert_eq!(urls_in("voir https://a.fr/x?y=1, puis (http://b.fr)."), ["https://a.fr/x?y=1", "http://b.fr/"]);
    }
}
