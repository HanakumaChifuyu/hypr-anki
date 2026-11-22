use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use strum::Display;
use thiserror::Error;

type Dict = Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display, Serialize, Deserialize, utoipa::ToSchema)]
#[strum(serialize_all = "snake_case")]
pub enum FieldType {
    Str,
    Json,
    Media,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Field {
    pub name: String,
    pub field_type: FieldType,
    pub writability: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, utoipa::ToSchema)]
pub struct NoteType {
    pub id: i64,
    pub name: String,
    #[sqlx(json)]
    pub fields: Vec<Field>,
}

#[derive(Debug, FromRow)]
pub struct Note {
    pub id: i64,
    pub note_type: i64,
    pub content: Dict,
}

/// 创建笔记类型所需的数据。
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateNoteType {
    pub name: String,
    pub fields: Vec<Field>,
}

/// 创建笔记所需的数据。
#[derive(Debug, Clone)]
pub struct CreateNote {
    pub note_type: i64,
    pub content: Value,
}

#[derive(Debug, Error)]
pub enum FieldValidError {
    #[error("笔记内容必须是 JSON 对象")]
    ContentNotObject,

    #[error("笔记包含未定义的字段: {name}")]
    UnknownField { name: String },
    #[error("找不到匹配的笔记类型: {{id: {id}, name:{name}}}")]
    NoteTypeMiss { id: i64, name: String },

    #[error("笔记缺少 {count} 个字段: {missed_field_list}")]
    FieldsMiss {
        count: usize,
        missed_field_list: String,
    },

    #[error("笔记缺少字段: {name}")]
    FieldMiss { name: String },

    #[error("类型 {type_name} 不匹配")]
    TypeDismatch { type_name: String },
}

impl Note {
    pub fn validate(&self, note_type: NoteType) -> Result<bool> {
        if self.note_type != note_type.id {
            bail!(FieldValidError::NoteTypeMiss {
                id: note_type.id,
                name: note_type.name,
            });
        }

        let object = self
            .content
            .as_object()
            .ok_or(FieldValidError::ContentNotObject)?;
        for key in object.keys() {
            if !note_type.fields.iter().any(|field| &field.name == key) {
                bail!(FieldValidError::UnknownField { name: key.clone() });
            }
        }

        let missing_fields: Vec<_> = note_type
            .fields
            .iter()
            .filter(|item| self.content.get(&item.name).is_none())
            .collect();

        if !missing_fields.is_empty() {
            let fields_list = missing_fields
                .iter()
                .map(|field| format!(" - {}", field.name))
                .collect::<Vec<_>>()
                .join("\n");
            bail!(FieldValidError::FieldsMiss {
                missed_field_list: fields_list,
                count: missing_fields.len()
            })
        }

        for note in note_type.fields.iter() {
            let note_field_type =
                self.content
                    .get(&note.name)
                    .ok_or_else(|| FieldValidError::FieldMiss {
                        name: note.name.clone(),
                    })?;

            let type_valid = match note.field_type {
                FieldType::Str => note_field_type.is_string(),
                FieldType::Json => note_field_type.is_object(),
                // TODO:由于media还没有设计好，所以以后再实现media的校验
                FieldType::Media => note_field_type.is_string(),
            };
            if !type_valid {
                bail!(FieldValidError::TypeDismatch {
                    type_name: note.field_type.to_string()
                });
            }
        }

        Ok(true)
    }
}
