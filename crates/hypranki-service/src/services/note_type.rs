use std::collections::HashSet;

use anyhow::{Result, ensure};
use hypranki_storage::{
    models::note::{CreateNoteType, Field, NoteType},
    repository::{note::NoteRepository, note_type::NoteTypeRepository},
};
use serde::{Deserialize, Serialize};

use sqlx::{Connection, SqliteConnection};

#[derive(Debug, thiserror::Error)]
pub enum NoteTypeError {
    #[error("笔记类型 {0} 不存在")]
    TypeNotFound(i64),
    #[error("{0}")]
    InvalidInput(String),
    #[error("笔记类型 {0} 已被使用，不能修改字段结构")]
    TypeInUseForUpdate(i64),
    #[error("笔记类型 {0} 已被使用，不能删除")]
    TypeInUseForDelete(i64),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateNoteType {
    pub name: Option<String>,
    /// 提供时整体替换字段列表；已被使用的类型只允许修改顺序和可编辑属性。
    pub fields: Option<Vec<Field>>,
}

/// 管理笔记类型和字段定义。
#[derive(Debug, Clone)]
pub struct NoteTypeService;

impl NoteTypeService {
    fn validate(name: &str, fields: &[Field]) -> Result<()> {
        ensure!(
            !name.trim().is_empty(),
            NoteTypeError::InvalidInput("笔记类型名称不能为空".into())
        );
        ensure!(
            !fields.is_empty(),
            NoteTypeError::InvalidInput("请至少添加一个字段".into())
        );
        let mut names = HashSet::new();
        for field in fields {
            ensure!(
                !field.name.trim().is_empty(),
                NoteTypeError::InvalidInput("字段名称不能为空".into())
            );
            ensure!(
                names.insert(&field.name),
                NoteTypeError::InvalidInput("字段名称不能重复".into())
            );
        }
        Ok(())
    }

    fn validate_id(id: i64) -> Result<()> {
        ensure!(
            id > 0,
            NoteTypeError::InvalidInput("请选择有效的笔记类型".into())
        );
        Ok(())
    }

    pub async fn create_type(
        conn: &mut SqliteConnection,
        input: &CreateNoteType,
    ) -> Result<NoteType> {
        Self::validate(&input.name, &input.fields)?;
        let input = CreateNoteType {
            name: input.name.trim().to_owned(),
            fields: input.fields.clone(),
        };
        NoteTypeRepository::create(conn, &input).await
    }

    pub async fn get_type(conn: &mut SqliteConnection, id: i64) -> Result<NoteType> {
        Self::validate_id(id)?;
        NoteTypeRepository::find_by_id(conn, id)
            .await?
            .ok_or_else(|| NoteTypeError::TypeNotFound(id).into())
    }

    pub async fn list_types(conn: &mut SqliteConnection) -> Result<Vec<NoteType>> {
        NoteTypeRepository::find_all(conn).await
    }

    pub async fn update_type(
        conn: &mut SqliteConnection,
        id: i64,
        input: &UpdateNoteType,
    ) -> Result<NoteType> {
        Self::validate_id(id)?;
        // 与创建/修改卡片共用 SQLite 写锁，避免检查引用后出现并发写入。
        let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
        let mut note_type = NoteTypeRepository::find_by_id(&mut tx, id)
            .await?
            .ok_or(NoteTypeError::TypeNotFound(id))?;
        let original = note_type.clone();
        if let Some(name) = &input.name {
            note_type.name = name.trim().to_owned();
        }
        if let Some(fields) = &input.fields {
            note_type.fields = fields.clone();
        }
        Self::validate(&note_type.name, &note_type.fields)?;
        let same_structure = original.fields.len() == note_type.fields.len()
            && original.fields.iter().all(|old| {
                note_type
                    .fields
                    .iter()
                    .any(|new| old.name == new.name && old.field_type == new.field_type)
            });
        if !same_structure {
            ensure!(
                !NoteRepository::exists_by_note_type(&mut tx, id).await?,
                NoteTypeError::TypeInUseForUpdate(id)
            );
        }
        NoteTypeRepository::update(&mut tx, &note_type).await?;
        tx.commit().await?;
        Ok(note_type)
    }

    pub async fn delete_type(conn: &mut SqliteConnection, id: i64) -> Result<()> {
        Self::validate_id(id)?;
        let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
        NoteTypeRepository::find_by_id(&mut tx, id)
            .await?
            .ok_or(NoteTypeError::TypeNotFound(id))?;
        ensure!(
            !NoteRepository::exists_by_note_type(&mut tx, id).await?,
            NoteTypeError::TypeInUseForDelete(id)
        );
        NoteTypeRepository::delete_by_id(&mut tx, id).await?;
        tx.commit().await?;
        Ok(())
    }
}
