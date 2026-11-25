CREATE TABLE IF NOT EXISTS DECKS (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  folder INTEGER NOT NULL DEFAULT 0 CHECK (folder IN (0, 1)),
  parent_id INTEGER,
  config_id INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_decks_parent_id ON DECKS (parent_id);

CREATE INDEX IF NOT EXISTS idx_decks_config_id ON DECKS (config_id);

-- Field 的 field_type 按 Serde 默认枚举名称存储：Str、Json、Media。
-- 字段定义及 content 的逐字段类型匹配由 Rust 模型负责校验。
CREATE TABLE IF NOT EXISTS NOTETYPES (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  fields TEXT NOT NULL CHECK (
    CASE WHEN json_valid(fields) THEN json_type(fields) = 'array' ELSE 0 END
  )
) STRICT;

CREATE TABLE IF NOT EXISTS NOTES (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  note_type INTEGER NOT NULL REFERENCES NOTETYPES (id) ON DELETE RESTRICT,
  content TEXT NOT NULL CHECK (
    CASE WHEN json_valid(content) THEN json_type(content) = 'object' ELSE 0 END
  )
) STRICT;

CREATE INDEX IF NOT EXISTS idx_notes_note_type ON NOTES (note_type);

CREATE TABLE TEMPLATES (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL
) STRICT;

CREATE TABLE CARDS (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    note_id INTEGER NOT NULL UNIQUE REFERENCES NOTES(id) ON DELETE RESTRICT,
    template_id INTEGER NOT NULL REFERENCES TEMPLATES(id) ON DELETE RESTRICT,
    deck_id INTEGER NOT NULL REFERENCES DECKS(id) ON DELETE RESTRICT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    -- SQL NULL 表示卡片尚未设置调度状态。
    schedule_state TEXT CHECK (
        CASE
            WHEN schedule_state IS NULL THEN 1
            WHEN json_valid(schedule_state) THEN json_type(schedule_state) = 'object'
            ELSE 0
        END
    ),
    last_reviewed_at INTEGER,
    due_at INTEGER
) STRICT;

CREATE INDEX idx_cards_template_id ON CARDS(template_id);
CREATE INDEX idx_cards_deck_id ON CARDS(deck_id);
CREATE INDEX idx_cards_due_at ON CARDS(due_at);

CREATE TABLE CARD_REVIEWS (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    card_id INTEGER NOT NULL REFERENCES CARDS(id) ON DELETE CASCADE,
    reviewed_at INTEGER NOT NULL,
    rating INTEGER NOT NULL CHECK (rating IN (1, 3)),
    elapsed_seconds INTEGER NOT NULL CHECK (elapsed_seconds >= 0),
    scheduled_seconds INTEGER NOT NULL CHECK (scheduled_seconds > 0),
    memory_before TEXT,
    memory_after TEXT NOT NULL,
    algorithm TEXT NOT NULL,
    parameters TEXT NOT NULL,
    desired_retention REAL NOT NULL
) STRICT;
CREATE INDEX idx_card_reviews_card_id ON CARD_REVIEWS(card_id, id);
