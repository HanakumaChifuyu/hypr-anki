CREATE TABLE IF NOT EXISTS DECKCONFIGS (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS FOLDERS (
  id BLOB PRIMARY KEY NOT NULL,
  name TEXT NOT NULL,
  parent_id BLOB REFERENCES FOLDERS (id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER DEFAULT NULL,
  -- 防止自己把 parent_id 设成自己
  CHECK (
    parent_id IS NULL
    OR parent_id <> id
  ),
  -- 强制校验必须为 16 字节 BLOB（防止误存 TEXT 或非法长度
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
  )
);

CREATE INDEX IF NOT EXISTS idx_folders_parent_id ON FOLDERS (parent_id);

CREATE UNIQUE INDEX IF NOT EXISTS idx_folders_parent_name_unique ON FOLDERS (COALESCE(parent_id, X''), name)
WHERE
  deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS DECKS (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  folder_id INTEGER,
  config_id INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER DEFAULT NULL,
  CONSTRAINT fk_decks_folder FOREIGN KEY (folder_id) REFERENCES FOLDERS (id) ON DELETE SET NULL,
  CONSTRAINT fk_decks_config FOREIGN KEY (config_id) REFERENCES DECKCONFIGS (id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS idx_decks_folder_id ON DECKS (folder_id);

CREATE INDEX IF NOT EXISTS idx_decks_config_id ON DECKS (config_id);
