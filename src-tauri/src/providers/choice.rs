//! Adapte MOCHI à la clé de l'utilisateur : quel fournisseur, et quel modèle pour commencer.

use super::ModelInfo;
use regex::Regex;

/// Fournisseur d'une clé, d'après son début. `None` si la forme est inconnue.
pub fn provider_of(key: &str) -> Option<&'static str> {
    // Du plus précis au plus général : toutes les clés d'OpenAI commencent par `sk-`.
    [("sk-ant-", "anthropic"), ("sk-or-", "openrouter"), ("xai-", "xai"), ("gsk_", "groq"), ("sk-", "openai")].iter().find(|(start, _)| key.trim().starts_with(start)).map(|(_, p)| *p)
}

/// Modèle général le plus récent parmi ceux que la clé permet. L'utilisateur peut en changer.
pub fn first_model(provider: &str, models: &[ModelInfo]) -> Option<String> {
    let latest = |pattern: &str| {
        let re = Regex::new(pattern).unwrap();
        let version = |id: &str| re.captures(id).map(|c| [1, 2].map(|i| c.get(i).and_then(|n| n.as_str().parse::<u32>().ok()).unwrap_or(0)));
        models.iter().filter_map(|m| version(&m.id).map(|v| (v, &m.id))).max().map(|(_, id)| id.clone())
    };
    let found = match provider {
        "openai" => latest(r"^gpt-(\d+)(?:\.(\d+))?$"),
        "xai" => latest(r"^grok-(\d+)(?:[.-](\d{1,2}))?$"),
        "groq" => latest(r"^openai/gpt-oss-(\d+)b$"),
        "openrouter" => models.iter().find(|m| m.id == "openrouter/auto").map(|m| m.id.clone()),
        _ => None,
    };
    found.or_else(|| models.first().map(|m| m.id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnait_la_cle() {
        assert_eq!(["sk-ant-api03-x", "sk-or-v1-x", " xai-x", "gsk_x", "sk-proj-x", "sk-x"].map(provider_of), [Some("anthropic"), Some("openrouter"), Some("xai"), Some("groq"), Some("openai"), Some("openai")]);
        assert!(provider_of("AIzaSy").is_none() && provider_of("").is_none());
    }

    #[test]
    fn choisit_un_modele_general_recent() {
        let pick = |provider, ids: &[&str]| first_model(provider, &ids.iter().map(|i| ModelInfo { id: i.to_string(), name: i.to_string() }).collect::<Vec<_>>());
        assert_eq!(pick("openai", &["o4-mini", "gpt-5.9", "gpt-5.10", "gpt-5.10-mini", "gpt-4o"]).unwrap(), "gpt-5.10");
        assert_eq!(pick("xai", &["grok-2-image-1212", "grok-3", "grok-4-1", "grok-4-0709", "grok-code-fast-1"]).unwrap(), "grok-4-1");
        assert_eq!(pick("openrouter", &["a/b", "openrouter/auto"]).unwrap(), "openrouter/auto");
        assert_eq!(pick("groq", &["llama-3.3-70b-versatile", "openai/gpt-oss-20b", "openai/gpt-oss-120b"]).unwrap(), "openai/gpt-oss-120b");
        // Aucun nom connu : le premier de la liste, plutôt que rien.
        assert_eq!(pick("openai", &["nouveau-modele"]).unwrap(), "nouveau-modele");
        assert!(pick("ollama", &[]).is_none());
    }
}
