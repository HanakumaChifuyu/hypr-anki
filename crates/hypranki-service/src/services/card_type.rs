use anyhow::{Result, anyhow};
use hypranki_storage::models::card_type::{CardType, Field};
use hypranki_storage::repository::{card, card_type};
use sqlx::{Connection, Error, SqliteConnection};

#[derive(Debug, thiserror::Error)]
pub enum CardTypeError {
    #[error("A record with the same name: {name} already exists.")]
    NameAlreadyExist { name: String },

    #[error("The array length is empty.")]
    EmptyArray,

    #[error("No rows returned.")]
    RowNotFound,

    #[error("This cardtype is still being used.")]
    InUse,
}

pub async fn create(conn: &mut SqliteConnection, name: &str, fields: &[Field]) -> Result<CardType> {
    let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
    if card_type::exist_by_name(&mut tx, name).await? {
        tx.commit().await?;
        return Err(CardTypeError::NameAlreadyExist { name: name.into() }.into());
    }
    if fields.len() == 0 {
        tx.commit().await?;
        return Err(CardTypeError::EmptyArray.into());
    }

    let card_type = card_type::create_card_type(&mut tx, name, fields).await?;
    tx.commit().await?;
    Ok(card_type)
}

pub async fn delete_by_id(conn: &mut SqliteConnection, id: uuid::Uuid) -> Result<bool> {
    let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
    if card_type::find_by_id(&mut tx, id).await?.is_none() {
        return Err(CardTypeError::RowNotFound.into());
    }
    if card::exist_by_card_type(&mut tx, id).await? {
        return Err(CardTypeError::InUse.into());
    }
    let result = card_type::delete_by_id(&mut tx, id).await?;
    tx.commit().await?;
    Ok(result)
}
