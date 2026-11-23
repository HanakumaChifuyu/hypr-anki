use std::collections::HashMap;

use anyhow::{Context, Result, anyhow, ensure};
use hypranki_storage::models::deck::{CreateDeck, Deck, UpdateDeck};
use hypranki_storage::repository::deck::DeckRepository;

use sqlx::{Connection, SqliteConnection};

#[derive(Debug, thiserror::Error)]
#[error("牌组 {0} 不存在")]
pub struct DeckNotFound(pub i64);

#[derive(Debug, thiserror::Error)]
pub enum DeckValidationError {
    #[error("牌组名称不能为空")]
    EmptyName,
    #[error("父节点 {0} 不存在")]
    ParentNotFound(i64),
    #[error("父节点 {0} 不是文件夹")]
    ParentNotFolder(i64),
    #[error("牌组层级校验失败：{0}")]
    InvalidHierarchy(String),
}

impl DeckValidationError {
    pub fn user_message(&self) -> &'static str {
        match self {
            Self::EmptyName => "牌组名称不能为空",
            Self::ParentNotFound(_) => "选择的父级文件夹不存在，请重新选择",
            Self::ParentNotFolder(_) => "只能将牌组放入文件夹，请重新选择",
            Self::InvalidHierarchy(_) => "无法调整牌组层级，请检查是否存在循环嵌套或非文件夹的父级",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeckService;

impl DeckService {
    /// 从数据库获取完整树快照，按先序排列；前端用 parent_id 组装树。
    pub async fn list(conn: &mut SqliteConnection) -> Result<Vec<Deck>> {
        let mut decks = DeckRepository::find_all(conn).await?;
        Self::sort_preorder(&mut decks)?;
        Ok(decks)
    }

    pub async fn get(conn: &mut SqliteConnection, id: i64) -> Result<Deck> {
        DeckRepository::find_by_id(conn, id)
            .await
            .context(format!("查询牌组 {} 的时候发生数据库错误", id))?
            .ok_or_else(|| anyhow::Error::new(DeckNotFound(id)))
    }

    /// 校验和写入共用 SQLite 写事务，避免并发修改使校验失效。
    pub async fn create(conn: &mut SqliteConnection, input: &CreateDeck) -> Result<Deck> {
        let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
        let decks = DeckRepository::find_all(&mut tx).await?;
        Self::preorder_indices(&decks)?;
        ensure!(
            !input.name.trim().is_empty(),
            DeckValidationError::EmptyName
        );
        if let Some(parent_id) = input.parent_id {
            let parent = decks
                .iter()
                .find(|deck| deck.id == parent_id)
                .ok_or(DeckValidationError::ParentNotFound(parent_id))?;
            ensure!(
                parent.folder,
                DeckValidationError::ParentNotFolder(parent_id)
            );
        }
        let deck = DeckRepository::create(&mut tx, input).await?;
        tx.commit().await?;
        Ok(deck)
    }

    /// 部分更新：合并后校验整棵树，失败时不会写入。
    /// parent_id 为 Some(None) 时移到根目录，为 None 时保持原父节点。
    pub async fn update(conn: &mut SqliteConnection, id: i64, input: &UpdateDeck) -> Result<Deck> {
        let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
        let mut decks = DeckRepository::find_all(&mut tx).await?;
        Self::preorder_indices(&decks)?;
        let deck = decks
            .iter_mut()
            .find(|deck| deck.id == id)
            .ok_or_else(|| anyhow::Error::new(DeckNotFound(id)))?;
        if let Some(name) = &input.name {
            ensure!(!name.trim().is_empty(), DeckValidationError::EmptyName);
            deck.name = name.clone();
        }
        if let Some(folder) = input.folder {
            deck.folder = folder;
        }
        if let Some(parent_id) = input.parent_id {
            deck.parent_id = parent_id;
        }
        if let Some(config_id) = input.config_id {
            deck.config_id = config_id;
        }
        let updated = deck.clone();
        Self::preorder_indices(&decks)
            .map_err(|error| DeckValidationError::InvalidHierarchy(error.to_string()))?;
        let saved = DeckRepository::update_returning(&mut tx, &updated)
            .await?
            .ok_or_else(|| anyhow::Error::new(DeckNotFound(id)))?;
        tx.commit().await?;
        Ok(saved)
    }

    pub async fn rename(
        conn: &mut SqliteConnection,
        id: i64,
        name: impl Into<String>,
    ) -> Result<Deck> {
        Self::update(
            conn,
            id,
            &UpdateDeck {
                name: Some(name.into()),
                ..Default::default()
            },
        )
        .await
    }

    /// 移动整个子树；None 表示移到根目录。同级顺序按 ID 排列。
    pub async fn move_to(
        conn: &mut SqliteConnection,
        id: i64,
        parent_id: Option<i64>,
    ) -> Result<Deck> {
        Self::update(
            conn,
            id,
            &UpdateDeck {
                parent_id: Some(parent_id),
                ..Default::default()
            },
        )
        .await
    }

    /// 删除节点及全部后代，返回删除的 ID，供前端同步移除节点。
    pub async fn delete_subtree(conn: &mut SqliteConnection, id: i64) -> Result<Vec<i64>> {
        let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
        let decks = DeckRepository::find_all(&mut tx).await?;
        let preorder = Self::preorder_indices(&decks)?;
        if !decks.iter().any(|deck| deck.id == id) {
            return Err(DeckNotFound(id).into());
        }
        let mut selected = std::collections::HashSet::from([id]);
        let mut deleted = Vec::new();
        for index in preorder {
            let deck = &decks[index];
            if deck.id == id
                || deck
                    .parent_id
                    .is_some_and(|parent| selected.contains(&parent))
            {
                selected.insert(deck.id);
                deleted.push(deck.id);
            }
        }
        // 分批删除，避免超出 SQLite 的绑定参数数量上限。
        for batch in deleted.chunks(500) {
            DeckRepository::delete_by_ids(&mut tx, batch).await?;
        }
        tx.commit().await?;
        Ok(deleted)
    }

    /// 校验树并返回先序排列的原始下标；同级按 ID 升序。
    ///
    /// ID 重复、父节点不存在、父节点不是文件夹或父子关系存在环时返回错误。
    fn preorder_indices(decks: &[Deck]) -> Result<Vec<usize>> {
        let mut by_id = HashMap::with_capacity(decks.len());
        for deck in decks {
            ensure!(
                by_id.insert(deck.id, deck).is_none(),
                "牌组 ID 重复：{}",
                deck.id
            );
        }
        for deck in decks {
            if let Some(parent_id) = deck.parent_id {
                ensure!(
                    by_id.contains_key(&parent_id),
                    "牌组 {} 的父节点 {} 不存在",
                    deck.id,
                    parent_id
                );
                ensure!(by_id[&parent_id].folder, "父节点 {} 不是文件夹", parent_id);
            }
        }

        let mut children: HashMap<Option<i64>, Vec<usize>> = HashMap::new();
        for (index, deck) in decks.iter().enumerate() {
            children.entry(deck.parent_id).or_default().push(index);
        }
        for siblings in children.values_mut() {
            siblings.sort_unstable_by_key(|&index| decks[index].id);
        }
        // 使用显式栈，避免很深的树耗尽调用栈。
        // ID 唯一且每个节点只有一个父节点，从根节点出发不会进入环。
        let mut stack: Vec<usize> = children
            .get(&None)
            .map(|roots| roots.iter().rev().copied().collect())
            .unwrap_or_default();
        let mut result = Vec::with_capacity(decks.len());
        while let Some(index) = stack.pop() {
            result.push(index);
            if let Some(nodes) = children.get(&Some(decks[index].id)) {
                stack.extend(nodes.iter().rev().copied());
            }
        }
        // 所有父节点均存在时，无法从根到达的分量必然包含环，
        // 包括自环、没有根节点的环，以及与正常树并存的独立环。
        ensure!(result.len() == decks.len(), "牌组父子关系存在环");
        Ok(result)
    }

    /// 校验成功后原地重排，不克隆 Deck；失败时保持输入不变。
    fn sort_preorder(decks: &mut [Deck]) -> Result<()> {
        let indices = Self::preorder_indices(decks)?;
        // destination[position] 表示当前位置的元素应该移到哪个位置。
        let mut destination = vec![0; indices.len()];
        for (target, original) in indices.into_iter().enumerate() {
            destination[original] = target;
        }
        for position in 0..decks.len() {
            while destination[position] != position {
                let target = destination[position];
                decks.swap(position, target);
                destination.swap(position, target);
            }
        }
        Ok(())
    }
}
