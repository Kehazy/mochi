use serde::Serialize;

/// Erreur renvoyée à l'interface : un message lisible, jamais de secret.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{p}{0}", p = tr!("Base de données : ", "Database: "))]
    Db(#[from] rusqlite::Error),
    #[error("{p}{0}", p = tr!("Données illisibles : ", "Unreadable data: "))]
    Json(#[from] serde_json::Error),
    #[error("{p}{0}", p = tr!("Fichier : ", "File: "))]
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
