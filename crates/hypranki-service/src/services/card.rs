use anyhow::{Result, anyhow, ensure};
use hypranki_storage::{
    models::{
        card::{Card, CreateCard},
        note::{Field, Note, NoteType},
        template::Template,
    },
    repository::{
        card::CardRepository, deck::DeckRepository, note::NoteRepository,
        note_type::NoteTypeRepository, template::TemplateRepository,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{Connection, SqliteConnection};

#[derive(Debug, thiserror::Error)]
pub enum CardError {
    #[error("卡片 {0} 不存在")]
    NotFound(i64),
    #[error("{0}")]
    InvalidInput(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CreateCardInput {
    pub note_type_id: i64,
    pub content: Value,
    pub template_id: i64,
    pub deck_id: i64,
}

/// 面向卡片详情页的数据，不暴露内部内容记录或算法状态。
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CardDetails {
    pub id: i64,
    pub content: Value,
    /// 动态表单的字段名称、类型及是否允许编辑。
    pub fields: Vec<Field>,
    pub card_type_name: String,
    pub deck_id: i64,
    pub deck_name: String,
    pub template_id: i64,
    pub template_name: String,
    /// 时间均为 Unix 秒；未复习或尚未安排时为 None。
    pub last_reviewed_at: Option<i64>,
    pub due_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct CardListQuery {
    pub deck_id: Option<i64>,
    /// 从 1 开始的页码。
    pub page: u32,
    /// 每页 1～200 张，默认 50。
    pub page_size: u32,
}

impl Default for CardListQuery {
    fn default() -> Self {
        Self {
            deck_id: None,
            page: 1,
            page_size: 50,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CardPage {
    pub items: Vec<Card>,
    pub total: i64,
    pub page: u32,
    pub page_size: u32,
    /// 没有匹配记录时为 0；越界页的 items 为空，总数保持不变。
    pub total_pages: i64,
}

/// 卡片增删改查入口。Service 管理数据库连接与事务，以便跨表事务一致。
#[derive(Debug, Clone)]
pub struct CardService;

fn invalid(message: impl Into<String>) -> anyhow::Error {
    CardError::InvalidInput(message.into()).into()
}

impl CardService {
    async fn card_on(conn: &mut SqliteConnection, id: i64) -> Result<Card> {
        CardRepository::find_by_id(conn, id)
            .await?
            .ok_or_else(|| CardError::NotFound(id).into())
    }
    async fn note_on(conn: &mut SqliteConnection, id: i64) -> Result<Note> {
        NoteRepository::find_by_id(conn, id)
            .await?
            .ok_or_else(|| anyhow!("卡片引用的内容 {id} 不存在"))
    }
    async fn type_on(conn: &mut SqliteConnection, id: i64) -> Result<NoteType> {
        NoteTypeRepository::find_by_id(conn, id)
            .await?
            .ok_or_else(|| {
                invalid("选择的卡片类型不存在，请重新选择").context(format!("note_type_id={id}"))
            })
    }
    async fn deck_on(conn: &mut SqliteConnection, id: i64) -> Result<()> {
        let deck = DeckRepository::find_by_id(conn, id).await?.ok_or_else(|| {
            invalid("选择的牌组不存在，请重新选择").context(format!("deck_id={id}"))
        })?;
        ensure!(
            !deck.folder,
            CardError::InvalidInput("文件夹不能直接存放卡片".into())
        );
        Ok(())
    }
    async fn template_on(conn: &mut SqliteConnection, id: i64) -> Result<Template> {
        TemplateRepository::find_by_id(conn, id)
            .await?
            .ok_or_else(|| {
                invalid("选择的模板不存在，请重新选择").context(format!("template_id={id}"))
            })
    }
    fn validate(note: &Note, note_type: NoteType) -> Result<()> {
        note.validate(note_type)
            .map_err(|error| invalid(error.to_string()))?;
        Ok(())
    }
    async fn create_on(conn: &mut SqliteConnection, input: &CreateCardInput) -> Result<Card> {
        Self::deck_on(conn, input.deck_id).await?;
        Self::template_on(conn, input.template_id).await?;
        let note_type = Self::type_on(conn, input.note_type_id).await?;
        let note = Note {
            id: 0,
            note_type: input.note_type_id,
            content: input.content.clone(),
        };
        Self::validate(&note, note_type)?;
        let saved = NoteRepository::create(
            conn,
            &hypranki_storage::models::note::CreateNote {
                note_type: note.note_type,
                content: note.content,
            },
        )
        .await?;
        CardRepository::create(
            conn,
            &CreateCard {
                note_id: saved.id,
                template_id: input.template_id,
                deck_id: input.deck_id,
            },
        )
        .await
    }

    pub async fn create(conn: &mut SqliteConnection, input: &CreateCardInput) -> Result<Card> {
        let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
        let card = Self::create_on(&mut tx, input).await?;
        tx.commit().await?;
        Ok(card)
    }
    pub async fn get(conn: &mut SqliteConnection, id: i64) -> Result<CardDetails> {
        let mut tx = conn.begin().await?;
        let card = Self::card_on(&mut tx, id).await?;
        let note = Self::note_on(&mut tx, card.note_id).await?;
        let note_type = Self::type_on(&mut tx, note.note_type).await?;
        let template = Self::template_on(&mut tx, card.template_id).await?;
        let deck = DeckRepository::find_by_id(&mut tx, card.deck_id)
            .await?
            .ok_or_else(|| anyhow!("卡片引用的牌组 {} 不存在", card.deck_id))?;
        tx.commit().await?;
        Ok(CardDetails {
            id: card.id,
            content: note.content,
            fields: note_type.fields,
            card_type_name: note_type.name,
            deck_id: deck.id,
            deck_name: deck.name,
            template_id: template.id,
            template_name: template.name,
            last_reviewed_at: card.last_reviewed_at,
            due_at: card.due_at,
            created_at: card.created_at,
            updated_at: card.updated_at,
        })
    }
    pub async fn list(conn: &mut SqliteConnection, query: &CardListQuery) -> Result<CardPage> {
        ensure!(
            query.page >= 1,
            CardError::InvalidInput("页码必须从 1 开始".into())
        );
        ensure!(
            (1..=200).contains(&query.page_size),
            CardError::InvalidInput("每页数量必须在 1 到 200 之间".into())
        );
        ensure!(
            query.deck_id.is_none_or(|id| id > 0),
            CardError::InvalidInput("请选择有效的牌组".into())
        );
        let offset = i64::from(query.page - 1) * i64::from(query.page_size);
        let mut tx = conn.begin().await?;
        let (items, total) =
            CardRepository::find_page(&mut tx, query.deck_id, query.page_size, offset).await?;
        tx.commit().await?;
        let size = i64::from(query.page_size);
        Ok(CardPage {
            items,
            total,
            page: query.page,
            page_size: query.page_size,
            total_pages: total / size + i64::from(total % size != 0),
        })
    }

    /// 完整替换字段内容；只读字段不能改变。是否重置记忆由调用者明确指定。
    pub async fn update_content(
        conn: &mut SqliteConnection,
        id: i64,
        content: Value,
        reset_memory: bool,
    ) -> Result<Card> {
        let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
        let card = Self::card_on(&mut tx, id).await?;
        let mut note = Self::note_on(&mut tx, card.note_id).await?;
        let note_type = Self::type_on(&mut tx, note.note_type).await?;
        for field in &note_type.fields {
            ensure!(
                field.writability || content.get(&field.name) == note.content.get(&field.name),
                CardError::InvalidInput(format!("字段 {} 是只读的", field.name))
            );
        }
        note.content = content;
        Self::validate(&note, note_type)?;
        NoteRepository::update(&mut tx, &note).await?;
        // 更新时间但保留当前记忆状态和调度字段。
        CardRepository::update(&mut tx, &card).await?;
        if reset_memory {
            CardRepository::reset_memory(&mut tx, id).await?;
        }
        let result = Self::card_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(result)
    }
    pub async fn move_to(conn: &mut SqliteConnection, id: i64, deck_id: i64) -> Result<Card> {
        let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
        Self::card_on(&mut tx, id).await?;
        Self::deck_on(&mut tx, deck_id).await?;
        CardRepository::update_deck(&mut tx, id, deck_id).await?;
        let card = Self::card_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(card)
    }
    /// 模板目前没有字段约束，现阶段只验证存在性。
    pub async fn change_template(
        conn: &mut SqliteConnection,
        id: i64,
        template_id: i64,
    ) -> Result<Card> {
        let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
        Self::card_on(&mut tx, id).await?;
        Self::template_on(&mut tx, template_id).await?;
        CardRepository::update_template(&mut tx, id, template_id).await?;
        let card = Self::card_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(card)
    }
    /// 复制内容而不是共享 Note，副本不继承学习状态。
    pub async fn duplicate(
        conn: &mut SqliteConnection,
        id: i64,
        deck_id: i64,
        template_id: i64,
    ) -> Result<Card> {
        let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
        let original = Self::card_on(&mut tx, id).await?;
        let note = Self::note_on(&mut tx, original.note_id).await?;
        let card = Self::create_on(
            &mut tx,
            &CreateCardInput {
                note_type_id: note.note_type,
                content: note.content,
                deck_id,
                template_id,
            },
        )
        .await?;
        tx.commit().await?;
        Ok(card)
    }
    pub async fn delete(conn: &mut SqliteConnection, id: i64) -> Result<()> {
        let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
        let card = Self::card_on(&mut tx, id).await?;
        CardRepository::delete_by_id(&mut tx, id).await?;
        NoteRepository::delete_by_id(&mut tx, card.note_id).await?;
        tx.commit().await?;
        Ok(())
    }
}
