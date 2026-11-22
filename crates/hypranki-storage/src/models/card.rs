use serde::{Deserialize, Serialize};
use sqlx::FromRow;

/// 一张独立卡片；内容、模板和牌组分别通过 ID 关联。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema, FromRow)]
pub struct Card {
    pub id: i64,
    /// 卡片独占的内容记录，同一条 Note 不被多张卡片共享。
    pub note_id: i64,
    /// 引用独立的 TEMPLATES 表，多张卡片可以使用同一个模板。
    pub template_id: i64,
    pub deck_id: i64,
    /// FSRS-7 记忆状态；尚未进行有效评分的新卡为 None。
    #[serde(default)]
    #[sqlx(json(nullable))]
    pub memory_state: Option<StoredMemoryState>,
    pub last_reviewed_at: Option<i64>,
    pub due_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 用于持久化的 FSRS-7 状态，不依赖算法库的序列化实现。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct StoredMemoryState {
    pub stability: f32,
    pub stability_fast: f32,
    pub difficulty: f32,
}

/// 创建卡片时需要的关联信息。
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CreateCard {
    pub note_id: i64,
    pub template_id: i64,
    pub deck_id: i64,
}
