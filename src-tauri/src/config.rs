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

/// Serveur MCP déclaré par l'utilisateur : un programme lancé sur la machine, ou une adresse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServer {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// Commande à lancer, vide pour un serveur distant.
    #[serde(default)]
    pub command: String,
    /// Adresse du serveur, vide pour un programme.
    #[serde(default)]
    pub url: String,
    /// Variable d'environnement où le programme lit son secret.
    #[serde(default)]
    pub secret_env: String,
}

impl McpServer {
    /// Le secret enregistré vaut pour cette destination seulement.
    pub fn same_target(&self, other: &Self) -> bool {
        (&self.id, &self.command, &self.url, &self.secret_env) == (&other.id, &other.command, &other.url, &other.secret_env)
    }

    fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err(tr!("Un serveur MCP doit avoir un nom", "An MCP server must have a name").into());
        }
        let wrong = match (self.command.trim().is_empty(), self.url.trim().is_empty()) {
            (false, true) => None,
            (true, false) => check_base_url(&self.url).err(),
            _ => Some(tr!("indiquez une commande ou une adresse", "give a command or an address").into()),
        };
        let env_ok = self.secret_env.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !self.secret_env.starts_with(|c: char| c.is_ascii_digit());
        let wrong = wrong.or((!env_ok).then(|| tr!("nom de variable invalide", "invalid variable name").to_string()));
        wrong.map_or(Ok(()), |e| Err(trf!("Serveur MCP {} : {e}", "MCP server {}: {e}", self.name)))
    }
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
    /// Bilan après une mission ou une tâche difficile. Chaque bilan est une requête de plus au modèle.
    pub self_review: bool,
    /// `duckduckgo`, `brave` ou `tavily`.
    pub search_engine: String,
    pub plugins: BTreeMap<String, PluginSettings>,
    pub connectors: Vec<Connector>,
    pub mcp_servers: Vec<McpServer>,
    /// `dark` ou `light`.
    pub theme: String,
    /// `auto`, `fr` ou `en`.
    pub language: String,
    /// Notification Windows quand MOCHI attend un accord ou a fini, hors du premier plan.
    pub notifications: bool,
    /// Demande à GitHub, au lancement, s'il existe une nouvelle version.
    pub check_updates: bool,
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
            self_review: true,
            search_engine: "duckduckgo".into(),
            plugins: BTreeMap::new(),
            connectors: vec![],
            mcp_servers: vec![],
            theme: "dark".into(),
            language: "auto".into(),
            notifications: true,
            check_updates: true,
            team: TeamLimits::default(),
        }
    }
}

impl Settings {
    pub fn plugin(&self, id: &str) -> PluginSettings {
        // Agir à l'écran est trop puissant pour être actif sans que l'utilisateur l'ait voulu.
        self.plugins.get(id).cloned().unwrap_or_else(|| PluginSettings { enabled: id != "screen", ..Default::default() })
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
        match self.provider.as_str() {
            "ollama" => self.ollama_num_ctx as usize,
            // Presque tous les modèles de Groq s'arrêtent à 131 072 jetons, réponse comprise.
            "groq" => self.context_tokens.min(120_000) as usize,
            _ => self.context_tokens as usize,
        }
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
        let mut names = std::collections::HashSet::new();
        for m in &self.mcp_servers {
            m.validate()?;
            if !names.insert(crate::mcp::slug(&m.name)) {
                return Err(trf!("Deux serveurs MCP ont un nom trop proche de « {} »", "Two MCP servers have a name too close to \"{}\"", m.name));
            }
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
    fn anciens_reglages_sans_notifications() {
        let s: Settings = serde_json::from_str(r#"{"theme": "light"}"#).unwrap();
        assert!(s.notifications && s.theme == "light");
    }

    #[test]
    fn valide_les_serveurs_mcp() {
        let server = |name: &str, command: &str, url: &str, env: &str| McpServer { id: name.into(), name: name.into(), enabled: true, command: command.into(), url: url.into(), secret_env: env.into() };
        let ok = |list: Vec<McpServer>| Settings { mcp_servers: list, ..Default::default() }.validate().is_ok();
        assert!(ok(vec![server("a", "npx -y x", "", "API_KEY"), server("b", "", "https://exemple.com/mcp", ""), server("c", "", "http://localhost:3000/mcp", "")]));
        assert!(!ok(vec![server("a", "", "", "")]) && !ok(vec![server("a", "x", "https://b.fr", "")]));
        assert!(!ok(vec![server("a", "", "http://exemple.com/mcp", "")]), "un secret circulerait en clair");
        assert!(!ok(vec![server("a", "x", "", "A B")]) && !ok(vec![server("Mon é", "x", "", ""), server("mon è", "y", "", "")]));
    }

    #[test]
    fn l_ecran_est_desactive_par_defaut() {
        let s = Settings::default();
        assert!(!s.plugin("screen").enabled && s.plugin("files").enabled);
        assert!(!crate::tools::active(&s).iter().any(|(_, t)| t.spec().name.starts_with("window_")));
    }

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
