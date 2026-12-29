use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bytes::Bytes;
use im_model::{ConversationId, ConversationKind, ErrorCode, Upload};
use im_transport::{AuthorizedSession, HttpClient, NetError, ServiceError};
use md5::{Digest, Md5};
use serde_json::{Value, json};
use tokio::task::spawn_blocking;
use tokio::time::sleep;

use crate::{dimensions, safe_name};

const PIECE: u64 = 2 << 20;
/// What the service takes at most.
pub const LARGEST: u64 = 1 << 30;
/// Larger pictures are sent as files.
const LARGEST_PICTURE: u64 = 30 << 20;
const TRIES: u32 = 3;

/// A file on this machine that somebody wants to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalFile {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    /// Only for what can be sent as a picture.
    pub picture: Option<(u32, u32)>,
}

impl LocalFile {
    /// Blocks. Folders, empty files and those that are too large are refused.
    pub fn look(path: &Path) -> Result<Self, ErrorCode> {
        let data = std::fs::metadata(path).map_err(|_| ErrorCode::NotFound)?;
        if !data.is_file() || data.len() == 0 || data.len() > LARGEST {
            return Err(ErrorCode::Rejected);
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let ending = path.extension().unwrap_or_default().to_ascii_lowercase();
        let known = ["jpg", "jpeg", "png", "webp"]
            .iter()
            .any(|kind| ending == *kind);
        let picture = if known && data.len() <= LARGEST_PICTURE {
            let bytes = std::fs::read(path).map_err(|_| ErrorCode::NotFound)?;
            dimensions(&bytes).ok()
        } else {
            None
        };
        Ok(Self {
            // Only a whole path can become an address.
            path: std::path::absolute(path).map_err(|_| ErrorCode::NotFound)?,
            name: safe_name(&name),
            size: data.len(),
            picture,
        })
    }
}

/// Hands a file to the service. The message that shows it is sent afterwards, so whatever goes
/// wrong here, nobody has received anything. `progress` hears how many bytes have arrived.
/// `sealed` is what goes instead of the content if only two people can read it. It is as long as that.
pub async fn upload(
    http: &HttpClient,
    session: &AuthorizedSession,
    to: &ConversationId,
    client_id: u64,
    file: &LocalFile,
    sealed: Option<Bytes>,
    mut progress: impl FnMut(u64) + Send,
) -> Result<Upload, ErrorCode> {
    let direct = to.kind == ConversationKind::Direct;
    let (kind, base) = place(direct);
    let what = if file.picture.is_some() {
        "photo_original"
    } else {
        "asyncfile"
    };
    let path = format!("/api/{base}/{what}/upload");
    let pieces = file.size.div_ceil(PIECE);
    let mut hash = Md5::new();
    let mut answer = Value::Null;
    for number in 0..pieces {
        let bytes = match &sealed {
            Some(sealed) => {
                let from = usize::try_from(number * PIECE).map_err(|_| ErrorCode::Internal)?;
                sealed.slice(from..sealed.len().min(from + PIECE as usize))
            }
            None => {
                let piece = read_piece(file.path.clone(), number * PIECE, file.size);
                Bytes::from(piece.await?)
            }
        };
        hash.update(&bytes);
        let mut params = json!({
            "totalChunk": pieces, "fileName": file.name, "clientId": client_id, "totalSize": file.size,
            "imei": session.identity.device_id, "isE2EE": u8::from(sealed.is_some()), "jxl": 0, "chunkId": number + 1,
        });
        if sealed.is_some() && file.picture.is_some() {
            params["eeType"] = json!("HD");
        }
        params[if direct { "toid" } else { "grid" }] = json!(to.remote_id);
        let sent = (number * PIECE + bytes.len() as u64).min(file.size);
        answer = send_piece(http, session, &path, kind, &params, &file.name, bytes).await?;
        progress(sent);
    }
    read_answer(&answer, file.picture.is_some(), in_letters(hash)).ok_or(ErrorCode::Rejected)
}

/// Hands over a small picture that is not a file, in one piece.
pub async fn upload_picture(
    http: &HttpClient,
    session: &AuthorizedSession,
    to: &ConversationId,
    client_id: u64,
    jpeg: Vec<u8>,
    is_sealed: bool,
) -> Result<Upload, ErrorCode> {
    let direct = to.kind == ConversationKind::Direct;
    let (kind, base) = place(direct);
    let name = format!("{client_id}.jpg");
    let mut params = json!({
        "totalChunk": 1, "fileName": name, "clientId": client_id, "totalSize": jpeg.len(),
        "imei": session.identity.device_id, "isE2EE": u8::from(is_sealed), "jxl": 0, "chunkId": 1,
    });
    if is_sealed {
        params["eeType"] = json!("normal");
    }
    params[if direct { "toid" } else { "grid" }] = json!(to.remote_id);
    let path = format!("/api/{base}/photo_original/upload");
    let answer = send_piece(http, session, &path, kind, &params, &name, jpeg.into()).await?;
    read_answer(&answer, true, String::new()).ok_or(ErrorCode::Rejected)
}

/// Hands over a recording, AAC as a whole, in one piece.
pub async fn upload_voice(
    http: &HttpClient,
    session: &AuthorizedSession,
    to: &ConversationId,
    client_id: u64,
    bytes: Vec<u8>,
    duration_ms: u32,
    is_sealed: bool,
) -> Result<Upload, ErrorCode> {
    let direct = to.kind == ConversationKind::Direct;
    let (kind, base) = place(direct);
    let name = format!("voice-{client_id}.aac");
    let mut params = json!({
        "clientId": client_id.to_string(), "fileName": name, "fileSize": bytes.len(), "totalSize": bytes.len(),
        "totalChunk": 1, "chunkId": 1, "duration": duration_ms.div_ceil(1000), "fileType": "aac",
        "imei": session.identity.device_id, "isE2EE": u8::from(is_sealed),
    });
    params[if direct { "toid" } else { "grid" }] = json!(to.remote_id);
    let path = format!("/api/{base}/voice/upload");
    let answer = send_piece(http, session, &path, kind, &params, &name, bytes.into()).await?;
    let text = |name: &str| answer[name].as_str().unwrap_or_default().to_owned();
    // The addresses come later, but may already be there.
    let (url, best) = (text("5"), text("6"));
    let id = id(&answer, "fileId").unwrap_or_default();
    let known = !id.is_empty() || !best.is_empty();
    known
        .then_some(Upload {
            id,
            url,
            best,
            ..Upload::default()
        })
        .ok_or(ErrorCode::Rejected)
}

fn in_letters(hash: Md5) -> String {
    let hash = hash.finalize();
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What the other side can check a file with.
pub fn checksum(bytes: &[u8]) -> String {
    in_letters(Md5::new_with_prefix(bytes))
}

/// The kind that goes beside the parameters, and the part of the address.
fn place(direct: bool) -> (u32, &'static str) {
    if direct {
        (2, "message")
    } else {
        (11, "group")
    }
}

async fn send_piece(
    http: &HttpClient,
    session: &AuthorizedSession,
    path: &str,
    kind: u32,
    params: &Value,
    name: &str,
    bytes: Bytes,
) -> Result<Value, ErrorCode> {
    let mut tries = 0;
    loop {
        tries += 1;
        // The number of the piece makes repeating it harmless.
        let sent = http.upload(session, path, Some(kind), params, name, bytes.clone());
        match sent.await {
            Ok(answer) => return Ok(answer),
            Err(
                ServiceError::Net(NetError::Offline | NetError::NoReply)
                | ServiceError::Http(500..),
            ) if tries < TRIES => {
                sleep(Duration::from_millis(400) * tries).await;
            }
            Err(error) => return Err(error.into()),
        }
    }
}

fn id(answer: &Value, name: &str) -> Option<String> {
    match &answer[name] {
        Value::String(text) if !text.is_empty() && text != "0" => Some(text.clone()),
        Value::Number(number) if number.as_i64() != Some(0) => Some(number.to_string()),
        _ => None,
    }
}

fn read_answer(answer: &Value, picture: bool, checksum: String) -> Option<Upload> {
    let id = |name: &str| id(answer, name);
    let text = |name: &str| answer[name].as_str().unwrap_or_default().to_owned();
    let upload = if picture {
        Upload {
            id: id("photoId")?,
            url: text("normalUrl"),
            best: text("hdUrl"),
            thumb: text("thumbUrl"),
            ..Upload::default()
        }
    } else {
        Upload {
            id: id("fileId")?,
            client_id: id("clientFileId").and_then(|id| id.parse().ok()),
            url: text("fileUrl"),
            checksum,
            ..Upload::default()
        }
    };
    (!picture || !upload.url.is_empty()).then_some(upload)
}

async fn read_piece(path: PathBuf, from: u64, size: u64) -> Result<Vec<u8>, ErrorCode> {
    let read = move || -> std::io::Result<Vec<u8>> {
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(from))?;
        let wanted = PIECE.min(size - from);
        let mut bytes = Vec::with_capacity(wanted as usize);
        file.take(wanted).read_to_end(&mut bytes)?;
        // Someone changed the file in the meantime.
        if bytes.len() as u64 != wanted {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        Ok(bytes)
    };
    let bytes = spawn_blocking(read)
        .await
        .map_err(|_| ErrorCode::Internal)?;
    bytes.map_err(|_| ErrorCode::NotFound)
}
