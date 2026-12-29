-- Apprentissage : bilans, propositions et documents étudiés. Appliqué à chaque ouverture par src-tauri/src/memory/mod.rs.
-- Ces tables s'ajoutent à celles de schema.sql sans changer sa version : une version plus ancienne de MOCHI les ignore.
CREATE TABLE IF NOT EXISTS reviews (
    id          TEXT PRIMARY KEY,
    source      TEXT NOT NULL,               -- run | mission
    source_id   TEXT NOT NULL,               -- conversation ou mission
    title       TEXT NOT NULL,
    outcome     TEXT NOT NULL,               -- état final de la tâche ou de la mission
    went_well   TEXT NOT NULL,               -- JSON : liste de phrases
    went_wrong  TEXT NOT NULL,               -- JSON : liste de phrases
    tokens      INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL
);

-- Rien de ce qui est proposé ne sert avant l'accord de l'utilisateur.
CREATE TABLE IF NOT EXISTS proposals (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL,               -- lesson | rule
    content     TEXT NOT NULL,
    reason      TEXT NOT NULL,
    origin      TEXT NOT NULL,
    workspace   TEXT,                        -- renseigné si la leçon ne vaut que pour un projet
    status      TEXT NOT NULL,               -- pending | accepted | refused
    created_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS documents (
    id          TEXT PRIMARY KEY,
    title       TEXT NOT NULL,
    source      TEXT NOT NULL UNIQUE,        -- chemin du fichier
    size        INTEGER NOT NULL,            -- caractères
    created_at  TEXT NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS passages USING fts5 (
    content, document_id UNINDEXED, seq UNINDEXED, tokenize = 'unicode61 remove_diacritics 2'
);
