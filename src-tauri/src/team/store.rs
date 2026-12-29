//! Persistance de l'équipe : agents, missions, tâches, messages, mémoires, documents et versions.

use super::Profile;
use crate::{
    config::TeamLimits,
    error::{AppError, Result},
    memory::{action_row, json_col, new_id, now, ActionRow, Store, ACTION},
    providers::Usage,
};
use rusqlite::{params, OptionalExtension, Row};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Mission {
    pub id: String,
    pub title: String,
    pub objective: String,
    pub workspace: Option<String>,
    pub status: String,
    pub result: String,
    pub limits: TeamLimits,
    pub members: Vec<Profile>,
    #[serde(flatten)]
    pub usage: Usage,
    pub created_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Task {
    pub mission_id: String,
    pub id: String,
    pub title: String,
    pub description: String,
    pub agent_id: String,
    pub created_by: String,
    pub status: String,
    pub depends_on: Vec<String>,
    pub result: String,
    pub attempts: u32,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TeamMessage {
    pub id: i64,
    pub mission_id: String,
    pub sender: String,
    pub recipient: String,
    pub kind: String,
    pub content: String,
    pub task_id: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TeamMemory {
    pub id: String,
    pub agent_id: Option<String>,
    pub author: String,
    pub workspace: Option<String>,
    pub content: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ArtifactInfo {
    pub mission_id: String,
    pub name: String,
    pub version: i64,
    pub kind: String,
    pub author: String,
    pub size: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Artifact {
    #[serde(flatten)]
    pub info: ArtifactInfo,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileVersion {
    pub mission_id: String,
    pub path: String,
    pub version: i64,
    pub author: String,
    /// `false` : le fichier n'existait pas ou a été supprimé.
    pub exists: bool,
    pub created_at: String,
}

/// État d'un fichier avant sa première modification par l'équipe.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Original {
    Absent,
    Saved(String),
    /// Le fichier existait, mais son contenu n'est pas conservable : binaire, trop gros ou secret.
    Unsaved,
}

/// Élément retrouvé dans les mémoires ou les anciennes missions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Recalled {
    pub source: String,
    pub text: String,
}

const MISSION: &str = "id, title, objective, workspace, status, result, limits, members, input_tokens, output_tokens, created_at, finished_at";
const TASK: &str = "mission_id, id, title, description, agent_id, created_by, status, depends_on, result, attempts, started_at, finished_at";
const MESSAGE: &str = "id, mission_id, sender, recipient, kind, content, task_id, created_at";
const MEMORY: &str = "id, agent_id, author, workspace, content, created_at";
const ARTIFACT: &str = "mission_id, name, version, kind, author, length(content), created_at";
const FILE: &str = "mission_id, path, version, author, content IS NOT NULL, created_at";

fn mission(r: &Row) -> rusqlite::Result<Mission> {
    Ok(Mission {
        id: r.get(0)?,
        title: r.get(1)?,
        objective: r.get(2)?,
        workspace: r.get(3)?,
        status: r.get(4)?,
        result: r.get(5)?,
        limits: json_col(r, 6)?,
        members: json_col(r, 7)?,
        usage: Usage { input_tokens: r.get::<_, i64>(8)? as u64, output_tokens: r.get::<_, i64>(9)? as u64 },
        created_at: r.get(10)?,
        finished_at: r.get(11)?,
    })
}

fn task(r: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        mission_id: r.get(0)?,
        id: r.get(1)?,
        title: r.get(2)?,
        description: r.get(3)?,
        agent_id: r.get(4)?,
        created_by: r.get(5)?,
        status: r.get(6)?,
        depends_on: json_col(r, 7)?,
        result: r.get(8)?,
        attempts: r.get(9)?,
        started_at: r.get(10)?,
        finished_at: r.get(11)?,
    })
}

fn message(r: &Row) -> rusqlite::Result<TeamMessage> {
    Ok(TeamMessage {
        id: r.get(0)?,
        mission_id: r.get(1)?,
        sender: r.get(2)?,
        recipient: r.get(3)?,
        kind: r.get(4)?,
        content: r.get(5)?,
        task_id: r.get(6)?,
        created_at: r.get(7)?,
    })
}

fn memory(r: &Row) -> rusqlite::Result<TeamMemory> {
    Ok(TeamMemory {
        id: r.get(0)?,
        agent_id: r.get(1)?,
        author: r.get(2)?,
        workspace: r.get(3)?,
        content: r.get(4)?,
        created_at: r.get(5)?,
    })
}

fn artifact(r: &Row) -> rusqlite::Result<ArtifactInfo> {
    Ok(ArtifactInfo {
        mission_id: r.get(0)?,
        name: r.get(1)?,
        version: r.get(2)?,
        kind: r.get(3)?,
        author: r.get(4)?,
        size: r.get(5)?,
        created_at: r.get(6)?,
    })
}

fn file(r: &Row) -> rusqlite::Result<FileVersion> {
    Ok(FileVersion {
        mission_id: r.get(0)?,
        path: r.get(1)?,
        version: r.get(2)?,
        author: r.get(3)?,
        exists: r.get(4)?,
        created_at: r.get(5)?,
    })
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max { text.into() } else { format!("{}…", text.chars().take(max).collect::<String>()) }
}

/// Mots utiles d'une recherche : assez longs pour être discriminants.
pub(crate) fn words(query: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for w in query.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
        if w.chars().count() >= 4 && !out.iter().any(|o| o == w) {
            out.push(w.into());
        }
    }
    out.truncate(24);
    out
}

impl Store {
    // --- Agents

    pub fn agents(&self) -> Result<Vec<Profile>> {
        self.list("SELECT profile FROM agents ORDER BY position, created_at", [], |r| json_col(r, 0))
    }

    /// Crée l'équipe de départ au premier lancement.
    pub fn seed_agents(&self) -> Result<()> {
        let agents = self.agents()?;
        if agents.iter().any(|a| a.manager) {
            return self.localize_agents(agents);
        }
        for p in super::profile::defaults() {
            self.save_agent(&p)?;
        }
        Ok(())
    }

    /// Traduit les textes d'origine des agents de départ après un changement de langue.
    pub fn localize_agents(&self, agents: Vec<Profile>) -> Result<()> {
        for mut p in agents {
            if super::profile::localize(&mut p) {
                self.save_agent(&p)?;
            }
        }
        Ok(())
    }

    pub fn save_agent(&self, p: &Profile) -> Result<()> {
        self.db().execute(
            "INSERT INTO agents (id, position, profile, created_at) \
             VALUES (?1, (SELECT COALESCE(MAX(position), 0) + 1 FROM agents), ?2, ?3) \
             ON CONFLICT (id) DO UPDATE SET profile = ?2",
            params![p.id, serde_json::to_string(p)?, now()],
        )?;
        Ok(())
    }

    /// Supprime l'agent et sa mémoire personnelle. Les anciennes missions gardent son profil.
    pub fn delete_agent(&self, id: &str) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM agent_memories WHERE agent_id = ?1", [id])?;
        tx.execute("DELETE FROM agents WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    // --- Missions

    pub(super) fn add_mission(&self, m: &Mission) -> Result<()> {
        self.db().execute(
            "INSERT INTO missions (id, title, objective, workspace, status, limits, members, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![m.id, m.title, m.objective, m.workspace, m.status, serde_json::to_string(&m.limits)?, serde_json::to_string(&m.members)?, m.created_at],
        )?;
        Ok(())
    }

    pub(super) fn update_mission(&self, m: &Mission) -> Result<()> {
        self.db().execute(
            "UPDATE missions SET status = ?2, result = ?3, input_tokens = ?4, output_tokens = ?5, finished_at = ?6 WHERE id = ?1",
            params![m.id, m.status, m.result, m.usage.input_tokens as i64, m.usage.output_tokens as i64, m.finished_at],
        )?;
        Ok(())
    }

    /// Remet en route une mission arrêtée, avec ses agents et ses limites du moment.
    pub(super) fn relaunch_mission(&self, m: &Mission) -> Result<()> {
        self.update_mission(m)?;
        self.db().execute("UPDATE missions SET limits = ?2, members = ?3 WHERE id = ?1", params![m.id, serde_json::to_string(&m.limits)?, serde_json::to_string(&m.members)?])?;
        Ok(())
    }

    pub fn mission(&self, id: &str) -> Result<Mission> {
        self.db()
            .query_row(&format!("SELECT {MISSION} FROM missions WHERE id = ?1"), [id], mission)
            .optional()?
            .ok_or_else(|| AppError::msg(tr!("Mission introuvable", "Mission not found")))
    }

    pub fn missions(&self) -> Result<Vec<Mission>> {
        self.list(&format!("SELECT {MISSION} FROM missions ORDER BY created_at DESC, rowid DESC LIMIT 200"), [], mission)
    }

    pub fn delete_mission(&self, id: &str) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM conversations WHERE mission_id = ?1", [id])?;
        tx.execute("DELETE FROM missions WHERE id = ?1", [id])?;
        tx.execute("DELETE FROM reviews WHERE source_id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// Une session existe déjà quand la mission reprend : l'agent garde son fil.
    pub(super) fn add_session(&self, id: &str, mission_id: &str, title: &str, workspace: Option<&str>) -> Result<()> {
        self.db().execute(
            "INSERT OR IGNORE INTO conversations (id, title, mission_id, workspace, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![id, title, mission_id, workspace, now()],
        )?;
        Ok(())
    }

    // --- Tâches

    pub(super) fn save_task(&self, t: &Task) -> Result<()> {
        self.db().execute(
            &format!("INSERT OR REPLACE INTO mission_tasks ({TASK}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)"),
            params![
                t.mission_id, t.id, t.title, t.description, t.agent_id, t.created_by, t.status,
                serde_json::to_string(&t.depends_on)?, t.result, t.attempts, t.started_at, t.finished_at
            ],
        )?;
        Ok(())
    }

    pub fn mission_tasks(&self, mission_id: &str) -> Result<Vec<Task>> {
        self.list(
            &format!("SELECT {TASK} FROM mission_tasks WHERE mission_id = ?1 ORDER BY CAST(substr(id, 2) AS INTEGER)"),
            [mission_id],
            task,
        )
    }

    /// Historique de missions d'un agent.
    pub fn agent_tasks(&self, agent_id: &str, limit: u32) -> Result<Vec<Task>> {
        self.list(
            &format!("SELECT {TASK} FROM mission_tasks WHERE agent_id = ?1 AND started_at IS NOT NULL ORDER BY started_at DESC LIMIT ?2"),
            params![agent_id, limit],
            task,
        )
    }

    // --- Messages

    pub(super) fn add_team_message(&self, mission_id: &str, sender: &str, recipient: &str, kind: &str, content: &str, task_id: Option<&str>) -> Result<TeamMessage> {
        let created_at = now();
        let db = self.db();
        db.execute(
            "INSERT INTO agent_messages (mission_id, sender, recipient, kind, content, task_id, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![mission_id, sender, recipient, kind, content, task_id, created_at],
        )?;
        Ok(TeamMessage {
            id: db.last_insert_rowid(),
            mission_id: mission_id.into(),
            sender: sender.into(),
            recipient: recipient.into(),
            kind: kind.into(),
            content: content.into(),
            task_id: task_id.map(Into::into),
            created_at,
        })
    }

    pub fn team_messages(&self, mission_id: &str) -> Result<Vec<TeamMessage>> {
        self.list(&format!("SELECT {MESSAGE} FROM agent_messages WHERE mission_id = ?1 ORDER BY id"), [mission_id], message)
    }

    pub fn mission_actions(&self, mission_id: &str) -> Result<Vec<ActionRow>> {
        self.list(
            &format!("SELECT {ACTION} FROM actions WHERE substr(conversation_id, 1, length(?1) + 1) = ?1 || ':' ORDER BY created_at, rowid"),
            [mission_id],
            action_row,
        )
    }

    // --- Mémoires

    /// `agent_id` vide : mémoire partagée.
    pub fn add_team_memory(&self, agent_id: Option<&str>, author: &str, workspace: Option<&str>, content: &str) -> Result<TeamMemory> {
        let content = content.trim();
        if content.is_empty() || content.chars().count() > 4000 {
            return Err(AppError::msg(tr!("Un souvenir doit contenir entre 1 et 4000 caractères.", "A memory must contain between 1 and 4000 characters.")));
        }
        let same = self.list(
            &format!("SELECT {MEMORY} FROM agent_memories WHERE content = ?1 AND agent_id IS ?2 AND workspace IS ?3"),
            params![content, agent_id, workspace],
            memory,
        )?;
        if let Some(m) = same.into_iter().next() {
            return Ok(m);
        }
        let m = TeamMemory {
            id: new_id()[..8].into(),
            agent_id: agent_id.map(Into::into),
            author: author.into(),
            workspace: workspace.map(Into::into),
            content: content.into(),
            created_at: now(),
        };
        self.db().execute(
            &format!("INSERT INTO agent_memories ({MEMORY}) VALUES (?1,?2,?3,?4,?5,?6)"),
            params![m.id, m.agent_id, m.author, m.workspace, m.content, m.created_at],
        )?;
        Ok(m)
    }

    /// Mémoire d'un agent, ou mémoire partagée si `agent_id` est vide.
    pub fn team_memories(&self, agent_id: Option<&str>) -> Result<Vec<TeamMemory>> {
        self.list(
            &format!("SELECT {MEMORY} FROM agent_memories WHERE agent_id IS ?1 ORDER BY created_at DESC, rowid DESC LIMIT 500"),
            [agent_id],
            memory,
        )
    }

    pub fn delete_team_memory(&self, id: &str) -> Result<()> {
        self.db().execute("DELETE FROM agent_memories WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Cherche dans la mémoire de l'agent, la mémoire partagée et les missions passées, du plus au moins pertinent.
    /// `agent_id` vide : pas de mémoire personnelle. `shared` : accès à ce qui est commun.
    pub fn recall_team(&self, agent_id: Option<&str>, shared: bool, workspace: Option<&str>, query: &str, except_mission: &str, limit: usize) -> Result<Vec<Recalled>> {
        let words = words(query);
        let mut found: Vec<(usize, Recalled)> = vec![];
        let mut consider = |source: String, text: &str, haystack: &str| {
            let low = haystack.to_lowercase();
            let score = words.iter().filter(|w| low.contains(w.as_str())).count();
            if score > 0 {
                found.push((score, Recalled { source, text: clip(text, 1500) }));
            }
        };
        // Une information propre à un projet ne vaut pas pour un autre.
        let here = |w: &Option<String>| w.is_none() || w.as_deref() == workspace;
        let missions: Vec<Mission> = self.missions()?.into_iter().filter(|m| m.id != except_mission && here(&m.workspace)).collect();
        if let Some(id) = agent_id {
            for m in self.team_memories(Some(id))? {
                consider(trf!("mémoire personnelle, {}", "personal memory, {}", &m.created_at[..10]), &m.content, &m.content);
            }
            if !shared {
                for t in self.agent_tasks(id, 200)?.iter().filter(|t| t.status == "done" && missions.iter().any(|m| m.id == t.mission_id)) {
                    consider(trf!("tâche passée « {} »", "past task \"{}\"", t.title), &t.result, &format!("{} {}", t.title, t.result));
                }
            }
        }
        if shared {
            for m in self.team_memories(None)? {
                if here(&m.workspace) {
                    consider(trf!("mémoire partagée, par {}, {}", "shared memory, by {}, {}", m.author, &m.created_at[..10]), &m.content, &m.content);
                }
            }
            for m in &missions {
                let source = match m.status.as_str() {
                    "completed" => trf!("mission « {} » du {}", "mission \"{}\" from {}", m.title, &m.created_at[..10]),
                    // Un échec évite de reprendre la même impasse.
                    "failed" | "limit" => trf!("mission « {} » du {}, non aboutie", "mission \"{}\" from {}, not completed", m.title, &m.created_at[..10]),
                    _ => continue,
                };
                consider(source, &m.result, &format!("{} {}", m.objective, m.result));
            }
            let tasks = self.list(
                &format!("SELECT {TASK} FROM mission_tasks WHERE status = 'done' AND mission_id <> ?1 \
                     AND mission_id IN (SELECT id FROM missions WHERE workspace IS NULL OR workspace = ?2) ORDER BY finished_at DESC LIMIT 400"),
                params![except_mission, workspace],
                task,
            )?;
            for t in tasks {
                consider(trf!("tâche passée « {} »", "past task \"{}\"", t.title), &t.result, &format!("{} {}", t.title, t.result));
            }
        }
        found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        Ok(found.into_iter().take(limit).map(|(_, r)| r).collect())
    }

    // --- Documents partagés

    /// Ajoute une version. `base` doit être la dernière version connue de l'auteur, sinon il y a conflit.
    pub(super) fn add_artifact(&self, mission_id: &str, name: &str, kind: &str, author: &str, content: &str, base: i64) -> Result<ArtifactInfo> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let last: Option<(i64, String)> = tx
            .query_row(
                "SELECT version, author FROM artifacts WHERE mission_id = ?1 AND name = ?2 ORDER BY version DESC LIMIT 1",
                [mission_id, name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let current = last.as_ref().map_or(0, |l| l.0);
        if base != current {
            let who = last.map_or_else(String::new, |l| trf!(", publiée par {}", ", published by {}", l.1));
            return Err(AppError::msg(trf!(
                "Conflit : « {name} » est en version {current}{who}. Lis-la avec read_artifact, reprends son contenu, puis publie avec base_version={current}.", "Conflict: \"{name}\" is at version {current}{who}. Read it with read_artifact, start from its content, then publish with base_version={current}."
            )));
        }
        let info = ArtifactInfo {
            mission_id: mission_id.into(),
            name: name.into(),
            version: current + 1,
            kind: kind.into(),
            author: author.into(),
            size: content.chars().count() as i64,
            created_at: now(),
        };
        tx.execute(
            "INSERT INTO artifacts (mission_id, name, version, kind, author, content, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![mission_id, name, info.version, kind, author, content, info.created_at],
        )?;
        tx.commit()?;
        Ok(info)
    }

    /// Dernière version de chaque document.
    pub fn artifacts(&self, mission_id: &str) -> Result<Vec<ArtifactInfo>> {
        self.list(
            &format!(
                "SELECT {ARTIFACT} FROM artifacts a WHERE mission_id = ?1 AND version = \
                 (SELECT MAX(version) FROM artifacts b WHERE b.mission_id = a.mission_id AND b.name = a.name) ORDER BY created_at"
            ),
            [mission_id],
            artifact,
        )
    }

    pub fn artifact(&self, mission_id: &str, name: &str, version: Option<i64>) -> Result<Artifact> {
        self.db()
            .query_row(
                &format!(
                    "SELECT {ARTIFACT}, content FROM artifacts WHERE mission_id = ?1 AND name = ?2 AND (?3 IS NULL OR version = ?3) \
                     ORDER BY version DESC LIMIT 1"
                ),
                params![mission_id, name, version],
                |r| Ok(Artifact { info: artifact(r)?, content: r.get(7)? }),
            )
            .optional()?
            .ok_or_else(|| AppError::msg(trf!("Document introuvable : {name}", "Document not found: {name}")))
    }

    // --- Versions de fichiers

    /// La première version est précédée de la version 0, sauf si l'original n'a pas pu être conservé.
    pub(super) fn add_file_version(&self, mission_id: &str, path: &str, author: &str, content: Option<&str>, before: Original) -> Result<FileVersion> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let insert = "INSERT INTO file_versions (mission_id, path, version, author, content, created_at) VALUES (?1,?2,?3,?4,?5,?6)";
        let last: Option<i64> =
            tx.query_row("SELECT MAX(version) FROM file_versions WHERE mission_id = ?1 AND path = ?2", [mission_id, path], |r| r.get(0))?;
        let created_at = now();
        let original = match before {
            Original::Saved(text) => Some(Some(text)),
            Original::Absent => Some(None),
            // Une version 0 sans contenu voudrait dire « fichier absent » : la restaurer supprimerait le fichier.
            Original::Unsaved => None,
        };
        if let (None, Some(text)) = (last, original) {
            tx.execute(insert, params![mission_id, path, 0, tr!("origine", "original"), text, created_at])?;
        }
        let version = last.unwrap_or(0) + 1;
        tx.execute(insert, params![mission_id, path, version, author, content, created_at])?;
        tx.commit()?;
        Ok(FileVersion { mission_id: mission_id.into(), path: path.into(), version, author: author.into(), exists: content.is_some(), created_at })
    }

    pub fn file_versions(&self, mission_id: &str) -> Result<Vec<FileVersion>> {
        self.list(&format!("SELECT {FILE} FROM file_versions WHERE mission_id = ?1 ORDER BY path, version"), [mission_id], file)
    }

    pub fn file_content(&self, mission_id: &str, path: &str, version: i64) -> Result<Option<String>> {
        self.db()
            .query_row(
                "SELECT content FROM file_versions WHERE mission_id = ?1 AND path = ?2 AND version = ?3",
                params![mission_id, path, version],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| AppError::msg(tr!("Version introuvable", "Version not found")))
    }
}
