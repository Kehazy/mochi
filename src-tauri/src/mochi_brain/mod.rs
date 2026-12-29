//! Mochi Brain : le modèle local de MOCHI, livré à part.
//!
//! Ce module gère le modèle installé et son cycle de vie. L'inférence passe par `Backend` et `Engine`, la frontière
//! d'intégration. `llama` en est la seule implémentation, inscrite au démarrage si le programme est livré avec MOCHI.
//! Voir docs/MOCHI-BRAIN.md.

pub mod llama;
pub mod memory;
pub mod package;
mod provider;

use crate::{
    error::{AppError, Result},
    memory::Store,
    providers::{ChatRequest, Completion, DeltaSink, ModelInfo, ProviderError},
};
use async_trait::async_trait;
use memory::BrainMemory;
use package::Package;
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex, MutexGuard, RwLock,
    },
};

pub use provider::MochiBrainProvider;

/// Identifiant du fournisseur, dans config/providers.json et dans les fiches d'agents.
pub const ID: &str = "mochi-brain";

/// Sait charger les modèles d'un type de moteur. À inscrire avec `Brain::register`.
#[async_trait]
pub trait Backend: Send + Sync {
    /// Valeur attendue dans le champ `runtime` du manifeste.
    fn runtime(&self) -> &'static str;
    /// Charge le modèle. Les fichiers du paquet ont déjà été vérifiés.
    async fn load(&self, package: &Package, memory: Arc<dyn BrainMemory>) -> std::result::Result<Arc<dyn Engine>, String>;
}

/// Modèle chargé, partagé par tous les agents. Doit accepter plusieurs demandes à la fois, quitte à les mettre en file.
#[async_trait]
pub trait Engine: Send + Sync {
    /// Même contrat que `Provider::stream` : diffuse la réponse, et s'arrête si le futur est abandonné.
    async fn generate(&self, req: &ChatRequest, on_delta: DeltaSink<'_>) -> std::result::Result<Completion, ProviderError>;
    /// Lit d'avance la consigne et les outils de `req`, pour que la première réponse arrive plus vite.
    async fn prepare(&self, _: &ChatRequest) -> std::result::Result<(), ProviderError> {
        Ok(())
    }
    /// Faux si le moteur s'est arrêté tout seul.
    fn alive(&self) -> bool {
        true
    }
    /// Libère la mémoire. Appelé quand plus aucune demande n'est en cours.
    async fn unload(&self) {}
}

/// Dossiers de modèles connus. L'utilisateur choisit celui qui sert : une nouvelle version n'en remplace jamais une autre.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub folders: Vec<String>,
    pub active: String,
}

enum State {
    Idle,
    Loading,
    Ready(Loaded),
    Failed(String),
}

#[derive(Clone)]
struct Loaded {
    package: Arc<Package>,
    engine: Arc<dyn Engine>,
}

#[derive(Debug, Serialize)]
pub struct Status {
    /// `absent`, `unloaded`, `loading`, `ready` ou `failed`.
    pub state: &'static str,
    /// Raison du dernier échec de chargement.
    pub error: Option<String>,
    /// Dernière erreur pendant une réponse, effacée par une réponse réussie.
    pub inference_error: Option<String>,
    /// Identifiant du modèle chargé.
    pub loaded: Option<String>,
    /// Demandes en cours.
    pub active_requests: usize,
    /// Le modèle lit d'avance les consignes de MOCHI.
    pub preparing: bool,
    /// Moteurs d'inférence que cette version de MOCHI sait utiliser.
    pub runtimes: Vec<&'static str>,
    pub models: Vec<Package>,
    /// Chemin du modèle choisi.
    pub active: String,
}

pub struct Brain {
    store: Arc<Store>,
    backends: RwLock<Vec<Arc<dyn Backend>>>,
    state: Mutex<State>,
    uses: Arc<AtomicUsize>,
    preparing: AtomicBool,
    /// Un seul chargement ou changement de modèle à la fois.
    turn: Arc<tokio::sync::Mutex<()>>,
    inference_error: Mutex<Option<String>>,
}

/// Demande en cours : le modèle ne peut pas être déchargé pendant ce temps.
struct InUse(Arc<AtomicUsize>);

impl Drop for InUse {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Brain {
    pub fn new(store: Arc<Store>) -> Arc<Self> {
        Arc::new(Self { store, backends: RwLock::default(), preparing: AtomicBool::new(false), turn: Arc::default(), state: Mutex::new(State::Idle), uses: Arc::default(), inference_error: Mutex::default() })
    }

    /// Ajoute un moteur d'inférence.
    pub fn register(&self, backend: Arc<dyn Backend>) {
        self.backends.write().unwrap().push(backend);
    }

    fn runtimes(&self) -> Vec<&'static str> {
        self.backends.read().unwrap().iter().map(|b| b.runtime()).collect()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(&*state, State::Ready(l) if !l.engine.alive()) {
            *state = State::Failed(tr!("Le moteur s'est arrêté de lui-même.", "The engine stopped by itself.").into());
        }
        state
    }

    fn loaded(&self) -> Option<Loaded> {
        match &*self.state() {
            State::Ready(l) => Some(l.clone()),
            _ => None,
        }
    }

    // --- Modèles installés

    fn models(&self, library: &Library) -> Vec<Package> {
        let runtimes = self.runtimes();
        library.folders.iter().map(|f| package::read(f, &runtimes)).collect()
    }

    pub fn status(&self) -> Result<Status> {
        let library = self.store.brain_library()?;
        let models = self.models(&library);
        let (state, error) = match &*self.state() {
            State::Loading => ("loading", None),
            State::Ready(_) => ("ready", None),
            State::Failed(e) => ("failed", Some(e.clone())),
            State::Idle if models.iter().any(|m| m.path == library.active && m.manifest.is_some()) => ("unloaded", None),
            State::Idle => ("absent", None),
        };
        Ok(Status {
            state,
            error,
            inference_error: self.inference_error.lock().unwrap().clone(),
            loaded: self.loaded().map(|l| l.package.id()),
            active_requests: self.uses.load(Ordering::SeqCst),
            preparing: self.preparing.load(Ordering::SeqCst),
            runtimes: self.runtimes(),
            models,
            active: library.active,
        })
    }

    /// Fait connaître un dossier de modèle. Rien n'est copié, téléchargé ni chargé.
    pub fn add_folder(&self, raw: &str) -> Result<Package> {
        let path = package::check_folder(raw).map_err(AppError::Msg)?.to_string_lossy().into_owned();
        let found = package::read(&path, &self.runtimes());
        // Un modèle incomplet est listé, avec ce qui lui manque. Un dossier sans manifeste lisible n'en est pas un.
        if found.manifest.is_none() {
            return Err(AppError::Msg(found.problems.join(" ")));
        }
        let mut library = self.store.brain_library()?;
        if !library.folders.contains(&path) {
            library.folders.push(path.clone());
        }
        // Le premier modèle est choisi d'office ; une nouvelle version attend que l'utilisateur la choisisse.
        if library.active.is_empty() {
            library.active = path;
        }
        self.store.save_brain_library(&library)?;
        Ok(found)
    }

    fn must_be_unloaded(&self) -> Result<()> {
        if matches!(&*self.state(), State::Loading | State::Ready(_)) {
            return Err(AppError::msg(tr!("Déchargez d'abord Mochi Brain.", "Unload Mochi Brain first.")));
        }
        Ok(())
    }

    /// Choisit la version à charger.
    pub fn select(&self, path: &str) -> Result<()> {
        self.must_be_unloaded()?;
        let mut library = self.store.brain_library()?;
        if !library.folders.iter().any(|f| f == path) {
            return Err(AppError::msg(tr!("Ce modèle n'est pas dans la liste.", "This model is not in the list.")));
        }
        library.active = path.into();
        *self.state() = State::Idle;
        self.store.save_brain_library(&library)
    }

    /// Retire un modèle de la liste. Ses fichiers restent sur le disque.
    pub fn forget(&self, path: &str) -> Result<()> {
        let mut library = self.store.brain_library()?;
        if library.active == path {
            self.must_be_unloaded()?;
            library.active.clear();
            *self.state() = State::Idle;
        }
        library.folders.retain(|f| f != path);
        self.store.save_brain_library(&library)
    }

    // --- Cycle de vie

    pub async fn load(&self) -> Result<()> {
        {
            let mut state = self.state();
            match &*state {
                State::Loading => return Err(AppError::msg(tr!("Mochi Brain est déjà en cours de chargement.", "Mochi Brain is already loading."))),
                State::Ready(_) => return Err(AppError::msg(tr!("Mochi Brain est déjà chargé.", "Mochi Brain is already loaded."))),
                _ => *state = State::Loading,
            }
        }
        *self.inference_error.lock().unwrap() = None;
        let done = self.open().await;
        *self.state() = match &done {
            Ok(l) => State::Ready(l.clone()),
            Err(e) => State::Failed(e.clone()),
        };
        done.map(|_| ()).map_err(AppError::Msg)
    }

    async fn open(&self) -> std::result::Result<Loaded, String> {
        let library = self.store.brain_library().map_err(|e| e.to_string())?;
        if library.active.is_empty() {
            return Err(tr!("Aucun modèle Mochi Brain n'est installé.", "No Mochi Brain model is installed.").into());
        }
        let runtimes = self.runtimes();
        // L'empreinte de fichiers de plusieurs gigaoctets prend du temps.
        let package = tokio::task::spawn_blocking(move || {
            let p = package::read(&library.active, &runtimes);
            match p.problems.first() {
                Some(e) => Err(e.clone()),
                None => p.verify().map(|()| p),
            }
        })
        .await
        .map_err(|e| e.to_string())??;
        let package = Arc::new(package);
        let wanted = package.manifest.as_ref().map(|m| m.runtime.clone()).unwrap_or_default();
        let backend = self.backends.read().unwrap().iter().find(|b| b.runtime() == wanted).cloned();
        let backend = backend.ok_or_else(|| package::no_runtime(&wanted))?;
        let (p, memory) = (package.clone(), self.store.clone() as Arc<dyn BrainMemory>);
        // Tâche séparée : une panique du moteur devient un échec de chargement.
        let engine = tokio::spawn(async move { backend.load(&p, memory).await })
            .await
            .map_err(|_| tr!("Le moteur d'inférence s'est arrêté de façon inattendue.", "The inference engine stopped unexpectedly.").to_string())??;
        Ok(Loaded { package, engine })
    }

    pub async fn unload(&self) -> Result<()> {
        let loaded = {
            let mut state = self.state();
            match &*state {
                State::Ready(l) => {
                    // Compté sous ce verrou : voir `borrow`.
                    if self.uses.load(Ordering::SeqCst) > 0 {
                        return Err(AppError::msg(tr!("Mochi Brain répond en ce moment. Attendez la fin, ou arrêtez la tâche.", "Mochi Brain is answering right now. Wait for it to finish, or stop the task.")));
                    }
                    let l = l.clone();
                    *state = State::Idle;
                    l
                }
                State::Loading => return Err(AppError::msg(tr!("Attendez la fin du chargement.", "Wait for loading to finish."))),
                _ => return Ok(()),
            }
        };
        loaded.engine.unload().await;
        Ok(())
    }

    // --- Utilisation par les agents

    /// Modèle installé et utilisable. `model` vide : celui qui a servi en dernier.
    fn installed(&self, model: &str) -> std::result::Result<Package, ProviderError> {
        let library = self.store.brain_library().map_err(|e| ProviderError::NotConfigured(e.to_string()))?;
        let mut models = self.models(&library);
        // Le même modèle dans deux dossiers : celui qui sert déjà passe d'abord.
        models.sort_by_key(|p| p.path != library.active);
        let found = models.into_iter().find(|p| if model.is_empty() { p.path == library.active } else { p.id() == model });
        let found = found.ok_or_else(|| {
            ProviderError::NotConfigured(if model.is_empty() {
                tr!("Aucun modèle Mochi Brain n'est installé. Ajoutez-en un depuis la liste des modèles.", "No Mochi Brain model is installed. Add one from the model list.").into()
            } else {
                trf!("Le modèle {model} n'est plus sur ce PC. Choisissez-en un autre, ou ajoutez son dossier depuis la liste des modèles.", "The model {model} is no longer on this PC. Choose another one, or add its folder from the model list.")
            })
        })?;
        match found.problems.first() {
            Some(e) => Err(ProviderError::NotConfigured(trf!("Mochi Brain ne peut pas utiliser ce modèle. {e}", "Mochi Brain cannot use this model. {e}"))),
            None => Ok(found),
        }
    }

    /// Vérifie que `model` peut servir, sans rien lancer. Il se charge à la première demande.
    pub fn ready(&self, model: &str) -> std::result::Result<(), ProviderError> {
        self.installed(model).map(|_| ())
    }

    /// Vrai si `model` répond déjà, consignes comprises.
    pub fn awake(&self, model: &str) -> bool {
        self.find(model).is_ok() && !self.preparing.load(Ordering::SeqCst)
    }

    /// Charge `model` s'il ne l'est pas, à la place de celui qui l'est. Renvoie vrai s'il vient d'être chargé.
    pub async fn wake(self: &Arc<Self>, model: &str) -> std::result::Result<bool, ProviderError> {
        if self.find(model).is_ok() {
            return Ok(false);
        }
        let (brain, model) = (self.clone(), model.to_string());
        // Tâche séparée : arrêter une demande n'interrompt pas un chargement à moitié fait.
        let work = tokio::spawn(async move {
            let _turn = brain.turn.lock().await;
            if brain.find(&model).is_ok() {
                return Ok(false);
            }
            let wanted = brain.installed(&model)?;
            let failed = |e: AppError| ProviderError::NotConfigured(trf!("Mochi Brain n'a pas pu être chargé : {e}", "Mochi Brain could not be loaded: {e}"));
            // Un autre modèle finit d'abord ses réponses.
            while brain.loaded().is_some() && brain.unload().await.is_err() {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
            brain.select(&wanted.path).map_err(failed)?;
            brain.load().await.map_err(failed)?;
            Ok(true)
        });
        work.await.map_err(|e| ProviderError::NotConfigured(e.to_string()))?
    }

    fn find(&self, model: &str) -> std::result::Result<Loaded, ProviderError> {
        match &*self.state() {
            State::Ready(l) if model.is_empty() || l.package.id() == model => Ok(l.clone()),
            State::Ready(l) => Err(ProviderError::NotConfigured(trf!("{model} n'est pas chargé : c'est {} qui l'est. Un seul modèle Mochi Brain peut être chargé à la fois.", "{model} is not loaded: {} is. Only one Mochi Brain model can be loaded at a time.", l.package.id()))),
            State::Loading => Err(ProviderError::NotConfigured(tr!("Mochi Brain est en cours de chargement.", "Mochi Brain is loading.").into())),
            State::Failed(e) => Err(ProviderError::NotConfigured(trf!("Mochi Brain n'a pas pu être chargé : {e}", "Mochi Brain could not be loaded: {e}"))),
            State::Idle => Err(ProviderError::NotConfigured(tr!("Mochi Brain n'est pas chargé.", "Mochi Brain is not loaded.").into())),
        }
    }

    fn borrow(&self, model: &str) -> std::result::Result<(Loaded, InUse), ProviderError> {
        let loaded = self.find(model)?;
        self.uses.fetch_add(1, Ordering::SeqCst);
        let guard = InUse(self.uses.clone());
        // Déchargé entre les deux : la demande est refusée au lieu d'utiliser un moteur fermé.
        self.find(model)?;
        Ok((loaded, guard))
    }

    /// Lit d'avance ce que MOCHI envoie à chaque demande. Une vraie demande arrivée entre-temps attend son tour.
    /// Elle ne compte pas parmi les demandes en cours : décharger le modèle l'interrompt.
    pub async fn prepare(&self, req: &ChatRequest) {
        let Ok(loaded) = self.find("") else { return };
        self.preparing.store(true, Ordering::SeqCst);
        // Un échec est sans conséquence : la première réponse sera seulement plus lente.
        let _ = loaded.engine.prepare(req).await;
        self.preparing.store(false, Ordering::SeqCst);
    }

    /// Un agent agit avec des outils : sans eux, le modèle ne peut que discuter.
    pub fn supports_tools(&self, model: &str) -> bool {
        self.installed(model).is_ok_and(|p| p.manifest.is_some_and(|m| m.tools))
    }

    pub fn context_length(&self, model: &str) -> Option<usize> {
        self.installed(model).ok()?.manifest.map(|m| m.context_length as usize)
    }

    /// Modèles que l'on peut choisir, chargés ou non.
    pub fn list(&self) -> Result<Vec<ModelInfo>> {
        let usable = self.models(&self.store.brain_library()?).into_iter().filter(|p| p.problems.is_empty());
        Ok(usable.map(|p| ModelInfo { id: p.id(), name: p.id() }).collect())
    }

    fn note(&self, error: Option<String>) {
        *self.inference_error.lock().unwrap() = error;
    }
}

/// Adresse d'un moteur lancé à part sur ce PC. Refuse toute adresse joignable depuis le réseau : l'inférence reste locale.
pub fn check_local_url(raw: &str) -> std::result::Result<url::Url, String> {
    let url = url::Url::parse(raw.trim()).map_err(|_| tr!("URL invalide", "Invalid URL").to_string())?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if url.scheme() != "http" || !local || !url.username().is_empty() || url.password().is_some() {
        return Err(tr!("Mochi Brain doit rester sur ce PC : seule une adresse http locale est acceptée.", "Mochi Brain must stay on this PC: only a local http address is accepted.").into());
    }
    Ok(url)
}

impl Store {
    pub fn brain_library(&self) -> Result<Library> {
        use rusqlite::OptionalExtension;
        let raw: Option<String> = self.db().query_row("SELECT value FROM settings WHERE key = 'mochi-brain'", [], |r| r.get(0)).optional()?;
        Ok(raw.map(|s| serde_json::from_str(&s)).transpose()?.unwrap_or_default())
    }

    fn save_brain_library(&self, l: &Library) -> Result<()> {
        // À part des réglages généraux : l'interface les renvoie en entier et pourrait écraser cette liste.
        self.db().execute("INSERT INTO settings (key, value) VALUES ('mochi-brain', ?1) ON CONFLICT (key) DO UPDATE SET value = ?1", [serde_json::to_string(l)?])?;
        Ok(())
    }
}

/// Dossier affiché quand l'utilisateur choisit un modèle.
pub fn start_folder(library: &Library) -> Option<PathBuf> {
    PathBuf::from(&library.active).parent().filter(|p| p.is_dir()).map(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_inference_reste_sur_ce_pc() {
        for ok in ["http://127.0.0.1:8123", "http://localhost:8123/x", "http://[::1]:1"] {
            assert!(check_local_url(ok).is_ok(), "{ok}");
        }
        for bad in ["http://192.168.1.4:8123", "https://exemple.com", "http://127.0.0.1.exemple.com", "http://localhost@exemple.com", "http://moi:secret@localhost", "file:///c:/x", "x"] {
            assert!(check_local_url(bad).is_err(), "{bad}");
        }
    }
}
