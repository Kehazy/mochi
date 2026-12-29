//! Profil d'un agent : identité, modèle, outils et permissions. Seul l'utilisateur peut le modifier.

use crate::{
    config::{PluginPolicy, PluginSettings, Settings},
    tools,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub avatar: String,
    pub color: String,
    pub specialty: String,
    pub description: String,
    pub personality: String,
    pub instructions: String,
    /// Vide : fournisseur des réglages généraux.
    pub provider: String,
    /// Vide : modèle choisi pour ce fournisseur dans les réglages généraux.
    pub model: String,
    /// Outils autorisés, par nom. `mcp:<id>` autorise un serveur MCP entier.
    pub tools: Vec<String>,
    /// Confirmations demandées pour cet agent.
    pub policy: PluginPolicy,
    pub personal_memory: bool,
    pub shared_memory: bool,
    pub enabled: bool,
    /// Dirige les missions. Un seul par équipe, ni supprimable ni désactivable.
    #[serde(default)]
    pub manager: bool,
}

pub const AVATARS: &[&str] = &["none", "crown", "glasses", "headset", "beret", "magnifier", "tie", "shield", "antenna", "leaf"];

#[derive(Deserialize)]
struct Texts {
    specialty: String,
    description: String,
    personality: String,
    instructions: String,
}

/// L'équipe de départ, en français puis en anglais.
fn both() -> (Vec<Profile>, Vec<Profile>) {
    let fr: Vec<Profile> = serde_json::from_str(include_str!("../../../config/agents.json")).expect("config/agents.json valide");
    let mut texts: HashMap<String, Texts> =
        serde_json::from_str(include_str!("../../../config/agents.en.json")).expect("config/agents.en.json valide");
    let en = fr
        .iter()
        .map(|p| {
            let t = texts.remove(&p.id).expect("agent traduit");
            Profile {
                specialty: t.specialty,
                description: t.description,
                personality: t.personality,
                instructions: t.instructions,
                ..p.clone()
            }
        })
        .collect();
    (fr, en)
}

pub fn defaults() -> Vec<Profile> {
    let (fr, en) = both();
    tr!(fr, en)
}

/// Passe un agent de départ dans la langue active. Un texte modifié par l'utilisateur reste tel quel.
pub fn localize(p: &mut Profile) -> bool {
    let (fr, en) = both();
    let (from, to) = tr!((&en, &fr), (&fr, &en));
    let Some((from, to)) = from.iter().zip(to).find(|(f, _)| f.id == p.id) else { return false };
    let before = p.clone();
    for (mine, from, to) in [
        (&mut p.specialty, &from.specialty, &to.specialty),
        (&mut p.description, &from.description, &to.description),
        (&mut p.personality, &from.personality, &to.personality),
        (&mut p.instructions, &from.instructions, &to.instructions),
    ] {
        if mine == from {
            mine.clone_from(to);
        }
    }
    (&before.specialty, &before.description, &before.personality, &before.instructions)
        != (&p.specialty, &p.description, &p.personality, &p.instructions)
}

/// Outils attribuables à un agent. Plan, dossier et mémoire personnelle relèvent du moteur d'équipe.
pub fn assignable_tools() -> HashSet<&'static str> {
    tools::plugins()
        .into_iter()
        .filter(|p| !matches!(p.id, "core" | "memory"))
        .flat_map(|p| p.tools.into_iter().map(|t| t.spec().name))
        .collect()
}

impl Profile {
    pub fn validate(&self, others: &[Profile]) -> Result<(), String> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > 30 || name != self.name {
            return Err(tr!("Le nom doit contenir entre 1 et 30 caractères, sans espace au début ni à la fin.", "The name must contain between 1 and 30 characters, with no leading or trailing space.").into());
        }
        // Les agents s'adressent les uns aux autres par leur nom.
        if name.contains([',', ':', '[', ']', '\n']) || ["all", "user", "system", tr!("utilisateur", "user"), "mochi"].contains(&name.to_lowercase().as_str()) {
            return Err(tr!("Ce nom est réservé ou contient un caractère interdit.", "This name is reserved or contains a forbidden character.").into());
        }
        if others.iter().any(|o| o.id != self.id && o.name.to_lowercase() == name.to_lowercase()) {
            return Err(trf!("Un agent s'appelle déjà « {name} ».", "An agent is already called \"{name}\"."));
        }
        if self.specialty.trim().is_empty() {
            return Err(tr!("Indiquez la spécialité de l'agent : le Manager s'en sert pour répartir le travail.", "Give the agent's specialty: the Manager uses it to distribute the work.").into());
        }
        if self.instructions.chars().count() > 20_000 {
            return Err(tr!("Les instructions dépassent 20 000 caractères.", "The instructions exceed 20,000 characters.").into());
        }
        if !self.provider.is_empty() && !crate::config::providers().iter().any(|p| p.id == self.provider) {
            return Err(tr!("Fournisseur inconnu.", "Unknown provider.").into());
        }
        if self.provider.is_empty() && !self.model.is_empty() {
            return Err(tr!("Choisissez un fournisseur avant de choisir un modèle.", "Choose a provider before choosing a model.").into());
        }
        if !AVATARS.contains(&self.avatar.as_str()) {
            return Err(tr!("Avatar inconnu.", "Unknown avatar.").into());
        }
        let hex = self.color.strip_prefix('#').unwrap_or("");
        if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(tr!("La couleur doit être au format #rrggbb.", "The color must use the #rrggbb format.").into());
        }
        let known = assignable_tools();
        if let Some(t) = self.tools.iter().find(|t| !known.contains(t.as_str()) && !t.starts_with("mcp:")) {
            return Err(trf!("Outil inconnu : {t}", "Unknown tool: {t}"));
        }
        if self.manager && !self.enabled {
            return Err(tr!("Le Manager ne peut pas être désactivé : il dirige les missions.", "The Manager cannot be disabled: it leads the missions.").into());
        }
        Ok(())
    }

    /// Réglages généraux, ajustés pour cet agent. Un plugin désactivé le reste pour toute l'équipe.
    pub fn settings(&self, base: &Settings) -> Settings {
        let mut s = base.clone();
        if !self.provider.is_empty() {
            s.provider = self.provider.clone();
            if !self.model.is_empty() {
                s.models.insert(self.provider.clone(), self.model.clone());
            }
        }
        for p in tools::plugins() {
            s.plugins.insert(p.id.into(), PluginSettings { enabled: base.plugin(p.id).enabled, policy: self.policy });
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equipe_par_defaut_valide() {
        let all = defaults();
        assert_eq!(all.len(), 7);
        assert_eq!(all.iter().filter(|p| p.manager).count(), 1);
        for p in &all {
            p.validate(&all).unwrap();
        }
    }

    #[test]
    fn refuse_un_profil_incoherent() {
        let all = defaults();
        let mut p = Profile { id: "x".into(), manager: false, ..all[1].clone() };
        assert!(p.validate(&all).unwrap_err().contains("déjà"));
        p.name = "Nouveau".into();
        assert!(p.validate(&all).is_ok());
        assert!(Profile { tools: vec!["set_workspace".into()], ..p.clone() }.validate(&all).is_err());
        assert!(Profile { name: "all".into(), ..p.clone() }.validate(&all).is_err());
        assert!(Profile { model: "m".into(), ..p.clone() }.validate(&all).is_err());
        assert!(Profile { enabled: false, ..all[0].clone() }.validate(&all).is_err());
    }
}
