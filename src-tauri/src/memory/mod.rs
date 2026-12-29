//! Persistance SQLite : conversations, journal des actions, souvenirs, tâches de projet, réglages.

use crate::{
    config::Settings,
    error::{AppError, Result},
    planner::Plan,
    providers::{Block, Role, Usage},
};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::Value;
use std::{path::Path, sync::Mutex};

const SCHEMA: &str = include_str!("../../../database/schema.sql");
const VERSION: i64 = 1;

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Debug, Clone, Serialize)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub workspace: Option<String>,
    pub plan: Option<Plan>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(skip)]
    pub compaction: Compaction,
}

/// Repères de compactage, exprimés en numéros de message (`seq`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Compaction {
    pub elide_upto: i64,
    pub strip_upto: i64,
    pub drop_upto: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MessageRow {
    pub id: String,
    pub conversation_id: String,
    pub run_id: Option<String>,
    pub seq: i64,
    pub role: Role,
    pub blocks: Vec<Block>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunRow {
    pub id: String,
    pub conversation_id: String,
    pub status: String,
    pub error: Option<String>,
    #[serde(flatten)]
    pub usage: Usage,
    pub started_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActionRow {
    pub id: String,
    pub conversation_id: String,
    pub run_id: String,
    pub tool_use_id: String,
    pub tool: String,
    pub label: String,
    pub input: Value,
    pub risk: String,
    pub decision: String,
    pub status: String,
    pub output: String,
    pub effects: Value,
    pub duration_ms: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Memory {
    pub id: String,
    pub kind: String,
    pub content: String,
    pub workspace: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectTask {
    pub id: i64,
    pub title: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub title: String,
    pub date: String,
    pub excerpt: String,
}

pub struct Store {
    db: Mutex<Connection>,
}

pub(crate) fn json_col<T: serde::de::DeserializeOwned>(row: &Row, i: usize) -> rusqlite::Result<T> {
    let raw: String = row.get(i)?;
    serde_json::from_str(&raw)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e)))
}

/// Recherche littérale : `%` et `_` saisis par l'utilisateur ne sont pas des jokers.
pub(crate) fn like(q: &str) -> String {
    format!("%{}%", q.trim().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

const CONV: &str = "id, title, workspace, plan, created_at, updated_at, elide_upto, strip_upto, drop_upto";
const RUN: &str = "id, conversation_id, status, error, input_tokens, output_tokens, started_at, finished_at";
pub(crate) const ACTION: &str = "id, conversation_id, run_id, tool, label, input, risk, decision, status, output, effects, duration_ms, created_at, tool_use_id";
const MEMORY: &str = "id, kind, content, workspace, created_at";

fn conversation(r: &Row) -> rusqlite::Result<Conversation> {
    let plan: Option<String> = r.get(3)?;
    Ok(Conversation {
        id: r.get(0)?,
        title: r.get(1)?,
        workspace: r.get(2)?,
        plan: plan.and_then(|p| serde_json::from_str(&p).ok()),
        created_at: r.get(4)?,
        updated_at: r.get(5)?,
        compaction: Compaction { elide_upto: r.get(6)?, strip_upto: r.get(7)?, drop_upto: r.get(8)? },
    })
}

fn run_row(r: &Row) -> rusqlite::Result<RunRow> {
    Ok(RunRow {
        id: r.get(0)?,
        conversation_id: r.get(1)?,
        status: r.get(2)?,
        error: r.get(3)?,
        usage: Usage { input_tokens: r.get::<_, i64>(4)? as u64, output_tokens: r.get::<_, i64>(5)? as u64 },
        started_at: r.get(6)?,
        finished_at: r.get(7)?,
    })
}

pub(crate) fn action_row(r: &Row) -> rusqlite::Result<ActionRow> {
    Ok(ActionRow {
        id: r.get(0)?,
        conversation_id: r.get(1)?,
        run_id: r.get(2)?,
        tool: r.get(3)?,
        label: r.get(4)?,
        input: json_col(r, 5)?,
        risk: r.get(6)?,
        decision: r.get(7)?,
        status: r.get(8)?,
        output: r.get(9)?,
        effects: json_col(r, 10)?,
        duration_ms: r.get(11)?,
        created_at: r.get(12)?,
        tool_use_id: r.get(13)?,
    })
}

fn memory_row(r: &Row) -> rusqlite::Result<Memory> {
    Ok(Memory { id: r.get(0)?, kind: r.get(1)?, content: r.get(2)?, workspace: r.get(3)?, created_at: r.get(4)? })
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut db: Connection) -> Result<Self> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > VERSION {
            return Err(AppError::msg(tr!("Cette base a été créée par une version plus récente de MOCHI.", "This database was created by a newer version of MOCHI.")));
        }
        if version == 0 {
            let tx = db.transaction()?;
            tx.execute_batch(SCHEMA)?;
            tx.pragma_update(None, "user_version", VERSION)?;
            tx.commit()?;
        }
        db.execute_batch(include_str!("../../../database/learning.sql"))?;
        // Une tâche encore « running » au démarrage a été coupée par la fermeture de l'application.
        db.execute("UPDATE runs SET status = 'interrupted', finished_at = ?1 WHERE status = 'running'", [now()])?;
        db.execute("UPDATE missions SET status = 'interrupted', finished_at = ?1 WHERE status = 'running'", [now()])?;
        db.execute("UPDATE mission_tasks SET status = 'interrupted' WHERE status IN ('running', 'pending') AND mission_id IN (SELECT id FROM missions WHERE status = 'interrupted')", [])?;
        db.execute("UPDATE actions SET status = 'cancelled' WHERE status = 'running'", [])?;
        Ok(Self { db: Mutex::new(db) })
    }

    pub(crate) fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn list<T>(&self, sql: &str, p: impl rusqlite::Params, f: fn(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
        let db = self.db();
        let mut stmt = db.prepare(sql)?;
        let rows = stmt.query_map(p, f)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    // --- Réglages

    pub fn settings(&self) -> Result<Settings> {
        let raw: Option<String> =
            self.db().query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| r.get(0)).optional()?;
        Ok(match raw {
            Some(s) => serde_json::from_str(&s)?,
            None => Settings::default(),
        })
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        self.db().execute(
            "INSERT INTO settings (key, value) VALUES ('app', ?1) ON CONFLICT (key) DO UPDATE SET value = ?1",
            [serde_json::to_string(s)?],
        )?;
        Ok(())
    }

    // --- Conversations

    pub fn create_conversation(&self, title: &str, workspace: Option<&str>) -> Result<Conversation> {
        let (id, t) = (new_id(), now());
        self.db().execute(
            "INSERT INTO conversations (id, title, workspace, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![id, title, workspace, t],
        )?;
        self.conversation(&id)
    }

    pub fn conversation(&self, id: &str) -> Result<Conversation> {
        self.db()
            .query_row(&format!("SELECT {CONV} FROM conversations WHERE id = ?1"), [id], conversation)
            .optional()?
            .ok_or_else(|| AppError::msg(tr!("Conversation introuvable", "Conversation not found")))
    }

    pub fn conversations(&self, query: &str) -> Result<Vec<Conversation>> {
        self.list(
            &format!(
                "SELECT {CONV} FROM conversations c WHERE mission_id IS NULL AND (?1 = '%%' OR title LIKE ?1 ESCAPE '\\' OR EXISTS \
                 (SELECT 1 FROM messages m WHERE m.conversation_id = c.id AND m.search_text LIKE ?1 ESCAPE '\\')) \
                 ORDER BY updated_at DESC LIMIT 300"
            ),
            [like(query)],
            conversation,
        )
    }

    pub fn rename_conversation(&self, id: &str, title: &str) -> Result<()> {
        self.db().execute("UPDATE conversations SET title = ?2 WHERE id = ?1", [id, title])?;
        Ok(())
    }

    pub fn delete_conversation(&self, id: &str) -> Result<()> {
        self.db().execute("DELETE FROM conversations WHERE id = ?1", [id])?;
        self.db().execute("DELETE FROM reviews WHERE source_id = ?1", [id])?;
        Ok(())
    }

    pub fn set_workspace(&self, id: &str, path: Option<&str>) -> Result<()> {
        self.db().execute("UPDATE conversations SET workspace = ?2 WHERE id = ?1", params![id, path])?;
        Ok(())
    }

    pub fn set_plan(&self, id: &str, plan: Option<&Plan>) -> Result<()> {
        let raw = plan.map(serde_json::to_string).transpose()?;
        self.db().execute("UPDATE conversations SET plan = ?2 WHERE id = ?1", params![id, raw])?;
        Ok(())
    }

    pub fn set_compaction(&self, id: &str, c: Compaction) -> Result<()> {
        self.db().execute(
            "UPDATE conversations SET elide_upto = ?2, strip_upto = ?3, drop_upto = ?4 WHERE id = ?1",
            params![id, c.elide_upto, c.strip_upto, c.drop_upto],
        )?;
        Ok(())
    }

    // --- Messages

    pub fn add_message(&self, conversation_id: &str, run_id: &str, role: Role, blocks: Vec<Block>) -> Result<MessageRow> {
        let text = blocks
            .iter()
            .filter_map(|b| if let Block::Text { text } = b { Some(text.as_str()) } else { None })
            .collect::<Vec<_>>()
            .join("\n");
        let (id, t) = (new_id(), now());
        let role_name = if role == Role::User { "user" } else { "assistant" };
        let mut db = self.db();
        let tx = db.transaction()?;
        let seq: i64 = tx.query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE conversation_id = ?1",
            [conversation_id],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO messages (id, conversation_id, run_id, seq, role, blocks, search_text, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![id, conversation_id, run_id, seq, role_name, serde_json::to_string(&blocks)?, text, t],
        )?;
        tx.execute("UPDATE conversations SET updated_at = ?2 WHERE id = ?1", [conversation_id, &t])?;
        tx.commit()?;
        Ok(MessageRow {
            id,
            conversation_id: conversation_id.into(),
            run_id: Some(run_id.into()),
            seq,
            role,
            blocks,
            created_at: t,
        })
    }

    pub fn messages(&self, conversation_id: &str) -> Result<Vec<MessageRow>> {
        self.list(
            "SELECT id, conversation_id, run_id, seq, role, blocks, created_at FROM messages \
             WHERE conversation_id = ?1 ORDER BY seq",
            [conversation_id],
            |r| {
                Ok(MessageRow {
                    id: r.get(0)?,
                    conversation_id: r.get(1)?,
                    run_id: r.get(2)?,
                    seq: r.get(3)?,
                    role: if r.get::<_, String>(4)? == "user" { Role::User } else { Role::Assistant },
                    blocks: json_col(r, 5)?,
                    created_at: r.get(6)?,
                })
            },
        )
    }

    pub fn search_messages(&self, query: &str, except: &str) -> Result<Vec<SearchHit>> {
        let needle = query.trim().to_lowercase();
        let rows = self.list(
            "SELECT c.title, m.created_at, m.search_text FROM messages m JOIN conversations c ON c.id = m.conversation_id \
             WHERE m.search_text LIKE ?1 ESCAPE '\\' AND c.id <> ?2 AND c.mission_id IS NULL ORDER BY m.created_at DESC LIMIT 8",
            params![like(query), except],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
        )?;
        Ok(rows
            .into_iter()
            .map(|(title, date, text)| {
                let at = text.to_lowercase().find(&needle).map(|b| text.to_lowercase()[..b].chars().count()).unwrap_or(0);
                let excerpt = text.chars().skip(at.saturating_sub(150)).take(400).collect();
                SearchHit { title, date: date.chars().take(10).collect(), excerpt }
            })
            .collect())
    }

    // --- Exécutions et journal

    pub fn start_run(&self, conversation_id: &str) -> Result<RunRow> {
        let run = RunRow {
            id: new_id(),
            conversation_id: conversation_id.into(),
            status: "running".into(),
            error: None,
            usage: Usage::default(),
            started_at: now(),
            finished_at: None,
        };
        self.db().execute(
            "INSERT INTO runs (id, conversation_id, status, started_at) VALUES (?1, ?2, 'running', ?3)",
            [&run.id, conversation_id, &run.started_at],
        )?;
        Ok(run)
    }

    pub fn finish_run(&self, run: &RunRow) -> Result<()> {
        self.db().execute(
            "UPDATE runs SET status = ?2, error = ?3, input_tokens = ?4, output_tokens = ?5, finished_at = ?6 WHERE id = ?1",
            params![run.id, run.status, run.error, run.usage.input_tokens as i64, run.usage.output_tokens as i64, run.finished_at],
        )?;
        Ok(())
    }

    pub fn runs(&self, conversation_id: &str) -> Result<Vec<RunRow>> {
        self.list(
            &format!("SELECT {RUN} FROM runs WHERE conversation_id = ?1 ORDER BY started_at"),
            [conversation_id],
            run_row,
        )
    }

    pub fn save_action(&self, a: &ActionRow) -> Result<()> {
        self.db().execute(
            &format!("INSERT OR REPLACE INTO actions ({ACTION}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)"),
            params![
                a.id, a.conversation_id, a.run_id, a.tool, a.label, a.input.to_string(), a.risk, a.decision, a.status,
                a.output, a.effects.to_string(), a.duration_ms, a.created_at, a.tool_use_id
            ],
        )?;
        Ok(())
    }

    pub fn actions(&self, conversation_id: &str) -> Result<Vec<ActionRow>> {
        self.list(
            &format!("SELECT {ACTION} FROM actions WHERE conversation_id = ?1 ORDER BY created_at, rowid"),
            [conversation_id],
            action_row,
        )
    }

    /// Actions d'une tâche, ou d'une mission entière.
    pub(crate) fn run_actions(&self, run_id: &str) -> Result<Vec<ActionRow>> {
        self.list(&format!("SELECT {ACTION} FROM actions WHERE run_id = ?1 ORDER BY created_at, rowid"), [run_id], action_row)
    }

    pub fn recent_actions(&self, limit: u32) -> Result<Vec<ActionRow>> {
        self.list(&format!("SELECT {ACTION} FROM actions ORDER BY created_at DESC, rowid DESC LIMIT ?1"), [limit], action_row)
    }

    // --- Souvenirs

    pub fn add_memory(&self, kind: &str, content: &str, workspace: Option<&str>) -> Result<Memory> {
        let content = content.trim();
        if content.is_empty() || content.chars().count() > 2000 {
            return Err(AppError::msg(tr!("Un souvenir doit contenir entre 1 et 2000 caractères.", "A memory must contain between 1 and 2000 characters.")));
        }
        if !["preference", "fact", "project", "correction", "lesson", "rule"].contains(&kind) {
            return Err(AppError::msg(tr!("Type de souvenir inconnu.", "Unknown memory type.")));
        }
        let workspace = if matches!(kind, "project" | "lesson") { workspace } else { None };
        let same = self.list(
            &format!("SELECT {MEMORY} FROM memories WHERE content = ?1 AND workspace IS ?2"),
            params![content, workspace],
            memory_row,
        )?;
        if let Some(m) = same.into_iter().next() {
            return Ok(m);
        }
        let m = Memory {
            id: new_id()[..8].to_string(),
            kind: kind.into(),
            content: content.into(),
            workspace: workspace.map(Into::into),
            created_at: now(),
        };
        self.db().execute(
            &format!("INSERT INTO memories ({MEMORY}) VALUES (?1, ?2, ?3, ?4, ?5)"),
            params![m.id, m.kind, m.content, m.workspace, m.created_at],
        )?;
        Ok(m)
    }

    pub fn update_memory(&self, id: &str, content: &str) -> Result<()> {
        if content.trim().is_empty() {
            return Err(AppError::msg(tr!("Le souvenir est vide.", "The memory is empty.")));
        }
        self.db().execute("UPDATE memories SET content = ?2 WHERE id = ?1", [id, content.trim()])?;
        Ok(())
    }

    pub fn delete_memory(&self, id: &str) -> Result<bool> {
        Ok(self.db().execute("DELETE FROM memories WHERE id = ?1", [id])? > 0)
    }

    pub fn memories(&self, query: &str) -> Result<Vec<Memory>> {
        self.list(
            &format!("SELECT {MEMORY} FROM memories WHERE content LIKE ?1 ESCAPE '\\' ORDER BY created_at DESC"),
            [like(query)],
            memory_row,
        )
    }

    /// Souvenirs généraux, plus ceux du projet ouvert. Les leçons sont choisies selon la demande : voir `lessons_for`.
    pub fn relevant_memories(&self, workspace: Option<&str>) -> Result<Vec<Memory>> {
        self.list(
            &format!(
                "SELECT {MEMORY} FROM memories WHERE kind <> 'lesson' AND (workspace IS NULL OR workspace = ?1) \
                 ORDER BY (kind IN ('preference', 'correction', 'rule')) DESC, created_at DESC LIMIT 60"
            ),
            [workspace.unwrap_or("")],
            memory_row,
        )
    }

    // --- Tâches de projet

    pub fn project_tasks(&self, workspace: &str) -> Result<Vec<ProjectTask>> {
        self.list("SELECT id, title, status FROM project_tasks WHERE workspace = ?1 ORDER BY id", [workspace], |r| {
            Ok(ProjectTask { id: r.get(0)?, title: r.get(1)?, status: r.get(2)? })
        })
    }

    pub fn add_project_task(&self, workspace: &str, title: &str) -> Result<i64> {
        let db = self.db();
        db.execute("INSERT INTO project_tasks (workspace, title, created_at) VALUES (?1, ?2, ?3)", [workspace, title, &now()])?;
        Ok(db.last_insert_rowid())
    }

    pub fn set_project_task(&self, workspace: &str, id: i64, status: &str) -> Result<bool> {
        let n = self
            .db()
            .execute("UPDATE project_tasks SET status = ?3 WHERE id = ?1 AND workspace = ?2", params![id, workspace, status])?;
        Ok(n > 0)
    }

    pub fn delete_project_task(&self, workspace: &str, id: i64) -> Result<bool> {
        Ok(self.db().execute("DELETE FROM project_tasks WHERE id = ?1 AND workspace = ?2", params![id, workspace])? > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persiste_apres_reouverture() {
        let dir = std::env::temp_dir().join(format!("mochi-db-{}", new_id()));
        let path = dir.join("mochi.db");
        let (conv, run) = {
            let s = Store::open(&path).unwrap();
            let c = s.create_conversation("Essai", Some("C:\\p")).unwrap();
            let run = s.start_run(&c.id).unwrap();
            s.add_message(&c.id, &run.id, Role::User, vec![Block::Text { text: "bonjour 100%".into() }]).unwrap();
            s.add_memory("preference", "répondre en français", None).unwrap();
            (c.id, run.id)
        };
        let s = Store::open(&path).unwrap();
        assert_eq!(s.messages(&conv).unwrap()[0].blocks, [Block::Text { text: "bonjour 100%".into() }]);
        assert_eq!(s.memories("").unwrap().len(), 1);
        let r = s.runs(&conv).unwrap().remove(0);
        assert_eq!((r.id, r.status.as_str()), (run, "interrupted"));
        assert_eq!(s.conversations("100%").unwrap().len(), 1);
        assert_eq!(s.conversations("%z").unwrap().len(), 0);
        s.delete_conversation(&conv).unwrap();
        assert!(s.messages(&conv).unwrap().is_empty());
        drop(s);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn souvenirs_par_projet() {
        let s = Store::in_memory().unwrap();
        s.add_memory("fact", "général", Some("A")).unwrap();
        s.add_memory("project", "propre à A", Some("A")).unwrap();
        s.add_memory("project", "propre à A", Some("A")).unwrap();
        assert_eq!(s.relevant_memories(Some("A")).unwrap().len(), 2);
        assert_eq!(s.relevant_memories(Some("B")).unwrap().len(), 1);
        assert!(s.add_memory("autre", "x", None).is_err());
    }
}
