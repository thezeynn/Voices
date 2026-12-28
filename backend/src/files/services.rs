use std::path::Path;

use chrono::{DateTime, Utc};
use sqlx::FromRow;
use uuid::Uuid;
use voices_shared::AttachmentDto;

use crate::error::{AppError, AppResult};
use crate::AppState;

const ALLOWED_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "pdf", "txt", "zip", "docx", "xlsx", "csv", "md", "json",
];

#[derive(Debug, FromRow)]
struct AttachmentMetaRow {
    uploader_id: Uuid,
    conversation_id: Option<Uuid>,
    channel_id: Option<Uuid>,
    file_name: String,
    mime_type: String,
    storage_key: String,
}

pub fn validate_extension(file_name: &str) -> AppResult<String> {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    if !ALLOWED_EXTENSIONS.contains(&ext.as_str()) {
        return Err(AppError::BadRequest(format!(
            "File extension '.{ext}' is not permitted"
        )));
    }
    Ok(ext)
}

/// Validates file magic bytes / signatures against the declared extension.
pub fn validate_file_content(ext: &str, bytes: &[u8]) -> AppResult<()> {
    if bytes.is_empty() {
        return Err(AppError::BadRequest("Cannot upload empty file".into()));
    }

    let valid = match ext {
        "png" => bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
        "jpg" | "jpeg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "webp" => bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP",
        "pdf" => bytes.starts_with(b"%PDF-"),
        "zip" | "docx" | "xlsx" => {
            bytes.starts_with(b"PK\x03\x04")
                || bytes.starts_with(b"PK\x05\x06")
                || bytes.starts_with(b"PK\x07\x08")
        }
        "txt" | "csv" | "md" | "json" => {
            !bytes.contains(&0)
                && !bytes.starts_with(b"MZ")
                && !bytes.starts_with(b"\x7fELF")
                && std::str::from_utf8(bytes).is_ok()
        }
        _ => false,
    };

    if !valid {
        return Err(AppError::BadRequest(format!(
            "File content does not match '.{ext}' format"
        )));
    }
    Ok(())
}

pub async fn store_attachment(
    state: &AppState,
    uploader_id: Uuid,
    file_name: &str,
    provided_mime: Option<&str>,
    bytes: &[u8],
) -> AppResult<AttachmentDto> {
    if bytes.is_empty() {
        return Err(AppError::BadRequest("Cannot upload empty file".into()));
    }

    let ext = validate_extension(file_name)?;
    validate_file_content(&ext, bytes)?;
    let mime_type = provided_mime
        .filter(|m| !m.is_empty() && *m != "application/octet-stream")
        .map(String::from)
        .unwrap_or_else(|| {
            mime_guess::from_ext(&ext)
                .first_or_octet_stream()
                .to_string()
        });

    let attachments_dir = Path::new(&state.config.local_storage_path).join("attachments");
    tokio::fs::create_dir_all(&attachments_dir)
        .await
        .map_err(|e| AppError::Internal(format!("Storage init failed: {e}")))?;

    let storage_key = format!("{}_{}.{}", uploader_id, Uuid::new_v4(), ext);
    let full_path = attachments_dir.join(&storage_key);
    tokio::fs::write(&full_path, bytes)
        .await
        .map_err(|e| AppError::Internal(format!("Failed writing file: {e}")))?;

    let safe_name = Path::new(file_name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();

    let row: (Uuid, DateTime<Utc>) = sqlx::query_as(
        r#"
        INSERT INTO attachments (uploader_id, file_name, mime_type, file_size, storage_key, storage_backend)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, created_at
        "#,
    )
    .bind(uploader_id)
    .bind(&safe_name)
    .bind(&mime_type)
    .bind(bytes.len() as i64)
    .bind(&storage_key)
    .bind(&state.config.storage_backend)
    .fetch_one(&state.db)
    .await?;

    let is_image = mime_type.starts_with("image/");
    Ok(AttachmentDto {
        id: row.0,
        file_name: safe_name,
        mime_type,
        file_size: bytes.len() as i64,
        download_url: format!("/api/v1/files/{}/download", row.0),
        is_image,
        created_at: row.1,
    })
}

pub async fn load_attachment(
    state: &AppState,
    user_id: Uuid,
    attachment_id: Uuid,
) -> AppResult<(String, String, Vec<u8>)> {
    let meta = sqlx::query_as::<_, AttachmentMetaRow>(
        "SELECT uploader_id, conversation_id, channel_id, file_name, mime_type, storage_key FROM attachments WHERE id = $1",
    )
    .bind(attachment_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Attachment not found".into()))?;

    ensure_attachment_access(&state.db, user_id, &meta).await?;

    let full_path = Path::new(&state.config.local_storage_path)
        .join("attachments")
        .join(&meta.storage_key);

    let data = tokio::fs::read(&full_path)
        .await
        .map_err(|_| AppError::NotFound("Stored file missing".into()))?;

    Ok((meta.file_name, meta.mime_type, data))
}

pub async fn delete_attachment(
    state: &AppState,
    user_id: Uuid,
    attachment_id: Uuid,
) -> AppResult<()> {
    let meta = sqlx::query_as::<_, AttachmentMetaRow>(
        "SELECT uploader_id, conversation_id, channel_id, file_name, mime_type, storage_key FROM attachments WHERE id = $1",
    )
    .bind(attachment_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Attachment not found".into()))?;

    if meta.uploader_id != user_id {
        return Err(AppError::Forbidden(
            "Only the uploader can delete this attachment".into(),
        ));
    }

    sqlx::query("DELETE FROM attachments WHERE id = $1")
        .bind(attachment_id)
        .execute(&state.db)
        .await?;

    let full_path = Path::new(&state.config.local_storage_path)
        .join("attachments")
        .join(&meta.storage_key);
    let _ = tokio::fs::remove_file(full_path).await;

    Ok(())
}

async fn ensure_attachment_access(
    db: &sqlx::PgPool,
    user_id: Uuid,
    meta: &AttachmentMetaRow,
) -> AppResult<()> {
    if meta.uploader_id == user_id {
        return Ok(());
    }
    if let Some(conv_id) = meta.conversation_id {
        let m: Option<(Uuid,)> = sqlx::query_as(
            "SELECT user_id FROM conversation_members WHERE conversation_id = $1 AND user_id = $2",
        )
        .bind(conv_id)
        .bind(user_id)
        .fetch_optional(db)
        .await?;
        if m.is_some() {
            return Ok(());
        }
    }
    if let Some(chan_id) = meta.channel_id {
        let m: Option<(Uuid,)> = sqlx::query_as(
            "SELECT gm.user_id FROM group_members gm JOIN channels c ON c.group_id = gm.group_id WHERE c.id = $1 AND gm.user_id = $2",
        )
        .bind(chan_id)
        .bind(user_id)
        .fetch_optional(db)
        .await?;
        if m.is_some() {
            return Ok(());
        }
    }
    Err(AppError::Forbidden(
        "You do not have access to this file".into(),
    ))
}
