//! Accueil de Mochi Brain. Le modèle réel n'existe pas encore : `Double` est un moteur de test, absent de l'application.

mod common;

use async_trait::async_trait;
use common::*;
use mochi_lib::{
    config::TeamLimits,
    memory::new_id,
    mochi_brain::{
        self,
        memory::BrainMemory,
        package::{Package, MANIFEST},
        Backend, Engine,
    },
    providers::{self, Block, ChatRequest, Completion, Delta, DeltaSink, Picture, ProviderError, StopReason, Usage},
    team::{Profile, Team},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

type Script = dyn Fn(&ChatRequest) -> Result<Completion, ProviderError> + Send + Sync;

#[derive(Clone)]
struct Double {
    script: Arc<Script>,
    seen: Arc<Mutex<Vec<ChatRequest>>>,
    unloaded: Arc<AtomicBool>,
    delay: Duration,
}

fn double(script: impl Fn(&ChatRequest) -> Result<Completion, ProviderError> + Send + Sync + 'static) -> Double {
    Double { script: Arc::new(script), seen: Arc::default(), unloaded: Arc::default(), delay: Duration::ZERO }
}

#[async_trait]
impl Backend for Double {
    fn runtime(&self) -> &'static str {
        "test"
    }
    async fn load(&self, package: &Package, _: Arc<dyn BrainMemory>) -> Result<Arc<dyn Engine>, String> {
        // Le moteur reçoit un paquet déjà vérifié, et les réglages que MOCHI n'interprète pas.
        assert!(package.file("poids.bin").unwrap().is_file());
        match package.manifest.as_ref().unwrap().options["panne"].as_str() {
            Some("panique") => panic!("panne du moteur"),
            Some(e) => Err(e.into()),
            None => Ok(Arc::new(self.clone())),
        }
    }
}

#[async_trait]
impl Engine for Double {
    async fn generate(&self, req: &ChatRequest, on_delta: DeltaSink<'_>) -> Result<Completion, ProviderError> {
        self.seen.lock().unwrap().push(req.clone());
        tokio::time::sleep(self.delay).await;
        let done = (self.script)(req)?;
        for b in &done.blocks {
            if let Block::Text { text } = b {
                on_delta(Delta::Text(text.clone()));
            }
        }
        Ok(done)
    }
    async fn unload(&self) {
        self.unloaded.store(true, Ordering::SeqCst);
    }
}

fn say(text: &str) -> Completion {
    Completion { blocks: vec![Block::Text { text: text.into() }], stop: StopReason::EndTurn, usage: Usage { input_tokens: 7, output_tokens: 3 } }
}

fn call(name: &str, input: Value) -> Completion {
    Completion { blocks: vec![Block::ToolUse { id: new_id(), name: name.into(), input }], stop: StopReason::ToolUse, usage: Usage::default() }
}

/// Paquet valide de quelques octets, que `tweak` peut abîmer.
fn package(dir: &Path, version: &str, tweak: impl FnOnce(&mut Value)) -> String {
    let dir = dir.join(format!("modele-{version}"));
    fs::create_dir_all(&dir).unwrap();
    let data = b"octets de test";
    fs::write(dir.join("poids.bin"), data).unwrap();
    let sha: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
    let mut m = json!({
        "format_version": 1, "name": "Essai", "version": version, "runtime": "test", "context_length": 32768, "tools": true,
        "files": [{"path": "poids.bin", "size": data.len(), "sha256": sha}]
    });
    tweak(&mut m);
    fs::write(dir.join(MANIFEST), m.to_string()).unwrap();
    dir.to_string_lossy().into_owned()
}

/// Application réglée sur Mochi Brain, avec un modèle de test installé mais pas chargé.
async fn installed(d: &Double, tweak: impl FnOnce(&mut Value)) -> Rig {
    let r = rig(vec![], |s| {
        s.provider = mochi_brain::ID.into();
        s.models.insert(mochi_brain::ID.into(), "Essai-1.0".into());
    })
    .await;
    r.agent.brain.register(Arc::new(d.clone()));
    r.agent.brain.add_folder(&package(&r.dir, "1.0", tweak)).unwrap();
    r
}

#[tokio::test(flavor = "multi_thread")]
async fn le_fournisseur_est_inscrit_et_sans_modele_rien_n_est_simule() {
    let info = mochi_lib::config::providers().into_iter().find(|p| p.id == mochi_brain::ID).unwrap();
    assert!(!info.needs_key);
    let mut r = rig(vec![claude("Toujours là.", &[])], |s| {
        s.models.insert(mochi_brain::ID.into(), "Essai-1.0".into());
    })
    .await;
    assert!(providers::build(&r.store.settings().unwrap(), mochi_brain::ID, None, providers::http_client()).is_err());

    let status = r.agent.brain.status().unwrap();
    assert_eq!((status.state, status.models.len(), status.runtimes.len(), status.loaded), ("absent", 0, 0, None));
    assert!(r.agent.brain.list().unwrap().is_empty());
    assert!(r.agent.brain.load().await.unwrap_err().to_string().contains("Aucun modèle"));

    // Sans modèle, la demande est refusée tout de suite, avec la raison. Les autres fournisseurs marchent toujours.
    let mut s = r.store.settings().unwrap();
    s.provider = mochi_brain::ID.into();
    s.validate().unwrap();
    r.store.save_settings(&s).unwrap();
    assert!(r.agent.start(&r.conv, "Bonjour").unwrap_err().to_string().contains("Mochi Brain"));
    s.provider = "anthropic".into();
    r.store.save_settings(&s).unwrap();
    assert_eq!(r.go("Bonjour", allow).await.run.status, "completed");
}

#[tokio::test(flavor = "multi_thread")]
async fn charge_repond_puis_change_de_fournisseur() {
    let d = double(|_| Ok(say("Bonjour depuis ce PC.")));
    let mut r = installed(&d, |_| {}).await;
    assert_eq!(r.agent.brain.status().unwrap().state, "unloaded");
    assert_eq!(r.agent.brain.list().unwrap()[0].id, "Essai-1.0");
    assert!(r.agent.start(&r.conv, "x").is_err(), "installé, mais pas chargé");

    r.agent.brain.load().await.unwrap();
    let status = r.agent.brain.status().unwrap();
    assert_eq!((status.state, status.loaded.as_deref()), ("ready", Some("Essai-1.0")));
    assert!(r.agent.brain.load().await.is_err(), "déjà chargé");
    let f = r.go("Bonjour", allow).await;
    assert_eq!((f.run.status.as_str(), f.run.usage.input_tokens), ("completed", 7));
    assert!(f.events.iter().any(|e| matches!(e, mochi_lib::events::AgentEvent::TextDelta { text } if text.contains("ce PC"))));
    assert_eq!(r.count(), 0, "aucune requête réseau");

    // Un autre modèle que celui chargé n'est pas remplacé en silence.
    let mut s = r.store.settings().unwrap();
    s.models.insert(mochi_brain::ID.into(), "Essai-2.0".into());
    r.store.save_settings(&s).unwrap();
    assert!(r.agent.start(&r.conv, "x").unwrap_err().to_string().contains("Essai-1.0"));

    s.provider = "ollama".into();
    r.store.save_settings(&s).unwrap();
    r.go("x", allow).await;
    assert!(r.count() >= 1 && d.seen.lock().unwrap().len() == 1);

    r.agent.brain.unload().await.unwrap();
    assert!(d.unloaded.load(Ordering::SeqCst));
    assert_eq!(r.agent.brain.status().unwrap().state, "unloaded");
}

#[tokio::test(flavor = "multi_thread")]
async fn un_paquet_invalide_n_est_jamais_charge() {
    let d = double(|_| Ok(say("x")));
    let r = rig(vec![], |_| {}).await;
    r.agent.brain.register(Arc::new(d));
    let cases: Vec<(&str, &str, Box<dyn FnOnce(&mut Value)>)> = vec![
        ("0.1", "Fichiers manquants : absent.bin", Box::new(|m| m["files"][0]["path"] = json!("absent.bin"))),
        ("0.2", "Chemin interdit", Box::new(|m| m["files"][0]["path"] = json!("../poids.bin"))),
        ("0.3", "pourrait exécuter du code", Box::new(|m| m["files"][0]["path"] = json!("outil.exe"))),
        ("0.4", "Fichier incomplet", Box::new(|m| m["files"][0]["size"] = json!(9999))),
        ("0.5", "Fichier abîmé", Box::new(|m| m["files"][0]["sha256"] = json!("00"))),
        ("0.6", "pas de moteur d'inférence pour « autre »", Box::new(|m| m["runtime"] = json!("autre"))),
        ("0.7", "Contexte trop petit", Box::new(|m| m["context_length"] = json!(2048))),
        ("0.8", "demande MOCHI 99.0", Box::new(|m| m["min_app_version"] = json!("99.0"))),
        ("0.9", "Format de modèle 2", Box::new(|m| m["format_version"] = json!(2))),
        ("0.10", "mémoire insuffisante", Box::new(|m| m["options"] = json!({"panne": "mémoire insuffisante"}))),
        ("0.11", "arrêté de façon inattendue", Box::new(|m| m["options"] = json!({"panne": "panique"}))),
    ];
    for (version, reason, tweak) in cases {
        let path = package(&r.dir, version, tweak);
        r.agent.brain.add_folder(&path).unwrap();
        r.agent.brain.select(&path).unwrap();
        let error = r.agent.brain.load().await.unwrap_err().to_string();
        assert!(error.contains(reason), "{version} : {error}");
        let status = r.agent.brain.status().unwrap();
        assert_eq!((status.state, status.error.as_deref(), status.loaded.is_none()), ("failed", Some(error.as_str()), true));
    }
    let missing = r.agent.brain.status().unwrap().models.into_iter().find(|m| m.id() == "Essai-0.1").unwrap();
    assert_eq!(missing.missing, ["absent.bin"]);

    // Un dossier sans manifeste, un fichier ou un chemin relatif ne sont même pas ajoutés.
    fs::write(r.dir.join("seul.txt"), "x").unwrap();
    for bad in [r.dir.to_string_lossy().into_owned(), r.dir.join("seul.txt").to_string_lossy().into_owned(), "modele".into(), String::new()] {
        assert!(r.agent.brain.add_folder(&bad).is_err(), "{bad}");
    }
    // Après un échec, un bon modèle se charge.
    let good = package(&r.dir, "1.0", |_| {});
    r.agent.brain.add_folder(&good).unwrap();
    r.agent.brain.select(&good).unwrap();
    r.agent.brain.load().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn une_nouvelle_version_ne_remplace_pas_l_ancienne() {
    let d = double(|_| Ok(say("x")));
    let r = installed(&d, |_| {}).await;
    let brain = &r.agent.brain;
    let old = brain.status().unwrap().active;
    let new = package(&r.dir, "2.0", |_| {});
    brain.add_folder(&new).unwrap();
    brain.add_folder(&new).unwrap();
    let status = brain.status().unwrap();
    assert_eq!((status.models.len(), status.active.as_str()), (2, old.as_str()), "l'utilisateur choisit la nouvelle version");
    brain.load().await.unwrap();
    assert!(brain.select(&new).is_err() && brain.forget(&old).is_err(), "pas pendant qu'il sert");
    brain.unload().await.unwrap();
    brain.select(&new).unwrap();
    brain.forget(&old).unwrap();
    assert!(Path::new(&old).join("poids.bin").is_file(), "les fichiers restent");
    assert!(brain.select(&old).is_err());
    brain.load().await.unwrap();
    assert_eq!(brain.status().unwrap().loaded.as_deref(), Some("Essai-2.0"));
    // Des fichiers supprimés à la main se voient.
    brain.unload().await.unwrap();
    fs::remove_dir_all(&new).unwrap();
    assert_eq!(brain.status().unwrap().state, "absent");
}

#[tokio::test(flavor = "multi_thread")]
async fn une_erreur_d_inference_est_signalee() {
    let broken = Arc::new(AtomicBool::new(true));
    let b = broken.clone();
    let d = double(move |_| if b.load(Ordering::SeqCst) { Err(ProviderError::Api { status: 400, message: "tenseur invalide".into() }) } else { Ok(say("ok")) });
    let mut r = installed(&d, |_| {}).await;
    r.agent.brain.load().await.unwrap();
    let f = r.go("x", allow).await;
    assert!(f.run.status == "failed" && f.run.error.unwrap().contains("tenseur invalide"));
    assert!(r.agent.brain.status().unwrap().inference_error.unwrap().contains("tenseur invalide"));
    broken.store(false, Ordering::SeqCst);
    r.go("x", allow).await;
    assert!(r.agent.brain.status().unwrap().inference_error.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn pas_de_dechargement_pendant_une_reponse() {
    let mut d = double(|_| Ok(say("Fini.")));
    d.delay = Duration::from_secs(30);
    let r = installed(&d, |_| {}).await;
    r.agent.brain.load().await.unwrap();
    r.agent.start(&r.conv, "x").unwrap();
    let start = Instant::now();
    while r.agent.brain.status().unwrap().active_requests == 0 {
        assert!(start.elapsed() < Duration::from_secs(10));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(r.agent.brain.unload().await.is_err());
    // L'arrêt abandonne la réponse, et libère le modèle.
    assert!(r.agent.stop(&r.conv));
    while r.agent.brain.unload().await.is_err() {
        assert!(start.elapsed() < Duration::from_secs(10), "toujours occupé");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn sans_images_ni_outils_il_repond_quand_meme() {
    let d = double(|_| Ok(say("Je ne vois pas l'image.")));
    let mut r = installed(&d, |m| m["tools"] = json!(false)).await;
    assert!(!r.agent.brain.status().unwrap().models[0].warnings.is_empty());
    r.agent.brain.load().await.unwrap();
    let pixel = Picture { media_type: "image/png".into(), data: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==".into() };
    r.agent.start_with(&r.conv, "Décris", vec![pixel]).unwrap();
    assert_eq!(r.wait(allow).await.run.status, "completed");
    let seen = d.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].tools.is_empty());
    assert!(!seen[0].messages.iter().flat_map(|m| &m.blocks).any(|b| matches!(b, Block::Image(_))));

    // Un agent d'équipe ne peut pas travailler sans outils : la mission le dit au lieu de tourner à vide.
    let team = Team::new(r.agent.clone()).unwrap();
    assert!(team.start("x", None, TeamLimits::default()).unwrap_err().to_string().contains("outils"));
}

const NAMES: [&str; 7] = ["Manager", "Research", "Developer", "Designer", "Tester", "Analyst", "Security"];

fn who(req: &ChatRequest) -> &str {
    req.system.strip_prefix("Tu es ").and_then(|s| s.split(',').next()).unwrap_or("?")
}

#[tokio::test(flavor = "multi_thread")]
async fn les_sept_agents_travaillent_avec_mochi_brain() {
    let handed = Arc::new(AtomicUsize::new(0));
    let count = handed.clone();
    let d = double(move |req| {
        let last = req.messages.last().unwrap().joined_text();
        if who(req) == "Manager" {
            if last.contains("Mission confiée") {
                let tasks: Vec<Value> = NAMES[1..].iter().map(|n| json!({"key": n, "title": n, "description": "Fais ta part.", "assignee": n})).collect();
                return Ok(call("create_tasks", json!({ "tasks": tasks })));
            }
            let over = count.load(Ordering::SeqCst) == 6 && last.contains("terminée");
            return Ok(if over { call("finish_mission", json!({"success": true, "result": "Tout est fait."})) } else { say("J'attends.") });
        }
        // Chacun rend la tâche qu'il a reçue, avec les outils de l'équipe.
        let id = last.split("[Tâche ").nth(1).and_then(|t| t.split(' ').next().map(str::to_string));
        Ok(match id {
            Some(id) => {
                count.fetch_add(1, Ordering::SeqCst);
                call("complete_task", json!({"task": id, "status": "done", "result": "Fait."}))
            }
            None => say("Terminé."),
        })
    });
    let r = installed(&d, |_| {}).await;
    r.agent.brain.load().await.unwrap();
    let team = Team::new(r.agent.clone()).unwrap();
    let m = team.start("Vérifier l'équipe", None, TeamLimits::default()).unwrap();
    assert_eq!(m.members.len(), 7);
    let start = Instant::now();
    let end = loop {
        let now = r.store.mission(&m.id).unwrap();
        if now.status != "running" {
            break now;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "mission bloquée");
        tokio::time::sleep(Duration::from_millis(30)).await;
    };
    assert_eq!((end.status.as_str(), end.result.as_str()), ("completed", "Tout est fait."));
    assert!(r.store.mission_tasks(&m.id).unwrap().iter().all(|t| t.status == "done"));

    // Chaque agent garde sa spécialité et ses outils.
    let seen = d.seen.lock().unwrap();
    for p in &m.members {
        let req = seen.iter().find(|q| who(q) == p.name).unwrap_or_else(|| panic!("{} n'a pas répondu", p.name));
        assert!(req.system.contains(&p.specialty) && req.system.contains(p.instructions.trim()), "{}", p.name);
        for tool in &p.tools {
            assert!(req.tools.iter().any(|t| t.name == tool), "{} a perdu {tool}", p.name);
        }
    }
    assert_eq!(r.count(), 0, "aucune requête réseau");
}

#[tokio::test(flavor = "multi_thread")]
async fn chaque_agent_peut_avoir_son_modele() {
    let d = double(|_| Ok(say("x")));
    let r = installed(&d, |_| {}).await;
    let mut s = r.store.settings().unwrap();
    s.provider = "anthropic".into();
    r.store.save_settings(&s).unwrap();
    let team = Team::new(r.agent.clone()).unwrap();
    let tester = r.store.agents().unwrap().into_iter().find(|a| a.name == "Tester").unwrap();
    team.save_agent(Profile { provider: mochi_brain::ID.into(), model: "Essai-1.0".into(), ..tester }).unwrap();
    // Pas chargé : seul cet agent manque, et la mission dit pourquoi.
    let m = team.start("x", None, TeamLimits::default()).unwrap();
    assert_eq!(m.members.len(), 6);
    assert!(r.store.team_messages(&m.id).unwrap().iter().any(|x| x.content.contains("Tester") && x.content.contains("Mochi Brain")));
    team.stop(&m.id);
    r.agent.brain.load().await.unwrap();
    let m = team.start("y", None, TeamLimits::default()).unwrap();
    assert_eq!(m.members.len(), 7);
    team.stop(&m.id);
}
