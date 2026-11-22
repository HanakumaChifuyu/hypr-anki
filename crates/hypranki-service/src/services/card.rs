use anyhow::{Result, anyhow, ensure};
use fsrs::{FSRS, MemoryState};
use hypranki_storage::{
    models::{
        card::{Card, CreateCard, StoredMemoryState},
        note::{Field, Note, NoteType},
        template::Template,
    },
    repository::{
        card::{CardRepository, CardReview},
        deck::DeckRepository,
        note::NoteRepository,
        note_type::NoteTypeRepository,
        template::TemplateRepository,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::SqliteConnection;
use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, thiserror::Error)]
pub enum CardError {
    #[error("卡片 {0} 不存在")]
    NotFound(i64),
    #[error("{0}")]
    InvalidInput(String),
    #[error("卡片记忆状态和复习时间不一致")]
    InvalidMemoryState,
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

#[derive(Debug, Clone, Copy, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReviewAnswer {
    Forgot,
    Remembered,
}

impl ReviewAnswer {
    fn rating(self) -> i64 {
        match self {
            Self::Forgot => 1,
            Self::Remembered => 3,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SchedulingOptions {
    pub desired_retention: f32,
    pub max_interval_days: u32,
}
impl Default for SchedulingOptions {
    fn default() -> Self {
        Self {
            desired_retention: 0.9,
            max_interval_days: 36500,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ReviewResult {
    pub card_id: i64,
    pub memory_state: StoredMemoryState,
    pub reviewed_at: i64,
    pub due_at: i64,
}

/// 统一的卡片业务入口。所有 repo 共用 cards 的连接池，以便跨表事务一致。
#[derive(Debug, Clone)]
pub struct CardService {
    cards: Arc<CardRepository>,
    scheduler: SchedulingOptions,
}

fn now() -> Result<i64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_secs()
        .try_into()?)
}
fn invalid(message: impl Into<String>) -> anyhow::Error {
    CardError::InvalidInput(message.into()).into()
}

impl CardService {
    pub fn new(cards: Arc<CardRepository>) -> Self {
        Self {
            cards,
            scheduler: SchedulingOptions::default(),
        }
    }

    pub fn with_scheduling(
        cards: Arc<CardRepository>,
        scheduler: SchedulingOptions,
    ) -> Result<Self> {
        ensure!(
            scheduler.desired_retention.is_finite()
                && scheduler.desired_retention > 0.0
                && scheduler.desired_retention < 1.0,
            CardError::InvalidInput("目标保持率必须在 0 和 1 之间".into())
        );
        ensure!(
            scheduler.max_interval_days > 0,
            CardError::InvalidInput("最大复习间隔必须大于零".into())
        );
        Ok(Self { cards, scheduler })
    }

    async fn card_on(conn: &mut SqliteConnection, id: i64) -> Result<Card> {
        CardRepository::find_by_id_on(conn, id)
            .await?
            .ok_or_else(|| CardError::NotFound(id).into())
    }
    async fn note_on(conn: &mut SqliteConnection, id: i64) -> Result<Note> {
        NoteRepository::find_by_id_on(conn, id)
            .await?
            .ok_or_else(|| anyhow!("卡片引用的内容 {id} 不存在"))
    }
    async fn type_on(conn: &mut SqliteConnection, id: i64) -> Result<NoteType> {
        NoteTypeRepository::find_by_id_on(conn, id)
            .await?
            .ok_or_else(|| {
                invalid("选择的卡片类型不存在，请重新选择").context(format!("note_type_id={id}"))
            })
    }
    async fn deck_on(conn: &mut SqliteConnection, id: i64) -> Result<()> {
        let deck = DeckRepository::find_by_id_on(conn, id)
            .await?
            .ok_or_else(|| {
                invalid("选择的牌组不存在，请重新选择").context(format!("deck_id={id}"))
            })?;
        ensure!(
            !deck.folder,
            CardError::InvalidInput("文件夹不能直接存放卡片".into())
        );
        Ok(())
    }
    async fn template_on(conn: &mut SqliteConnection, id: i64) -> Result<Template> {
        TemplateRepository::find_by_id_on(conn, id)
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
        let saved = NoteRepository::create_on(
            conn,
            &hypranki_storage::models::note::CreateNote {
                note_type: note.note_type,
                content: note.content,
            },
        )
        .await?;
        CardRepository::create_on(
            conn,
            &CreateCard {
                note_id: saved.id,
                template_id: input.template_id,
                deck_id: input.deck_id,
            },
        )
        .await
    }

    pub async fn create(&self, input: &CreateCardInput) -> Result<Card> {
        let mut tx = self.cards.pool().begin_with("BEGIN IMMEDIATE").await?;
        let card = Self::create_on(&mut tx, input).await?;
        tx.commit().await?;
        Ok(card)
    }
    pub async fn get(&self, id: i64) -> Result<CardDetails> {
        let mut tx = self.cards.pool().begin().await?;
        let card = Self::card_on(&mut tx, id).await?;
        let note = Self::note_on(&mut tx, card.note_id).await?;
        let note_type = Self::type_on(&mut tx, note.note_type).await?;
        let template = Self::template_on(&mut tx, card.template_id).await?;
        let deck = DeckRepository::find_by_id_on(&mut tx, card.deck_id)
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
    pub async fn list(&self, query: &CardListQuery) -> Result<CardPage> {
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
        let (items, total) = self
            .cards
            .find_page(query.deck_id, query.page_size, offset)
            .await?;
        let size = i64::from(query.page_size);
        Ok(CardPage {
            items,
            total,
            page: query.page,
            page_size: query.page_size,
            total_pages: total / size + i64::from(total % size != 0),
        })
    }
    pub async fn list_due(&self, limit: u32) -> Result<Vec<Card>> {
        self.cards.find_due(now()?, limit).await
    }

    /// 完整替换字段内容；只读字段不能改变。是否重置记忆由调用者明确指定。
    pub async fn update_content(
        &self,
        id: i64,
        content: Value,
        reset_memory: bool,
    ) -> Result<Card> {
        let mut tx = self.cards.pool().begin_with("BEGIN IMMEDIATE").await?;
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
        NoteRepository::update_on(&mut tx, &note).await?;
        // 更新时间但保留当前记忆状态和调度字段。
        CardRepository::update_on(&mut tx, &card).await?;
        if reset_memory {
            CardRepository::reset_memory_on(&mut tx, id).await?;
        }
        let result = Self::card_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(result)
    }
    pub async fn move_to(&self, id: i64, deck_id: i64) -> Result<Card> {
        let mut tx = self.cards.pool().begin_with("BEGIN IMMEDIATE").await?;
        Self::card_on(&mut tx, id).await?;
        Self::deck_on(&mut tx, deck_id).await?;
        CardRepository::update_deck_on(&mut tx, id, deck_id).await?;
        let card = Self::card_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(card)
    }
    /// 模板目前没有字段约束，现阶段只验证存在性。
    pub async fn change_template(&self, id: i64, template_id: i64) -> Result<Card> {
        let mut tx = self.cards.pool().begin_with("BEGIN IMMEDIATE").await?;
        Self::card_on(&mut tx, id).await?;
        Self::template_on(&mut tx, template_id).await?;
        CardRepository::update_template_on(&mut tx, id, template_id).await?;
        let card = Self::card_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(card)
    }
    /// 复制内容而不是共享 Note，副本不继承学习状态。
    pub async fn duplicate(&self, id: i64, deck_id: i64, template_id: i64) -> Result<Card> {
        let mut tx = self.cards.pool().begin_with("BEGIN IMMEDIATE").await?;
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
    pub async fn delete(&self, id: i64) -> Result<()> {
        let mut tx = self.cards.pool().begin_with("BEGIN IMMEDIATE").await?;
        let card = Self::card_on(&mut tx, id).await?;
        CardRepository::delete_by_id_on(&mut tx, id).await?;
        NoteRepository::delete_by_id_on(&mut tx, card.note_id).await?;
        tx.commit().await?;
        Ok(())
    }
    /// 清空当前状态和到期时间，历史记录保留。
    pub async fn reset_memory(&self, id: i64) -> Result<Card> {
        let mut tx = self.cards.pool().begin_with("BEGIN IMMEDIATE").await?;
        Self::card_on(&mut tx, id).await?;
        CardRepository::reset_memory_on(&mut tx, id).await?;
        let card = Self::card_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(card)
    }

    fn transition(
        &self,
        card: &Card,
        answer: ReviewAnswer,
        reviewed_at: i64,
    ) -> Result<CardReview> {
        ensure!(
            card.memory_state.is_some() == card.last_reviewed_at.is_some(),
            CardError::InvalidMemoryState
        );
        let elapsed = match card.last_reviewed_at {
            Some(last) => reviewed_at
                .checked_sub(last)
                .filter(|value| *value >= 0)
                .ok_or_else(|| invalid("复习时间早于上次复习时间"))?,
            None => 0,
        };
        if let Some(state) = card.memory_state {
            ensure!(
                state.stability.is_finite()
                    && state.stability > 0.0
                    && state.stability_fast.is_finite()
                    && state.stability_fast > 0.0
                    && state.difficulty.is_finite()
                    && (1.0..=10.0).contains(&state.difficulty),
                CardError::InvalidMemoryState
            );
        }
        let fsrs = FSRS::default();
        let previous = card.memory_state.map(|state| MemoryState {
            stability: state.stability,
            stability_fast: state.stability_fast,
            difficulty: state.difficulty,
        });
        let states = fsrs.next_states_with_elapsed_days(
            previous,
            self.scheduler.desired_retention,
            elapsed as f32 / 86400.0,
        )?;
        let next = match answer {
            ReviewAnswer::Forgot => states.again,
            ReviewAnswer::Remembered => states.good,
        };
        ensure!(
            next.interval.is_finite() && next.interval >= 0.0,
            CardError::InvalidMemoryState
        );
        let seconds = ((next.interval as f64).min(self.scheduler.max_interval_days as f64)
            * 86400.0)
            .ceil()
            .max(1.0) as i64;
        Ok(CardReview {
            id: 0,
            card_id: card.id,
            reviewed_at,
            rating: answer.rating(),
            elapsed_seconds: elapsed,
            scheduled_seconds: seconds,
            memory_before: card.memory_state,
            memory_after: StoredMemoryState {
                stability: next.memory.stability,
                stability_fast: next.memory.stability_fast,
                difficulty: next.memory.difficulty,
            },
            algorithm: "fsrs-7".into(),
            parameters: fsrs::DEFAULT_PARAMETERS.to_vec(),
            desired_retention: self.scheduler.desired_retention,
        })
    }
    pub async fn review(&self, id: i64, answer: ReviewAnswer) -> Result<ReviewResult> {
        let mut tx = self.cards.pool().begin_with("BEGIN IMMEDIATE").await?;
        let card = Self::card_on(&mut tx, id).await?;
        let review = self.transition(&card, answer, now()?)?;
        let updated = CardRepository::save_review_on(&mut tx, &review).await?;
        tx.commit().await?;
        Ok(ReviewResult {
            card_id: id,
            memory_state: review.memory_after,
            reviewed_at: review.reviewed_at,
            due_at: updated.due_at.unwrap(),
        })
    }
    /// 只预览，不写入；提交时始终重新读取、计算。
    pub async fn preview_review(&self, id: i64, answer: ReviewAnswer) -> Result<ReviewResult> {
        let card = self
            .cards
            .find_by_id(id)
            .await?
            .ok_or(CardError::NotFound(id))?;
        let review = self.transition(&card, answer, now()?)?;
        Ok(ReviewResult {
            card_id: id,
            memory_state: review.memory_after,
            reviewed_at: review.reviewed_at,
            due_at: review
                .reviewed_at
                .checked_add(review.scheduled_seconds)
                .ok_or_else(|| invalid("复习时间溢出"))?,
        })
    }
    pub async fn review_history(&self, id: i64) -> Result<Vec<CardReview>> {
        self.cards
            .find_by_id(id)
            .await?
            .ok_or(CardError::NotFound(id))?;
        self.cards.review_history(id).await
    }
}
