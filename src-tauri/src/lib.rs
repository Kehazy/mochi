//! MOCHI : agent IA autonome. Le moteur ne dépend pas de l'interface, voir `agent::Agent`.

#[macro_use]
pub mod i18n;

pub mod agent;
pub mod brain;
mod commands;
pub mod config;
pub mod error;
pub mod events;
pub mod executor;
pub mod mcp;
pub mod learn;
pub mod memory;
pub mod mochi_brain;
pub mod os;
pub mod notify;
pub mod planner;
pub mod providers;
pub mod security;
pub mod team;
pub mod tools;
mod update;

use security::{approval::Approvals, secrets::SystemSecrets};
use std::{path::PathBuf, sync::Arc};
use tauri::{AppHandle, Emitter, Manager};

struct WindowSink {
    app: AppHandle,
    store: Arc<memory::Store>,
}

impl events::EventSink for WindowSink {
    fn emit(&self, envelope: events::Envelope) {
        let notice = notify::notice(&envelope);
        // Échoue seulement si la fenêtre est fermée ; l'état reste dans la base.
        let _ = self.app.emit("agent", envelope);
        if let Some(n) = notice {
            let (app, store) = (self.app.clone(), self.store.clone());
            // À part : interroger la fenêtre attend le fil principal, et l'appelant tient parfois un verrou.
            tauri::async_runtime::spawn_blocking(move || show_notice(app, &store, n));
        }
    }
}

fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Prévient l'utilisateur quand MOCHI n'est pas au premier plan. Un clic ouvre la conversation ou la mission.
fn show_notice(app: AppHandle, store: &memory::Store, mut n: notify::Notice) {
    let looking = app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false));
    if looking || !store.settings().is_ok_and(|s| s.notifications) {
        return;
    }
    if n.body.is_empty() {
        n.body = store.conversation(&n.id).map(|c| c.title).unwrap_or_default();
    }
    #[cfg(windows)]
    {
        use tauri_winrt_notification::Toast;
        // Windows n'accepte que l'identifiant d'une application installée : une version de développement en emprunte un.
        let id = if cfg!(debug_assertions) { Toast::POWERSHELL_APP_ID.to_string() } else { app.config().identifier.clone() };
        // Une notification perdue ne doit pas gêner le travail : l'accord reste affiché dans l'application.
        let _ = Toast::new(&id)
            .title(&n.title.clone())
            .text1(&n.body.clone())
            .on_activated(move |_| {
                show_window(&app);
                let _ = app.emit("open", n.clone());
                Ok(())
            })
            .show();
    }
    #[cfg(not(windows))]
    {
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder().title(&n.title).body(&n.body).show();
    }
}

pub fn run() {
    let mut builder = tauri::Builder::default();
    // Un profil séparé (tests) peut tourner à côté de l'application installée.
    let profile = std::env::var("MOCHI_PROFILE_DIR").ok().filter(|p| !p.is_empty()).map(PathBuf::from);
    if profile.is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| show_window(app)));
    }
    // Windows a ses propres notifications, qui ouvrent la conversation au clic.
    #[cfg(not(windows))]
    {
        builder = builder.plugin(tauri_plugin_notification::init());
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let service = if profile.is_some() { "MOCHI (profil de test)" } else { "MOCHI" };
            let dir = match profile {
                Some(p) => p,
                None => app.path().app_local_data_dir()?,
            };
            let store = Arc::new(memory::Store::open(&dir.join("mochi.db"))?);
            i18n::set(&store.settings()?.language);
            let secrets: Arc<dyn security::secrets::SecretStore> = Arc::new(SystemSecrets::new(service));
            let approvals = Arc::new(Approvals::default());
            let sink = Arc::new(WindowSink { app: app.handle().clone(), store: store.clone() });
            let agent = agent::Agent::new(store.clone(), secrets.clone(), approvals.clone(), sink);
            // Livré avec l'installateur Windows. Absent d'une version de développement, sauf si ce dossier est donné.
            #[cfg(debug_assertions)]
            let llama = std::env::var_os("MOCHI_LLAMA_DIR").map(PathBuf::from);
            #[cfg(not(debug_assertions))]
            let llama = app.path().resource_dir().ok().map(|d| d.join("llama"));
            if let Some(server) = llama.map(|d| d.join(if cfg!(windows) { "llama-server.exe" } else { "llama-server" })).filter(|p| p.is_file()) {
                agent.brain.register(Arc::new(mochi_brain::llama::LlamaCpp { server }));
            }
            let follow = agent.clone();
            tauri::async_runtime::spawn(async move { follow.follow_brain().await });
            let team = team::Team::new(agent.clone())?;
            let (a, t) = (agent.clone(), team.clone());
            security::screen::on_stop(Box::new(move || {
                t.running().iter().for_each(|id| {
                    t.stop(id);
                });
                a.stop_all();
            }));
            app.manage(commands::AppState { store, secrets, approvals, agent, team, update: Default::default() });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::save_settings,
            commands::set_secret,
            update::check_update,
            update::install_update,
            commands::add_key,
            commands::test_mcp,
            commands::list_models,
            commands::list_conversations,
            commands::open_conversation,
            commands::create_conversation,
            commands::rename_conversation,
            commands::delete_conversation,
            commands::pick_folder,
            commands::set_workspace,
            commands::send_message,
            commands::stop_run,
            commands::resolve_approval,
            commands::list_memories,
            commands::add_memory,
            commands::update_memory,
            commands::delete_memory,
            commands::learning,
            commands::brain_status,
            commands::brain_add,
            commands::brain_forget,
            commands::decide_proposal,
            commands::delete_review,
            commands::pick_documents,
            commands::delete_document,
            commands::list_actions,
            commands::open_link,
            commands::team_overview,
            commands::save_agent,
            commands::duplicate_agent,
            commands::delete_agent,
            commands::agent_history,
            commands::add_team_memory,
            commands::delete_team_memory,
            commands::open_mission,
            commands::start_mission,
            commands::resume_mission,
            commands::stop_mission,
            commands::stop_everything,
            commands::delete_mission,
            commands::say_to_agent,
            commands::read_artifact,
            commands::read_file_version,
            commands::restore_file_version,
        ])
        .run(tauri::generate_context!())
        .expect("démarrage de MOCHI");
}
