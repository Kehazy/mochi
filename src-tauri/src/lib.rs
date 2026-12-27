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
pub mod memory;
pub mod planner;
pub mod providers;
pub mod security;
pub mod team;
pub mod tools;

use security::{approval::Approvals, secrets::SystemSecrets};
use std::{path::PathBuf, sync::Arc};
use tauri::{AppHandle, Emitter, Manager};

struct WindowSink(AppHandle);

impl events::EventSink for WindowSink {
    fn emit(&self, envelope: events::Envelope) {
        // Échoue seulement si la fenêtre est fermée ; l'état reste dans la base.
        let _ = self.0.emit("agent", envelope);
    }
}

pub fn run() {
    let mut builder = tauri::Builder::default();
    // Un profil séparé (tests) peut tourner à côté de l'application installée.
    let profile = std::env::var("MOCHI_PROFILE_DIR").ok().filter(|p| !p.is_empty()).map(PathBuf::from);
    if profile.is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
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
            let sink = Arc::new(WindowSink(app.handle().clone()));
            let agent = agent::Agent::new(store.clone(), secrets.clone(), approvals.clone(), sink);
            let team = team::Team::new(agent.clone())?;
            app.manage(commands::AppState { store, secrets, approvals, agent, team });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::save_settings,
            commands::set_secret,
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
