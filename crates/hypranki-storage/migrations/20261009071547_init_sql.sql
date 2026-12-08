CREATE TABLE IF NOT EXISTS FOLDERS (
  id BLOB PRIMARY KEY NOT NULL,
  name TEXT NOT NULL,
  parent_id BLOB REFERENCES FOLDERS (id) ON DELETE RESTRICT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  -- 防止自己把 parent_id 设成自己
  CHECK (
    parent_id IS NULL
    OR parent_id <> id
  ),
  -- 强制校验必须为 16 字节 BLOB（防止误存 TEXT 或非法长度）
  CHECK (
    typeof (id) = 'blob'
    AND length (id) = 16
  ),
  CHECK (
    parent_id IS NULL
    OR (
      typeof (parent_id) = 'blob'
      AND length (parent_id) = 16
    )
  ),
  CHECK (length (trim(name)) > 0)
);

CREATE INDEX IF NOT EXISTS idx_folders_parent_id ON FOLDERS (parent_id);

CREATE UNIQUE INDEX IF NOT EXISTS idx_folders_parent_name_unique ON FOLDERS (COALESCE(parent_id, X''), name);

CREATE TABLE IF NOT EXISTS DECKCONFIGS (
  id BLOB PRIMARY KEY NOT NULL,
  name TEXT NOT NULL,
  CHECK (
    typeof (id) = 'blob'
    AND length (id) = 16
  ),
  CHECK (length (trim(name)) > 0)
);

CREATE TABLE IF NOT EXISTS DECKS (
  id BLOB PRIMARY KEY NOT NULL,
  name TEXT NOT NULL,
  folder_id BLOB,
  config_id BLOB NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  CHECK (
    typeof (id) = 'blob'
    AND length (id) = 16
  ),
  CHECK (
    folder_id IS NULL
    OR (
      typeof (folder_id) = 'blob'
      AND length (folder_id) = 16
    )
  ),
  CHECK (
    typeof (config_id) = 'blob'
    AND length (config_id) = 16
  ),
  CHECK (length (trim(name)) > 0),
  CONSTRAINT fk_decks_folder FOREIGN KEY (folder_id) REFERENCES FOLDERS (id) ON DELETE RESTRICT,
  CONSTRAINT fk_decks_config FOREIGN KEY (config_id) REFERENCES DECKCONFIGS (id) ON DELETE RESTRICT
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_decks_folder_name_unique ON DECKS (COALESCE(folder_id, X''), name);

CREATE INDEX IF NOT EXISTS idx_decks_folder_id ON DECKS (folder_id);

CREATE INDEX IF NOT EXISTS idx_decks_config_id ON DECKS (config_id);

CREATE TABLE IF NOT EXISTS CARDTYPES (
  id BLOB PRIMARY KEY NOT NULL,
  name TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  fields TEXT NOT NULL,
  CHECK (
    typeof (id) = 'blob'
    AND length (id) = 16
  ),
  CHECK (length (trim(name)) > 0),
  CHECK (
    json_valid (fields)
    AND json_type (fields) = 'array'
  )
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_card_types_name_unique ON CARDTYPES (name);

CREATE TABLE IF NOT EXISTS CARDS (
  id BLOB PRIMARY KEY NOT NULL,
  deck_id BLOB NOT NULL,
  card_type_id BLOB NOT NULL,
  content TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  CHECK (
    typeof (id) = 'blob'
    AND length (id) = 16
  ),
  CHECK (
    json_valid (content)
    AND json_type (content) = 'object'
  ),
  CONSTRAINT fk_cards_deck FOREIGN KEY (deck_id) REFERENCES DECKS (id) ON DELETE RESTRICT,
  CONSTRAINT fk_cards_card_type FOREIGN KEY (card_type_id) REFERENCES CARDTYPES (id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS idx_cards_deck_id ON CARDS (deck_id);

CREATE INDEX IF NOT EXISTS idx_cards_card_type_id ON CARDS (card_type_id);
