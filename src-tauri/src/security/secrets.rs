//! Clés API : Gestionnaire d'identification Windows, jamais dans la base ni dans l'interface.

use regex::Regex;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

pub trait SecretStore: Send + Sync {
    fn get(&self, name: &str) -> Result<Option<String>, String>;
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
    fn delete(&self, name: &str) -> Result<(), String>;
}

pub struct SystemSecrets {
    service: String,
}

impl SystemSecrets {
    pub fn new(service: impl Into<String>) -> Self {
        Self { service: service.into() }
    }

    fn entry(&self, name: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(&self.service, name).map_err(|e| trf!("Coffre de clés inaccessible : {e}", "Credential vault inaccessible: {e}"))
    }
}

impl SecretStore for SystemSecrets {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        match self.entry(name)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(trf!("Coffre de clés inaccessible : {e}", "Credential vault inaccessible: {e}")),
        }
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        self.entry(name)?.set_password(value).map_err(|e| trf!("Clé non enregistrée : {e}", "Key not saved: {e}"))
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        match self.entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(trf!("Clé non supprimée : {e}", "Key not deleted: {e}")),
        }
    }
}

/// Coffre en mémoire, pour les tests.
#[derive(Default)]
pub struct MemorySecrets(Mutex<HashMap<String, String>>);

impl SecretStore for MemorySecrets {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(name).cloned())
    }
    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(name.into(), value.into());
        Ok(())
    }
    fn delete(&self, name: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(name);
        Ok(())
    }
}

static KEY_SHAPES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        \b(?: sk-[A-Za-z0-9_\-]{16,} | xai-[A-Za-z0-9_\-]{16,} | gsk_[A-Za-z0-9]{16,} | gh[pousr]_[A-Za-z0-9]{20,}
            | github_pat_[A-Za-z0-9_]{20,} | AKIA[0-9A-Z]{16} | tvly-[A-Za-z0-9_\-]{10,} )
        | -----BEGIN[ A-Z]*PRIVATE\ KEY-----[\s\S]*?-----END[ A-Z]*PRIVATE\ KEY-----",
    )
    .unwrap()
});

/// Masque les clés connues et tout ce qui en a la forme, avant envoi au modèle ou écriture au journal.
pub fn redact(text: &str, known: &[String]) -> String {
    let mut out = text.to_string();
    for k in known.iter().filter(|k| k.len() >= 8) {
        out = out.replace(k.as_str(), tr!("[secret masqué]", "[hidden secret]"));
    }
    KEY_SHAPES.replace_all(&out, tr!("[secret masqué]", "[hidden secret]")).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masque_les_cles() {
        let t = redact("a=cle-perso-123 b=sk-ant-abcdefghijklmnopqrst c=ok", &["cle-perso-123".into()]);
        assert_eq!(t, "a=[secret masqué] b=[secret masqué] c=ok");
    }
}
