//! Mises à jour depuis les versions publiées sur GitHub.
//!
//! Rien ne s'installe sans un clic de l'utilisateur. Le fichier reçu doit être signé avec la clé de MOCHI,
//! pour la version annoncée exactement : un faux fichier ou une ancienne version sont refusés.

use crate::{
    commands::AppState,
    error::{AppError, Result},
};
use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::{Error, Update, UpdaterExt};
use tokio::sync::Mutex;

/// Mise à jour trouvée, en attente du choix de l'utilisateur.
#[derive(Default)]
pub struct Found(Mutex<Option<Update>>);

#[derive(Serialize)]
pub struct UpdateInfo {
    version: String,
    notes: String,
}

#[derive(Clone, Serialize)]
struct Progress {
    received: usize,
    total: Option<u64>,
}

/// Une version d'essai a une autre identité : la version publiée s'installerait à côté, sans la remplacer.
pub fn supported(app: &AppHandle) -> bool {
    // Sous Linux, seule l'AppImage se remplace elle-même ; un paquet .deb se met à jour à la main.
    let replaceable = !cfg!(target_os = "linux") || std::env::var_os("APPIMAGE").is_some();
    cfg!(debug_assertions) || (replaceable && app.config().identifier == "app.mochi.desktop")
}

fn explain(e: Error) -> AppError {
    let text = match &e {
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) | Error::SignedVersionMismatch { .. } | Error::MissingSignedVersion => {
            tr!("Le fichier reçu n'est pas signé par MOCHI pour cette version. Rien n'a été installé.", "The file received is not signed by MOCHI for this version. Nothing was installed.").to_string()
        }
        _ => trf!("Mise à jour impossible : {e}", "Could not update: {e}"),
    };
    AppError::Msg(text)
}

fn updater(app: &AppHandle) -> std::result::Result<tauri_plugin_updater::Updater, Error> {
    let builder = app.updater_builder();
    // Les tests ont leur propre serveur et leur propre clé. Ignoré dans une version publiée.
    #[cfg(debug_assertions)]
    if let (Ok(url), Ok(key)) = (std::env::var("MOCHI_UPDATE_URL"), std::env::var("MOCHI_UPDATE_KEY")) {
        return builder.pubkey(key).endpoints(vec![url.parse()?])?.build();
    }
    builder.build()
}

/// Cherche une version plus récente. `None` si MOCHI est à jour.
#[tauri::command]
pub async fn check_update(app: AppHandle, state: State<'_, AppState>) -> Result<Option<UpdateInfo>> {
    if !supported(&app) {
        return Ok(None);
    }
    let checked = tokio::time::timeout(Duration::from_secs(20), updater(&app).map_err(explain)?.check()).await;
    let found = match checked {
        Ok(Ok(found)) => found,
        // La dernière version publiée n'annonce pas de mise à jour automatique.
        Ok(Err(Error::ReleaseNotFound)) => None,
        Ok(Err(e)) => return Err(explain(e)),
        Err(_) => return Err(AppError::msg(tr!("GitHub ne répond pas. Réessayez plus tard.", "GitHub is not responding. Try again later."))),
    };
    let info = found.as_ref().map(|u| UpdateInfo { version: u.version.clone(), notes: u.body.clone().unwrap_or_default() });
    *state.update.0.lock().await = found;
    Ok(info)
}

fn idle(state: &AppState) -> Result<()> {
    if state.agent.busy() || !state.team.running().is_empty() {
        return Err(AppError::msg(tr!("Attendez la fin des tâches et des missions en cours, ou arrêtez-les : la mise à jour ferme MOCHI.", "Wait for the running tasks and missions to end, or stop them: the update closes MOCHI.")));
    }
    Ok(())
}

/// Télécharge, vérifie et installe. En cas de succès, MOCHI se ferme puis se rouvre à jour.
#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    idle(&state)?;
    // Tenu jusqu'au bout : deux clics ne lancent pas deux installations.
    let found = state.update.0.lock().await;
    let update = found.as_ref().ok_or_else(|| AppError::msg(tr!("Aucune mise à jour à installer.", "No update to install.")))?;
    let (mut received, mut shown) = (0, 0);
    let bytes = update
        .download(
            |n, total| {
                received += n;
                if received - shown > 200_000 {
                    shown = received;
                    let _ = app.emit("update", Progress { received, total });
                }
            },
            || {},
        )
        .await
        .map_err(explain)?;
    // Une tâche a pu commencer pendant le téléchargement.
    idle(&state)?;
    update.install(bytes).map_err(explain)?;
    // Windows ferme MOCHI pendant l'installation. Ailleurs, il faut le relancer.
    #[cfg(not(windows))]
    app.restart();
    #[cfg(windows)]
    Ok(())
}
