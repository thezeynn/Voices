use axum::body::Body;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use uuid::Uuid;
use voices_shared::AttachmentDto;

use crate::error::{AppError, AppResult};
use crate::files::services;
use crate::middleware::{verify_access_token, AuthUser};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct DownloadQuery {
    pub token: Option<String>,
}

pub async fn upload_file(
    State(state): State<AppState>,
    auth: AuthUser,
    mut multipart: Multipart,
) -> AppResult<(StatusCode, Json<AttachmentDto>)> {
    let mut file_name = None;
    let mut content_type = None;
    let mut bytes_opt = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid multipart payload: {e}")))?
    {
        if field.name() == Some("file") {
            file_name = field.file_name().map(String::from);
            content_type = field.content_type().map(String::from);
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("Failed reading file: {e}")))?;
            if bytes.len() > state.config.max_upload_size_bytes {
                return Err(AppError::PayloadTooLarge(format!(
                    "File exceeds maximum size of {} bytes",
                    state.config.max_upload_size_bytes
                )));
            }
            bytes_opt = Some(bytes.to_vec());
            break;
        }
    }

    let bytes = bytes_opt.ok_or_else(|| AppError::BadRequest("Missing 'file' field".into()))?;
    let name = file_name.unwrap_or_else(|| "upload.bin".into());

    let dto = services::store_attachment(
        &state,
        auth.user_id,
        &name,
        content_type.as_deref(),
        &bytes,
    )
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn download_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<DownloadQuery>,
    Path(attachment_id): Path<Uuid>,
) -> AppResult<Response> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(String::from)
        .or(q.token)
        .ok_or_else(|| AppError::Unauthorized("Missing authentication token".into()))?;

    let auth = verify_access_token(&state, &token).await?;
    let (file_name, mime_type, data) =
        services::load_attachment(&state, auth.user_id, attachment_id).await?;

    let mut resp = Response::new(Body::from(data));
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&mime_type)
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
    );
    let safe_name = file_name.replace('"', "");
    if let Ok(disp) = HeaderValue::from_str(&format!("inline; filename=\"{safe_name}\"")) {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, disp);
    }
    Ok(resp)
}

pub async fn delete_file(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(attachment_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::delete_attachment(&state, auth.user_id, attachment_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn serve_avatar(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> AppResult<Response> {
    // Prevent path traversal
    if key.contains('/') || key.contains('\\') || key.contains("..") {
        return Err(AppError::BadRequest("Invalid avatar key".into()));
    }

    let db_row = sqlx::query_as::<_, (String, Vec<u8>)>(
        "SELECT mime_type, data FROM user_avatars WHERE avatar_key = $1",
    )
    .bind(&key)
    .fetch_optional(&state.db)
    .await?;

    let (mime, data) = if let Some((mime_type, bytes)) = db_row {
        (mime_type, bytes)
    } else {
        let path = std::path::Path::new(&state.config.local_storage_path)
            .join("avatars")
            .join(&key);

        let bytes = tokio::fs::read(&path)
            .await
            .map_err(|_| AppError::NotFound("Avatar not found".into()))?;
        let mime_type = mime_guess::from_path(&path)
            .first_or_octet_stream()
            .to_string();
        (mime_type, bytes)
    };

    let mut resp = Response::new(Body::from(data));
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&mime)
            .unwrap_or_else(|_| HeaderValue::from_static("image/png")),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    Ok(resp)
}
