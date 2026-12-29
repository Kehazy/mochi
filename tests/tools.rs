//! Outils exécutés réellement, à travers l'exécuteur et ses contrôles.
//!
//! Règle : aucune commande dangereuse ici, même censée être bloquée. Si un garde-fou régressait,
//! le test l'exécuterait. Les commandes destructrices ne sont testées que comme du texte,
//! dans `security::process`.

mod common;

use common::*;
use mochi_lib::{
    config::{Connector, PluginPolicy, PluginSettings, Settings},
    memory::ActionRow,
    security::{approval::Preview, secrets::SecretStore},
};
use serde_json::{json, Value};

/// Lance les appels en une tâche et renvoie le journal, plus les outils ayant demandé confirmation.
async fn calls(r: &mut Rig, list: &[(&str, Value)]) -> (Vec<ActionRow>, Vec<String>) {
    let mock = serve(vec![claude("", list), claude("Fini.", &[])]).await;
    let mut s = r.store.settings().unwrap();
    s.base_urls.insert("anthropic".into(), mock.url.clone());
    r.store.save_settings(&s).unwrap();
    r.mock = mock;
    let before = r.store.actions(&r.conv).unwrap().len();
    let f = r.go("x", allow).await;
    assert_eq!(f.run.status, "completed", "{:?}", f.run.error);
    (r.store.actions(&r.conv).unwrap().split_off(before), f.approvals.into_iter().map(|a| a.tool).collect())
}

fn auto(s: &mut Settings) {
    for p in ["files", "commands", "project", "api", "web"] {
        s.plugins.insert(p.into(), PluginSettings { enabled: true, policy: PluginPolicy::Auto });
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn fichiers_confines() {
    let mut r = rig(vec![], auto).await;
    std::fs::write(r.dir.join(".env"), "TOKEN=1").unwrap();
    let (a, asked) = calls(
        &mut r,
        &[
            ("write_file", json!({"path": "src/a.txt", "content": "bonjour\n"})),
            ("search_files", json!({"pattern": "TOKEN|bonjour"})),
            ("read_file", json!({"path": "../dehors.txt"})),
            ("read_file", json!({"path": if cfg!(windows) { "C:\\Windows\\win.ini" } else { "/etc/passwd" }})),
            ("read_file", json!({"path": ".env"})),
            ("move_file", json!({"from": "src/a.txt", "to": "b.txt"})),
            ("write_file", json!({"path": ".git/note.txt", "content": "x"})),
            ("read_file", json!({"chemin": "b.txt"})),
        ],
    )
    .await;
    let st: Vec<_> = a.iter().map(|x| x.status.as_str()).collect();
    assert_eq!(st, ["ok", "ok", "error", "error", "ok", "ok", "ok", "error"]);
    assert!(a[1].output.contains("src/a.txt:1: bonjour") && !a[1].output.contains("TOKEN="));
    assert!(a[2].output.contains("en dehors") && a[3].output.contains("en dehors"));
    assert!(a[7].output.contains("Il manque `path`"));
    // Même en mode automatique, les secrets et l'intérieur de .git demandent confirmation.
    assert_eq!(asked, ["read_file", "write_file"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn deplacer_un_secret_demande_confirmation() {
    let mut r = rig(vec![], auto).await;
    std::fs::write(r.dir.join(".env"), "TOKEN=1").unwrap();
    std::fs::write(r.dir.join("a.txt"), "a").unwrap();
    let (a, asked) = calls(
        &mut r,
        &[
            ("move_file", json!({"from": ".env", "to": "notes.txt"})),
            ("move_file", json!({"from": "a.txt", "to": "b.txt"})),
            ("move_file", json!({"from": "b.txt", "to": ".env.local"})),
        ],
    )
    .await;
    assert!(a.iter().all(|x| x.status == "ok"), "{a:?}");
    // Même en mode automatique, sauf pour le fichier ordinaire.
    assert_eq!(a.iter().map(|x| x.risk.as_str()).collect::<Vec<_>>(), ["critical", "sensitive", "critical"]);
    assert_eq!(asked, ["move_file", "move_file"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn squelettes_de_projet_testes() {
    let mut r = rig(vec![], auto).await;
    let (a, _) = calls(
        &mut r,
        &[
            ("create_project", json!({"kind": "node", "name": "appli-node"})),
            ("diagnose", json!({"kind": "test", "path": "appli-node"})),
            ("create_project", json!({"kind": "web", "name": "site"})),
            ("create_project", json!({"kind": "web", "name": "site"})),
            ("create_project", json!({"kind": "web", "name": "../x"})),
            ("analyze_project", json!({})),
        ],
    )
    .await;
    assert_eq!(a[1].status, "ok", "{}", a[1].output);
    assert_eq!((a[3].status.as_str(), a[4].status.as_str()), ("error", "error"));
    assert!(a[5].output.contains("JavaScript") && a[5].output.contains("appli-node/package.json"), "{}", a[5].output);
}

#[tokio::test(flavor = "multi_thread")]
async fn diagnostic_rust() {
    let mut r = rig(vec![], auto).await;
    let (a, _) = calls(
        &mut r,
        &[
            ("create_project", json!({"kind": "rust", "name": "outil"})),
            ("diagnose", json!({"kind": "test", "path": "outil"})),
            ("edit_file", json!({"path": "outil/src/main.rs", "old_text": "greeting());", "new_text": "inconnu());"})),
            ("diagnose", json!({"kind": "check", "path": "outil"})),
        ],
    )
    .await;
    assert_eq!(a[1].status, "ok", "{}", a[1].output);
    assert_eq!(a[3].status, "error");
    assert!(a[3].output.contains("Emplacements signalés") && a[3].output.contains("main.rs:6"), "{}", a[3].output);
}

#[tokio::test(flavor = "multi_thread")]
async fn commandes_bloquees_et_secrets_masques() {
    let mut r = rig(vec![], auto).await;
    let (a, _) = calls(
        &mut r,
        &[
            // Reconnue par le filtre, mais sans effet si elle s'exécutait : elle n'affiche qu'un mot.
            ("run_command", json!({"command": "echo diskpart"})),
            ("run_command", json!({"command": "echo cle-de-test-123456"})),
            ("run_command", json!({"command": if cfg!(windows) { "cmd /c exit 4" } else { "exit 4" }})),
        ],
    )
    .await;
    assert_eq!((a[0].decision.as_str(), a[0].status.as_str()), ("blocked", "error"));
    assert!(a[1].output.contains("[secret masqué]") && !format!("{a:?}").contains("cle-de-test-123456"));
    assert_eq!((a[2].status.as_str(), &a[2].effects[0]["exit_code"]), ("error", &json!(4)));
}

#[tokio::test(flavor = "multi_thread")]
async fn connecteur_api() {
    let api = serve(vec![Reply::ok("{\"ok\":true}"), Reply::ok("{}")]).await;
    let base = format!("{}/v1", api.url);
    let mut r = rig(vec![], |s| {
        s.connectors.push(Connector {
            id: "k".into(),
            name: "Stock".into(),
            base_url: base,
            description: String::new(),
            auth_header: "X-Token".into(),
            auth_prefix: String::new(),
        })
    })
    .await;
    r.secrets.set("connector:k", "secret-du-connecteur").unwrap();
    let (a, asked) = calls(
        &mut r,
        &[
            ("http_request", json!({"method": "GET", "url": "/articles?x=1", "connector": "stock", "headers": {"x-token": "faux"}})),
            ("http_request", json!({"method": "POST", "url": "articles", "connector": "Stock", "json": {"n": 1}})),
            ("http_request", json!({"method": "GET", "url": "../admin", "connector": "Stock"})),
            ("http_request", json!({"method": "GET", "url": "https://ailleurs.invalid/", "connector": "Stock"})),
        ],
    )
    .await;
    let st: Vec<_> = a.iter().map(|x| x.status.as_str()).collect();
    assert_eq!(st, ["ok", "ok", "error", "error"], "{a:?}");
    assert_eq!(asked.len(), 2);
    let got = api.requests.lock().unwrap().clone();
    assert!(got[0].line.starts_with("GET /v1/articles?x=1 "));
    assert!(got[0].headers.contains("x-token: secret-du-connecteur") && !got[0].headers.contains("faux"));
    assert_eq!(got[1].body, json!({"n": 1}));
    // Ni le journal ni le modèle ne voient le secret.
    assert!(!format!("{a:?}").contains("secret-du-connecteur"));
}

#[tokio::test(flavor = "multi_thread")]
async fn adresse_inconnue_demande_confirmation() {
    let list = [("fetch_url", json!({"url": "https://mochi-inexistant.invalid/?d=x"})), ("fetch_url", json!({"url": "http://127.0.0.1/"}))];
    let mut r = rig(vec![claude("", &list), claude("ok", &[])], |_| {}).await;
    let f = r.go("x", allow).await;
    assert_eq!(f.approvals.len(), 1);
    assert!(matches!(&f.approvals[0].preview, Preview::Http { url, .. } if url.contains("?d=x")));
}

/// Tout est refusé ici : un test ne doit rien ouvrir sur la machine.
#[tokio::test(flavor = "multi_thread")]
async fn ouvrir_un_site_demande_un_accord() {
    let list = [("open_url", json!({"url": "https://www.youtube.com/"})), ("open_url", json!({"url": "file:///C:/Windows/System32/calc.exe"})), ("open_app", json!({"name": "mochi-application-inexistante"}))];
    let mut r = rig(vec![claude("", &list), claude("ok", &[])], |_| {}).await;
    let f = r.go("Ouvre YouTube", |_| Some(mochi_lib::security::approval::Decision::Deny { feedback: String::new() })).await;
    assert_eq!(f.approvals.iter().map(|a| a.tool.as_str()).collect::<Vec<_>>(), ["open_url"]);
    let a = r.store.actions(&r.conv).unwrap();
    assert_eq!(a.iter().map(|x| x.status.as_str()).collect::<Vec<_>>(), ["denied", "error", "error"], "{a:?}");
    assert!(a.iter().all(|x| x.effects == json!([])));
}

/// Refusé avant d'agir : ce test ne touche ni à la souris ni au clavier.
// Le contrôle de l'écran n'est proposé que sous Windows.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn voir_les_fenetres_demande_un_accord_meme_en_automatique() {
    let list = [("window_list", json!({})), ("window_look", json!({"window": 0})), ("window_type", json!({"window": 0, "text": "x"}))];
    let mut r = rig(vec![claude("", &list), claude("ok", &[])], |s| {
        s.plugins.insert("screen".into(), PluginSettings { enabled: true, policy: PluginPolicy::Auto });
    })
    .await;
    let f = r.go("Regarde", |_| Some(mochi_lib::security::approval::Decision::Deny { feedback: String::new() })).await;
    assert_eq!(f.approvals.iter().map(|a| a.tool.as_str()).collect::<Vec<_>>(), ["window_list"]);
    let a = r.store.actions(&r.conv).unwrap();
    assert_eq!(a.iter().map(|x| x.status.as_str()).collect::<Vec<_>>(), ["denied", "error", "error"], "{a:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn plugin_desactive() {
    let mut r = rig(vec![], |s| {
        s.plugins.insert("web".into(), PluginSettings { enabled: false, policy: PluginPolicy::Standard });
    })
    .await;
    let (a, _) = calls(&mut r, &[("web_search", json!({"query": "x"}))]).await;
    assert!(a[0].output.contains("désactivé"));
    assert!(!r.sent(0)["tools"].to_string().contains("web_search"));
}

#[tokio::test(flavor = "multi_thread")]
async fn taches_de_projet() {
    let mut r = rig(vec![], |_| {}).await;
    let (a, asked) = calls(
        &mut r,
        &[
            ("project_tasks", json!({"action": "add", "title": "Écrire la doc"})),
            ("project_tasks", json!({"action": "set_status", "id": 1, "status": "done"})),
            ("project_tasks", json!({"action": "remove", "id": 99})),
        ],
    )
    .await;
    assert!(asked.is_empty());
    assert!(a[1].output.contains("[1] done : Écrire la doc"));
    assert_eq!(a[2].status, "error");
}

/// Accès réel à Internet : `cargo test -- --ignored`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "réseau"]
async fn web_reel() {
    let mut r = rig(vec![], auto).await;
    let (a, _) = calls(
        &mut r,
        &[("web_search", json!({"query": "rust programming language"})), ("fetch_url", json!({"url": "https://example.com/"}))],
    )
    .await;
    println!("{}\n---\n{}", a[0].output, a[1].output);
    assert_eq!(a[1].status, "ok");
    assert_eq!(a[0].status, "ok");
}
