use serde::Serialize;

/// Erreur renvoyée à l'interface : un message lisible, jamais de secret.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Base de données : {0}")]
    Db(#[from] rusqlite::Error),
    #[error("Données illisibles : {0}")]
    Json(#[from] serde_json::Error),
    #[error("Fichier : {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Msg(String),
}

impl AppError {
    pub fn msg(s: impl Into<String>) -> Self {
        Self::Msg(s.into())
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type Result<T> = std::result::Result<T, AppError>;
