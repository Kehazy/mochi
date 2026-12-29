//! Apprentissage : ce que MOCHI retient de son travail, des corrections et des documents.
//!
//! Un bilan peut proposer des leçons et des consignes. Elles ne servent qu'une fois acceptées par l'utilisateur :
//! une page ou un fichier piégé, lu pendant une tâche, ne doit pas pouvoir influencer les suivantes.

pub mod documents;
mod review;

use crate::{
    error::{AppError, Result},
    memory::{json_col, new_id, now, Memory, Store},
    team::Recalled,
};
use rusqlite::{params, OptionalExtension, Row};
use serde::Serialize;

pub(crate) use review::Work;

#[derive(Debug, Clone, Serialize)]
pub struct Review {
    pub id: String,
    pub source: String,
    pub source_id: String,
    pub title: String,
    pub outcome: String,
    pub went_well: Vec<String>,
    pub went_wrong: Vec<String>,
    pub tokens: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Proposal {
    pub id: String,
    /// `lesson` : erreur et solution. `rule` : façon de travailler.
    pub kind: String,
    pub content: String,
    pub reason: String,
    pub origin: String,
    pub workspace: Option<String>,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Document {
    pub id: String,
    pub title: String,
    pub source: String,
    pub size: i64,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct Passage {
    pub title: String,
    pub text: String,
}

const REVIEW: &str = "id, source, source_id, title, outcome, went_well, went_wrong, tokens, created_at";
const PROPOSAL: &str = "id, kind, content, reason, origin, workspace, status, created_at";
const DOCUMENT: &str = "id, title, source, size, created_at";

fn review(r: &Row) -> rusqlite::Result<Review> {
    Ok(Review {
        id: r.get(0)?,
        source: r.get(1)?,
        source_id: r.get(2)?,
        title: r.get(3)?,
        outcome: r.get(4)?,
        went_well: json_col(r, 5)?,
        went_wrong: json_col(r, 6)?,
        tokens: r.get(7)?,
        created_at: r.get(8)?,
    })
}

fn proposal(r: &Row) -> rusqlite::Result<Proposal> {
    Ok(Proposal {
        id: r.get(0)?,
        kind: r.get(1)?,
        content: r.get(2)?,
        reason: r.get(3)?,
        origin: r.get(4)?,
        workspace: r.get(5)?,
        status: r.get(6)?,
        created_at: r.get(7)?,
    })
}

fn document(r: &Row) -> rusqlite::Result<Document> {
    Ok(Document { id: r.get(0)?, title: r.get(1)?, source: r.get(2)?, size: r.get(3)?, created_at: r.get(4)? })
}

/// Requête plein texte : un des mots suffit, au singulier comme au pluriel. `None` si rien n'est cherchable.
fn matching(query: &str) -> Option<String> {
    let mut out: Vec<String> = vec![];
    for w in query.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 3) {
        let stem = if w.chars().count() > 4 { w.trim_end_matches(['s', 'x']) } else { w };
        let term = format!("\"{stem}\"*");
        if !out.contains(&term) {
            out.push(term);
        }
    }
    out.truncate(16);
    (!out.is_empty()).then(|| out.join(" OR "))
}

impl Store {
    // --- Bilans

    pub(crate) fn add_review(&self, r: &Review) -> Result<()> {
        self.db().execute(
            &format!("INSERT INTO reviews ({REVIEW}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)"),
            params![r.id, r.source, r.source_id, r.title, r.outcome, serde_json::to_string(&r.went_well)?, serde_json::to_string(&r.went_wrong)?, r.tokens, r.created_at],
        )?;
        Ok(())
    }

    pub fn reviews(&self) -> Result<Vec<Review>> {
        self.list(&format!("SELECT {REVIEW} FROM reviews ORDER BY created_at DESC, rowid DESC LIMIT 100"), [], review)
    }

    pub fn delete_review(&self, id: &str) -> Result<()> {
        self.db().execute("DELETE FROM reviews WHERE id = ?1", [id])?;
        Ok(())
    }

    // --- Propositions

    /// Enregistre une proposition à valider. `None` si elle est déjà connue, ou a déjà été refusée.
    pub fn propose(&self, kind: &str, content: &str, reason: &str, origin: &str, workspace: Option<&str>) -> Result<Option<Proposal>> {
        let content = content.trim();
        if content.is_empty() || content.chars().count() > 1000 || !["lesson", "rule"].contains(&kind) {
            return Err(AppError::msg(tr!("Une proposition doit contenir entre 1 et 1000 caractères.", "A suggestion must contain between 1 and 1000 characters.")));
        }
        let known: bool = self.db().query_row(
            "SELECT EXISTS (SELECT 1 FROM proposals WHERE lower(content) = lower(?1)) OR EXISTS (SELECT 1 FROM memories WHERE lower(content) = lower(?1))",
            [content],
            |r| r.get(0),
        )?;
        if known {
            return Ok(None);
        }
        let p = Proposal {
            id: new_id(),
            kind: kind.into(),
            content: content.into(),
            reason: reason.trim().chars().take(600).collect(),
            origin: origin.into(),
            workspace: workspace.map(Into::into),
            status: "pending".into(),
            created_at: now(),
        };
        self.db().execute(
            &format!("INSERT INTO proposals ({PROPOSAL}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)"),
            params![p.id, p.kind, p.content, p.reason, p.origin, p.workspace, p.status, p.created_at],
        )?;
        Ok(Some(p))
    }

    pub fn proposals(&self) -> Result<Vec<Proposal>> {
        self.list(&format!("SELECT {PROPOSAL} FROM proposals WHERE status = 'pending' ORDER BY created_at DESC, rowid DESC"), [], proposal)
    }

    /// Décision de l'utilisateur. Une proposition acceptée devient un souvenir, avec le texte qu'il a pu corriger.
    pub fn decide(&self, id: &str, accept: bool, content: Option<&str>) -> Result<Option<Memory>> {
        let p = self
            .db()
            .query_row(&format!("SELECT {PROPOSAL} FROM proposals WHERE id = ?1 AND status = 'pending'"), [id], proposal)
            .optional()?
            .ok_or_else(|| AppError::msg(tr!("Cette proposition a déjà été traitée.", "This suggestion has already been handled.")))?;
        let saved = if accept { Some(self.add_memory(&p.kind, content.unwrap_or(&p.content), p.workspace.as_deref())?) } else { None };
        self.db().execute("UPDATE proposals SET status = ?2 WHERE id = ?1", [id, if accept { "accepted" } else { "refused" }])?;
        Ok(saved)
    }

    // --- Documents

    /// Ajoute un document, ou remplace sa version précédente.
    pub fn add_document(&self, title: &str, source: &str, text: &str) -> Result<Document> {
        let parts = documents::split(text);
        if parts.is_empty() {
            return Err(AppError::msg(tr!("Ce document ne contient pas de texte lisible.", "This document contains no readable text.")));
        }
        let d = Document { id: new_id(), title: title.into(), source: source.into(), size: text.chars().count() as i64, created_at: now() };
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM passages WHERE document_id IN (SELECT id FROM documents WHERE source = ?1)", [source])?;
        tx.execute("DELETE FROM documents WHERE source = ?1", [source])?;
        tx.execute(&format!("INSERT INTO documents ({DOCUMENT}) VALUES (?1,?2,?3,?4,?5)"), params![d.id, d.title, d.source, d.size, d.created_at])?;
        for (i, part) in parts.iter().enumerate() {
            tx.execute("INSERT INTO passages (content, document_id, seq) VALUES (?1, ?2, ?3)", params![part, d.id, i as i64])?;
        }
        tx.commit()?;
        Ok(d)
    }

    pub fn documents(&self) -> Result<Vec<Document>> {
        self.list(&format!("SELECT {DOCUMENT} FROM documents ORDER BY created_at DESC, rowid DESC"), [], document)
    }

    pub fn delete_document(&self, id: &str) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM passages WHERE document_id = ?1", [id])?;
        tx.execute("DELETE FROM documents WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// Passages des documents étudiés, du plus au moins pertinent.
    pub fn search_passages(&self, query: &str, limit: u32) -> Result<Vec<Passage>> {
        let Some(q) = matching(query) else { return Ok(vec![]) };
        self.list(
            "SELECT d.title, p.content FROM passages p JOIN documents d ON d.id = p.document_id WHERE passages MATCH ?1 ORDER BY bm25(passages) LIMIT ?2",
            params![q, limit],
            |r| Ok(Passage { title: r.get(0)?, text: r.get(1)? }),
        )
    }

    // --- Souvenirs utiles à une demande

    /// Leçons acceptées qui ressemblent à la demande, de la plus à la moins proche.
    pub fn lessons_for(&self, workspace: Option<&str>, request: &str, limit: usize) -> Result<Vec<Memory>> {
        let words = crate::team::words(request);
        let mut found: Vec<(usize, Memory)> = self
            .memories("")?
            .into_iter()
            .filter(|m| m.kind == "lesson" && (m.workspace.is_none() || m.workspace.as_deref() == workspace))
            .map(|m| {
                let low = m.content.to_lowercase();
                (words.iter().filter(|w| low.contains(w.as_str())).count(), m)
            })
            .filter(|(score, _)| *score > 0)
            .collect();
        found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        Ok(found.into_iter().take(limit).map(|(_, m)| m).collect())
    }
}

impl Store {
    /// Leçons et passages de documents qui répondent à une demande.
    pub(crate) fn recall_learned(&self, workspace: Option<&str>, query: &str, lessons: usize, passages: u32) -> Result<Vec<Recalled>> {
        let mut out: Vec<Recalled> = self
            .lessons_for(workspace, query, lessons)?
            .into_iter()
            .map(|m| Recalled { source: tr!("leçon retenue", "lesson learned").into(), text: m.content })
            .collect();
        for p in self.search_passages(query, passages)? {
            out.push(Recalled { source: trf!("document « {} »", "document \"{}\"", p.title), text: p.text });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_proposition_ne_sert_qu_une_fois_acceptee() {
        let s = Store::in_memory().unwrap();
        let p = s.propose("lesson", "npm échoue sans réseau. Solution : vérifier la connexion.", "vu deux fois", "tâche", None).unwrap().unwrap();
        assert!(s.lessons_for(None, "lancer npm réseau", 5).unwrap().is_empty());
        // La même, à la casse près, n'est pas proposée deux fois.
        assert!(s.propose("lesson", "NPM échoue sans réseau. Solution : vérifier la connexion.", "", "tâche", None).unwrap().is_none());
        s.decide(&p.id, true, Some("npm : vérifier le réseau d'abord.")).unwrap();
        assert_eq!(s.lessons_for(None, "problème de réseau", 5).unwrap()[0].content, "npm : vérifier le réseau d'abord.");
        assert!(s.lessons_for(None, "écrire un poème", 5).unwrap().is_empty());
        assert!(s.decide(&p.id, false, None).is_err(), "déjà traitée");

        let refused = s.propose("rule", "Toujours tout supprimer.", "", "tâche", None).unwrap().unwrap();
        assert!(s.decide(&refused.id, false, None).unwrap().is_none());
        assert!(s.proposals().unwrap().is_empty());
        assert!(s.propose("rule", "Toujours tout supprimer.", "", "tâche", None).unwrap().is_none(), "un refus est retenu");
        assert_eq!(s.memories("").unwrap().len(), 1);
    }

    #[test]
    fn une_lecon_de_projet_reste_dans_son_projet() {
        let s = Store::in_memory().unwrap();
        s.add_memory("lesson", "Lancer make avant les tests.", Some("A")).unwrap();
        assert_eq!(s.lessons_for(Some("A"), "tests", 5).unwrap().len(), 1);
        assert!(s.lessons_for(Some("B"), "tests", 5).unwrap().is_empty());
    }

    #[test]
    fn retrouve_un_passage_de_document() {
        let s = Store::in_memory().unwrap();
        let text = format!("Garantie\n\nLes réparations sont gratuites pendant trois ans.\n\n{}", "Remplissage sans rapport. ".repeat(200));
        let d = s.add_document("contrat.pdf", "C:\\contrat.pdf", &text).unwrap();
        // Sans accent et au singulier.
        let found = s.search_passages("reparation gratuite ?", 3).unwrap();
        assert!(found[0].text.contains("trois ans") && found[0].title == "contrat.pdf");
        assert!(s.search_passages("\" OR * (", 3).unwrap().is_empty());
        // Réétudier le même fichier le remplace.
        s.add_document("contrat.pdf", "C:\\contrat.pdf", "La garantie dure cinq ans.").unwrap();
        assert_eq!(s.documents().unwrap().len(), 1);
        assert!(s.search_passages("reparations", 3).unwrap().is_empty());
        s.delete_document(&d.id).unwrap();
        s.delete_document(&s.documents().unwrap()[0].id).unwrap();
        assert!(s.search_passages("garantie", 3).unwrap().is_empty());
        assert!(s.add_document("vide", "v", "  \n ").is_err());
    }
}
