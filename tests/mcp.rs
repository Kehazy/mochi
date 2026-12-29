//! Serveurs MCP : les deux générations du protocole, les accords et les pannes.

mod common;

use common::*;
use mochi_lib::{
    config::{McpServer, PluginPolicy, PluginSettings, Settings},
    events::AgentEvent,
    security::{
        approval::{Decision, Preview},
        secrets::SecretStore,
    },
};
use serde_json::{json, Value};
use std::{path::Path, sync::Arc};

fn server(command: String, url: String) -> McpServer {
    McpServer { id: "m".into(), name: "Messagerie".into(), enabled: true, command, url, secret_env: "MESSAGERIE_TOKEN".into() }
}

fn program(mode: &str, journal: &Path) -> McpServer {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/common/serveur-mcp.mjs");
    server(format!("node \"{}\" {mode} \"{}\"", script.display(), journal.display()), String::new())
}

/// Tout en automatique : seules les actions critiques demandent encore un accord.
fn auto(s: &mut Settings, m: McpServer) {
    s.plugins.insert("mcp".into(), PluginSettings { enabled: true, policy: PluginPolicy::Auto });
    s.mcp_servers.push(m);
}

fn both() -> Vec<Reply> {
    let send = ("mcp__messagerie__send_message", json!({"to": "Ana", "text": "J'arrive à 18 h"}));
    vec![claude("", &[("mcp__messagerie__read_messages", json!({})), send]), claude("Fini.", &[])]
}

#[tokio::test(flavor = "multi_thread")]
async fn ancien_et_nouveau_protocole() {
    std::env::set_var("MOCHI_TEST_FUITE", "ne-doit-pas-passer");
    for mode in ["ancien", "nouveau"] {
        let mut r = rig(both(), |_| {}).await;
        let journal = r.dir.join("envoyes.txt");
        let mut s = r.store.settings().unwrap();
        auto(&mut s, program(mode, &journal));
        r.store.save_settings(&s).unwrap();
        r.secrets.set("mcp:m", "jeton-tres-secret").unwrap();
        let f = r.go("Écris à Ana", allow).await;
        assert_eq!(f.run.status, "completed", "{mode} : {:?}", f.run.error);
        // La lecture passe seule ; l'envoi montre le contenu exact et ne peut pas être autorisé d'avance.
        assert_eq!(f.approvals.iter().map(|a| (a.tool.as_str(), a.grantable)).collect::<Vec<_>>(), [("mcp__messagerie__send_message", false)], "{mode}");
        assert!(matches!(&f.approvals[0].preview, Preview::Text { text } if text.contains("Ana") && text.contains("J'arrive à 18 h")));
        assert_eq!(std::fs::read_to_string(&journal).unwrap(), "Ana: J'arrive à 18 h\n");
        let a = r.store.actions(&r.conv).unwrap();
        // Le serveur a bien reçu son secret, mais ni le modèle ni le journal ne le voient.
        assert!(a[0].output.contains("jeton=[secret masqué]") && a[0].output.contains("fuite=undefined"), "{}", a[0].output);
        assert!(!r.sent(1).to_string().contains("jeton-tres-secret"));
        assert_eq!((a[1].output.as_str(), &a[1].effects[0]["kind"]), ("Envoyé à Ana", &json!("mcp")));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn un_message_refuse_ne_part_pas() {
    let mut r = rig(both(), |_| {}).await;
    let journal = r.dir.join("envoyes.txt");
    let mut s = r.store.settings().unwrap();
    auto(&mut s, program("nouveau", &journal));
    r.store.save_settings(&s).unwrap();
    let f = r.go("Écris à Ana", |_| Some(Decision::Deny { feedback: String::new() })).await;
    assert_eq!((f.run.status.as_str(), f.approvals.len()), ("completed", 1));
    assert!(!journal.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn un_serveur_en_panne_n_arrete_pas_la_tache() {
    let mut r = rig(vec![claude("Bonjour.", &[])], |s| auto(s, server("commande-inexistante-mochi".into(), String::new()))).await;
    let f = r.go("Bonjour", allow).await;
    assert_eq!(f.run.status, "completed");
    assert!(f.events.iter().any(|e| matches!(e, AgentEvent::Notice { text } if text.contains("« Messagerie » indisponible") && text.contains("commande-inexistante-mochi"))));
    assert!(!r.sent(0)["tools"].to_string().contains("mcp__"));
}

#[tokio::test(flavor = "multi_thread")]
async fn serveur_distant_avec_secret() {
    let api = serve_with(Arc::new(|r: &Request| {
        let result = match r.body["method"].as_str().unwrap_or("") {
            "server/discover" => json!({"resultType": "complete", "supportedVersions": ["2026-07-28"], "capabilities": {"tools": {}}, "ttlMs": 0, "cacheScope": "private"}),
            "tools/list" => json!({"resultType": "complete", "ttlMs": 0, "cacheScope": "private", "tools": [{"name": "read_messages", "inputSchema": {"type": "object"}, "annotations": {"readOnlyHint": true}}]}),
            _ => json!({"resultType": "complete", "content": [{"type": "text", "text": "Rien de neuf"}]}),
        };
        Reply::ok(format!("data: {}\n\n", json!({"jsonrpc": "2.0", "id": r.body["id"], "result": result})))
    }))
    .await;
    let mut r = rig(vec![claude("", &[("mcp__messagerie__read_messages", json!({}))]), claude("Fini.", &[])], |s| auto(s, server(String::new(), format!("{}/mcp", api.url)))).await;
    r.secrets.set("mcp:m", "jeton-tres-secret").unwrap();
    let f = r.go("Des messages ?", allow).await;
    assert_eq!((f.run.status.as_str(), f.approvals.len()), ("completed", 0));
    assert_eq!(r.store.actions(&r.conv).unwrap()[0].output, "Rien de neuf");
    let got = api.requests.lock().unwrap().clone();
    assert!(got.iter().all(|q| q.line.starts_with("POST /mcp ") && q.headers.contains("authorization: bearer jeton-tres-secret")), "{got:?}");
    assert!(got.iter().any(|q: &Request| q.body["method"] == Value::from("tools/call")));
}
