//! Réglages de l'application. Aucun secret ici : les clés vivent dans `security::secrets`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub needs_key: bool,
    pub key_url: String,
    pub default_model: String,
}

pub fn providers() -> Vec<ProviderInfo> {
    serde_json::from_str(include_str!("../../config/providers.json")).expect("config/providers.json valide")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginPolicy {
    /// Confirmation pour chaque appel, même en lecture.
    Strict,
    /// Confirmation pour les actions sensibles.
    Standard,
    /// Actions sensibles exécutées sans demander ; les actions critiques demandent toujours.
    Auto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSettings {
    pub enabled: bool,
    pub policy: PluginPolicy,
}

impl Default for PluginSettings {
    fn default() -> Self {
        Self { enabled: true, policy: PluginPolicy::Standard }
    }
}

/// Limites d'une mission d'équipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TeamLimits {
    /// Jetons envoyés et reçus par toute l'équipe.
    pub max_tokens: u64,
    /// Temps de travail. L'attente d'une confirmation ne compte pas.
    pub max_minutes: u32,
    /// Agents qui travaillent en même temps.
    pub max_parallel: u32,
}

impl Default for TeamLimits {
    fn default() -> Self {
        Self { max_tokens: 3_000_000, max_minutes: 60, max_parallel: 4 }
    }
}

impl TeamLimits {
    pub fn validate(&self) -> Result<(), String> {
        if self.max_tokens < 10_000 {
            return Err(tr!("La limite de jetons d'une mission doit être d'au moins 10 000", "A mission's token limit must be at least 10,000").into());
        }
        if !(1..=1440).contains(&self.max_minutes) {
            return Err(tr!("La durée d'une mission doit être comprise entre 1 et 1440 minutes", "A mission's duration must be between 1 and 1440 minutes").into());
        }
        if !(1..=16).contains(&self.max_parallel) {
            return Err(tr!("Le nombre d'agents simultanés doit être compris entre 1 et 16", "The number of simultaneous agents must be between 1 and 16").into());
        }
        Ok(())
    }
}

/// API externe déclarée par l'utilisateur. Le secret est ajouté côté Rust, le modèle ne le voit pas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Connector {
    pub id: String,
    pub name: String,
    pub base_url: String,
    #[serde(default)]
    pub description: String,
    /// Nom de l'en-tête d'authentification, vide si l'API est ouverte.
    #[serde(default)]
    pub auth_header: String,
    /// Préfixe de la valeur, par exemple `Bearer `.
    #[serde(default)]
    pub auth_prefix: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub provider: String,
    pub models: BTreeMap<String, String>,
    pub base_urls: BTreeMap<String, String>,
    /// `auto`, `low`, `medium` ou `high`.
    pub effort: String,
    pub max_steps: u32,
    pub context_tokens: u32,
    pub ollama_num_ctx: u32,
    pub command_timeout_secs: u64,
    pub memory_enabled: bool,
    /// `duckduckgo`, `brave` ou `tavily`.
    pub search_engine: String,
    pub plugins: BTreeMap<String, PluginSettings>,
    pub connectors: Vec<Connector>,
    /// `dark` ou `light`.
    pub theme: String,
    /// `auto`, `fr` ou `en`.
    pub language: String,
    pub team: TeamLimits,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            provider: "anthropic".into(),
            models: providers().into_iter().filter(|p| !p.default_model.is_empty()).map(|p| (p.id, p.default_model)).collect(),
            base_urls: BTreeMap::new(),
            effort: "auto".into(),
            max_steps: 60,
            context_tokens: 150_000,
            ollama_num_ctx: 16_384,
            command_timeout_secs: 300,
            memory_enabled: true,
            search_engine: "duckduckgo".into(),
            plugins: BTreeMap::new(),
            connectors: vec![],
            theme: "dark".into(),
            language: "auto".into(),
            team: TeamLimits::default(),
        }
    }
}

impl Settings {
    pub fn plugin(&self, id: &str) -> PluginSettings {
        self.plugins.get(id).cloned().unwrap_or_default()
    }

    pub fn base_url(&self, provider: &str) -> String {
        self.base_urls
            .get(provider)
            .filter(|u| !u.trim().is_empty())
            .cloned()
            .or_else(|| providers().into_iter().find(|p| p.id == provider).map(|p| p.base_url))
            .unwrap_or_default()
            .trim_end_matches('/')
            .to_string()
    }

    pub fn model(&self) -> String {
        self.models.get(&self.provider).cloned().unwrap_or_default()
    }

    /// Taille de contexte utilisable. Un modèle Ollama est borné par `num_ctx`.
    pub fn context_budget(&self) -> usize {
        if self.provider == "ollama" { self.ollama_num_ctx as usize } else { self.context_tokens as usize }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !providers().iter().any(|p| p.id == self.provider) {
            return Err(tr!("Fournisseur inconnu", "Unknown provider").into());
        }
        if !["auto", "low", "medium", "high"].contains(&self.effort.as_str()) {
            return Err(tr!("Niveau d'effort inconnu", "Unknown effort level").into());
        }
        if !["auto", "fr", "en"].contains(&self.language.as_str()) {
            return Err(tr!("Langue inconnue", "Unknown language").into());
        }
        if !(1..=500).contains(&self.max_steps) {
            return Err(tr!("Le nombre d'étapes doit être compris entre 1 et 500", "The number of steps must be between 1 and 500").into());
        }
        if self.context_tokens < 8_000 || self.ollama_num_ctx < 8_192 {
            return Err(tr!("Contexte trop petit : minimum 8 000 jetons, 8 192 pour Ollama", "Context too small: at least 8,000 tokens, 8,192 for Ollama").into());
        }
        if !(5..=3600).contains(&self.command_timeout_secs) {
            return Err(tr!("Le délai des commandes doit être compris entre 5 et 3600 secondes", "The command timeout must be between 5 and 3600 seconds").into());
        }
        self.team.validate()?;
        for (id, raw) in self.base_urls.iter().filter(|(_, u)| !u.trim().is_empty()) {
            // Ollama n'utilise pas de clé : un serveur du réseau local en http est accepté.
            if id == "ollama" && raw.trim().starts_with("http://") {
                continue;
            }
            check_base_url(raw).map_err(|e| trf!("Adresse de {id} : {e}", "Address of {id}: {e}"))?;
        }
        for c in &self.connectors {
            if c.name.trim().is_empty() {
                return Err(tr!("Un connecteur doit avoir un nom", "A connector must have a name").into());
            }
            check_base_url(&c.base_url).map_err(|e| trf!("Connecteur {} : {e}", "Connector {}: {e}", c.name))?;
        }
        Ok(())
    }
}

/// HTTPS obligatoire, sauf pour la machine locale : une clé ne doit pas circuler en clair.
fn check_base_url(raw: &str) -> Result<(), String> {
    let url = url::Url::parse(raw.trim()).map_err(|_| tr!("URL invalide", "Invalid URL").to_string())?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    match url.scheme() {
        "https" => Ok(()),
        "http" if local => Ok(()),
        _ => Err(tr!("utilisez https (http est réservé à localhost)", "use https (http is only allowed for localhost)").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuse_http_distant() {
        let mut s = Settings::default();
        assert!(s.validate().is_ok());
        s.base_urls.insert("openai".into(), "http://exemple.com/v1".into());
        assert!(s.validate().is_err());
        s.base_urls.insert("openai".into(), "http://127.0.0.1:9/v1".into());
        assert!(s.validate().is_ok());
    }
}
