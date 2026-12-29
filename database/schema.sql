-- Schéma de MOCHI, version 1. Appliqué par src-tauri/src/memory/mod.rs.
CREATE TABLE conversations (
    id          TEXT PRIMARY KEY,
    title       TEXT NOT NULL,
    mission_id  TEXT,                        -- renseigné pour la session privée d'un agent d'équipe
    workspace   TEXT,
    plan        TEXT,                        -- JSON : planner::Plan
    -- Repères de compactage : les messages dont seq < valeur sont allégés avant envoi au modèle.
    elide_upto  INTEGER NOT NULL DEFAULT 0,  -- anciens résultats d'outils raccourcis
    strip_upto  INTEGER NOT NULL DEFAULT 0,  -- blocs de raisonnement retirés
    drop_upto   INTEGER NOT NULL DEFAULT 0,  -- messages omis
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE messages (
    id              TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    run_id          TEXT,
    seq             INTEGER NOT NULL,
    role            TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    blocks          TEXT NOT NULL,           -- JSON : Vec<providers::Block>
    search_text     TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    UNIQUE (conversation_id, seq)
);

CREATE TABLE runs (
    id              TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    status          TEXT NOT NULL,           -- running | completed | cancelled | failed | limit | interrupted
    error           TEXT,
    input_tokens    INTEGER NOT NULL DEFAULT 0,
    output_tokens   INTEGER NOT NULL DEFAULT 0,
    started_at      TEXT NOT NULL,
    finished_at     TEXT
);

-- Journal des actions. Conservé même si la conversation est supprimée.
CREATE TABLE actions (
    id              TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL,
    run_id          TEXT NOT NULL,
    tool_use_id     TEXT NOT NULL,           -- appel du modèle à l'origine de l'action
    tool            TEXT NOT NULL,
    label           TEXT NOT NULL,
    input           TEXT NOT NULL,
    risk            TEXT NOT NULL,
    decision        TEXT NOT NULL,           -- auto | approved | approved_task | denied | blocked
    status          TEXT NOT NULL,           -- running | ok | error | denied | cancelled
    output          TEXT NOT NULL DEFAULT '',
    effects         TEXT NOT NULL DEFAULT '[]',
    duration_ms     INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL
);
CREATE INDEX actions_by_conversation ON actions(conversation_id, created_at);

CREATE TABLE memories (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL,               -- preference | fact | project | correction | lesson | rule
    content     TEXT NOT NULL,
    workspace   TEXT,                        -- renseigné pour kind = project, parfois lesson
    created_at  TEXT NOT NULL
);

CREATE TABLE project_tasks (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace   TEXT NOT NULL,
    title       TEXT NOT NULL,
    status      TEXT NOT NULL DEFAULT 'todo', -- todo | doing | done
    created_at  TEXT NOT NULL
);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- Équipe d'agents ----------------------------------------------------------

CREATE TABLE agents (
    id          TEXT PRIMARY KEY,
    position    INTEGER NOT NULL,
    profile     TEXT NOT NULL,               -- JSON : team::profile::Profile
    created_at  TEXT NOT NULL
);

CREATE TABLE missions (
    id            TEXT PRIMARY KEY,
    title         TEXT NOT NULL,
    objective     TEXT NOT NULL,
    workspace     TEXT,
    status        TEXT NOT NULL,             -- running | completed | failed | cancelled | limit | interrupted
    result        TEXT NOT NULL DEFAULT '',
    limits        TEXT NOT NULL,             -- JSON : config::TeamLimits
    members       TEXT NOT NULL,             -- JSON : profils figés au lancement
    input_tokens  INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    created_at    TEXT NOT NULL,
    finished_at   TEXT
);

CREATE TABLE mission_tasks (
    mission_id  TEXT NOT NULL REFERENCES missions(id) ON DELETE CASCADE,
    id          TEXT NOT NULL,               -- T1, T2…
    title       TEXT NOT NULL,
    description TEXT NOT NULL,
    agent_id    TEXT NOT NULL,
    created_by  TEXT NOT NULL,
    status      TEXT NOT NULL,               -- pending | running | done | failed | cancelled | interrupted
    depends_on  TEXT NOT NULL,               -- JSON : identifiants de tâches
    result      TEXT NOT NULL DEFAULT '',
    attempts    INTEGER NOT NULL DEFAULT 0,
    started_at  TEXT,
    finished_at TEXT,
    PRIMARY KEY (mission_id, id)
);

CREATE TABLE agent_messages (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    mission_id  TEXT NOT NULL REFERENCES missions(id) ON DELETE CASCADE,
    sender      TEXT NOT NULL,               -- agent, « user » ou « system »
    recipient   TEXT NOT NULL,               -- agent ou « all »
    kind        TEXT NOT NULL,               -- message | help | result | handoff | notification
    content     TEXT NOT NULL,
    task_id     TEXT,
    created_at  TEXT NOT NULL
);

CREATE TABLE agent_memories (
    id          TEXT PRIMARY KEY,
    agent_id    TEXT,                        -- vide : mémoire partagée
    author      TEXT NOT NULL,
    workspace   TEXT,                        -- mémoire partagée rattachée à un projet
    content     TEXT NOT NULL,
    created_at  TEXT NOT NULL
);

-- Rapports, notes et code partagés. Chaque publication ajoute une version.
CREATE TABLE artifacts (
    mission_id  TEXT NOT NULL REFERENCES missions(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    version     INTEGER NOT NULL,
    kind        TEXT NOT NULL,               -- report | note | code | design
    author      TEXT NOT NULL,
    content     TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    PRIMARY KEY (mission_id, name, version)
);

-- Versions des fichiers modifiés par l'équipe. content NULL : fichier absent.
CREATE TABLE file_versions (
    mission_id  TEXT NOT NULL REFERENCES missions(id) ON DELETE CASCADE,
    path        TEXT NOT NULL,
    version     INTEGER NOT NULL,            -- 0 : état avant la mission
    author      TEXT NOT NULL,
    content     TEXT,
    created_at  TEXT NOT NULL,
    PRIMARY KEY (mission_id, path, version)
);
