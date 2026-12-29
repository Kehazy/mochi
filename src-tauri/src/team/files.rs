//! Fichiers communs : un agent ne peut pas écraser une version qu'il n'a pas lue, et chaque
//! modification faite avec les outils de fichiers est conservée.

use super::store::Original;
use crate::{
    events::{AgentEvent, Envelope, EventSink},
    executor::FileGuard,
    memory::Store,
    security::paths,
    tools::Effect,
};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use tokio::sync::OwnedMutexGuard;

const MAX_SIZE: u64 = 1_000_000;

pub struct SharedFiles {
    pub store: Arc<Store>,
    pub sink: Arc<dyn EventSink>,
    pub mission_id: String,
    /// Empreinte de la dernière version connue de chaque agent.
    seen: Mutex<HashMap<(String, String), u64>>,
    last_author: Mutex<HashMap<String, String>>,
    before: Mutex<HashMap<String, Original>>,
    lock: Arc<tokio::sync::Mutex<()>>,
    /// Compte les modifications : elles montrent que l'équipe avance.
    pub changes: AtomicU64,
}

impl SharedFiles {
    pub fn new(store: Arc<Store>, sink: Arc<dyn EventSink>, mission_id: String) -> Arc<Self> {
        Arc::new(Self {
            store,
            sink,
            mission_id,
            seen: Mutex::default(),
            last_author: Mutex::default(),
            before: Mutex::default(),
            lock: Arc::default(),
            changes: AtomicU64::new(0),
        })
    }
}

/// Vue d'un agent sur les fichiers communs.
pub struct AgentFiles {
    pub shared: Arc<SharedFiles>,
    pub agent: String,
}

fn digest(path: &Path) -> Option<u64> {
    let mut h = DefaultHasher::new();
    fs::read(path).ok()?.hash(&mut h);
    Some(h.finish())
}

/// Contenu conservable : texte, de taille raisonnable et sans secret.
fn text(path: &Path) -> Option<String> {
    let small = fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_SIZE);
    if small && !paths::is_secret_file(path) { fs::read_to_string(path).ok() } else { None }
}

/// Distingue un fichier absent d'un fichier présent mais non conservable.
fn original(path: &Path) -> Original {
    match text(path) {
        Some(t) => Original::Saved(t),
        None if fs::symlink_metadata(path).is_ok() => Original::Unsaved,
        None => Original::Absent,
    }
}

fn inputs(tool: &str) -> &'static [&'static str] {
    match tool {
        "read_file" | "write_file" | "edit_file" | "delete_file" => &["path"],
        "move_file" => &["from", "to"],
        _ => &[],
    }
}

impl AgentFiles {
    fn see(&self, root: &Path, shown: &str) {
        let key = (self.agent.clone(), shown.to_string());
        let mut seen = self.shared.seen.lock().unwrap();
        match digest(&root.join(shown)) {
            Some(d) => seen.insert(key, d),
            None => seen.remove(&key),
        };
    }

    fn record(&self, root: &Path, shown: &str, deleted: bool) {
        self.shared.changes.fetch_add(1, Ordering::Relaxed);
        self.shared.last_author.lock().unwrap().insert(shown.into(), self.agent.clone());
        self.see(root, shown);
        let path = root.join(shown);
        let content = text(&path);
        if !deleted && content.is_none() {
            return; // Binaire, trop gros ou secret : pas de copie.
        }
        // Seul `create_project` ne passe pas par `before` : il ne crée que des fichiers nouveaux.
        let before = self.shared.before.lock().unwrap().remove(shown).unwrap_or(Original::Absent);
        if let Ok(file) = self.shared.store.add_file_version(&self.shared.mission_id, shown, &self.agent, content.as_deref(), before) {
            self.shared.sink.emit(Envelope { conversation_id: self.shared.mission_id.clone(), event: AgentEvent::TeamFile { file } });
        }
    }
}

#[async_trait::async_trait]
impl FileGuard for AgentFiles {
    fn check(&self, root: &Path, tool: &str, input: &Value) -> Result<(), String> {
        let key = match tool {
            "write_file" | "delete_file" => "path",
            "move_file" => "from",
            // `edit_file` remplace un passage exact du contenu actuel : il ne peut pas écraser le travail d'un autre.
            _ => return Ok(()),
        };
        let path = paths::resolve(root, input[key].as_str().unwrap_or(""))?;
        if !path.is_file() {
            return Ok(());
        }
        let shown = paths::display(root, &path);
        let known = self.shared.seen.lock().unwrap().get(&(self.agent.clone(), shown.clone())).copied();
        match known {
            None => Err(trf!("Conflit évité : {shown} existe déjà et tu ne l'as pas lu. Lis-le avec read_file avant de le remplacer.", "Conflict avoided: {shown} already exists and you have not read it. Read it with read_file before replacing it.")),
            Some(d) if Some(d) != digest(&path) => {
                let who = self.shared.last_author.lock().unwrap().get(&shown).cloned();
                let who = who.filter(|w| *w != self.agent).map_or_else(String::new, |w| trf!(" par {w}", " by {w}"));
                Err(trf!("Conflit : {shown} a été modifié{who} depuis ta dernière lecture. Relis-le et intègre ces changements avant d'écrire.", "Conflict: {shown} was modified{who} since you last read it. Read it again and include those changes before writing."))
            }
            _ => Ok(()),
        }
    }

    async fn lock(&self) -> OwnedMutexGuard<()> {
        self.shared.lock.clone().lock_owned().await
    }

    fn before(&self, root: &Path, tool: &str, input: &Value) {
        for key in inputs(tool) {
            if let Ok(path) = paths::resolve(root, input[*key].as_str().unwrap_or("")) {
                self.shared.before.lock().unwrap().insert(paths::display(root, &path), original(&path));
            }
        }
    }

    fn after(&self, root: &Path, tool: &str, input: &Value, effects: &[Effect]) {
        if tool == "read_file" {
            if let Ok(path) = paths::resolve(root, input["path"].as_str().unwrap_or("")) {
                self.see(root, &paths::display(root, &path));
            }
        }
        for e in effects {
            match e {
                Effect::FileCreated { path } | Effect::FileModified { path, .. } => self.record(root, path, false),
                Effect::FileDeleted { path } => self.record(root, path, true),
                Effect::FileMoved { from, to } => {
                    self.record(root, from, true);
                    self.record(root, to, false);
                }
                _ => {}
            }
        }
    }
}
