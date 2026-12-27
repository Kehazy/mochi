//! Le moteur en anglais. Un seul test : la langue est globale au processus.

mod common;

use common::*;
use mochi_lib::{i18n, team::profile, tools};
use serde_json::json;

/// Repère un texte resté en français.
fn french(text: &str) -> bool {
    text.chars().any(|c| "àâçéèêëîïôùûœÀÂÇÉÈÊ«»".contains(c))
        || text.split(|c: char| !c.is_alphabetic()).any(|w| ["le", "les", "des", "une", "dans", "avec", "pour", "est", "du"].contains(&w))
}

#[tokio::test]
async fn tout_le_moteur_parle_anglais() {
    i18n::set("en");

    // Outils, plugins et agents de départ.
    let input = json!({"path": "a.txt", "command": "dir", "kind": "test", "name": "x", "url": "u", "query": "q", "pattern": "p", "id": 1});
    for p in tools::plugins() {
        assert!(!french(p.name) && !french(p.description), "{} : {}", p.name, p.description);
        for t in p.tools {
            let spec = t.spec();
            let all = format!("{} {} {}", spec.description, spec.schema, t.label(&input));
            assert!(!french(&all), "{} : {all}", spec.name);
        }
    }
    let agents = profile::defaults();
    assert!(agents.iter().all(|a| !french(&serde_json::to_string(a).unwrap())));

    // Une demande complète : prompt, contexte, accord, résultat et refus.
    let mut r = rig(
        vec![
            claude("", &[("write_file", json!({"path": "a.txt", "content": "x"})), ("read_file", json!({"path": "absent.txt"}))]),
            claude("Done.", &[]),
        ],
        |_| {},
    )
    .await;
    let mut asked = vec![];
    r.go("Write a file", |a| {
        asked.push(format!("{} {}", a.label, a.reason));
        Some(mochi_lib::security::approval::Decision::Deny { feedback: String::new() })
    })
    .await;
    assert_eq!(asked, ["Write a.txt A new file will be created."]);
    let sent = r.sent(1).to_string();
    assert!(sent.contains("You are MOCHI") && sent.contains("Working folder") && sent.contains("The user refused this action"), "{sent}");
    // « réflexion » vient du faux modèle, pas de MOCHI.
    assert!(!french(&sent.replace("réflexion", "")), "{sent}");
    for prompt in [include_str!("../config/team-prompt.en.md"), include_str!("../config/manager-prompt.en.md")] {
        assert!(!french(prompt));
    }

    // Retour au français : les textes d'origine suivent, ceux de l'utilisateur restent.
    i18n::set("fr");
    let mut agent = agents[2].clone();
    agent.personality = "Mine".into();
    assert!(profile::localize(&mut agent));
    assert_eq!((agent.specialty.as_str(), agent.personality.as_str()), ("Développement logiciel", "Mine"));
    assert!(!profile::localize(&mut agent));
}
