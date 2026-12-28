//! Plays the service and the phone that take a backup. See docs/plans/2026-12-28-m8-the-last-four.md.

use std::io::Read;

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use im_crypto::backup::BackupKey;
use im_crypto::transfer::{Field, fields};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const NONCE: [u8; 32] = [5; 32];

/// What the phone has restored: whose conversation, from whom, when, and the text, with the names of the phone.
pub type Restored = Vec<(String, String, u64, String)>;

#[derive(Default)]
pub(crate) struct Restore {
    pub(crate) refuses: bool,
    about: Value,
    file: Vec<u8>,
    pieces: u64,
    pub(crate) restored: Option<Restored>,
}

impl Restore {
    /// A command over the connection, and the data of its answer.
    pub(crate) fn hear(&mut self, cmd: u16, request: &Value) -> Value {
        if self.refuses {
            return json!({"reqId": request["reqId"], "err": 7});
        }
        match cmd {
            631 => {
                json!({"reqId": request["reqId"], "err": 0, "bkid": "bk1", "server_nonce": BASE64.encode(NONCE)})
            }
            630 => {
                self.about = request["data"].clone();
                assert_eq!(self.about["bkid"], "bk1");
                self.file.clear();
                json!({"reqId": request["reqId"], "err": 0, "bkid": "bk1"})
            }
            _ => {
                self.restored = Some(self.read());
                json!({"reqId": request["reqId"], "err": 0})
            }
        }
    }

    pub(crate) fn take(&mut self, params: &Value, piece: &[u8]) {
        assert_eq!(params["bkid"], "bk1");
        let batch: Value = serde_json::from_str(params["batch_data"].as_str().unwrap()).unwrap();
        self.pieces = batch["chunk_id"].as_u64().unwrap();
        self.file.extend_from_slice(piece);
        let is_last = batch["last"] == 1;
        assert_eq!(is_last, batch["chunk_id"] == batch["total_chunk"]);
        assert_eq!(is_last, batch["size"] == self.file.len());
    }

    fn read(&self) -> Restored {
        let sum = Sha256::digest(&self.file);
        let sum: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(self.about["checksum"], sum);
        assert_eq!(self.about["size"], self.file.len());
        let salt = BASE64.decode(self.about["client_salt"].as_str().unwrap());
        let key = BackupKey::new(&NONCE, &salt.unwrap()).unwrap();
        let (mut rest, mut original, mut restored) = (&self.file[..], 0, Vec::new());
        while let Some((length, more)) = rest.split_first_chunk() {
            let (block, more) = more.split_at(u32::from_le_bytes(*length) as usize);
            rest = more;
            let packed = key.open(block).unwrap();
            let mut chunk = Vec::new();
            ruzstd::decoding::StreamingDecoder::new(&packed[..])
                .unwrap()
                .read_to_end(&mut chunk)
                .unwrap();
            original += chunk.len();
            for partition in inner(&chunk, 2) {
                let name = text(inner(partition, 1).next().unwrap());
                for message in inner(partition, 2) {
                    let word = |place| inner(message, place).next().map(text).unwrap_or_default();
                    let when = fields(message).find_map(|field| match field.unwrap() {
                        (5, Field::Number(number)) => Some(number),
                        _ => None,
                    });
                    restored.push((name.clone(), word(1), when.unwrap(), word(7)));
                }
            }
        }
        assert_eq!(self.about["original_size"], original);
        assert_eq!(self.about["msg_count"], restored.len());
        restored
    }
}

fn inner(record: &[u8], place: u64) -> impl Iterator<Item = &[u8]> {
    fields(record).filter_map(move |field| match field.unwrap() {
        (at, Field::Bytes(bytes)) if at == place => Some(bytes),
        _ => None,
    })
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The two parts of the form: the sealed parameters, and the piece.
pub(crate) fn parts(form: &[u8]) -> (String, Vec<u8>) {
    let find = |within: &[u8], what: &[u8]| {
        within
            .windows(what.len())
            .position(|part| part == what)
            .unwrap()
    };
    let boundary = [b"\r\n", &form[..find(form, b"\r\n")]].concat();
    let part = |form: &[u8]| {
        let start = find(form, b"\r\n\r\n") + 4;
        let end = start + find(&form[start..], &boundary);
        (form[start..end].to_vec(), end)
    };
    let (params, end) = part(form);
    let (piece, _) = part(&form[end + 2..]);
    (text(&params), piece)
}
