use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use im_crypto::open_frame;
use serde_json::Value;
use zeroize::Zeroizing;

const VERSION: u8 = 1;
const HEADER_LEN: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub cmd: u16,
    pub sub: u8,
    /// Decrypted. `Null` when the frame has no body.
    pub body: Value,
}

pub fn encode_frame(cmd: u16, sub: u8, body: &Value) -> Vec<u8> {
    let [low, high] = cmd.to_le_bytes();
    let mut bytes = vec![VERSION, low, high, sub];
    bytes.extend_from_slice(body.to_string().as_bytes());
    bytes
}

/// Decodes the frames of one connection. The key arrives in its first frame, so every
/// connection needs a codec of its own.
#[derive(Default)]
pub struct FrameCodec {
    key: Option<Zeroizing<Vec<u8>>>,
}

impl FrameCodec {
    /// `None` for anything that cannot be understood; the connection stays usable.
    pub fn decode(&mut self, bytes: &[u8]) -> Option<Frame> {
        let (header, body) = bytes.split_at_checked(HEADER_LEN)?;
        let frame = |body| {
            let cmd = u16::from_le_bytes([header[1], header[2]]);
            Some(Frame {
                cmd,
                sub: header[3],
                body,
            })
        };
        if body.is_empty() {
            return frame(Value::Null);
        }
        let envelope: Value = serde_json::from_slice(body).ok().filter(Value::is_object)?;
        if let Some(key) = envelope["key"].as_str().filter(|key| !key.is_empty()) {
            self.key = Some(Zeroizing::new(BASE64.decode(key.trim()).ok()?));
        }
        let Some(data) = envelope["data"].as_str() else {
            return frame(envelope); // Already plain JSON.
        };
        let scheme = match &envelope["encrypt"] {
            Value::Null => 0,
            scheme => u8::try_from(scheme.as_u64()?).ok()?,
        };
        let key = self.key.as_deref().map(Vec::as_slice);
        let plain = open_frame(key, scheme, data).ok()?;
        if plain.is_empty() {
            return frame(Value::Null);
        }
        frame(serde_json::from_slice(&plain).ok()?)
    }
}
