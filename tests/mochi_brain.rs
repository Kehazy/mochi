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
    /// Durée d'un chargement.
    start: Duration,
    loads: Arc<AtomicUsize>,
}

fn double(script: impl Fn(&ChatRequest) -> Result<Completion, ProviderError> + Send + Sync + 'static) -> Double {
    Double { script: Arc::new(script), seen: Arc::default(), unloaded: Arc::default(), delay: Duration::ZERO, start: Duration::ZERO, loads: Arc::default() }
}

#[async_trait]
impl Backend for Double {
    fn runtime(&self) -> &'static str {
        "test"
    }
    async fn load(&self, package: &Package, _: Arc<dyn BrainMemory>) -> Result<Arc<dyn Engine>, String> {
        // Le moteur reçoit un paquet déjà vérifié, et les réglages que MOCHI n'interprète pas.
        assert!(package.file("poids.bin").unwrap().is_file());
        self.loads.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(self.start).await;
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
    async fn prepare(&self, _: &ChatRequest) -> Result<(), ProviderError> {
        tokio::time::sleep(self.delay).await;
        Ok(())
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
    assert!(r.agent.start(&r.conv, "Bonjour").unwrap_err().to_string().contains("n'est plus sur ce PC"));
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

    // Choisi mais pas chargé : la première demande le charge, et le dit.
    let f = r.go("Bonjour", allow).await;
    let status = r.agent.brain.status().unwrap();
    assert_eq!((status.state, status.loaded.as_deref()), ("ready", Some("Essai-1.0")));
    assert!(r.agent.brain.load().await.is_err(), "déjà chargé");
    assert!(f.events.iter().any(|e| matches!(e, mochi_lib::events::AgentEvent::Phase { detail, .. } if detail.contains("Mochi Brain démarre"))));
    assert_eq!((f.run.status.as_str(), f.run.usage.input_tokens), ("completed", 7));
    assert!(f.events.iter().any(|e| matches!(e, mochi_lib::events::AgentEvent::TextDelta { text } if text.contains("ce PC"))));
    assert_eq!(r.count(), 0, "aucune requête réseau");

    // Un modèle absent de ce PC n'est pas remplacé en silence.
    let mut s = r.store.settings().unwrap();
    s.models.insert(mochi_brain::ID.into(), "Essai-2.0".into());
    r.store.save_settings(&s).unwrap();
    assert!(r.agent.start(&r.conv, "x").unwrap_err().to_string().contains("Essai-2.0 n'est plus sur ce PC"));
    // Ajouté, il prend la place de l'autre à la demande suivante.
    r.agent.brain.add_folder(&package(&r.dir, "2.0", |_| {})).unwrap();
    assert_eq!(r.go("x", allow).await.run.status, "completed");
    assert!(d.unloaded.load(Ordering::SeqCst));
    assert_eq!(r.agent.brain.status().unwrap().loaded.as_deref(), Some("Essai-2.0"));

    s.provider = "ollama".into();
    r.store.save_settings(&s).unwrap();
    r.go("x", allow).await;
    assert!(r.count() >= 1 && d.seen.lock().unwrap().len() == 2);

    // Suivre le réglage libère la mémoire quand un autre fournisseur est choisi, et charge d'avance dans l'autre sens.
    r.agent.follow_brain().await;
    assert_eq!(r.agent.brain.status().unwrap().state, "unloaded");
    s.provider = mochi_brain::ID.into();
    r.store.save_settings(&s).unwrap();
    r.agent.follow_brain().await;
    assert!(r.agent.brain.awake("Essai-2.0"));
}

#[tokio::test(flavor = "multi_thread")]
async fn changer_de_fournisseur_libere_la_memoire_apres_la_reponse() {
    let mut d = double(|_| Ok(say("Fini.")));
    d.delay = Duration::from_millis(1200);
    let mut r = installed(&d, |_| {}).await;
    r.agent.start(&r.conv, "x").unwrap();
    let t = Instant::now();
    while r.agent.brain.status().unwrap().active_requests == 0 {
        assert!(t.elapsed() < Duration::from_secs(10));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let mut s = r.store.settings().unwrap();
    s.provider = "ollama".into();
    r.store.save_settings(&s).unwrap();
    r.agent.follow_brain().await;
    assert_eq!(r.wait(allow).await.run.status, "completed", "la réponse en cours n'est pas coupée");
    assert_eq!(r.agent.brain.status().unwrap().state, "unloaded");
}

#[tokio::test(flavor = "multi_thread")]
async fn arreter_pendant_le_chargement_ne_bloque_rien() {
    let mut d = double(|_| Ok(say("Prêt.")));
    d.start = Duration::from_millis(1500);
    let mut r = installed(&d, |_| {}).await;
    r.agent.start(&r.conv, "x").unwrap();
    let t = Instant::now();
    while r.agent.brain.status().unwrap().state != "loading" {
        assert!(t.elapsed() < Duration::from_secs(10));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(r.agent.stop(&r.conv));
    assert_eq!(r.wait(allow).await.run.status, "cancelled");
    assert_eq!(r.go("y", allow).await.run.status, "completed");
    assert_eq!(d.loads.load(Ordering::SeqCst), 1, "le chargement commencé a servi");
}

#[tokio::test(flavor = "multi_thread")]
async fn decharger_reste_possible_pendant_la_lecture_des_consignes() {
    let mut d = double(|_| Ok(say("x")));
    d.delay = Duration::from_secs(2);
    let r = installed(&d, |_| {}).await;
    r.agent.brain.load().await.unwrap();
    let agent = r.agent.clone();
    let reading = tokio::spawn(async move { agent.prepare_brain().await });
    let t = Instant::now();
    while !r.agent.brain.status().unwrap().preparing {
        assert!(t.elapsed() < Duration::from_secs(2), "la lecture n'a pas commencé");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    r.agent.brain.unload().await.unwrap();
    assert!(d.unloaded.load(Ordering::SeqCst));
    reading.await.unwrap().unwrap();
    let status = r.agent.brain.status().unwrap();
    assert_eq!((status.state, status.preparing), ("unloaded", false));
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
    // Modèle retiré : seul cet agent manque, et la mission dit pourquoi.
    let path = r.agent.brain.status().unwrap().active;
    r.agent.brain.forget(&path).unwrap();
    let m = team.start("x", None, TeamLimits::default()).unwrap();
    assert_eq!(m.members.len(), 6);
    assert!(r.store.team_messages(&m.id).unwrap().iter().any(|x| x.content.contains("Tester") && x.content.contains("n'est plus sur ce PC")));
    team.stop(&m.id);
    // Installé, même au repos, il compte : il se chargera à sa première demande.
    r.agent.brain.add_folder(&path).unwrap();
    let m = team.start("y", None, TeamLimits::default()).unwrap();
    assert_eq!(m.members.len(), 7);
    team.stop(&m.id);
}

#[tokio::test(flavor = "multi_thread")]
async fn llama_cpp_refuse_ce_qu_il_ne_peut_pas_lancer() {
    let r = rig(vec![], |_| {}).await;
    r.agent.brain.register(Arc::new(mochi_brain::llama::LlamaCpp { server: r.dir.join("absent.exe") }));
    let gguf = |m: &mut Value| {
        m["runtime"] = json!("llama.cpp");
        m["files"][0]["path"] = json!("poids.gguf");
    };
    let cases: Vec<(&str, &str, Box<dyn Fn(&mut Value)>)> = vec![
        ("3.1", "un seul fichier .gguf", Box::new(|m| m["runtime"] = json!("llama.cpp"))),
        ("3.2", "Réglages du modèle illisibles", Box::new(move |m| { gguf(m); m["options"] = json!({"args": "--host 0.0.0.0"}); })),
        ("3.3", "Réglage inconnu", Box::new(move |m| { gguf(m); m["options"] = json!({"cache_type": "--host"}); })),
        ("3.4", "Programme non démarré", Box::new(gguf)),
    ];
    for (version, reason, tweak) in cases {
        let path = package(&r.dir, version, tweak);
        fs::copy(Path::new(&path).join("poids.bin"), Path::new(&path).join("poids.gguf")).unwrap();
        r.agent.brain.add_folder(&path).unwrap();
        r.agent.brain.select(&path).unwrap();
        let error = r.agent.brain.load().await.unwrap_err().to_string();
        assert!(error.contains(reason), "{version} : {error}");
    }
}

/// Le vrai moteur et un vrai modèle, absents du dépôt : `MOCHI_LLAMA_DIR` et `MOCHI_BRAIN_MODEL` donnent leurs dossiers.
/// cargo test --test mochi_brain -- --ignored --nocapture
#[ignore = "demande llama.cpp et un modèle de plusieurs gigaoctets"]
#[tokio::test(flavor = "multi_thread")]
async fn un_vrai_modele_travaille_dans_mochi() {
    let dir = |name: &str| std::path::PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("{name} manque")));
    let mut r = rig(vec![], |s| {
        s.provider = mochi_brain::ID.into();
        s.models.insert(mochi_brain::ID.into(), String::new());
    })
    .await;
    let brain = r.agent.brain.clone();
    let program = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };
    brain.register(Arc::new(mochi_brain::llama::LlamaCpp { server: dir("MOCHI_LLAMA_DIR").join(program) }));
    brain.add_folder(&dir("MOCHI_BRAIN_MODEL").to_string_lossy()).unwrap();
    let found = brain.status().unwrap().models.remove(0);
    assert!(found.problems.is_empty(), "{:?}", found.problems);
    let mut s = r.store.settings().unwrap();
    s.models.insert(mochi_brain::ID.into(), found.id());
    r.store.save_settings(&s).unwrap();

    let step = |what: &str, t: Instant| println!("{what} : {:.1} s", t.elapsed().as_secs_f32());
    let t = Instant::now();
    brain.load().await.unwrap();
    step("vérification et chargement", t);
    let t = Instant::now();
    r.agent.prepare_brain().await.unwrap();
    step("lecture des consignes", t);

    // Une vraie tâche, avec un vrai fichier et un accord demandé.
    let t = Instant::now();
    let f = r.go("Crée le fichier liste.txt avec le mot pain dedans.", allow).await;
    step("fichier créé", t);
    assert_eq!(f.run.status, "completed", "{:?}", f.run.error);
    assert_eq!(f.approvals.iter().map(|a| a.tool.as_str()).collect::<Vec<_>>(), ["write_file"]);
    assert!(fs::read_to_string(r.dir.join("liste.txt")).unwrap().contains("pain"));

    // Arrêtée en route, une réponse ne bloque pas la suivante.
    let t = Instant::now();
    r.agent.start(&r.conv, "Raconte une très longue histoire de marin, en vingt paragraphes, sans utiliser d'outil.").unwrap();
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert!(r.agent.stop(&r.conv));
    assert_eq!(r.wait(allow).await.run.status, "cancelled");
    let f = r.go("Combien font 17 fois 6 ? Réponds seulement par le nombre.", allow).await;
    step("arrêt puis nouvelle demande", t);
    assert_eq!(f.run.status, "completed");
    let said = r.store.messages(&r.conv).unwrap().last().unwrap().blocks.iter().map(|b| if let Block::Text { text } = b { text.clone() } else { String::new() }).collect::<String>();
    assert!(said.contains("102"), "{said}");
    assert_eq!(r.count(), 0, "aucune requête ailleurs");

    let t = Instant::now();
    brain.unload().await.unwrap();
    step("déchargement", t);
    assert_eq!(brain.status().unwrap().state, "unloaded");
}
