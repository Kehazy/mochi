//! Apprentissage : bilans, propositions à valider, corrections, documents, et protection du code de MOCHI.

mod common;

use common::*;
use mochi_lib::{
    config::{PluginPolicy, PluginSettings, Settings},
    learn::documents,
    security::{approval::Decision, Risk},
};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const REVIEW: &str = r#"{"went_well": ["Le fichier a été lu."], "went_wrong": ["Mauvais nom de fichier."],
 "lessons": [{"problem": "Le fichier de réglages est introuvable sous le nom config.", "solution": "lister le dossier avant de lire.", "project": false}],
 "improvement": {"reason": "Une lecture a échoué.", "rule": "Lister un dossier inconnu avant d'y lire un fichier."}}"#;

/// Une tâche qui échoue une fois, puis réussit, puis le bilan.
fn stumble(review: &str) -> Vec<Reply> {
    vec![claude("", &[("read_file", json!({"path": "config"}))]), claude("Trouvé autrement.", &[]), claude(review, &[])]
}

fn auto(s: &mut Settings, plugins: &[&str]) {
    for p in plugins {
        s.plugins.insert((*p).into(), PluginSettings { enabled: true, policy: PluginPolicy::Auto });
    }
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(20), "{what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn last_message(body: &Value) -> String {
    body["messages"].as_array().unwrap().last().unwrap().to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn un_bilan_propose_et_l_utilisateur_decide() {
    let mut replies = stumble(REVIEW);
    replies.extend([claude("Bien.", &[]), claude("Encore.", &[]), claude("Et encore.", &[])]);
    let mut r = rig(replies, |s| s.self_review = true).await;
    assert_eq!(r.go("Lis les réglages", allow).await.run.status, "completed");
    until("pas de bilan", || r.store.reviews().unwrap().len() == 1).await;
    until("pas de propositions", || r.store.proposals().unwrap().len() == 2).await;

    // Le bilan reçoit les faits enregistrés par l'application, sans outil.
    let asked = r.sent(2);
    assert!(asked.to_string().contains("[error]") && asked["tools"].as_array().unwrap().is_empty());
    let review = &r.store.reviews().unwrap()[0];
    assert_eq!((review.outcome.as_str(), review.went_wrong[0].as_str()), ("completed", "Mauvais nom de fichier."));
    assert!(review.tokens > 0);

    // Rien ne sert avant l'accord.
    r.go("Lis encore les réglages du dossier", allow).await;
    assert!(!last_message(&r.sent(3)).contains("lister le dossier"));
    for p in r.store.proposals().unwrap() {
        r.store.decide(&p.id, true, None).unwrap();
    }
    r.go("Relis les réglages du dossier", allow).await;
    let next = last_message(&r.sent(4));
    assert!(next.contains("lister le dossier avant de lire") && next.contains("Lister un dossier inconnu"), "{next}");
    // Une leçon déjà donnée dans la conversation n'est pas répétée.
    r.go("Relis les réglages du dossier", allow).await;
    assert!(!last_message(&r.sent(5)).contains("lister le dossier avant de lire"));
}

#[tokio::test(flavor = "multi_thread")]
async fn en_automatique_une_lecon_est_retenue_mais_pas_une_consigne() {
    let mut r = rig(stumble(REVIEW), |s| {
        s.self_review = true;
        auto(s, &["memory"]);
    })
    .await;
    r.go("Lis les réglages", allow).await;
    until("consigne non proposée", || r.store.proposals().unwrap().len() == 1).await;
    assert_eq!(r.store.proposals().unwrap()[0].kind, "rule");
    let kept = r.store.memories("").unwrap();
    assert_eq!((kept.len(), kept[0].kind.as_str()), (1, "lesson"));
}

#[tokio::test(flavor = "multi_thread")]
async fn pas_de_bilan_inutile_ni_de_bilan_illisible() {
    // Rien d'anormal : aucune requête de plus.
    let mut r = rig(vec![claude("Bonjour.", &[])], |s| s.self_review = true).await;
    r.go("Bonjour", allow).await;
    // Désactivé par l'utilisateur.
    let mut off = rig(stumble(REVIEW), |_| {}).await;
    off.go("Lis", allow).await;
    // Réponse inexploitable : la tâche, elle, reste réussie.
    let mut bad = rig(stumble("Je n'ai rien à dire."), |s| s.self_review = true).await;
    assert_eq!(bad.go("Lis", allow).await.run.status, "completed");
    until("bilan non demandé", || bad.count() == 3).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!((r.count(), off.count()), (1, 2));
    assert!(bad.store.reviews().unwrap().is_empty() && bad.store.proposals().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn une_correction_sert_aux_demandes_suivantes() {
    let correction = json!({"kind": "correction", "content": "Ne pas tutoyer les clients : les vouvoyer."});
    let mut r = rig(vec![claude("", &[("remember", correction)]), claude("C'est noté.", &[]), claude("Oui.", &[])], |_| {}).await;
    let f = r.go("Non, il fallait vouvoyer", allow).await;
    assert_eq!(f.approvals.len(), 1, "un souvenir demande un accord");
    r.conv = r.store.create_conversation("autre", None).unwrap().id;
    r.go("Écris à un client", allow).await;
    assert!(last_message(&r.sent(2)).contains("(correction) Ne pas tutoyer les clients"));
}

/// PDF d'une page, avec sa table de références.
fn pdf(text: &str) -> Vec<u8> {
    let stream = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut at = vec![];
    for (i, o) in objects.iter().enumerate() {
        at.push(out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let start = out.len();
    out += "xref\n0 6\n0000000000 65535 f \n";
    for a in at {
        out += &format!("{a:010} 00000 n \n");
    }
    out += &format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n");
    out.into_bytes()
}

#[tokio::test(flavor = "multi_thread")]
async fn etudie_un_pdf_avec_accord_puis_s_en_sert() {
    let study = || claude("", &[("study_document", json!({"path": "contrat.pdf"}))]);
    let search = claude("", &[("search_knowledge", json!({"query": "durée garantie"}))]);
    let mut r = rig(vec![study(), claude("Refusé.", &[]), study(), search, claude("Trois ans.", &[]), claude("Oui.", &[])], |_| {}).await;
    std::fs::write(r.dir.join("contrat.pdf"), pdf("The garantie lasts three years")).unwrap();
    assert!(documents::extract(&r.dir.join("contrat.pdf")).unwrap().contains("three years"));

    r.go("Étudie le contrat", |_| Some(Decision::Deny { feedback: String::new() })).await;
    assert!(r.store.documents().unwrap().is_empty());
    let f = r.go("Étudie le contrat", allow).await;
    assert_eq!(f.approvals.len(), 1, "chercher ne demande rien");
    assert!(last_message(&r.sent(4)).contains("[contrat.pdf]") && last_message(&r.sent(4)).contains("three years"));
    // Une nouvelle conversation sait que le document existe.
    r.conv = r.store.create_conversation("autre", None).unwrap().id;
    r.go("Et la garantie ?", allow).await;
    assert!(last_message(&r.sent(5)).contains("search_knowledge") && last_message(&r.sent(5)).contains("contrat.pdf"));
}

#[tokio::test(flavor = "multi_thread")]
async fn mochi_ne_touche_pas_a_son_code_sans_accord() {
    let calls = || {
        claude("", &[
            ("write_file", json!({"path": "src/main.rs", "content": "fn main() {}"})),
            ("run_command", json!({"command": "Write-Output bonjour"})),
        ])
    };
    let everything = |s: &mut Settings| auto(s, &["files", "commands"]);
    // Dans un dossier quelconque, le mode automatique ne demande rien.
    let mut other = rig(vec![calls(), claude("Fini.", &[])], everything).await;
    assert!(other.go("x", |_| None).await.approvals.is_empty());

    let mut own = rig(vec![calls(), claude("Compris.", &[])], everything).await;
    std::fs::create_dir_all(own.dir.join("src-tauri")).unwrap();
    std::fs::write(own.dir.join("src-tauri/tauri.conf.json"), r#"{"identifier": "app.mochi.desktop"}"#).unwrap();
    let f = own.go("Améliore-toi", |_| Some(Decision::Deny { feedback: String::new() })).await;
    assert_eq!(f.approvals.len(), 2);
    assert!(f.approvals.iter().all(|a| a.risk == Risk::Critical && !a.grantable));
    assert!(!own.dir.join("src/main.rs").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn proposer_n_applique_rien() {
    let idea = json!({"rule": "Toujours lancer les tests.", "reason": "Un bug est passé."});
    let mut r = rig(vec![claude("", &[("propose_improvement", idea)]), claude("Proposé.", &[]), claude("Oui.", &[])], |_| {}).await;
    r.go("x", allow).await;
    assert_eq!(r.store.proposals().unwrap().len(), 1);
    r.conv = r.store.create_conversation("autre", None).unwrap().id;
    r.go("y", allow).await;
    assert!(!last_message(&r.sent(2)).contains("Toujours lancer les tests"));
}
