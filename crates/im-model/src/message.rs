#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageState {
    Sending,
    Sent,
    Failed,
    /// The request left this machine but no answer came back. Never resent automatically.
    Uncertain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageKind {
    Text,
    Unsupported,
}

/// One row of an open conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct MessageRow {
    pub local_id: i64,
    pub server_id: Option<String>,
    pub client_id: Option<u64>,
    pub sender_id: String,
    pub sender_name: String,
    pub body: String,
    pub kind: MessageKind,
    pub ts_ms: i64,
    pub outgoing: bool,
    pub state: MessageState,
    /// Its sender took it back. `body` is what it said, or empty if it never reached us.
    pub recalled: bool,
}
