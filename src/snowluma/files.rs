use std::io;
use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use uuid::Uuid;

use crate::api::StreamOptions;
use crate::onebot::{action::Action, response::ApiResponse};
use crate::{Api, Error, Result};

const UPLOAD_ACTION: &str = "upload_file_stream";
const DEFAULT_UPLOAD_CHUNK_SIZE: usize = 64 * 1024;
const MAX_UPLOAD_CHUNK_SIZE: usize = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct UploadOptions {
    pub chunk_size: usize,

    pub stream_id: Option<String>,
    pub filename: Option<String>,

    pub expected_sha256: Option<String>,

    pub file_retention: Option<u64>,

    pub stream_options: StreamOptions,
}

impl Default for UploadOptions {
    fn default() -> Self {
        Self {
            chunk_size: DEFAULT_UPLOAD_CHUNK_SIZE,
            stream_id: None,
            filename: None,
            expected_sha256: None,
            file_retention: None,
            stream_options: StreamOptions::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UploadComplete {
    pub stream_id: String,
    pub received_chunks: u64,
    pub total_chunks: u64,

    pub file_path: String,
    pub file_name: String,
    pub file_size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DownloadKind {
    #[default]
    File,
    Image,
    Record,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Download {
    pub file: Option<String>,
    pub file_id: Option<String>,
    pub chunk_size: Option<usize>,
    pub kind: DownloadKind,
}

impl Download {
    pub fn file(file: impl Into<String>) -> Self {
        Self {
            file: Some(file.into()),
            ..Self::default()
        }
    }

    pub fn file_id(file_id: impl Into<String>) -> Self {
        Self {
            file_id: Some(file_id.into()),
            ..Self::default()
        }
    }

    pub fn with_kind(mut self, kind: DownloadKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn with_chunk_size(mut self, chunk_size: usize) -> Self {
        self.chunk_size = Some(chunk_size);
        self
    }

    fn into_action(self) -> Result<Action> {
        let mut params = json!({});
        if let Some(file) = self.file.filter(|file| !file.is_empty()) {
            params["file"] = json!(file);
        }
        if let Some(file_id) = self.file_id.filter(|file_id| !file_id.is_empty()) {
            params["file_id"] = json!(file_id);
        }
        if params.get("file").is_none() && params.get("file_id").is_none() {
            return Err(invalid_input("download requires a file or file_id"));
        }
        if let Some(chunk_size) = self.chunk_size {
            if chunk_size == 0 {
                return Err(invalid_input("download chunk_size must be positive"));
            }
            params["chunk_size"] = json!(chunk_size);
        }
        let action = match self.kind {
            DownloadKind::File => "download_file_stream",
            DownloadKind::Image => "download_file_image_stream",
            DownloadKind::Record => "download_file_record_stream",
        };
        Ok(Action::new(action, params))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DownloadInfo {
    pub file_name: String,

    pub file_size: u64,
    pub chunk_size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadComplete {
    pub info: DownloadInfo,
    pub total_chunks: u64,
    pub total_bytes: u64,
    pub message: String,
}

pub async fn upload<R: AsyncRead + Unpin>(
    api: &Api,
    mut source: R,
    declared_size: u64,
    options: UploadOptions,
) -> Result<UploadComplete> {
    if !(1..=MAX_UPLOAD_CHUNK_SIZE).contains(&options.chunk_size) {
        return Err(invalid_input(
            "upload chunk_size must be between 1 and 1048576",
        ));
    }
    let stream_id = options
        .stream_id
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    if !(1..=128).contains(&stream_id.len())
        || !stream_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err(invalid_input(
            "upload stream_id must contain 1–128 ASCII letters, digits, underscores or hyphens",
        ));
    }
    if options
        .expected_sha256
        .as_deref()
        .is_some_and(|digest| !valid_sha256(digest))
    {
        return Err(invalid_input(
            "upload expected_sha256 must contain 64 hex digits",
        ));
    }

    let chunk_size = options.chunk_size as u64;
    let total_chunks = declared_size.div_ceil(chunk_size).max(1);
    let mut remaining = declared_size;
    let mut buffer = vec![0; declared_size.min(chunk_size) as usize];
    for index in 0..total_chunks {
        let size = remaining.min(chunk_size);
        let bytes = &mut buffer[..size as usize];
        read_upload_chunk(&mut source, bytes, index + 1 == total_chunks).await?;

        let mut params = json!({
            "stream_id": stream_id,
            "total_chunks": total_chunks,
            "file_size": declared_size,
            "chunk_index": index,
            "chunk_data": BASE64.encode(bytes),
        });
        if let Some(filename) = &options.filename {
            params["filename"] = json!(filename);
        }
        if let Some(digest) = &options.expected_sha256 {
            params["expected_sha256"] = json!(digest);
        }
        if let Some(retention) = options.file_retention {
            params["file_retention"] = json!(retention);
        }

        let data = upload_ack(api, params, options.stream_options.clone()).await?;
        validate_chunk_ack(&data, &stream_id, total_chunks, index)?;
        remaining -= size;
    }

    let data = upload_ack(
        api,
        json!({ "stream_id": stream_id, "is_complete": true }),
        options.stream_options,
    )
    .await?;
    validate_upload_complete(
        data,
        &stream_id,
        total_chunks,
        declared_size,
        options.expected_sha256.as_deref(),
    )
}

pub async fn upload_file(
    api: &Api,
    path: impl AsRef<Path>,
    mut options: UploadOptions,
) -> Result<UploadComplete> {
    let path = path.as_ref();
    let source = tokio::fs::File::open(path).await?;
    let metadata = source.metadata().await?;
    if !metadata.is_file() {
        return Err(invalid_input("upload_file requires a regular file"));
    }
    if options.filename.is_none() {
        options.filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned);
    }
    upload(api, source, metadata.len(), options).await
}

pub async fn download<W: AsyncWrite + Unpin>(
    api: &Api,
    request: Download,
    target: W,
    options: StreamOptions,
) -> Result<DownloadComplete> {
    download_action(api, request.into_action()?, target, options).await
}

pub async fn download_file(
    api: &Api,
    request: Download,
    path: impl AsRef<Path>,
    options: StreamOptions,
) -> Result<DownloadComplete> {
    let action = request.into_action()?;
    let target = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .await?;
    download_action(api, action, target, options).await
}

async fn download_action<W: AsyncWrite + Unpin>(
    api: &Api,
    action: Action,
    mut target: W,
    options: StreamOptions,
) -> Result<DownloadComplete> {
    let mut responses = api.request_stream(action, options).await?;
    let mut state = DownloadState::default();
    while let Some(envelope) = responses.next().await {
        let data = stream_data(envelope?)?;
        match (data["type"].as_str(), data["data_type"].as_str()) {
            (Some("stream"), Some("file_info")) => state.set_info(data)?,
            (Some("stream"), Some("file_chunk")) => {
                let bytes = state.decode_chunk(data)?;
                target.write_all(&bytes).await?;
            }
            (Some("response"), Some("file_complete")) => {
                let complete = state.finish(data)?;
                drop(responses);
                target.flush().await?;
                return Ok(complete);
            }
            _ => {
                return Err(invalid_response(
                    "unexpected download frame type or data_type",
                ));
            }
        }
    }
    Err(invalid_response("download ended before file_complete"))
}

async fn read_upload_chunk<R: AsyncRead + Unpin>(
    source: &mut R,
    bytes: &mut [u8],
    last: bool,
) -> Result<()> {
    source.read_exact(bytes).await.map_err(|error| {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "upload source is shorter than declared_size",
            )
        } else {
            error
        }
    })?;
    if last && source.read(&mut [0]).await? != 0 {
        return Err(invalid_input("upload source is longer than declared_size"));
    }
    Ok(())
}

async fn upload_ack(api: &Api, params: Value, options: StreamOptions) -> Result<Value> {
    let mut responses = api
        .request_stream(Action::new(UPLOAD_ACTION, params), options)
        .await?;
    let envelope = responses
        .next()
        .await
        .ok_or_else(|| invalid_response("upload request returned no acknowledgement"))??;
    let data = stream_data(envelope)?;

    if let Some(extra) = responses.next().await {
        stream_data(extra?)?;
        return Err(invalid_response(
            "upload request returned multiple acknowledgements",
        ));
    }
    Ok(data)
}

fn validate_chunk_ack(data: &Value, stream_id: &str, total_chunks: u64, index: u64) -> Result<()> {
    if data["type"].as_str() != Some("stream")
        || data["status"].as_str() != Some("chunk_received")
        || data["stream_id"].as_str() != Some(stream_id)
        || data["total_chunks"].as_u64() != Some(total_chunks)
        || data["received_chunks"].as_u64() != Some(index + 1)
    {
        return Err(invalid_response(format!(
            "acknowledgement did not match upload chunk {index}"
        )));
    }
    Ok(())
}

fn validate_upload_complete(
    data: Value,
    stream_id: &str,
    total_chunks: u64,
    declared_size: u64,
    expected_sha256: Option<&str>,
) -> Result<UploadComplete> {
    if data["type"].as_str() != Some("response") || data["status"].as_str() != Some("file_complete")
    {
        return Err(invalid_response(
            "expected an upload file_complete response",
        ));
    }
    let complete: UploadComplete = payload_as(data, "upload completion")?;
    if complete.stream_id != stream_id
        || complete.total_chunks != total_chunks
        || complete.received_chunks != total_chunks
        || complete.file_size != declared_size
        || complete.file_path.is_empty()
    {
        return Err(invalid_response(
            "upload completion did not match the uploaded file",
        ));
    }
    if !valid_sha256(&complete.sha256) {
        return Err(invalid_response("invalid SHA-256 in upload completion"));
    }
    if expected_sha256.is_some_and(|expected| !expected.eq_ignore_ascii_case(&complete.sha256)) {
        return Err(invalid_response(
            "upload completion SHA-256 did not match expected_sha256",
        ));
    }
    Ok(complete)
}

#[derive(Default)]
struct DownloadState {
    info: Option<DownloadInfo>,
    chunks: u64,
    bytes: u64,
}

#[derive(Deserialize)]
struct Chunk {
    index: u64,
    data: String,
    size: u64,
    base64_size: u64,
    progress: f64,
}

#[derive(Deserialize)]
struct Completion {
    file_name: String,
    total_chunks: u64,
    total_bytes: u64,
    message: String,
}

impl DownloadState {
    fn set_info(&mut self, data: Value) -> Result<()> {
        if self.info.is_some() {
            return Err(invalid_response("duplicate download file_info"));
        }
        let info: DownloadInfo = payload_as(data, "download file_info")?;
        if info.chunk_size == 0 {
            return Err(invalid_response(
                "download file_info chunk_size must be positive",
            ));
        }
        self.info = Some(info);
        Ok(())
    }

    fn decode_chunk(&mut self, data: Value) -> Result<Vec<u8>> {
        let info = self
            .info
            .as_ref()
            .ok_or_else(|| invalid_response("download file_chunk arrived before file_info"))?;
        let chunk: Chunk = payload_as(data, "download file_chunk")?;
        if chunk.index != self.chunks {
            return Err(invalid_response(format!(
                "expected download chunk index {}, got {}",
                self.chunks, chunk.index
            )));
        }
        if chunk.base64_size != chunk.data.len() as u64 || !(0.0..=100.0).contains(&chunk.progress)
        {
            return Err(invalid_response(
                "invalid base64_size or progress in download chunk",
            ));
        }

        let bytes = BASE64
            .decode(chunk.data)
            .map_err(|_| invalid_response("invalid canonical base64 in download chunk"))?;
        let size = bytes.len() as u64;
        if size != chunk.size {
            return Err(invalid_response(
                "decoded download chunk length did not match size",
            ));
        }
        let total = self
            .bytes
            .checked_add(size)
            .ok_or_else(|| invalid_response("download byte count overflow"))?;
        if info.file_size != 0 && total > info.file_size {
            return Err(invalid_response(
                "download exceeded the announced file_size",
            ));
        }
        self.chunks = self
            .chunks
            .checked_add(1)
            .ok_or_else(|| invalid_response("download chunk count overflow"))?;
        self.bytes = total;
        Ok(bytes)
    }

    fn finish(self, data: Value) -> Result<DownloadComplete> {
        let info = self
            .info
            .ok_or_else(|| invalid_response("download file_complete arrived before file_info"))?;
        let complete: Completion = payload_as(data, "download file_complete")?;
        if complete.file_name != info.file_name
            || complete.total_chunks != self.chunks
            || complete.total_bytes != self.bytes
            || (info.file_size != 0 && info.file_size != self.bytes)
        {
            return Err(invalid_response(
                "download completion did not match the received file",
            ));
        }
        Ok(DownloadComplete {
            info,
            total_chunks: complete.total_chunks,
            total_bytes: complete.total_bytes,
            message: complete.message,
        })
    }
}

fn stream_data(response: ApiResponse) -> Result<Value> {
    let marked = response.extra.get("stream").and_then(Value::as_str) == Some("stream-action");

    let data = response.into_data()?;
    if !marked {
        return Err(invalid_response("missing or invalid stream-action marker"));
    }
    Ok(data)
}

fn payload_as<T: DeserializeOwned>(data: Value, frame: &str) -> Result<T> {
    serde_json::from_value(data).map_err(|_| invalid_response(format!("invalid {frame} fields")))
}

fn valid_sha256(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn invalid_input(message: &'static str) -> Error {
    io::Error::new(io::ErrorKind::InvalidInput, message).into()
}

fn invalid_response(message: impl std::fmt::Display) -> Error {
    Error::InvalidResponse(format!("SnowLuma file stream: {message}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(file_size: u64) -> Value {
        json!({"file_name": "test", "file_size": file_size, "chunk_size": 2})
    }

    fn chunk() -> Value {
        json!({"index": 0, "data": "YWI=", "size": 2, "base64_size": 4, "progress": 100})
    }

    fn complete(chunks: u64, bytes: u64) -> Value {
        json!({"file_name": "test", "total_chunks": chunks, "total_bytes": bytes, "message": "done"})
    }

    #[test]
    fn builds_download_actions_with_only_supplied_parameters() {
        let file = Download::file("path").into_action().unwrap();
        assert_eq!(file.action, "download_file_stream");
        assert_eq!(file.params, json!({"file": "path"}));

        let image = Download::file_id("media")
            .with_kind(DownloadKind::Image)
            .with_chunk_size(2048)
            .into_action()
            .unwrap();
        assert_eq!(image.action, "download_file_image_stream");
        assert_eq!(
            image.params,
            json!({"file_id": "media", "chunk_size": 2048})
        );
        assert!(Download::default().into_action().is_err());
        assert!(
            Download::file("path")
                .with_chunk_size(0)
                .into_action()
                .is_err()
        );
    }

    #[test]
    fn preserves_failed_envelopes_and_requires_the_marker_for_success() {
        let failed = ApiResponse::parse(&json!({"status": "failed", "retcode": 1500})).unwrap();
        assert!(matches!(
            stream_data(failed),
            Err(Error::ApiFailed { retcode: 1500, .. })
        ));
        let unmarked =
            ApiResponse::parse(&json!({"status": "ok", "retcode": 0, "data": {}})).unwrap();
        assert!(matches!(
            stream_data(unmarked),
            Err(Error::InvalidResponse(_))
        ));
    }

    #[tokio::test]
    async fn checks_short_long_and_empty_upload_sources() {
        let mut short = &b"a"[..];
        let mut bytes = [0; 2];
        assert!(
            matches!(read_upload_chunk(&mut short, &mut bytes, true).await,
            Err(Error::Io(e)) if e.kind() == io::ErrorKind::UnexpectedEof)
        );
        for extra in [&b"x"[..], &b"\n"[..]] {
            let mut input = b"abc".to_vec();
            input.extend_from_slice(extra);
            let mut long = &input[..];
            read_upload_chunk(&mut long, &mut bytes, false)
                .await
                .unwrap();
            assert!(
                matches!(read_upload_chunk(&mut long, &mut bytes[..1], true).await,
                Err(Error::Io(e)) if e.kind() == io::ErrorKind::InvalidInput)
            );
        }
        let mut exact = &b"abc"[..];
        read_upload_chunk(&mut exact, &mut bytes, false)
            .await
            .unwrap();
        assert_eq!(&bytes, b"ab");
        read_upload_chunk(&mut exact, &mut bytes[..1], true)
            .await
            .unwrap();
        assert_eq!(bytes[0], b'c');
        read_upload_chunk(&mut &b""[..], &mut [], true)
            .await
            .unwrap();
    }

    #[test]
    fn checks_upload_ack_and_completion() {
        let mut ack = json!({"type": "stream", "status": "chunk_received", "stream_id": "id",
            "received_chunks": 1, "total_chunks": 2});
        validate_chunk_ack(&ack, "id", 2, 0).unwrap();
        ack["received_chunks"] = json!(2);
        assert!(validate_chunk_ack(&ack, "id", 2, 0).is_err());

        let mut complete = json!({"type": "response", "status": "file_complete", "stream_id": "id",
            "received_chunks": 2, "total_chunks": 2, "file_size": 3, "file_name": "test",
            "file_path": "/remote/test", "sha256": "a".repeat(64)});
        let result = validate_upload_complete(complete.clone(), "id", 2, 3, Some(&"A".repeat(64)));
        assert_eq!(result.unwrap().file_path, "/remote/test");
        assert!(
            validate_upload_complete(complete.clone(), "id", 2, 3, Some(&"b".repeat(64))).is_err()
        );
        complete["file_size"] = json!(4);
        assert!(validate_upload_complete(complete, "id", 2, 3, None).is_err());
    }

    #[test]
    fn verifies_download_metadata_and_totals() {
        for initial_size in [0, 2] {
            let mut state = DownloadState::default();
            state.set_info(info(initial_size)).unwrap();
            assert_eq!(state.decode_chunk(chunk()).unwrap(), b"ab");
            let verified = state.finish(complete(1, 2)).unwrap();
            assert_eq!(verified.info.file_size, initial_size);
            assert_eq!(verified.total_bytes, 2);
        }
        let mut state = DownloadState::default();
        state.set_info(info(0)).unwrap();
        assert_eq!(state.finish(complete(0, 0)).unwrap().total_chunks, 0);
    }

    #[test]
    fn rejects_invalid_download_frames() {
        let mut state = DownloadState::default();
        assert!(state.decode_chunk(chunk()).is_err());
        state.set_info(info(2)).unwrap();
        assert!(state.set_info(info(2)).is_err());
        for (field, invalid) in [
            ("index", json!(1)),
            ("data", json!("YWL=")),
            ("data", json!("YWI ")),
            ("data", json!("YWI")),
            ("base64_size", json!(5)),
            ("progress", json!(101)),
            ("size", json!(3)),
        ] {
            let mut frame = chunk();
            frame[field] = invalid;
            if field == "data" {
                frame["base64_size"] = json!(frame["data"].as_str().unwrap().len());
            }
            assert!(
                state.decode_chunk(frame).is_err(),
                "accepted invalid {field}"
            );
        }
        state.decode_chunk(chunk()).unwrap();
        assert!(state.decode_chunk(chunk()).is_err());
        assert!(state.finish(complete(1, 3)).is_err());
    }
}
